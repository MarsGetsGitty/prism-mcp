use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;

use crate::error::PrismError;
use crate::paths::display_clean_path;

/// Typed subset of Prism Launcher's `instance.cfg` (`ConfigVersion=1.3`) `[General]` keys.
#[derive(Debug, Clone, Default, Serialize)]
pub struct InstanceConfig {
    pub name: Option<String>,
    pub instance_type: Option<String>,
    pub notes: Option<String>,
    pub override_java_location: Option<bool>,
    pub automatic_java: Option<bool>,
    pub java_path: Option<String>,
    pub override_java_args: Option<bool>,
    pub jvm_args: Option<String>,
    pub override_memory: Option<bool>,
    pub min_mem_alloc: Option<u64>,
    pub max_mem_alloc: Option<u64>,
    pub override_commands: Option<bool>,
    pub pre_launch_command: Option<String>,
    pub wrapper_command: Option<String>,
    pub post_exit_command: Option<String>,
    pub last_launch_time_ms: Option<i64>,
    pub total_time_played_secs: Option<u64>,
    pub masking_warnings: Vec<String>,
}

pub fn read_instance_cfg(path: &Path) -> Result<InstanceConfig, PrismError> {
    let raw = std::fs::read_to_string(path).map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            PrismError::NotFound(format!("instance.cfg missing: {}", display_clean_path(path)))
        } else {
            PrismError::IoFailure {
                path: display_clean_path(path),
                source: err,
            }
        }
    })?;
    Ok(parse_instance_cfg_str(&raw))
}

pub fn parse_instance_cfg_str(raw: &str) -> InstanceConfig {
    let mut section = String::new();
    let mut general = BTreeMap::<String, String>::new();

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') && trimmed.len() >= 2 {
            section = trimmed[1..trimmed.len() - 1].to_string();
            continue;
        }
        if (section.is_empty() || section.eq_ignore_ascii_case("General"))
            && let Some((k, v)) = trimmed.split_once('=')
        {
            let key = k.trim().to_string();
            let val = unquote_qt_value(v.trim());
            general.insert(key, val);
        }
    }

    let mut cfg = InstanceConfig {
        name: non_empty(general.get("name")),
        instance_type: non_empty(general.get("InstanceType")),
        notes: non_empty(general.get("notes")),
        override_java_location: parse_bool(general.get("OverrideJavaLocation")),
        automatic_java: parse_bool(general.get("AutomaticJava")),
        java_path: non_empty(general.get("JavaPath")),
        override_java_args: parse_bool(general.get("OverrideJavaArgs")),
        jvm_args: non_empty(general.get("JvmArgs")),
        override_memory: parse_bool(general.get("OverrideMemory")),
        min_mem_alloc: parse_u64(general.get("MinMemAlloc")),
        max_mem_alloc: parse_u64(general.get("MaxMemAlloc")),
        override_commands: parse_bool(general.get("OverrideCommands")),
        pre_launch_command: non_empty(general.get("PreLaunchCommand")),
        wrapper_command: non_empty(general.get("WrapperCommand")),
        post_exit_command: non_empty(general.get("PostExitCommand")),
        last_launch_time_ms: general
            .get("lastLaunchTime")
            .and_then(|s| s.trim().parse::<i64>().ok())
            .filter(|&v| v > 0),
        total_time_played_secs: parse_u64(general.get("totalTimePlayed")),
        masking_warnings: Vec::new(),
    };
    cfg.masking_warnings = collect_masking_warnings(&cfg);
    cfg
}

fn collect_masking_warnings(cfg: &InstanceConfig) -> Vec<String> {
    let mut warnings = Vec::new();
    if cfg.override_memory == Some(false)
        && (cfg.min_mem_alloc.is_some() || cfg.max_mem_alloc.is_some())
    {
        warnings.push("MinMemAlloc/MaxMemAlloc present while OverrideMemory=false".to_string());
    }
    if cfg.override_java_args == Some(false) && cfg.jvm_args.is_some() {
        warnings.push("JvmArgs present while OverrideJavaArgs=false".to_string());
    }
    if cfg.override_commands == Some(false)
        && (cfg.pre_launch_command.is_some()
            || cfg.wrapper_command.is_some()
            || cfg.post_exit_command.is_some())
    {
        warnings.push(
            "PreLaunchCommand/WrapperCommand/PostExitCommand present while OverrideCommands=false"
                .to_string(),
        );
    }
    if cfg.override_java_location == Some(false) && cfg.java_path.is_some() {
        warnings.push("JavaPath present while OverrideJavaLocation=false".to_string());
    }
    warnings
}

fn unquote_qt_value(raw: &str) -> String {
    if raw.len() >= 2 && raw.starts_with('"') && raw.ends_with('"') {
        raw[1..raw.len() - 1]
            .replace(r#"\""#, "\"")
            .replace(r"\\", r"\")
    } else {
        raw.to_string()
    }
}

fn non_empty(val: Option<&String>) -> Option<String> {
    val.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

fn parse_bool(val: Option<&String>) -> Option<bool> {
    val.and_then(|s| match s.trim().to_ascii_lowercase().as_str() {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    })
}

fn parse_u64(val: Option<&String>) -> Option<u64> {
    val.and_then(|s| s.trim().parse::<u64>().ok())
}
