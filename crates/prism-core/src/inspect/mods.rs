use serde::{Deserialize, Serialize};

use crate::error::PrismError;
use crate::formats::pw_toml::{PwTomlFile, load_mod_index};
use crate::paths::{canonicalize_contained, resolve_game_root, resolve_instance_dir};
use crate::types::{InstanceId, Paged, PrismDataDir, UNTRUSTED_SAFETY_NOTICE};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ModStatusFilter {
    #[default]
    All,
    Enabled,
    Disabled,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ModSourceFilter {
    #[default]
    All,
    Modrinth,
    Curseforge,
    Unindexed,
}

#[derive(Debug, Clone)]
pub struct ListModsQuery<'a> {
    pub data_dir: &'a PrismDataDir,
    pub instance_id: &'a InstanceId,
    pub status: ModStatusFilter,
    pub source: ModSourceFilter,
    pub patterns: Option<Vec<String>>,
    pub limit: Option<usize>,
    pub offset: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ModSummaryCounts {
    pub total_files: usize,
    pub enabled_count: usize,
    pub disabled_count: usize,
    pub matched_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct ModEntry {
    pub filename: String,
    pub base_filename: String,
    pub enabled: bool,
    pub size_bytes: u64,
    pub source: ModSourceFilter,
    pub name: Option<String>,
    pub version_number: Option<String>,
    pub modrinth_id: Option<String>,
    pub curseforge_project_id: Option<u64>,
    pub loaders: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ListModsResult {
    pub instance_id: String,
    pub untrusted_external_data: bool,
    pub safety_notice: &'static str,
    pub summary: ModSummaryCounts,
    pub parse_warnings: Vec<String>,
    pub mods: Paged<ModEntry>,
}

/// Matches Prism `Resource.cpp` extensions (`.jar`, `.zip`, `.nilmod`) and optional `.disabled`.
pub fn classify_mod_filename(name: &str) -> Option<(&str, bool)> {
    let lower = name.to_ascii_lowercase();
    if let Some(base_len) = lower.strip_suffix(".disabled").map(str::len) {
        let base = &name[..base_len];
        let base_lower = base.to_ascii_lowercase();
        if has_mod_ext(&base_lower) {
            return Some((base, false));
        }
        return None;
    }
    if has_mod_ext(&lower) {
        Some((name, true))
    } else {
        None
    }
}

fn has_mod_ext(lower: &str) -> bool {
    lower.ends_with(".jar") || lower.ends_with(".zip") || lower.ends_with(".nilmod")
}

pub fn list_mods(query: ListModsQuery<'_>) -> Result<ListModsResult, PrismError> {
    let limit = query.limit.unwrap_or(100).clamp(1, 300);
    let offset = query.offset.unwrap_or(0);
    let instance_dir = resolve_instance_dir(query.data_dir, query.instance_id)?;
    let (game_root, _) = resolve_game_root(&instance_dir)?;
    let mods_candidate = game_root.join("mods");

    let mut total_files = 0usize;
    let mut enabled_count = 0usize;
    let mut disabled_count = 0usize;
    let mut parse_warnings = Vec::new();
    let mut matched = Vec::new();

    if mods_candidate.symlink_metadata().is_ok() {
        let mods_dir = canonicalize_contained(&game_root, &mods_candidate)?;
        let index = load_mod_index(&mods_dir);
        parse_warnings = index.warnings;

        let needles: Vec<String> = query
            .patterns
            .unwrap_or_default()
            .into_iter()
            .map(|p| p.trim().to_ascii_lowercase())
            .filter(|p| !p.is_empty())
            .collect();

        let rd = std::fs::read_dir(&mods_dir).map_err(|err| PrismError::IoFailure {
            path: mods_dir.to_string_lossy().into_owned(),
            source: err,
        })?;

        for entry in rd.filter_map(Result::ok) {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let filename = entry.file_name().to_string_lossy().into_owned();
            let Some((base_name, is_enabled)) = classify_mod_filename(&filename) else {
                continue;
            };
            let base_filename = base_name.to_string();
            total_files += 1;
            if is_enabled {
                enabled_count += 1;
            } else {
                disabled_count += 1;
            }

            let meta = index.by_filename.get(&base_filename);
            let source_kind = classify_source(meta);
            if !matches_status(query.status, is_enabled) || !matches_source(query.source, source_kind)
            {
                continue;
            }

            let modrinth_id = meta
                .and_then(|m| m.update.modrinth.as_ref())
                .map(|m| m.mod_id.clone())
                .filter(|s| !s.is_empty());
            let curseforge_project_id = meta
                .and_then(|m| m.update.curseforge.as_ref())
                .map(|c| c.project_id)
                .filter(|&id| id > 0);
            let mod_name = meta.map(|m| m.name.clone()).filter(|s| !s.is_empty());

            if !needles.is_empty()
                && !matches_any_pattern(
                    &needles,
                    &filename,
                    mod_name.as_deref(),
                    modrinth_id.as_deref(),
                    curseforge_project_id,
                )
            {
                continue;
            }

            let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
            matched.push(ModEntry {
                filename,
                base_filename,
                enabled: is_enabled,
                size_bytes,
                source: source_kind,
                name: mod_name,
                version_number: meta
                    .map(|m| m.x_prismlauncher_version_number.clone())
                    .filter(|s| !s.is_empty()),
                modrinth_id,
                curseforge_project_id,
                loaders: meta
                    .map(|m| m.x_prismlauncher_loaders.clone())
                    .unwrap_or_default(),
            });
        }
    }

    matched.sort_by(|a, b| a.filename.cmp(&b.filename));
    let matched_count = matched.len();
    let page = matched
        .into_iter()
        .skip(offset)
        .take(limit)
        .collect::<Vec<_>>();
    let truncated = offset.saturating_add(page.len()) < matched_count;

    Ok(ListModsResult {
        instance_id: query.instance_id.as_str().to_string(),
        untrusted_external_data: true,
        safety_notice: UNTRUSTED_SAFETY_NOTICE,
        summary: ModSummaryCounts {
            total_files,
            enabled_count,
            disabled_count,
            matched_count,
        },
        parse_warnings,
        mods: Paged {
            items: page,
            total_count: matched_count,
            offset,
            limit,
            truncated,
        },
    })
}

fn classify_source(meta: Option<&PwTomlFile>) -> ModSourceFilter {
    let Some(m) = meta else {
        return ModSourceFilter::Unindexed;
    };
    if m.update.modrinth.is_some() {
        ModSourceFilter::Modrinth
    } else if m.update.curseforge.is_some() {
        ModSourceFilter::Curseforge
    } else {
        ModSourceFilter::Unindexed
    }
}

fn matches_status(filter: ModStatusFilter, is_enabled: bool) -> bool {
    match filter {
        ModStatusFilter::All => true,
        ModStatusFilter::Enabled => is_enabled,
        ModStatusFilter::Disabled => !is_enabled,
    }
}

fn matches_source(filter: ModSourceFilter, actual: ModSourceFilter) -> bool {
    filter == ModSourceFilter::All || filter == actual
}

fn matches_any_pattern(
    needles: &[String],
    filename: &str,
    mod_name: Option<&str>,
    modrinth_id: Option<&str>,
    cf_project_id: Option<u64>,
) -> bool {
    let file_lower = filename.to_ascii_lowercase();
    let name_lower = mod_name.unwrap_or_default().to_ascii_lowercase();
    let mr_lower = modrinth_id.unwrap_or_default().to_ascii_lowercase();
    let cf_str = cf_project_id.map(|id| id.to_string()).unwrap_or_default();

    needles.iter().any(|needle| {
        file_lower.contains(needle)
            || (!name_lower.is_empty() && name_lower.contains(needle))
            || (!mr_lower.is_empty() && mr_lower.contains(needle))
            || (!cf_str.is_empty() && cf_str.contains(needle))
    })
}
