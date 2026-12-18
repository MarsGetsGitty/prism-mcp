use schemars::JsonSchema;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct LaunchInstanceArgs {
    /// Target Prism instance folder identifier under instances/.
    pub instance_id: String,
    /// Optional Prism Launcher data directory path.
    #[serde(default)]
    pub data_dir: Option<String>,
    /// Optional offline player name (--offline <name>).
    #[serde(default)]
    pub offline_player: Option<String>,
    /// Optional account profile name (--profile <profile>).
    #[serde(default)]
    pub profile: Option<String>,
    /// Optional server address to join immediately on launch (--server <address>).
    #[serde(default)]
    pub server: Option<String>,
    /// Optional save/world name to load on launch (--world <world>).
    #[serde(default)]
    pub world: Option<String>,
    /// Show the Prism Launcher main window alongside launch (--show-window).
    #[serde(default)]
    pub show_window: bool,
    /// If true, validate target + Prism binary and return planned args + launched_at_utc without spawning.
    #[serde(default)]
    pub dry_run: bool,
    /// Required explicit confirmation when launching an instance in live %APPDATA%\PrismLauncher.
    #[serde(default)]
    pub confirm_live: bool,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct CheckLaunchStatusArgs {
    /// Target Prism instance folder identifier under instances/.
    pub instance_id: String,
    /// Optional Prism Launcher data directory path.
    #[serde(default)]
    pub data_dir: Option<String>,
    /// Optional RFC 3339 UTC timestamp from launch_instance; logs/crashes older than since_utc are ignored.
    #[serde(default)]
    pub since_utc: Option<String>,
    /// Trailing lines included per fresh log digest (default 80, clamped 1..=300).
    #[serde(default)]
    pub tail_lines: Option<usize>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct StopInstanceArgs {
    /// Target Prism instance folder identifier under instances/.
    pub instance_id: String,
    /// Optional Prism Launcher data directory path.
    #[serde(default)]
    pub data_dir: Option<String>,
    /// If true, forcefully kill the matched instance JVM (/F on Windows); default false sends graceful termination first.
    #[serde(default)]
    pub force: bool,
    /// If true, return matched target JVM PIDs without terminating processes.
    #[serde(default)]
    pub dry_run: bool,
    /// Required explicit confirmation when stopping an instance in live %APPDATA%\PrismLauncher.
    #[serde(default)]
    pub confirm_live: bool,
}
