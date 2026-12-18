use std::path::Path;
use std::process::{Command, Stdio};

use jiff::Timestamp;
use serde::Serialize;

use crate::error::PrismError;
use crate::paths::{display_clean_path, resolve_instance_dir, resolve_prism_exe};
use crate::policy::WriteGuard;
use crate::types::{InstanceId, PrismDataDir};

#[derive(Debug, Clone)]
pub struct LaunchInstanceQuery<'a> {
    pub data_dir: &'a PrismDataDir,
    pub instance_id: &'a InstanceId,
    pub prism_exe_override: Option<&'a Path>,
    pub offline_player: Option<&'a str>,
    pub profile: Option<&'a str>,
    pub server: Option<&'a str>,
    pub world: Option<&'a str>,
    pub show_window: bool,
    pub dry_run: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct LaunchInstanceResult {
    pub dry_run: bool,
    pub applied: bool,
    pub is_live_target: bool,
    pub instance_id: String,
    pub data_dir: String,
    pub exe_path: String,
    pub args: Vec<String>,
    pub spawned_pid: Option<u32>,
    pub launched_at_utc: String,
    pub note: &'static str,
}

pub fn build_launch_args(query: &LaunchInstanceQuery<'_>) -> Result<Vec<String>, PrismError> {
    let mut args = vec![
        "-d".to_string(),
        query.data_dir.display_path(),
        "--launch".to_string(),
        query.instance_id.as_str().to_string(),
    ];

    push_opt_arg(&mut args, "--offline", query.offline_player)?;
    push_opt_arg(&mut args, "--profile", query.profile)?;
    push_opt_arg(&mut args, "--server", query.server)?;
    push_opt_arg(&mut args, "--world", query.world)?;
    if query.show_window {
        args.push("--show-window".to_string());
    }
    Ok(args)
}

fn push_opt_arg(args: &mut Vec<String>, flag: &str, val: Option<&str>) -> Result<(), PrismError> {
    let Some(raw) = val else { return Ok(()) };
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains(['\r', '\n', '\0']) {
        return Err(PrismError::InvalidInput(format!(
            "launch option '{flag}' value cannot be empty or contain control characters"
        )));
    }
    args.push(flag.to_string());
    args.push(trimmed.to_string());
    Ok(())
}

pub fn launch_instance(
    query: LaunchInstanceQuery<'_>,
    guard: &WriteGuard,
) -> Result<LaunchInstanceResult, PrismError> {
    let _instance_dir = resolve_instance_dir(query.data_dir, query.instance_id)?;
    let exe_path = resolve_prism_exe(query.prism_exe_override).ok_or_else(|| {
        PrismError::Unavailable(
            "prismlauncher.exe not found via --prism-exe, PRISM_LAUNCHER_EXE, PATH, %LOCALAPPDATA%, or %PROGRAMFILES%".to_string(),
        )
    })?;
    let args = build_launch_args(&query)?;
    let exe_display = display_clean_path(&exe_path);
    let launched_at_utc = Timestamp::now().to_string();

    if query.dry_run {
        return Ok(LaunchInstanceResult {
            dry_run: true,
            applied: false,
            is_live_target: guard.is_live_target(),
            instance_id: query.instance_id.as_str().to_string(),
            data_dir: query.data_dir.display_path(),
            exe_path: exe_display,
            args,
            spawned_pid: None,
            launched_at_utc,
            note: "Dry-run preview; pass launched_at_utc to check_launch_status after a real launch.",
        });
    }

    let child = Command::new(&exe_path)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|err| PrismError::IoFailure {
            path: exe_display.clone(),
            source: err,
        })?;
    let pid = child.id();
    drop(child);

    Ok(LaunchInstanceResult {
        dry_run: false,
        applied: true,
        is_live_target: guard.is_live_target(),
        instance_id: query.instance_id.as_str().to_string(),
        data_dir: query.data_dir.display_path(),
        exe_path: exe_display,
        args,
        spawned_pid: Some(pid),
        launched_at_utc,
        note: "Launched detached from MCP stdio. IPC launches return before JVM init; poll check_launch_status with since_utc = launched_at_utc.",
    })
}
