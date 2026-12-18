use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::backup::{atomic_write_file, backup_file};
use crate::error::PrismError;
use crate::formats::instgroups::{add_instance_to_group, read_instgroups, serialize_instgroups};
use crate::formats::qt_ini_patch::{InstanceConfigPatch, apply_instance_cfg_patch};
use crate::paths::{
    canonicalize_contained, canonicalize_new_child_contained, display_clean_path,
    is_account_firewall_path, is_subpath_of, resolve_game_root, resolve_instance_dir,
};
use crate::policy::WriteGuard;
use crate::types::{InstanceId, PrismDataDir};

#[derive(Debug, Clone)]
pub struct CloneInstanceQuery<'a> {
    pub source_data_dir: &'a PrismDataDir,
    pub source_instance_id: &'a InstanceId,
    pub target_data_dir: &'a PrismDataDir,
    pub target_instance_id: &'a InstanceId,
    pub new_name: Option<&'a str>,
    pub group: Option<&'a str>,
    pub include_saves: bool,
    pub include_logs: bool,
    pub dry_run: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct CloneInstanceResult {
    pub dry_run: bool,
    pub applied: bool,
    pub is_live_target: bool,
    pub source_instance_id: String,
    pub target_instance_id: String,
    pub target_path: String,
    pub planned_files: usize,
    pub planned_bytes: u64,
    pub skipped_directories: Vec<String>,
    pub updated_name: Option<String>,
    pub added_to_group: Option<String>,
    pub backup_path: Option<String>,
}

struct CopyPlan {
    dirs: Vec<PathBuf>,
    files: Vec<(PathBuf, PathBuf, u64)>,
    total_bytes: u64,
    skipped_dirs: Vec<String>,
}

pub fn clone_instance(
    query: CloneInstanceQuery<'_>,
    guard: &WriteGuard,
) -> Result<CloneInstanceResult, PrismError> {
    let source_dir = resolve_instance_dir(query.source_data_dir, query.source_instance_id)?;
    let raw_target = query
        .target_data_dir
        .path()
        .join("instances")
        .join(query.target_instance_id.as_str());
    let target_dir = canonicalize_new_child_contained(query.target_data_dir.path(), &raw_target)?;

    if target_dir.symlink_metadata().is_ok() {
        return Err(PrismError::InvalidInput(format!(
            "target instance '{}' already exists at '{}'",
            query.target_instance_id.as_str(),
            display_clean_path(&target_dir)
        )));
    }
    if is_subpath_of(&source_dir, &target_dir) {
        return Err(PrismError::PathViolation(
            "target_instance_dir cannot be nested inside source_instance_dir".to_string(),
        ));
    }

    let (_, game_root_kind) = resolve_game_root(&source_dir)?;
    let plan = build_copy_plan(
        &source_dir,
        game_root_kind,
        query.include_saves,
        query.include_logs,
    )?;

    if query.dry_run {
        return Ok(CloneInstanceResult {
            dry_run: true,
            applied: false,
            is_live_target: guard.is_live_target(),
            source_instance_id: query.source_instance_id.as_str().to_string(),
            target_instance_id: query.target_instance_id.as_str().to_string(),
            target_path: display_clean_path(&target_dir),
            planned_files: plan.files.len(),
            planned_bytes: plan.total_bytes,
            skipped_directories: plan.skipped_dirs,
            updated_name: query.new_name.map(str::to_string),
            added_to_group: query.group.map(str::to_string),
            backup_path: None,
        });
    }

    if let Err(err) = execute_copy_plan(&source_dir, &target_dir, &plan) {
        if let Err(cleanup_err) = std::fs::remove_dir_all(&target_dir) {
            tracing::warn!(error = %cleanup_err, "failed to clean up partial clone directory");
        }
        return Err(err);
    }

    if let Some(new_name) = query.new_name {
        patch_cloned_name(&target_dir, new_name)?;
    }

    let backup_path = if let Some(group_name) = query.group {
        apply_target_group(
            query.target_data_dir,
            query.target_instance_id,
            group_name,
        )?
    } else {
        None
    };

    Ok(CloneInstanceResult {
        dry_run: false,
        applied: true,
        is_live_target: guard.is_live_target(),
        source_instance_id: query.source_instance_id.as_str().to_string(),
        target_instance_id: query.target_instance_id.as_str().to_string(),
        target_path: display_clean_path(&target_dir),
        planned_files: plan.files.len(),
        planned_bytes: plan.total_bytes,
        skipped_directories: plan.skipped_dirs,
        updated_name: query.new_name.map(str::to_string),
        added_to_group: query.group.map(str::to_string),
        backup_path,
    })
}

fn build_copy_plan(
    source_root: &Path,
    game_root_kind: &str,
    include_saves: bool,
    include_logs: bool,
) -> Result<CopyPlan, PrismError> {
    let mut dirs = Vec::new();
    let mut files = Vec::new();
    let mut total_bytes = 0u64;
    let mut skipped_dirs = Vec::new();
    let mut stack = vec![PathBuf::new()];

    while let Some(rel_dir) = stack.pop() {
        let abs_dir = if rel_dir.as_os_str().is_empty() {
            source_root.to_path_buf()
        } else {
            canonicalize_contained(source_root, &source_root.join(&rel_dir))?
        };
        let rd = std::fs::read_dir(&abs_dir).map_err(|err| PrismError::IoFailure {
            path: display_clean_path(&abs_dir),
            source: err,
        })?;
        let mut children: Vec<_> = rd.filter_map(Result::ok).collect();
        children.sort_by_key(std::fs::DirEntry::file_name);

        for entry in children {
            let name = entry.file_name();
            let rel_child = rel_dir.join(&name);
            let rel_slash = to_slash_string(&rel_child);
            if should_skip_clone_subdir(&rel_slash, game_root_kind, include_saves, include_logs) {
                skipped_dirs.push(rel_slash);
                continue;
            }
            let canon_child = canonicalize_contained(source_root, &entry.path())?;
            if is_account_firewall_path(&canon_child) {
                return Err(PrismError::AccountFirewallBlocked(display_clean_path(
                    &canon_child,
                )));
            }
            if canon_child.is_dir() {
                dirs.push(rel_child.clone());
                stack.push(rel_child);
            } else if canon_child.is_file() {
                let len = canon_child.metadata().map(|m| m.len()).unwrap_or(0);
                total_bytes = total_bytes.saturating_add(len);
                files.push((canon_child, rel_child, len));
            }
        }
    }

    skipped_dirs.sort();
    Ok(CopyPlan {
        dirs,
        files,
        total_bytes,
        skipped_dirs,
    })
}

fn should_skip_clone_subdir(
    rel_slash: &str,
    game_root_kind: &str,
    include_saves: bool,
    include_logs: bool,
) -> bool {
    let lower = rel_slash.to_ascii_lowercase();
    let prefix = if game_root_kind == "missing" {
        "minecraft"
    } else {
        game_root_kind
    };
    let prefix_lower = prefix.to_ascii_lowercase();
    if !include_saves && lower == format!("{prefix_lower}/saves") {
        return true;
    }
    if !include_logs
        && (lower == format!("{prefix_lower}/logs")
            || lower == format!("{prefix_lower}/crash-reports"))
    {
        return true;
    }
    false
}

fn execute_copy_plan(
    _source_root: &Path,
    target_root: &Path,
    plan: &CopyPlan,
) -> Result<(), PrismError> {
    std::fs::create_dir_all(target_root).map_err(|err| PrismError::IoFailure {
        path: display_clean_path(target_root),
        source: err,
    })?;
    for rel_dir in &plan.dirs {
        let dest = target_root.join(rel_dir);
        std::fs::create_dir_all(&dest).map_err(|err| PrismError::IoFailure {
            path: display_clean_path(&dest),
            source: err,
        })?;
    }
    for (src, rel_file, _) in &plan.files {
        let dest = target_root.join(rel_file);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|err| PrismError::IoFailure {
                path: display_clean_path(parent),
                source: err,
            })?;
        }
        std::fs::copy(src, &dest).map_err(|err| PrismError::IoFailure {
            path: display_clean_path(&dest),
            source: err,
        })?;
    }
    Ok(())
}

fn patch_cloned_name(target_dir: &Path, new_name: &str) -> Result<(), PrismError> {
    let cfg_path = target_dir.join("instance.cfg");
    let raw = if cfg_path.exists() {
        std::fs::read_to_string(&cfg_path).map_err(|err| PrismError::IoFailure {
            path: display_clean_path(&cfg_path),
            source: err,
        })?
    } else {
        "[General]\n".to_string()
    };
    let patch = InstanceConfigPatch {
        name: Some(new_name.to_string()),
        ..InstanceConfigPatch::default()
    };
    let patched = apply_instance_cfg_patch(&raw, &patch)?;
    atomic_write_file(&cfg_path, patched.content.as_bytes())
}

fn apply_target_group(
    target_data_dir: &PrismDataDir,
    target_instance_id: &InstanceId,
    group_name: &str,
) -> Result<Option<String>, PrismError> {
    let groups_path = target_data_dir.path().join("instgroups.json");
    let backup = if groups_path.exists() {
        let b = backup_file(
            target_data_dir,
            target_instance_id,
            &groups_path,
            "instgroups.json",
        )?;
        Some(display_clean_path(&b))
    } else {
        None
    };
    let mut groups = read_instgroups(&groups_path)?;
    if add_instance_to_group(&mut groups, group_name, target_instance_id.as_str()) {
        let serialized = serialize_instgroups(&groups)?;
        atomic_write_file(&groups_path, serialized.as_bytes())?;
    }
    Ok(backup)
}

fn to_slash_string(path: &Path) -> String {
    path.components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}
