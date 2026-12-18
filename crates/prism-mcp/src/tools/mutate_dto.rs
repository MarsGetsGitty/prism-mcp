use prism_core::mutate::ModToggleAction;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct CloneInstanceArgs {
    /// Source instance folder identifier under source_data_dir/instances/.
    pub source_instance_id: String,
    /// New target instance folder identifier under target_data_dir/instances/.
    pub target_instance_id: String,
    /// Target Prism Launcher data directory path (recommended: isolated sandbox directory).
    pub target_data_dir: String,
    /// Optional source Prism Launcher data directory path (defaults to configured root).
    #[serde(default)]
    pub source_data_dir: Option<String>,
    /// Optional updated display name written into the cloned instance.cfg.
    #[serde(default)]
    pub new_name: Option<String>,
    /// Optional group name added to target instgroups.json.
    #[serde(default)]
    pub group: Option<String>,
    /// Whether to copy saves/ (default false to avoid copying live worlds).
    #[serde(default)]
    pub include_saves: bool,
    /// Whether to copy logs/ and crash-reports/ (default false).
    #[serde(default)]
    pub include_logs: bool,
    /// If true, preview planned file/byte copy counts without modifying disk.
    #[serde(default)]
    pub dry_run: bool,
    /// Required explicit confirmation when targeting the live %APPDATA%\PrismLauncher directory.
    #[serde(default)]
    pub confirm_live: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ModActionArg {
    Enable,
    Disable,
    Toggle,
}

impl From<ModActionArg> for ModToggleAction {
    fn from(value: ModActionArg) -> Self {
        match value {
            ModActionArg::Enable => Self::Enable,
            ModActionArg::Disable => Self::Disable,
            ModActionArg::Toggle => Self::Toggle,
        }
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct ToggleModArgs {
    /// Target Prism instance folder identifier under instances/.
    pub instance_id: String,
    /// Single mod archive filename (.jar, .zip, .nilmod, or *.disabled).
    pub mod_filename: String,
    /// Desired action: enable, disable, or toggle.
    pub action: ModActionArg,
    /// Optional Prism Launcher data directory path.
    #[serde(default)]
    pub data_dir: Option<String>,
    /// If true, preview the rename without touching disk.
    #[serde(default)]
    pub dry_run: bool,
    /// Required explicit confirmation when targeting the live %APPDATA%\PrismLauncher directory.
    #[serde(default)]
    pub confirm_live: bool,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct PatchInstanceConfigArgs {
    /// Target Prism instance folder identifier under instances/.
    pub instance_id: String,
    /// Optional Prism Launcher data directory path.
    #[serde(default)]
    pub data_dir: Option<String>,
    /// Updated instance display name ([General] name).
    #[serde(default)]
    pub name: Option<String>,
    /// Enable/disable per-instance memory overrides (OverrideMemory).
    #[serde(default)]
    pub override_memory: Option<bool>,
    /// Minimum JVM heap MiB (MinMemAlloc).
    #[serde(default)]
    pub min_mem_alloc: Option<u64>,
    /// Maximum JVM heap MiB (MaxMemAlloc).
    #[serde(default)]
    pub max_mem_alloc: Option<u64>,
    /// Enable/disable per-instance JVM argument overrides (OverrideJavaArgs).
    #[serde(default)]
    pub override_java_args: Option<bool>,
    /// High-sensitivity JVM arguments string (JvmArgs).
    #[serde(default)]
    pub jvm_args: Option<String>,
    /// Enable/disable pre-launch/post-exit command overrides (OverrideCommands).
    #[serde(default)]
    pub override_commands: Option<bool>,
    /// High-sensitivity command run before Minecraft launches (PreLaunchCommand).
    #[serde(default)]
    pub pre_launch_command: Option<String>,
    /// High-sensitivity command run after Minecraft exits (PostExitCommand).
    #[serde(default)]
    pub post_exit_command: Option<String>,
    /// Enable/disable custom Java path overrides (OverrideJavaLocation).
    #[serde(default)]
    pub override_java_location: Option<bool>,
    /// Enable/disable Prism automatic Java selection (AutomaticJava).
    #[serde(default)]
    pub automatic_java: Option<bool>,
    /// Custom javaw.exe / java executable path (JavaPath).
    #[serde(default)]
    pub java_path: Option<String>,
    /// Instance notes text (notes).
    #[serde(default)]
    pub notes: Option<String>,
    /// If true, return planned key diffs and masking warnings without modifying disk.
    #[serde(default)]
    pub dry_run: bool,
    /// Required explicit confirmation when targeting the live %APPDATA%\PrismLauncher directory.
    #[serde(default)]
    pub confirm_live: bool,
}
