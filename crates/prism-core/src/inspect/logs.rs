use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::error::PrismError;
use crate::paths::{
    canonicalize_contained, display_clean_path, resolve_game_root, resolve_instance_dir,
};
use crate::types::{InstanceId, PrismDataDir, SafeRelPath, TextSlice, UNTRUSTED_SAFETY_NOTICE};

const MAX_READ_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LogSource {
    #[default]
    LatestLog,
    DebugLog,
    LatestCrash,
    PrismLauncherLog,
    Custom,
}

#[derive(Debug, Clone)]
pub struct ReadLogsQuery<'a> {
    pub data_dir: &'a PrismDataDir,
    pub instance_id: &'a InstanceId,
    pub source: LogSource,
    pub log_file: Option<&'a str>,
    pub list_available: bool,
    pub errors_only: bool,
    pub pattern: Option<&'a str>,
    pub start_line: Option<usize>,
    pub tail_lines: Option<usize>,
    pub max_lines: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AvailableLogFile {
    pub relative_path: String,
    pub scope: String,
    pub size_bytes: u64,
    pub modified_utc: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReadLogsResult {
    pub instance_id: String,
    pub available_files: Option<Vec<AvailableLogFile>>,
    pub slice: Option<TextSlice>,
}

pub fn read_logs(query: ReadLogsQuery<'_>) -> Result<ReadLogsResult, PrismError> {
    let instance_dir = resolve_instance_dir(query.data_dir, query.instance_id)?;
    let (game_root, _) = resolve_game_root(&instance_dir)?;

    if query.list_available {
        let files = collect_available_logs(query.data_dir.path(), &game_root)?;
        return Ok(ReadLogsResult {
            instance_id: query.instance_id.as_str().to_string(),
            available_files: Some(files),
            slice: None,
        });
    }

    let target = resolve_log_target(query.data_dir.path(), &game_root, query.source, query.log_file)?;
    let slice = stream_log_slice(&target, &query)?;
    Ok(ReadLogsResult {
        instance_id: query.instance_id.as_str().to_string(),
        available_files: None,
        slice: Some(slice),
    })
}

fn resolve_log_target(
    data_dir: &Path,
    game_root: &Path,
    source: LogSource,
    log_file: Option<&str>,
) -> Result<PathBuf, PrismError> {
    match source {
        LogSource::LatestLog => canonicalize_contained(game_root, &game_root.join("logs/latest.log")),
        LogSource::DebugLog => canonicalize_contained(game_root, &game_root.join("logs/debug.log")),
        LogSource::PrismLauncherLog => {
            canonicalize_contained(data_dir, &data_dir.join("logs/PrismLauncher-0.log"))
        }
        LogSource::LatestCrash => newest_crash_report(game_root),
        LogSource::Custom => {
            let raw = log_file.ok_or_else(|| {
                PrismError::InvalidInput(
                    "log_file is required when source is 'custom'".to_string(),
                )
            })?;
            let safe = SafeRelPath::parse(raw)?;
            let norm = safe.normalized_slashes();
            let lower = norm.to_ascii_lowercase();
            let candidate = if lower.starts_with("logs/") || lower.starts_with("crash-reports/") {
                game_root.join(safe.as_path())
            } else {
                return Err(PrismError::PathViolation(format!(
                    "custom log_file '{raw}' must start with 'logs/' or 'crash-reports/'"
                )));
            };
            canonicalize_contained(game_root, &candidate)
        }
    }
}

fn newest_crash_report(game_root: &Path) -> Result<PathBuf, PrismError> {
    let crash_dir = canonicalize_contained(game_root, &game_root.join("crash-reports"))?;
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    let rd = std::fs::read_dir(&crash_dir).map_err(|err| PrismError::IoFailure {
        path: display_clean_path(&crash_dir),
        source: err,
    })?;
    for entry in rd.filter_map(Result::ok) {
        let path = entry.path();
        let is_txt = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("txt"));
        if !path.is_file() || !is_txt {
            continue;
        }
        if let Ok(canon) = canonicalize_contained(game_root, &path)
            && let Ok(meta) = canon.metadata()
            && let Ok(mtime) = meta.modified()
            && best.as_ref().is_none_or(|(prev, _)| mtime > *prev)
        {
            best = Some((mtime, canon));
        }
    }
    best.map(|(_, p)| p).ok_or_else(|| {
        PrismError::NotFound("no crash report .txt files found in crash-reports/".to_string())
    })
}

fn collect_available_logs(
    data_dir: &Path,
    game_root: &Path,
) -> Result<Vec<AvailableLogFile>, PrismError> {
    let mut out = Vec::new();
    scan_log_dir(game_root, &game_root.join("logs"), "logs", "instance_game_root", &mut out)?;
    scan_log_dir(
        game_root,
        &game_root.join("crash-reports"),
        "crash-reports",
        "instance_game_root",
        &mut out,
    )?;
    scan_log_dir(data_dir, &data_dir.join("logs"), "logs", "prism_data_dir", &mut out)?;
    out.sort_by(|a, b| a.scope.cmp(&b.scope).then(a.relative_path.cmp(&b.relative_path)));
    Ok(out)
}

fn scan_log_dir(
    root: &Path,
    dir: &Path,
    prefix: &str,
    scope: &str,
    out: &mut Vec<AvailableLogFile>,
) -> Result<(), PrismError> {
    if dir.symlink_metadata().is_err() {
        return Ok(());
    }
    let canon_dir = canonicalize_contained(root, dir)?;
    let rd = std::fs::read_dir(&canon_dir).map_err(|err| PrismError::IoFailure {
        path: display_clean_path(&canon_dir),
        source: err,
    })?;
    for entry in rd.filter_map(Result::ok) {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        let name = entry.file_name().to_string_lossy().into_owned();
        if scope == "prism_data_dir" && !name.starts_with("PrismLauncher") {
            continue;
        }
        let modified_utc = meta
            .modified()
            .ok()
            .and_then(|st| Timestamp::try_from(st).ok())
            .map(|ts| ts.to_string());
        out.push(AvailableLogFile {
            relative_path: format!("{prefix}/{name}"),
            scope: scope.to_string(),
            size_bytes: meta.len(),
            modified_utc,
        });
    }
    Ok(())
}

fn stream_log_slice(path: &Path, query: &ReadLogsQuery<'_>) -> Result<TextSlice, PrismError> {
    let file = File::open(path).map_err(|err| PrismError::IoFailure {
        path: display_clean_path(path),
        source: err,
    })?;
    let total_bytes = file.metadata().map(|m| m.len() as usize).unwrap_or(0);
    let mut reader = BufReader::new(file);
    let pattern_lower = query.pattern.map(str::trim).filter(|s| !s.is_empty()).map(str::to_ascii_lowercase);
    let mut matched = Vec::<(usize, String)>::new();
    let mut tail_ring = VecDeque::<(usize, String)>::new();

    let limit = query
        .start_line
        .map(|_| query.max_lines.unwrap_or(150).clamp(1, 400))
        .unwrap_or_else(|| query.tail_lines.or(query.max_lines).unwrap_or(150).clamp(1, 400));
    let forward_start = query.start_line.map(|s| s.max(1));

    let mut line_no = 0usize;
    let mut raw_buf = Vec::new();
    let mut captured_bytes = 0usize;
    let mut total_matched = 0usize;

    loop {
        raw_buf.clear();
        let n = reader.read_until(b'\n', &mut raw_buf).map_err(|err| PrismError::IoFailure {
            path: display_clean_path(path),
            source: err,
        })?;
        if n == 0 {
            break;
        }
        line_no += 1;
        let line = String::from_utf8_lossy(&raw_buf)
            .trim_end_matches(&['\r', '\n'][..])
            .to_string();

        if query.errors_only && !is_error_line(&line) {
            continue;
        }
        if let Some(ref p) = pattern_lower
            && !line.to_ascii_lowercase().contains(p)
        {
            continue;
        }

        total_matched += 1;
        if let Some(start) = forward_start {
            if line_no >= start && matched.len() < limit && captured_bytes + line.len() <= MAX_READ_BYTES {
                captured_bytes += line.len() + 1;
                matched.push((line_no, line));
            }
        } else {
            tail_ring.push_back((line_no, line));
            if tail_ring.len() > limit {
                tail_ring.pop_front();
            }
        }
    }

    let final_lines: Vec<(usize, String)> = if forward_start.is_some() {
        matched
    } else {
        tail_ring.into_iter().collect()
    };
    let start_line = final_lines.first().map_or(0, |(n, _)| *n);
    let end_line = final_lines.last().map_or(0, |(n, _)| *n);
    let mut content = final_lines
        .into_iter()
        .map(|(_, s)| s)
        .collect::<Vec<_>>()
        .join("\n");
    if content.len() > MAX_READ_BYTES {
        let mut bound = MAX_READ_BYTES;
        while bound > 0 && !content.is_char_boundary(bound) {
            bound -= 1;
        }
        content.truncate(bound);
    }
    let truncated = if forward_start.is_some() {
        total_matched > end_line || end_line < line_no
    } else {
        total_matched > limit
    };

    Ok(TextSlice {
        source_path: display_clean_path(path),
        untrusted_external_data: true,
        safety_notice: UNTRUSTED_SAFETY_NOTICE,
        start_line,
        end_line,
        total_lines: line_no,
        total_bytes,
        truncated,
        content,
    })
}

fn is_error_line(line: &str) -> bool {
    line.contains("/ERROR")
        || line.contains("/FATAL")
        || line.contains("Exception")
        || line.contains("Caused by:")
        || line.trim_start().starts_with("at ")
        || line.starts_with("---- Minecraft Crash Report ----")
        || line.starts_with("Description:")
}
