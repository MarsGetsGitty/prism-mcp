use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct PwTomlFile {
    pub filename: String,
    pub name: String,
    pub side: String,
    pub download: PwDownload,
    pub update: PwUpdate,
    #[serde(rename = "x-prismlauncher-loaders")]
    pub x_prismlauncher_loaders: Vec<String>,
    #[serde(rename = "x-prismlauncher-mc-versions")]
    pub x_prismlauncher_mc_versions: Vec<String>,
    #[serde(rename = "x-prismlauncher-release-type")]
    pub x_prismlauncher_release_type: String,
    #[serde(rename = "x-prismlauncher-version-number")]
    pub x_prismlauncher_version_number: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct PwDownload {
    pub mode: String,
    pub url: String,
    pub hash_format: String,
    pub hash: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct PwUpdate {
    pub modrinth: Option<PwModrinth>,
    pub curseforge: Option<PwCurseforge>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct PwModrinth {
    pub mod_id: String,
    pub version: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct PwCurseforge {
    pub file_id: u64,
    pub project_id: u64,
}

#[derive(Debug, Default)]
pub struct ModIndexLoadResult {
    pub by_filename: BTreeMap<String, PwTomlFile>,
    pub warnings: Vec<String>,
}

/// Loads `mods/.index/*.pw.toml` metadata, degrading malformed entries to warnings.
pub fn load_mod_index(mods_dir: &Path) -> ModIndexLoadResult {
    let mut out = ModIndexLoadResult::default();
    let index_dir = mods_dir.join(".index");
    let Ok(entries) = std::fs::read_dir(&index_dir) else {
        return out;
    };

    let mut files = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with(".pw.toml"))
        })
        .collect::<Vec<_>>();
    files.sort();

    for path in files {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let Ok(raw) = std::fs::read_to_string(&path) else {
            out.warnings.push(format!("failed to read index file '{name}'"));
            continue;
        };
        match toml::from_str::<PwTomlFile>(&raw) {
            Ok(parsed) if !parsed.filename.is_empty() => {
                out.by_filename.insert(parsed.filename.clone(), parsed);
            }
            Ok(_) => {
                out.warnings
                    .push(format!("index file '{name}' missing filename field"));
            }
            Err(err) => {
                out.warnings
                    .push(format!("malformed index file '{name}': {err}"));
            }
        }
    }
    out
}
