use std::io::Write;
use std::path::{Path, PathBuf};

use jiff::Timestamp;
use tempfile::NamedTempFile;

use crate::error::PrismError;
use crate::paths::{canonicalize_new_child_contained, display_clean_path};
use crate::types::{InstanceId, PrismDataDir};

pub const BACKUP_ROOT_DIR: &str = ".prism-mcp-backups";

/// Formats a UTC `Timestamp` as NTFS-safe `YYYYMMDDTHHMMSSZ` (no colons).
pub fn backup_timestamp_slug(ts: Timestamp) -> String {
    let raw = ts.to_string();
    let head = raw.split(['.', 'Z']).next().unwrap_or("19700101T000000");
    let mut slug: String = head.chars().filter(char::is_ascii_alphanumeric).collect();
    slug.push('Z');
    slug
}

pub fn allocate_backup_dir(
    data_dir: &PrismDataDir,
    instance_id: &InstanceId,
) -> Result<PathBuf, PrismError> {
    let base_backups = data_dir.path().join(BACKUP_ROOT_DIR);
    let slug = backup_timestamp_slug(Timestamp::now());
    let mut suffix = 0usize;
    loop {
        let dir_name = if suffix == 0 {
            slug.clone()
        } else {
            format!("{slug}-{suffix}")
        };
        let candidate = base_backups.join(dir_name).join(instance_id.as_str());
        if !candidate.exists() {
            let contained = canonicalize_new_child_contained(data_dir.path(), &candidate)?;
            std::fs::create_dir_all(&contained).map_err(|err| PrismError::IoFailure {
                path: display_clean_path(&contained),
                source: err,
            })?;
            return Ok(contained);
        }
        suffix += 1;
    }
}

pub fn backup_file(
    data_dir: &PrismDataDir,
    instance_id: &InstanceId,
    source_file: &Path,
    rel_label: &str,
) -> Result<PathBuf, PrismError> {
    let backup_dir = allocate_backup_dir(data_dir, instance_id)?;
    let dest = backup_dir.join(rel_label);
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|err| PrismError::IoFailure {
            path: display_clean_path(parent),
            source: err,
        })?;
    }
    std::fs::copy(source_file, &dest).map_err(|err| PrismError::IoFailure {
        path: display_clean_path(&dest),
        source: err,
    })?;
    Ok(dest)
}

pub fn write_backup_manifest(
    data_dir: &PrismDataDir,
    instance_id: &InstanceId,
    filename: &str,
    json_bytes: &[u8],
) -> Result<PathBuf, PrismError> {
    let backup_dir = allocate_backup_dir(data_dir, instance_id)?;
    let dest = backup_dir.join(filename);
    atomic_write_file(&dest, json_bytes)?;
    Ok(dest)
}

/// Persists bytes atomically on the target's parent directory/volume via `tempfile`.
pub fn atomic_write_file(target_path: &Path, bytes: &[u8]) -> Result<(), PrismError> {
    let parent = target_path.parent().ok_or_else(|| {
        PrismError::InvalidInput(format!(
            "target path has no parent directory: {}",
            display_clean_path(target_path)
        ))
    })?;
    let mut tmp = NamedTempFile::new_in(parent).map_err(|err| PrismError::IoFailure {
        path: display_clean_path(parent),
        source: err,
    })?;
    tmp.write_all(bytes).map_err(|err| PrismError::IoFailure {
        path: display_clean_path(target_path),
        source: err,
    })?;
    tmp.as_file().sync_all().map_err(|err| PrismError::IoFailure {
        path: display_clean_path(target_path),
        source: err,
    })?;
    tmp.persist(target_path).map_err(|err| PrismError::IoFailure {
        path: display_clean_path(target_path),
        source: err.error,
    })?;
    Ok(())
}
