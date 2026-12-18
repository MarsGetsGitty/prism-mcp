use prism_core::inspect::{LogSource, ModSourceFilter, ModStatusFilter};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(default)]
pub struct ListInstancesArgs {
    /// Optional Prism Launcher data directory path (defaults to configured sandbox or %APPDATA%\PrismLauncher).
    pub data_dir: Option<String>,
    /// Optional group name filter (case-insensitive exact match).
    pub group: Option<String>,
    /// Optional substring filter matching instance ID or display name (case-insensitive).
    pub name_filter: Option<String>,
    /// Maximum instances to return (default 50, max 200).
    pub limit: Option<usize>,
    /// Zero-based pagination offset (default 0).
    pub offset: Option<usize>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct InspectInstanceArgs {
    /// Prism instance folder identifier under instances/.
    pub instance_id: String,
    /// Optional Prism Launcher data directory path.
    #[serde(default)]
    pub data_dir: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ModStatusArg {
    #[default]
    All,
    Enabled,
    Disabled,
}

impl From<ModStatusArg> for ModStatusFilter {
    fn from(value: ModStatusArg) -> Self {
        match value {
            ModStatusArg::All => Self::All,
            ModStatusArg::Enabled => Self::Enabled,
            ModStatusArg::Disabled => Self::Disabled,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ModSourceArg {
    #[default]
    All,
    Modrinth,
    Curseforge,
    Unindexed,
}

impl From<ModSourceArg> for ModSourceFilter {
    fn from(value: ModSourceArg) -> Self {
        match value {
            ModSourceArg::All => Self::All,
            ModSourceArg::Modrinth => Self::Modrinth,
            ModSourceArg::Curseforge => Self::Curseforge,
            ModSourceArg::Unindexed => Self::Unindexed,
        }
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct ListModsArgs {
    /// Prism instance folder identifier under instances/.
    pub instance_id: String,
    /// Optional Prism Launcher data directory path.
    #[serde(default)]
    pub data_dir: Option<String>,
    /// Filter by enabled/disabled mod state (default: all).
    #[serde(default)]
    pub status: ModStatusArg,
    /// Filter by mod index provenance (default: all).
    #[serde(default)]
    pub source: ModSourceArg,
    /// Optional list of case-insensitive substrings; matches if ANY pattern hits filename, mod name, or Modrinth/CurseForge ID.
    #[serde(default)]
    pub patterns: Option<Vec<String>>,
    /// Maximum mod entries to return (default 100, max 300).
    #[serde(default)]
    pub limit: Option<usize>,
    /// Zero-based pagination offset (default 0).
    #[serde(default)]
    pub offset: Option<usize>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LogSourceArg {
    #[default]
    LatestLog,
    DebugLog,
    LatestCrash,
    PrismLauncherLog,
    Custom,
}

impl From<LogSourceArg> for LogSource {
    fn from(value: LogSourceArg) -> Self {
        match value {
            LogSourceArg::LatestLog => Self::LatestLog,
            LogSourceArg::DebugLog => Self::DebugLog,
            LogSourceArg::LatestCrash => Self::LatestCrash,
            LogSourceArg::PrismLauncherLog => Self::PrismLauncherLog,
            LogSourceArg::Custom => Self::Custom,
        }
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct ReadLogsArgs {
    /// Prism instance folder identifier under instances/.
    pub instance_id: String,
    /// Optional Prism Launcher data directory path.
    #[serde(default)]
    pub data_dir: Option<String>,
    /// Which log source to inspect (default: latest_log).
    #[serde(default)]
    pub source: LogSourceArg,
    /// Relative log path under logs/ or crash-reports/ when source is 'custom'.
    #[serde(default)]
    pub log_file: Option<String>,
    /// If true, returns available log/crash file metadata instead of log contents.
    #[serde(default)]
    pub list_available: bool,
    /// If true, filters to error/fatal/exception/stack-trace lines only.
    #[serde(default)]
    pub errors_only: bool,
    /// Optional case-insensitive substring filter applied to log lines.
    #[serde(default)]
    pub pattern: Option<String>,
    /// Optional 1-based start line for forward reading; omit to tail from end.
    #[serde(default)]
    pub start_line: Option<usize>,
    /// Number of trailing lines when tailing (default 150, max 400).
    #[serde(default)]
    pub tail_lines: Option<usize>,
    /// Maximum lines to return when reading forward with start_line (default 150, max 400).
    #[serde(default)]
    pub max_lines: Option<usize>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct ReadInstanceFileArgs {
    /// Prism instance folder identifier under instances/.
    pub instance_id: String,
    /// Relative path under the instance game root, restricted strictly to config/, defaultconfigs/, kubejs/, logs/, or crash-reports/.
    pub relative_path: String,
    /// Optional Prism Launcher data directory path.
    #[serde(default)]
    pub data_dir: Option<String>,
    /// 1-based start line (default 1).
    #[serde(default)]
    pub start_line: Option<usize>,
    /// Maximum lines per call (default 150, max 400).
    #[serde(default)]
    pub max_lines: Option<usize>,
}
