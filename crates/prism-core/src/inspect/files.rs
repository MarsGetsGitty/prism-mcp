use crate::error::PrismError;
use crate::paths::{
    canonicalize_contained, display_clean_path, resolve_game_root, resolve_instance_dir,
};
use crate::types::{InstanceId, PrismDataDir, SafeRelPath, TextSlice, UNTRUSTED_SAFETY_NOTICE};

const ALLOWED_SUBFOLDERS: &[&str] = &[
    "config",
    "defaultconfigs",
    "kubejs",
    "logs",
    "crash-reports",
];

const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct ReadInstanceFileQuery<'a> {
    pub data_dir: &'a PrismDataDir,
    pub instance_id: &'a InstanceId,
    pub relative_path: &'a SafeRelPath,
    pub start_line: Option<usize>,
    pub max_lines: Option<usize>,
}

pub fn read_instance_file(query: ReadInstanceFileQuery<'_>) -> Result<TextSlice, PrismError> {
    let norm = query.relative_path.normalized_slashes();
    let first_seg = norm.split('/').next().unwrap_or_default().to_ascii_lowercase();
    if !ALLOWED_SUBFOLDERS.contains(&first_seg.as_str()) {
        return Err(PrismError::PathViolation(format!(
            "relative_path '{}' is outside allowlisted folders (config/, defaultconfigs/, kubejs/, logs/, crash-reports/)",
            norm
        )));
    }

    let instance_dir = resolve_instance_dir(query.data_dir, query.instance_id)?;
    let (game_root, game_root_kind) = resolve_game_root(&instance_dir)?;
    if game_root_kind == "missing" {
        return Err(PrismError::NotFound(format!(
            "game root missing under instance '{}'",
            query.instance_id.as_str()
        )));
    }

    let candidate = game_root.join(query.relative_path.as_path());
    let target = canonicalize_contained(&game_root, &candidate)?;
    if !target.is_file() {
        return Err(PrismError::InvalidInput(format!(
            "path is not a regular file: {}",
            display_clean_path(&target)
        )));
    }

    let meta = target.metadata().map_err(|err| PrismError::IoFailure {
        path: display_clean_path(&target),
        source: err,
    })?;
    if meta.len() > MAX_FILE_BYTES {
        return Err(PrismError::InvalidInput(format!(
            "file '{}' exceeds 2 MiB safety cap ({} bytes); use read_logs for large log files",
            norm,
            meta.len()
        )));
    }

    let bytes = std::fs::read(&target).map_err(|err| PrismError::IoFailure {
        path: display_clean_path(&target),
        source: err,
    })?;
    if bytes.contains(&0) {
        return Err(PrismError::ParseFailure {
            file: norm,
            detail: "binary NUL byte detected; read_instance_file only reads UTF-8 text files"
                .to_string(),
        });
    }
    let text = String::from_utf8(bytes).map_err(|err| PrismError::ParseFailure {
        file: norm,
        detail: format!("file is not valid UTF-8: {err}"),
    })?;

    let all_lines: Vec<&str> = text.lines().collect();
    let total_lines = all_lines.len();
    let start_line = query.start_line.unwrap_or(1).max(1);
    let max_lines = query.max_lines.unwrap_or(150).clamp(1, 400);

    let slice_lines: Vec<&str> = if start_line > total_lines {
        Vec::new()
    } else {
        all_lines
            .into_iter()
            .skip(start_line - 1)
            .take(max_lines)
            .collect()
    };
    let end_line = if slice_lines.is_empty() {
        0
    } else {
        start_line + slice_lines.len() - 1
    };
    let truncated = end_line > 0 && end_line < total_lines;

    Ok(TextSlice {
        source_path: display_clean_path(&target),
        untrusted_external_data: true,
        safety_notice: UNTRUSTED_SAFETY_NOTICE,
        start_line: if slice_lines.is_empty() { 0 } else { start_line },
        end_line,
        total_lines,
        total_bytes: meta.len() as usize,
        truncated,
        content: slice_lines.join("\n"),
    })
}
