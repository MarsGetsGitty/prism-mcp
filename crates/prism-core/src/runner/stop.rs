use std::path::Path;

use serde::Serialize;

use crate::error::PrismError;
use crate::locks::{instance_match_needle, is_matching_game_process, snapshot_processes};
use crate::paths::{resolve_instance_dir, strip_verbatim_prefix};
use crate::policy::WriteGuard;
use crate::types::{InstanceId, PrismDataDir};

#[derive(Debug, Clone)]
pub struct StopInstanceQuery<'a> {
    pub data_dir: &'a PrismDataDir,
    pub instance_id: &'a InstanceId,
    pub force: bool,
    pub dry_run: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct StopInstanceResult {
    pub dry_run: bool,
    pub applied: bool,
    pub is_live_target: bool,
    pub instance_id: String,
    pub force: bool,
    pub running_before: bool,
    pub matched_pids: Vec<u32>,
    pub stopped_pids: Vec<u32>,
    pub failed_pids: Vec<u32>,
}

pub fn stop_instance(
    query: StopInstanceQuery<'_>,
    guard: &WriteGuard,
) -> Result<StopInstanceResult, PrismError> {
    let instance_dir = resolve_instance_dir(query.data_dir, query.instance_id)?;
    let sys = snapshot_processes()?;
    let needle = instance_match_needle(&instance_dir);
    let clean_inst = strip_verbatim_prefix(&instance_dir);

    let mut matches: Vec<(u32, &sysinfo::Process)> = sys
        .processes()
        .iter()
        .filter(|(_, p)| is_matching_game_process(p, &clean_inst, &needle))
        .map(|(pid, p)| (pid.as_u32(), p))
        .collect();
    matches.sort_by_key(|(pid, _)| *pid);

    let matched_pids: Vec<u32> = matches.iter().map(|(pid, _)| *pid).collect();
    let running_before = !matched_pids.is_empty();

    if query.dry_run || !running_before {
        return Ok(StopInstanceResult {
            dry_run: query.dry_run,
            applied: false,
            is_live_target: guard.is_live_target(),
            instance_id: query.instance_id.as_str().to_string(),
            force: query.force,
            running_before,
            matched_pids,
            stopped_pids: Vec::new(),
            failed_pids: Vec::new(),
        });
    }

    let mut stopped_pids = Vec::new();
    let mut failed_pids = Vec::new();
    for (pid_u32, proc_info) in matches {
        if terminate_process(pid_u32, proc_info, query.force) {
            stopped_pids.push(pid_u32);
        } else {
            failed_pids.push(pid_u32);
        }
    }

    Ok(StopInstanceResult {
        dry_run: false,
        applied: !stopped_pids.is_empty(),
        is_live_target: guard.is_live_target(),
        instance_id: query.instance_id.as_str().to_string(),
        force: query.force,
        running_before,
        matched_pids,
        stopped_pids,
        failed_pids,
    })
}

fn terminate_process(pid_u32: u32, proc_info: &sysinfo::Process, force: bool) -> bool {
    if force {
        return proc_info.kill();
    }
    terminate_graceful_platform(pid_u32, proc_info, Path::new("taskkill.exe"))
}

#[cfg(windows)]
fn terminate_graceful_platform(pid_u32: u32, _proc_info: &sysinfo::Process, exe: &Path) -> bool {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    Command::new(exe)
        .args(["/PID", &pid_u32.to_string()])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|st| st.success())
}

#[cfg(not(windows))]
fn terminate_graceful_platform(_pid_u32: u32, proc_info: &sysinfo::Process, _exe: &Path) -> bool {
    proc_info.kill_with(sysinfo::Signal::Term).unwrap_or(false)
}
