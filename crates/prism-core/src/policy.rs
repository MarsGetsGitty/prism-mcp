use std::path::{Path, PathBuf};

use crate::error::PrismError;
use crate::locks::{detect_game_running, detect_launcher_running};
use crate::paths::{default_appdata_dir, is_account_firewall_path, is_live_default_dir_with};
use crate::types::PrismDataDir;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockScope<'a> {
    LauncherMetadata,
    InstanceGame(&'a Path),
    LiveGateOnly,
}

#[derive(Debug, Clone, Default)]
pub struct WritePolicyContext {
    pub allow_live_writes: bool,
    pub confirm_live: bool,
    pub custom_appdata_dir: Option<PathBuf>,
}

/// Token proving firewall clearance, Two-Key Live Check, and scoped OS lock clearance.
#[derive(Debug)]
pub struct WriteGuard {
    is_live_target: bool,
}

impl WriteGuard {
    pub fn acquire(
        target_data_dir: &PrismDataDir,
        scope: LockScope<'_>,
        policy: &WritePolicyContext,
    ) -> Result<Self, PrismError> {
        if is_account_firewall_path(target_data_dir.path()) {
            return Err(PrismError::AccountFirewallBlocked(
                target_data_dir.display_path(),
            ));
        }

        let appdata = policy.custom_appdata_dir.clone().or_else(default_appdata_dir);
        let is_live = is_live_default_dir_with(target_data_dir, appdata.as_deref());
        check_live_write_gate(is_live, policy.allow_live_writes, policy.confirm_live)?;

        match scope {
            LockScope::LauncherMetadata => {
                let status = detect_launcher_running(target_data_dir)?;
                if status.running {
                    return Err(PrismError::ProcessLocked(format!(
                        "prismlauncher.exe is running against '{}' (PIDs: {:?})",
                        target_data_dir.display_path(),
                        status.pids
                    )));
                }
            }
            LockScope::InstanceGame(instance_dir) => {
                let pids = detect_game_running(instance_dir)?;
                if !pids.is_empty() {
                    return Err(PrismError::ProcessLocked(format!(
                        "Minecraft JVM process is running for this instance (PIDs: {pids:?})"
                    )));
                }
            }
            LockScope::LiveGateOnly => {}
        }

        Ok(Self {
            is_live_target: is_live,
        })
    }

    pub fn is_live_target(&self) -> bool {
        self.is_live_target
    }
}

pub fn check_live_write_gate(
    is_live: bool,
    allow_live_writes: bool,
    confirm_live: bool,
) -> Result<(), PrismError> {
    if !is_live {
        return Ok(());
    }
    if !allow_live_writes {
        return Err(PrismError::LiveWriteBlocked(
            "target is live %APPDATA%\\PrismLauncher but server was started without --allow-live-writes / PRISM_MCP_ALLOW_LIVE=1".to_string(),
        ));
    }
    if !confirm_live {
        return Err(PrismError::LiveWriteBlocked(
            "target is live %APPDATA%\\PrismLauncher and requires per-call confirm_live=true"
                .to_string(),
        ));
    }
    Ok(())
}
