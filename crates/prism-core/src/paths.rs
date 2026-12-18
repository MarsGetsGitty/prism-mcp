use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};

use crate::error::PrismError;
use crate::types::{InstanceId, PrismDataDir};

/// Strips Windows `\\?\` verbatim prefixes so user-facing paths and comparisons stay uniform.
pub fn strip_verbatim_prefix(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    if let Some(stripped) = raw.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{stripped}"))
    } else if let Some(stripped) = raw.strip_prefix(r"\\?\") {
        PathBuf::from(stripped)
    } else {
        path.to_path_buf()
    }
}

pub fn display_clean_path(path: &Path) -> String {
    strip_verbatim_prefix(path).to_string_lossy().into_owned()
}

pub fn paths_equal_platform(a: &Path, b: &Path) -> bool {
    let a_clean = strip_verbatim_prefix(a);
    let b_clean = strip_verbatim_prefix(b);
    if cfg!(windows) {
        a_clean
            .to_string_lossy()
            .eq_ignore_ascii_case(&b_clean.to_string_lossy())
    } else {
        a_clean == b_clean
    }
}

/// Hard credential firewall blocking `accounts/` directories and `accounts.json*` files.
pub fn is_account_firewall_path(path: &Path) -> bool {
    for comp in path.components() {
        if let Component::Normal(part) = comp {
            let lower = part.to_string_lossy().to_ascii_lowercase();
            if lower == "accounts" || lower == "accounts.json" || lower.starts_with("accounts.json.")
            {
                return true;
            }
        }
    }
    false
}

/// Resolves canonical filesystem path and guarantees containment under `root` and firewall clearance.
pub fn canonicalize_contained(root: &Path, candidate: &Path) -> Result<PathBuf, PrismError> {
    if is_account_firewall_path(candidate) {
        return Err(PrismError::AccountFirewallBlocked(display_clean_path(
            candidate,
        )));
    }
    let canon_root = std::fs::canonicalize(root).map_err(|err| map_path_io(root, err))?;
    let canon_target =
        std::fs::canonicalize(candidate).map_err(|err| map_path_io(candidate, err))?;
    if is_account_firewall_path(&canon_target) {
        return Err(PrismError::AccountFirewallBlocked(display_clean_path(
            &canon_target,
        )));
    }
    if !canon_target.starts_with(&canon_root) {
        return Err(PrismError::PathViolation(format!(
            "resolved path '{}' escapes root '{}'",
            display_clean_path(&canon_target),
            display_clean_path(&canon_root)
        )));
    }
    Ok(canon_target)
}

fn map_path_io(path: &Path, err: std::io::Error) -> PrismError {
    if err.kind() == std::io::ErrorKind::NotFound {
        PrismError::NotFound(format!("path not found: {}", display_clean_path(path)))
    } else {
        PrismError::IoFailure {
            path: display_clean_path(path),
            source: err,
        }
    }
}

pub fn resolve_default_data_dir(cli_override: Option<&Path>) -> Result<PrismDataDir, PrismError> {
    let env_dir = std::env::var_os("PRISM_DATA_DIR").map(PathBuf::from);
    let appdata = default_appdata_dir();
    resolve_default_data_dir_with(cli_override, env_dir.as_deref(), appdata.as_deref())
}

pub fn resolve_default_data_dir_with(
    cli_override: Option<&Path>,
    env_override: Option<&Path>,
    appdata_dir: Option<&Path>,
) -> Result<PrismDataDir, PrismError> {
    if let Some(path) = cli_override {
        return PrismDataDir::new_existing(path);
    }
    if let Some(path) = env_override {
        return PrismDataDir::new_existing(path);
    }
    if let Some(appdata) = appdata_dir {
        let candidate = appdata.join("PrismLauncher");
        return PrismDataDir::new_existing(&candidate);
    }
    Err(PrismError::Unavailable(
        "no --prism-dir, PRISM_DATA_DIR, or %APPDATA%\\PrismLauncher location available"
            .to_string(),
    ))
}

pub fn is_live_default_dir(data_dir: &PrismDataDir) -> bool {
    let appdata = default_appdata_dir();
    is_live_default_dir_with(data_dir, appdata.as_deref())
}

pub fn is_live_default_dir_with(data_dir: &PrismDataDir, appdata_dir: Option<&Path>) -> bool {
    let Some(appdata) = appdata_dir else {
        return false;
    };
    let live_candidate = appdata.join("PrismLauncher");
    let resolved_live = std::fs::canonicalize(&live_candidate).unwrap_or(live_candidate);
    paths_equal_platform(data_dir.path(), &resolved_live)
}

pub fn resolve_instance_dir(data_dir: &PrismDataDir, id: &InstanceId) -> Result<PathBuf, PrismError> {
    let instances_root = data_dir.path().join("instances");
    canonicalize_contained(data_dir.path(), &instances_root.join(id.as_str()))
}

pub fn resolve_game_root(instance_dir: &Path) -> Result<(PathBuf, &'static str), PrismError> {
    let primary = instance_dir.join("minecraft");
    if primary.symlink_metadata().is_ok() {
        let canon = canonicalize_contained(instance_dir, &primary)?;
        return Ok((canon, "minecraft"));
    }
    let fallback = instance_dir.join(".minecraft");
    if fallback.symlink_metadata().is_ok() {
        let canon = canonicalize_contained(instance_dir, &fallback)?;
        return Ok((canon, ".minecraft"));
    }
    Ok((primary, "missing"))
}

pub fn resolve_prism_exe(cli_override: Option<&Path>) -> Option<PathBuf> {
    let env_exe = std::env::var_os("PRISM_LAUNCHER_EXE").map(PathBuf::from);
    let path_var = std::env::var_os("PATH");
    let local_appdata = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let program_files = std::env::var_os("PROGRAMFILES").map(PathBuf::from);
    resolve_prism_exe_with(
        cli_override,
        env_exe.as_deref(),
        path_var.as_deref(),
        local_appdata.as_deref(),
        program_files.as_deref(),
    )
}

pub fn resolve_prism_exe_with(
    cli_override: Option<&Path>,
    env_override: Option<&Path>,
    path_env: Option<&OsStr>,
    local_appdata: Option<&Path>,
    program_files: Option<&Path>,
) -> Option<PathBuf> {
    if let Some(p) = cli_override.filter(|p| p.is_file()) {
        return Some(strip_verbatim_prefix(p));
    }
    if let Some(p) = env_override.filter(|p| p.is_file()) {
        return Some(strip_verbatim_prefix(p));
    }
    if let Some(paths) = path_env {
        let exe_name = if cfg!(windows) {
            "prismlauncher.exe"
        } else {
            "prismlauncher"
        };
        for dir in std::env::split_paths(paths) {
            let candidate = dir.join(exe_name);
            if candidate.is_file() {
                return Some(strip_verbatim_prefix(&candidate));
            }
        }
    }
    if let Some(local) = local_appdata {
        let candidate = local
            .join("Programs")
            .join("PrismLauncher")
            .join("prismlauncher.exe");
        if candidate.is_file() {
            return Some(strip_verbatim_prefix(&candidate));
        }
    }
    if let Some(pf) = program_files {
        let candidate = pf.join("PrismLauncher").join("prismlauncher.exe");
        if candidate.is_file() {
            return Some(strip_verbatim_prefix(&candidate));
        }
    }
    None
}

pub(crate) fn default_appdata_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
}


/// Resolves containment under `root` for paths whose final components may not exist yet.
pub fn canonicalize_new_child_contained(root: &Path, candidate: &Path) -> Result<PathBuf, PrismError> {
    if is_account_firewall_path(candidate) {
        return Err(PrismError::AccountFirewallBlocked(display_clean_path(
            candidate,
        )));
    }
    let canon_root = std::fs::canonicalize(root).map_err(|err| map_path_io(root, err))?;
    if candidate.symlink_metadata().is_ok() {
        return canonicalize_contained(&canon_root, candidate);
    }

    let mut tail = Vec::new();
    let mut cur = candidate.to_path_buf();
    while cur.symlink_metadata().is_err() {
        let Some(name) = cur.file_name().map(std::ffi::OsStr::to_os_string) else {
            return Err(PrismError::PathViolation(format!(
                "path '{}' escapes root '{}'",
                display_clean_path(candidate),
                display_clean_path(&canon_root)
            )));
        };
        tail.push(name);
        if !cur.pop() {
            return Err(PrismError::PathViolation(format!(
                "path '{}' has no existing ancestor under '{}'",
                display_clean_path(candidate),
                display_clean_path(&canon_root)
            )));
        }
    }

    let canon_ancestor = std::fs::canonicalize(&cur).map_err(|err| map_path_io(&cur, err))?;
    if is_account_firewall_path(&canon_ancestor) {
        return Err(PrismError::AccountFirewallBlocked(display_clean_path(
            &canon_ancestor,
        )));
    }
    if !canon_ancestor.starts_with(&canon_root) {
        return Err(PrismError::PathViolation(format!(
            "resolved ancestor '{}' escapes root '{}'",
            display_clean_path(&canon_ancestor),
            display_clean_path(&canon_root)
        )));
    }

    let mut resolved = canon_ancestor;
    for seg in tail.into_iter().rev() {
        resolved.push(seg);
    }
    if is_account_firewall_path(&resolved) {
        return Err(PrismError::AccountFirewallBlocked(display_clean_path(
            &resolved,
        )));
    }
    Ok(resolved)
}

/// Returns true if `candidate` is equal to or nested beneath `parent`.
pub fn is_subpath_of(parent: &Path, candidate: &Path) -> bool {
    let parent_resolved = std::fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf());
    let cand_resolved = std::fs::canonicalize(candidate).unwrap_or_else(|_| candidate.to_path_buf());
    let parent_comps = normalized_components(&strip_verbatim_prefix(&parent_resolved));
    let cand_comps = normalized_components(&strip_verbatim_prefix(&cand_resolved));
    cand_comps.len() >= parent_comps.len() && cand_comps[..parent_comps.len()] == parent_comps[..]
}

fn normalized_components(path: &Path) -> Vec<String> {
    path.components()
        .filter(|c| !matches!(c, Component::CurDir))
        .map(|c| {
            let s = c.as_os_str().to_string_lossy();
            if cfg!(windows) {
                s.to_ascii_lowercase()
            } else {
                s.into_owned()
            }
        })
        .collect()
}
