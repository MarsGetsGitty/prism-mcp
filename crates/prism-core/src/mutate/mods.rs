use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::backup::write_backup_manifest;
use crate::error::PrismError;
use crate::paths::{
    canonicalize_contained, display_clean_path, resolve_game_root, resolve_instance_dir,
};
use crate::policy::WriteGuard;
use crate::types::{InstanceId, ModFilename, PrismDataDir};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ModToggleAction {
    Enable,
    Disable,
    Toggle,
}

#[derive(Debug, Clone)]
pub struct ToggleModQuery<'a> {
    pub data_dir: &'a PrismDataDir,
    pub instance_id: &'a InstanceId,
    pub mod_filename: &'a ModFilename,
    pub action: ModToggleAction,
    pub dry_run: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToggleModResult {
    pub dry_run: bool,
    pub applied: bool,
    pub changed: bool,
    pub is_live_target: bool,
    pub instance_id: String,
    pub before_filename: String,
    pub after_filename: String,
    pub index_preserved: bool,
    pub backup_manifest_path: Option<String>,
}

#[derive(Serialize)]
struct ToggleRollbackManifest<'a> {
    timestamp_utc: String,
    instance_id: &'a str,
    before_path: String,
    after_path: String,
    action: ModToggleAction,
}

pub fn toggle_mod(
    query: ToggleModQuery<'_>,
    guard: &WriteGuard,
) -> Result<ToggleModResult, PrismError> {
    let instance_dir = resolve_instance_dir(query.data_dir, query.instance_id)?;
    let (game_root, _) = resolve_game_root(&instance_dir)?;
    let mods_dir = canonicalize_contained(&game_root, &game_root.join("mods"))?;

    let enabled_name = query.mod_filename.enabled_name();
    let disabled_name = query.mod_filename.disabled_name();
    let enabled_path = mods_dir.join(&enabled_name);
    let disabled_path = mods_dir.join(&disabled_name);

    let has_enabled = enabled_path.symlink_metadata().is_ok();
    let has_disabled = disabled_path.symlink_metadata().is_ok();
    if has_enabled && has_disabled {
        return Err(PrismError::InvalidInput(format!(
            "collision detected: both '{enabled_name}' and '{disabled_name}' exist in mods/"
        )));
    }
    if !has_enabled && !has_disabled {
        return Err(PrismError::NotFound(format!(
            "neither '{enabled_name}' nor '{disabled_name}' exists in mods/"
        )));
    }

    let (current_name, current_path, currently_enabled) = if has_enabled {
        let canon = canonicalize_contained(&mods_dir, &enabled_path)?;
        (enabled_name.clone(), canon, true)
    } else {
        let canon = canonicalize_contained(&mods_dir, &disabled_path)?;
        (disabled_name.clone(), canon, false)
    };

    let want_enabled = match query.action {
        ModToggleAction::Enable => true,
        ModToggleAction::Disable => false,
        ModToggleAction::Toggle => !currently_enabled,
    };

    let after_name = if want_enabled {
        enabled_name
    } else {
        disabled_name
    };
    let index_preserved = mods_dir.join(".index").is_dir();

    if want_enabled == currently_enabled {
        return Ok(ToggleModResult {
            dry_run: query.dry_run,
            applied: false,
            changed: false,
            is_live_target: guard.is_live_target(),
            instance_id: query.instance_id.as_str().to_string(),
            before_filename: current_name.clone(),
            after_filename: current_name,
            index_preserved,
            backup_manifest_path: None,
        });
    }

    let after_path = mods_dir.join(&after_name);
    if query.dry_run {
        return Ok(ToggleModResult {
            dry_run: true,
            applied: false,
            changed: true,
            is_live_target: guard.is_live_target(),
            instance_id: query.instance_id.as_str().to_string(),
            before_filename: current_name,
            after_filename: after_name,
            index_preserved,
            backup_manifest_path: None,
        });
    }

    let manifest = ToggleRollbackManifest {
        timestamp_utc: Timestamp::now().to_string(),
        instance_id: query.instance_id.as_str(),
        before_path: display_clean_path(&current_path),
        after_path: display_clean_path(&after_path),
        action: query.action,
    };
    let manifest_bytes =
        serde_json::to_vec_pretty(&manifest).map_err(|err| PrismError::ParseFailure {
            file: "toggle_mod.json".to_string(),
            detail: err.to_string(),
        })?;
    let manifest_path = write_backup_manifest(
        query.data_dir,
        query.instance_id,
        "toggle_mod.json",
        &manifest_bytes,
    )?;

    std::fs::rename(&current_path, &after_path).map_err(|err| PrismError::IoFailure {
        path: display_clean_path(&after_path),
        source: err,
    })?;

    Ok(ToggleModResult {
        dry_run: false,
        applied: true,
        changed: true,
        is_live_target: guard.is_live_target(),
        instance_id: query.instance_id.as_str().to_string(),
        before_filename: current_name,
        after_filename: after_name,
        index_preserved,
        backup_manifest_path: Some(display_clean_path(&manifest_path)),
    })
}
