use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::PrismError;
use crate::paths::display_clean_path;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstGroupsFile {
    pub format_version: String,
    #[serde(default)]
    pub groups: BTreeMap<String, InstanceGroup>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct InstanceGroup {
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub instances: Vec<String>,
}

impl Default for InstGroupsFile {
    fn default() -> Self {
        Self {
            format_version: "1".to_string(),
            groups: BTreeMap::new(),
            extra: BTreeMap::new(),
        }
    }
}

pub fn read_instgroups(path: &Path) -> Result<InstGroupsFile, PrismError> {
    let raw = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Ok(InstGroupsFile::default());
        }
        Err(err) => {
            return Err(PrismError::IoFailure {
                path: display_clean_path(path),
                source: err,
            });
        }
    };
    serde_json::from_str::<InstGroupsFile>(&raw).map_err(|err| PrismError::ParseFailure {
        file: display_clean_path(path),
        detail: err.to_string(),
    })
}

pub fn groups_for_instance(file: &InstGroupsFile, instance_id: &str) -> (Vec<String>, bool) {
    let mut names = Vec::new();
    let mut hidden = false;
    for (group_name, group) in &file.groups {
        if group.instances.iter().any(|id| id == instance_id) {
            names.push(group_name.clone());
            if group.hidden {
                hidden = true;
            }
        }
    }
    (names, hidden)
}


/// Adds `instance_id` to `group_name` if not already present; returns `true` when modified.
pub fn add_instance_to_group(
    file: &mut InstGroupsFile,
    group_name: &str,
    instance_id: &str,
) -> bool {
    let entry = file.groups.entry(group_name.to_string()).or_default();
    if entry.instances.iter().any(|id| id == instance_id) {
        return false;
    }
    entry.instances.push(instance_id.to_string());
    true
}

pub fn serialize_instgroups(file: &InstGroupsFile) -> Result<String, PrismError> {
    serde_json::to_string_pretty(file).map_err(|err| PrismError::ParseFailure {
        file: "instgroups.json".to_string(),
        detail: err.to_string(),
    })
}
