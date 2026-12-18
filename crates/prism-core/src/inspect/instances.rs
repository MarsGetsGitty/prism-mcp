use std::path::Path;

use jiff::Timestamp;
use serde::Serialize;

use crate::error::PrismError;
use crate::formats::instgroups::{groups_for_instance, read_instgroups};
use crate::formats::mmc_pack::{PackComponent, read_mmc_pack, summarize_pack};
use crate::formats::pw_toml::load_mod_index;
use crate::formats::qt_ini::{InstanceConfig, read_instance_cfg};
use crate::inspect::mods::classify_mod_filename;
use crate::locks::{detect_game_running, detect_launcher_running};
use crate::paths::{
    canonicalize_contained, is_live_default_dir, resolve_game_root, resolve_instance_dir,
};
use crate::types::{InstanceId, ModLoader, Paged, PrismDataDir};

#[derive(Debug, Clone)]
pub struct ListInstancesQuery<'a> {
    pub data_dir: &'a PrismDataDir,
    pub group: Option<&'a str>,
    pub name_filter: Option<&'a str>,
    pub limit: Option<usize>,
    pub offset: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ListInstancesResult {
    pub data_dir: String,
    pub is_live_default_dir: bool,
    pub launcher_running: bool,
    pub launcher_pids: Vec<u32>,
    pub instances: Paged<InstanceSummary>,
}

#[derive(Debug, Clone, Serialize)]
pub struct InstanceSummary {
    pub id: String,
    pub name: String,
    pub groups: Vec<String>,
    pub hidden: bool,
    pub mc_version: Option<String>,
    pub loader: ModLoader,
    pub loader_version: Option<String>,
    pub game_root_kind: String,
    pub last_launch_utc: Option<String>,
    pub total_time_played_secs: Option<u64>,
    pub mods_dir_exists: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ModCounts {
    pub enabled: usize,
    pub disabled: usize,
    pub indexed: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct InspectInstanceResult {
    pub id: String,
    pub data_dir: String,
    pub is_live_default_dir: bool,
    pub name: String,
    pub groups: Vec<String>,
    pub hidden: bool,
    pub mc_version: Option<String>,
    pub loader: ModLoader,
    pub loader_version: Option<String>,
    pub components: Vec<PackComponent>,
    pub game_root: String,
    pub config: InstanceConfig,
    pub mod_counts: ModCounts,
    pub log_file_count: usize,
    pub crash_report_count: usize,
    pub has_config_dir: bool,
    pub has_kubejs_dir: bool,
    pub launcher_running: bool,
    pub launcher_pids: Vec<u32>,
    pub game_running: bool,
    pub game_pids: Vec<u32>,
}

pub fn list_instances(query: ListInstancesQuery<'_>) -> Result<ListInstancesResult, PrismError> {
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let offset = query.offset.unwrap_or(0);
    let instances_root = query.data_dir.path().join("instances");
    let groups_file = read_instgroups(&query.data_dir.path().join("instgroups.json"))?;
    let launcher = detect_launcher_running(query.data_dir)?;

    let mut summaries = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&instances_root) {
        for entry in entries.filter_map(Result::ok) {
            let raw_name = entry.file_name().to_string_lossy().into_owned();
            if raw_name.starts_with('.') {
                continue;
            }
            let Ok(id) = InstanceId::parse(&raw_name) else {
                continue;
            };
            let Ok(instance_dir) = canonicalize_contained(query.data_dir.path(), &entry.path())
            else {
                continue;
            };
            if !instance_dir.is_dir() {
                continue;
            }
            let cfg = read_instance_cfg(&instance_dir.join("instance.cfg")).unwrap_or_default();
            let pack = read_mmc_pack(&instance_dir.join("mmc-pack.json")).ok();
            let pack_summary = pack.as_ref().map(summarize_pack);
            let (groups, hidden) = groups_for_instance(&groups_file, id.as_str());
            let (game_root, game_root_kind) =
                resolve_game_root(&instance_dir).unwrap_or((instance_dir.join("minecraft"), "missing"));
            let display_name = cfg.name.clone().unwrap_or_else(|| id.as_str().to_string());

            if let Some(gf) = query.group
                && !groups.iter().any(|g| g.eq_ignore_ascii_case(gf))
            {
                continue;
            }
            if let Some(nf) = query.name_filter {
                let needle = nf.to_ascii_lowercase();
                if !display_name.to_ascii_lowercase().contains(&needle)
                    && !id.as_str().to_ascii_lowercase().contains(&needle)
                {
                    continue;
                }
            }

            let last_launch_utc = cfg
                .last_launch_time_ms
                .and_then(|ms| Timestamp::from_millisecond(ms).ok())
                .map(|ts| ts.to_string());

            summaries.push(InstanceSummary {
                id: id.as_str().to_string(),
                name: display_name,
                groups,
                hidden,
                mc_version: pack_summary.as_ref().and_then(|p| p.mc_version.clone()),
                loader: pack_summary
                    .as_ref()
                    .map_or(ModLoader::Unknown, |p| p.loader),
                loader_version: pack_summary.as_ref().and_then(|p| p.loader_version.clone()),
                game_root_kind: game_root_kind.to_string(),
                last_launch_utc,
                total_time_played_secs: cfg.total_time_played_secs,
                mods_dir_exists: game_root.join("mods").is_dir(),
            });
        }
    }

    summaries.sort_by(|a, b| a.id.cmp(&b.id));
    let total_count = summaries.len();
    let page_items = summaries
        .into_iter()
        .skip(offset)
        .take(limit)
        .collect::<Vec<_>>();
    let truncated = offset.saturating_add(page_items.len()) < total_count;

    Ok(ListInstancesResult {
        data_dir: query.data_dir.display_path(),
        is_live_default_dir: is_live_default_dir(query.data_dir),
        launcher_running: launcher.running,
        launcher_pids: launcher.pids,
        instances: Paged {
            items: page_items,
            total_count,
            offset,
            limit,
            truncated,
        },
    })
}

pub fn inspect_instance(
    data_dir: &PrismDataDir,
    id: &InstanceId,
) -> Result<InspectInstanceResult, PrismError> {
    let instance_dir = resolve_instance_dir(data_dir, id)?;
    let cfg = read_instance_cfg(&instance_dir.join("instance.cfg")).unwrap_or_default();
    let pack = read_mmc_pack(&instance_dir.join("mmc-pack.json")).ok();
    let pack_summary = pack.as_ref().map(summarize_pack);
    let groups_file = read_instgroups(&data_dir.path().join("instgroups.json"))?;
    let (groups, hidden) = groups_for_instance(&groups_file, id.as_str());
    let (game_root, game_root_kind) = resolve_game_root(&instance_dir)?;
    let launcher = detect_launcher_running(data_dir)?;
    let game_pids = detect_game_running(&instance_dir)?;
    let mod_counts = count_mods(&game_root.join("mods"));

    Ok(InspectInstanceResult {
        id: id.as_str().to_string(),
        data_dir: data_dir.display_path(),
        is_live_default_dir: is_live_default_dir(data_dir),
        name: cfg.name.clone().unwrap_or_else(|| id.as_str().to_string()),
        groups,
        hidden,
        mc_version: pack_summary.as_ref().and_then(|p| p.mc_version.clone()),
        loader: pack_summary
            .as_ref()
            .map_or(ModLoader::Unknown, |p| p.loader),
        loader_version: pack_summary.as_ref().and_then(|p| p.loader_version.clone()),
        components: pack.map(|p| p.components).unwrap_or_default(),
        game_root: game_root_kind.to_string(),
        config: cfg,
        mod_counts,
        log_file_count: count_dir_files(&game_root.join("logs")),
        crash_report_count: count_dir_files(&game_root.join("crash-reports")),
        has_config_dir: game_root.join("config").is_dir(),
        has_kubejs_dir: game_root.join("kubejs").is_dir(),
        launcher_running: launcher.running,
        launcher_pids: launcher.pids,
        game_running: !game_pids.is_empty(),
        game_pids,
    })
}

fn count_mods(mods_dir: &Path) -> ModCounts {
    let mut enabled = 0usize;
    let mut disabled = 0usize;
    if let Ok(entries) = std::fs::read_dir(mods_dir) {
        for entry in entries.filter_map(Result::ok) {
            if !entry.path().is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if let Some((_, is_enabled)) = classify_mod_filename(&name) {
                if is_enabled {
                    enabled += 1;
                } else {
                    disabled += 1;
                }
            }
        }
    }
    let indexed = load_mod_index(mods_dir).by_filename.len();
    ModCounts {
        enabled,
        disabled,
        indexed,
    }
}

fn count_dir_files(dir: &Path) -> usize {
    std::fs::read_dir(dir)
        .ok()
        .map(|rd| {
            rd.filter_map(Result::ok)
                .filter(|e| e.path().is_file())
                .count()
        })
        .unwrap_or(0)
}
