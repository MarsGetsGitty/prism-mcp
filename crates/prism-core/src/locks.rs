use std::ffi::OsString;
use std::path::{Path, PathBuf};

use sysinfo::{Process, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use crate::error::PrismError;
use crate::paths::{is_live_default_dir_with, paths_equal_platform, strip_verbatim_prefix};
use crate::types::PrismDataDir;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherLockStatus {
    pub running: bool,
    pub pids: Vec<u32>,
}

pub(crate) fn snapshot_processes() -> Result<System, PrismError> {
    let mut sys = System::new()
        .map_err(|err| PrismError::Unavailable(format!("process snapshot failed: {err}")))?;
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .with_cmd(UpdateKind::OnlyIfNotSet)
            .with_cwd(UpdateKind::OnlyIfNotSet),
    );
    Ok(sys)
}

/// Inspects running `prismlauncher.exe` / `prismlauncher` processes scoped to `data_dir`.
pub fn detect_launcher_running(data_dir: &PrismDataDir) -> Result<LauncherLockStatus, PrismError> {
    let sys = snapshot_processes()?;
    let default_target = compute_default_launcher_target(data_dir);
    let mut pids = Vec::new();
    for (pid, proc_info) in sys.processes() {
        let name = proc_info.name().to_string_lossy().to_ascii_lowercase();
        if name != "prismlauncher.exe" && name != "prismlauncher" {
            continue;
        }
        let explicit_dir = extract_prism_dir_arg(proc_info.cmd());
        let matches = match explicit_dir {
            Some(dir) => paths_match_canonical(data_dir.path(), &dir),
            None => default_target,
        };
        if matches {
            pids.push(pid.as_u32());
        }
    }
    pids.sort_unstable();
    Ok(LauncherLockStatus {
        running: !pids.is_empty(),
        pids,
    })
}

/// Inspects running Java game processes whose `cwd` or `cmd` references `instance_dir`.
pub fn detect_game_running(instance_dir: &Path) -> Result<Vec<u32>, PrismError> {
    let sys = snapshot_processes()?;
    let needle = instance_match_needle(instance_dir);
    let clean_inst = strip_verbatim_prefix(instance_dir);
    let mut pids = Vec::new();
    for (pid, proc_info) in sys.processes() {
        if is_matching_game_process(proc_info, &clean_inst, &needle) {
            pids.push(pid.as_u32());
        }
    }
    pids.sort_unstable();
    Ok(pids)
}

pub(crate) fn instance_match_needle(instance_dir: &Path) -> String {
    strip_verbatim_prefix(instance_dir)
        .to_string_lossy()
        .to_ascii_lowercase()
}

pub(crate) fn is_matching_game_process(
    proc_info: &Process,
    clean_instance_dir: &Path,
    needle_lower: &str,
) -> bool {
    let name = proc_info.name().to_string_lossy().to_ascii_lowercase();
    if name != "javaw.exe" && name != "java.exe" && name != "java" {
        return false;
    }
    let cwd_hit = proc_info.cwd().is_some_and(|cwd| {
        let clean = strip_verbatim_prefix(cwd);
        clean.starts_with(clean_instance_dir)
            || clean
                .to_string_lossy()
                .to_ascii_lowercase()
                .contains(needle_lower)
    });
    let cmd_hit = proc_info.cmd().iter().any(|arg| {
        strip_verbatim_prefix(Path::new(arg))
            .to_string_lossy()
            .to_ascii_lowercase()
            .contains(needle_lower)
    });
    cwd_hit || cmd_hit
}

/// Extracts `-d <dir>`, `--dir <dir>`, `-d=<dir>`, or `--dir=<dir>` from process argv.
pub fn extract_prism_dir_arg(cmd: &[OsString]) -> Option<PathBuf> {
    let mut iter = cmd.iter().skip(1);
    while let Some(arg) = iter.next() {
        let s = arg.to_string_lossy();
        if s == "-d" || s == "--dir" {
            return iter.next().map(PathBuf::from);
        }
        if let Some(rest) = s.strip_prefix("-d=")
            && !rest.is_empty()
        {
            return Some(PathBuf::from(rest));
        }
        if let Some(rest) = s.strip_prefix("--dir=")
            && !rest.is_empty()
        {
            return Some(PathBuf::from(rest));
        }
    }
    None
}

fn compute_default_launcher_target(data_dir: &PrismDataDir) -> bool {
    if let Some(prism_env) = std::env::var_os("PRISMLAUNCHER_DATA_DIR") {
        return paths_match_canonical(data_dir.path(), Path::new(&prism_env));
    }
    is_live_default_dir_with(data_dir, crate::paths::default_appdata_dir().as_deref())
}

fn paths_match_canonical(canon_data_dir: &Path, raw_arg: &Path) -> bool {
    let resolved = std::fs::canonicalize(raw_arg).unwrap_or_else(|_| raw_arg.to_path_buf());
    paths_equal_platform(canon_data_dir, &resolved)
}
