use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use jiff::Timestamp;
use serde::Serialize;

use crate::error::PrismError;
use crate::locks::{detect_game_running, detect_launcher_running};
use crate::paths::{
    canonicalize_contained, display_clean_path, resolve_game_root, resolve_instance_dir,
};
use crate::types::{InstanceId, PrismDataDir, UNTRUSTED_SAFETY_NOTICE};

const MAX_TAIL_BYTES: usize = 512 * 1024;
const MAX_CLUES_PER_LOG: usize = 25;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LaunchState {
    Starting,
    Running,
    ExitedCleanly,
    Crashed,
    NotRunning,
}

#[derive(Debug, Clone)]
pub struct CheckLaunchStatusQuery<'a> {
    pub data_dir: &'a PrismDataDir,
    pub instance_id: &'a InstanceId,
    pub since_utc: Option<&'a str>,
    pub tail_lines: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FreshLogDigest {
    pub source: String,
    pub path: String,
    pub modified_utc: Option<String>,
    pub error_clues: Vec<String>,
    pub tail_excerpt: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CheckLaunchStatusResult {
    pub instance_id: String,
    pub state: LaunchState,
    pub game_running: bool,
    pub game_pids: Vec<u32>,
    pub launcher_running: bool,
    pub launcher_pids: Vec<u32>,
    pub since_utc: Option<String>,
    pub crash_report: Option<FreshLogDigest>,
    pub latest_log: Option<FreshLogDigest>,
    pub launcher_log: Option<FreshLogDigest>,
    pub untrusted_external_data: bool,
    pub safety_notice: &'static str,
}

pub fn check_launch_status(
    query: CheckLaunchStatusQuery<'_>,
) -> Result<CheckLaunchStatusResult, PrismError> {
    let since_ts = match query.since_utc {
        Some(raw) => Some(raw.trim().parse::<Timestamp>().map_err(|err| {
            PrismError::InvalidInput(format!("invalid RFC 3339 since_utc '{raw}': {err}"))
        })?),
        None => None,
    };
    let tail_limit = query.tail_lines.unwrap_or(80).clamp(1, 300);

    let instance_dir = resolve_instance_dir(query.data_dir, query.instance_id)?;
    let (game_root, game_root_kind) = resolve_game_root(&instance_dir)?;
    let game_pids = detect_game_running(&instance_dir)?;
    let launcher = detect_launcher_running(query.data_dir)?;

    let mut crash_report = None;
    let mut latest_log = None;
    if game_root_kind != "missing" {
        if let Some(crash_path) = newest_crash_file(&game_root) {
            crash_report = read_fresh_digest("crash_report", &crash_path, since_ts, tail_limit)?;
        }
        let latest_candidate = game_root.join("logs").join("latest.log");
        if let Ok(canon) = canonicalize_contained(&game_root, &latest_candidate) {
            latest_log = read_fresh_digest("latest_log", &canon, since_ts, tail_limit)?;
        }
    }

    let launcher_candidate = query.data_dir.path().join("logs").join("PrismLauncher-0.log");
    let launcher_log = if let Ok(canon) = canonicalize_contained(query.data_dir.path(), &launcher_candidate) {
        read_fresh_digest("prism_launcher_log", &canon, since_ts, tail_limit)?
    } else {
        None
    };

    let state = classify_launch_state(
        !game_pids.is_empty(),
        launcher.running,
        crash_report.is_some(),
        latest_log.as_ref(),
        launcher_log.as_ref(),
    );

    Ok(CheckLaunchStatusResult {
        instance_id: query.instance_id.as_str().to_string(),
        state,
        game_running: !game_pids.is_empty(),
        game_pids,
        launcher_running: launcher.running,
        launcher_pids: launcher.pids,
        since_utc: since_ts.map(|ts| ts.to_string()),
        crash_report,
        latest_log,
        launcher_log,
        untrusted_external_data: true,
        safety_notice: UNTRUSTED_SAFETY_NOTICE,
    })
}

pub fn classify_launch_state(
    game_running: bool,
    launcher_running: bool,
    has_fresh_crash: bool,
    latest_log: Option<&FreshLogDigest>,
    launcher_log: Option<&FreshLogDigest>,
) -> LaunchState {
    if game_running {
        return LaunchState::Running;
    }
    if has_fresh_crash {
        return LaunchState::Crashed;
    }
    if has_fatal_digest(latest_log) || has_fatal_digest(launcher_log) {
        return LaunchState::Crashed;
    }
    if has_clean_exit_digest(latest_log) || has_clean_exit_digest(launcher_log) {
        return LaunchState::ExitedCleanly;
    }
    if launcher_running {
        return LaunchState::Starting;
    }
    if latest_log.is_some() {
        return LaunchState::ExitedCleanly;
    }
    LaunchState::NotRunning
}

fn has_fatal_digest(digest: Option<&FreshLogDigest>) -> bool {
    let Some(d) = digest else { return false };
    if d.error_clues
        .iter()
        .any(|c| c.contains("ModLoadingException") || c.contains("Missing or unsupported") || c.contains("Incompatible mod set") || c.contains("/FATAL"))
    {
        return true;
    }
    d.tail_excerpt.lines().any(has_nonzero_exit_line)
}

fn has_clean_exit_digest(digest: Option<&FreshLogDigest>) -> bool {
    let Some(d) = digest else { return false };
    d.tail_excerpt.lines().any(|line| {
        line.contains("Process exited with exit code 0")
            || line.contains("Process exited with code 0")
            || line.contains("Stopping!")
    })
}

fn has_nonzero_exit_line(line: &str) -> bool {
    for prefix in ["Process exited with exit code ", "Process exited with code "] {
        if let Some((_, rest)) = line.split_once(prefix) {
            let code_tok = rest.trim().trim_end_matches('.');
            if !code_tok.is_empty() && code_tok != "0" {
                return true;
            }
        }
    }
    line.contains("Process crashed with exitcode")
}

fn newest_crash_file(game_root: &Path) -> Option<PathBuf> {
    let crash_dir = canonicalize_contained(game_root, &game_root.join("crash-reports")).ok()?;
    let rd = std::fs::read_dir(&crash_dir).ok()?;
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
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
    best.map(|(_, p)| p)
}

fn read_fresh_digest(
    source: &str,
    path: &Path,
    since: Option<Timestamp>,
    tail_limit: usize,
) -> Result<Option<FreshLogDigest>, PrismError> {
    let file = File::open(path).map_err(|err| PrismError::IoFailure {
        path: display_clean_path(path),
        source: err,
    })?;
    let mtime_ts = file
        .metadata()
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|st| Timestamp::try_from(st).ok());
    if let (Some(floor), Some(actual)) = (since, mtime_ts)
        && actual < floor
    {
        return Ok(None);
    }

    let mut reader = BufReader::new(file);
    let mut buf = Vec::new();
    let mut tail_ring = VecDeque::new();
    let mut clues = Vec::new();

    loop {
        buf.clear();
        let n = reader.read_until(b'\n', &mut buf).map_err(|err| PrismError::IoFailure {
            path: display_clean_path(path),
            source: err,
        })?;
        if n == 0 {
            break;
        }
        let line = String::from_utf8_lossy(&buf)
            .trim_end_matches(&['\r', '\n'][..])
            .to_string();
        if clues.len() < MAX_CLUES_PER_LOG && is_diagnostic_clue(&line) {
            clues.push(line.clone());
        }
        tail_ring.push_back(line);
        if tail_ring.len() > tail_limit {
            tail_ring.pop_front();
        }
    }

    let mut tail_excerpt = tail_ring.into_iter().collect::<Vec<_>>().join("\n");
    if tail_excerpt.len() > MAX_TAIL_BYTES {
        let mut bound = MAX_TAIL_BYTES;
        while bound > 0 && !tail_excerpt.is_char_boundary(bound) {
            bound -= 1;
        }
        tail_excerpt.truncate(bound);
    }

    Ok(Some(FreshLogDigest {
        source: source.to_string(),
        path: display_clean_path(path),
        modified_utc: mtime_ts.map(|ts| ts.to_string()),
        error_clues: clues,
        tail_excerpt,
    }))
}

fn is_diagnostic_clue(line: &str) -> bool {
    line.contains("ModLoadingException")
        || line.contains("Missing or unsupported mandatory dependencies")
        || line.contains("Incompatible mod set")
        || line.contains("/FATAL")
        || line.contains("/ERROR")
        || line.contains("Exception")
        || line.contains("Caused by:")
        || line.starts_with("Description:")
        || has_nonzero_exit_line(line)
}
