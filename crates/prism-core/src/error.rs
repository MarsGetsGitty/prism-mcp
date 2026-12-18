use std::fmt;

/// Machine-readable error classification surfaced to MCP agents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorClass {
    InvalidInput,
    NotFound,
    PathViolation,
    AccountFirewallBlocked,
    ProcessLocked,
    LiveWriteBlocked,
    ParseFailure,
    IoFailure,
    Unavailable,
}

impl ErrorClass {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InvalidInput => "invalid_input",
            Self::NotFound => "not_found",
            Self::PathViolation => "path_violation",
            Self::AccountFirewallBlocked => "account_firewall_blocked",
            Self::ProcessLocked => "process_locked",
            Self::LiveWriteBlocked => "live_write_blocked",
            Self::ParseFailure => "parse_failure",
            Self::IoFailure => "io_failure",
            Self::Unavailable => "unavailable",
        }
    }
}

impl fmt::Display for ErrorClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Typed domain error across all `prism-core` operations.
#[derive(Debug, thiserror::Error)]
pub enum PrismError {
    #[error("invalid input: {0}")]
    InvalidInput(String),

    #[error("not found: {0}")]
    NotFound(String),

    #[error("path violation: {0}")]
    PathViolation(String),

    #[error("account firewall blocked access to '{0}'")]
    AccountFirewallBlocked(String),

    #[error("process lock active: {0}")]
    ProcessLocked(String),

    #[error("live write blocked: {0}")]
    LiveWriteBlocked(String),

    #[error("failed to parse '{file}': {detail}")]
    ParseFailure { file: String, detail: String },

    #[error("I/O error on '{path}': {source}")]
    IoFailure {
        path: String,
        #[source]
        source: std::io::Error,
    },

    #[error("unavailable: {0}")]
    Unavailable(String),
}

impl PrismError {
    pub fn class(&self) -> ErrorClass {
        match self {
            Self::InvalidInput(_) => ErrorClass::InvalidInput,
            Self::NotFound(_) => ErrorClass::NotFound,
            Self::PathViolation(_) => ErrorClass::PathViolation,
            Self::AccountFirewallBlocked(_) => ErrorClass::AccountFirewallBlocked,
            Self::ProcessLocked(_) => ErrorClass::ProcessLocked,
            Self::LiveWriteBlocked(_) => ErrorClass::LiveWriteBlocked,
            Self::ParseFailure { .. } => ErrorClass::ParseFailure,
            Self::IoFailure { .. } => ErrorClass::IoFailure,
            Self::Unavailable(_) => ErrorClass::Unavailable,
        }
    }

    pub fn remediation_hint(&self) -> &'static str {
        match self {
            Self::InvalidInput(_) => {
                "Check instance_id, relative_path, or pagination bounds and retry."
            }
            Self::NotFound(_) => {
                "Call list_instances or read_logs with list_available=true to verify valid names and paths."
            }
            Self::PathViolation(_) => {
                "Use a relative path strictly inside the allowed instance folder with no traversal or symlinks escaping the root."
            }
            Self::AccountFirewallBlocked(_) => {
                "Account and credential files (accounts.json, accounts/) are permanently blocked; authenticate directly in Prism Launcher."
            }
            Self::ProcessLocked(_) => {
                "Close the conflicting Prism Launcher GUI or game instance for this directory, or target an isolated sandbox data_dir."
            }
            Self::LiveWriteBlocked(_) => {
                "Target a sandbox data_dir, or enable --allow-live-writes with explicit confirm_live=true."
            }
            Self::ParseFailure { .. } => {
                "Verify the target file is valid UTF-8 / expected Prism metadata format and inspect a smaller line range if needed."
            }
            Self::IoFailure { .. } => {
                "Verify the filesystem path exists, is readable, and is not held exclusively open by another process."
            }
            Self::Unavailable(_) => {
                "Ensure Prism Launcher or the configured default data directory is present on this host, or pass data_dir explicitly."
            }
        }
    }
}
