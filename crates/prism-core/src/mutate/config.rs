use serde::Serialize;

use crate::backup::{atomic_write_file, backup_file};
use crate::error::PrismError;
use crate::formats::qt_ini_patch::{
    ConfigFieldDiff, InstanceConfigPatch, apply_instance_cfg_patch,
};
use crate::paths::{canonicalize_contained, display_clean_path, resolve_instance_dir};
use crate::policy::WriteGuard;
use crate::types::{InstanceId, PrismDataDir};

#[derive(Debug, Clone)]
pub struct PatchInstanceConfigQuery<'a> {
    pub data_dir: &'a PrismDataDir,
    pub instance_id: &'a InstanceId,
    pub patch: InstanceConfigPatch,
    pub dry_run: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PatchInstanceConfigResult {
    pub dry_run: bool,
    pub applied: bool,
    pub changed: bool,
    pub is_live_target: bool,
    pub instance_id: String,
    pub config_path: String,
    pub changes: Vec<ConfigFieldDiff>,
    pub high_sensitivity_keys: Vec<String>,
    pub masking_warnings: Vec<String>,
    pub backup_path: Option<String>,
}

pub fn patch_instance_config(
    query: PatchInstanceConfigQuery<'_>,
    guard: &WriteGuard,
) -> Result<PatchInstanceConfigResult, PrismError> {
    let instance_dir = resolve_instance_dir(query.data_dir, query.instance_id)?;
    let cfg_path = canonicalize_contained(&instance_dir, &instance_dir.join("instance.cfg"))?;
    let raw = std::fs::read_to_string(&cfg_path).map_err(|err| PrismError::IoFailure {
        path: display_clean_path(&cfg_path),
        source: err,
    })?;

    let patched = apply_instance_cfg_patch(&raw, &query.patch)?;
    if query.dry_run || !patched.changed {
        return Ok(PatchInstanceConfigResult {
            dry_run: query.dry_run,
            applied: false,
            changed: patched.changed,
            is_live_target: guard.is_live_target(),
            instance_id: query.instance_id.as_str().to_string(),
            config_path: display_clean_path(&cfg_path),
            changes: patched.changes,
            high_sensitivity_keys: patched.high_sensitivity_keys,
            masking_warnings: patched.masking_warnings,
            backup_path: None,
        });
    }

    let backup = backup_file(
        query.data_dir,
        query.instance_id,
        &cfg_path,
        "instance.cfg",
    )?;
    atomic_write_file(&cfg_path, patched.content.as_bytes())?;

    Ok(PatchInstanceConfigResult {
        dry_run: false,
        applied: true,
        changed: true,
        is_live_target: guard.is_live_target(),
        instance_id: query.instance_id.as_str().to_string(),
        config_path: display_clean_path(&cfg_path),
        changes: patched.changes,
        high_sensitivity_keys: patched.high_sensitivity_keys,
        masking_warnings: patched.masking_warnings,
        backup_path: Some(display_clean_path(&backup)),
    })
}
