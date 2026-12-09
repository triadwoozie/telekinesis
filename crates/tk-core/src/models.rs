use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RamCapMode {
    Auto,
    Limit2Gb,
    Limit4Gb,
    Uncapped,
}

impl RamCapMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto (2 GB)",
            Self::Limit2Gb => "2 GB",
            Self::Limit4Gb => "4 GB",
            Self::Uncapped => "Uncapped",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RamDecision {
    pub mode: RamCapMode,
    pub effective_mb: Option<u32>,
    pub total_ram_mb: u64,
    pub available_ram_mb: u64,
    pub reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DefenderPromptMode {
    #[default]
    AskBeforeRepackInstalls,
    NeverAskManualOnly,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    pub preferred_languages: Vec<String>,
    pub default_install_dir: PathBuf,
    pub default_staging_dir: PathBuf,
    #[serde(alias = "opt_in_seeding")]
    pub seed_after_install: bool,
    pub max_download_kbps: u64,
    pub max_upload_kbps: u64,
    pub seed_ratio_cap: f32,
    pub ram_cap_mode: RamCapMode,
    #[serde(default)]
    pub defender_prompt_mode: DefenderPromptMode,
    #[serde(default = "default_true")]
    pub prompt_windows_import: bool,
    #[serde(default = "default_tile_width")]
    pub library_tile_width: f32,
    #[serde(default = "default_true")]
    pub keep_screen_awake: bool,
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    #[serde(default = "default_ui_language")]
    pub ui_language: String,
}

fn default_true() -> bool {
    true
}

fn default_ui_language() -> String {
    "en".to_string()
}

fn default_tile_width() -> f32 {
    165.0
}

/// Formats a duration in seconds into a concise human-readable playtime string
/// (`0m`, `45m`, `6h`, `126h 28m`).
pub fn format_playtime(secs: u64) -> String {
    let total_mins = secs / 60;
    if total_mins == 0 {
        return "0m".to_string();
    }
    let hours = total_mins / 60;
    let mins = total_mins % 60;
    if hours == 0 {
        format!("{mins}m")
    } else if mins == 0 {
        format!("{hours}h")
    } else {
        format!("{hours}h {mins}m")
    }
}

impl Settings {
    pub fn with_defaults(default_install_dir: PathBuf, default_staging_dir: PathBuf) -> Self {
        Self {
            preferred_languages: vec!["english".to_string()],
            default_install_dir,
            default_staging_dir,
            seed_after_install: false,
            max_download_kbps: 0,
            max_upload_kbps: 0,
            seed_ratio_cap: 1.0,
            ram_cap_mode: RamCapMode::Auto,
            defender_prompt_mode: DefenderPromptMode::AskBeforeRepackInstalls,
            prompt_windows_import: true,
            library_tile_width: 165.0,
            keep_screen_awake: true,
            auto_check_updates: true,
            ui_language: "en".to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InstallStage {
    Pending,
    Downloading,
    VerifyingBins,
    PreparingPrefix,
    UnpackingRepack,
    InstallingDependencies,
    FinalizingLibrary,
    Completed,
    Paused,
    Cancelled,
    Failed,
}

impl InstallStage {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "Pending",
            Self::Downloading => "Downloading",
            Self::VerifyingBins => "Verifying Bins",
            Self::PreparingPrefix => "Preparing Prefix",
            Self::UnpackingRepack => "Unpacking Repack",
            Self::InstallingDependencies => "Installing Dependencies",
            Self::FinalizingLibrary => "Finalizing Library",
            Self::Completed => "Completed",
            Self::Paused => "Paused",
            Self::Cancelled => "Cancelled",
            Self::Failed => "Failed",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "Pending" => Self::Pending,
            "Downloading" => Self::Downloading,
            "Verifying Bins" => Self::VerifyingBins,
            "Preparing Prefix" => Self::PreparingPrefix,
            "Unpacking Repack" => Self::UnpackingRepack,
            "Installing Dependencies" => Self::InstallingDependencies,
            "Finalizing Library" => Self::FinalizingLibrary,
            "Completed" => Self::Completed,
            "Paused" => Self::Paused,
            "Cancelled" => Self::Cancelled,
            _ => Self::Failed,
        }
    }

    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Cancelled | Self::Failed)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum InstallOrigin {
    #[default]
    Managed,
    Imported,
    Steam,
}

impl InstallOrigin {
    pub fn to_db(self) -> &'static str {
        match self {
            Self::Managed => "managed",
            Self::Imported => "imported",
            Self::Steam => "steam",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "imported" => Self::Imported,
            "steam" => Self::Steam,
            _ => Self::Managed,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallJob {
    pub job_id: String,
    pub title: String,
    pub source_uri: String,
    pub staging_dir: PathBuf,
    pub install_dir: PathBuf,
    pub auto_cleanup: bool,
    pub ram_cap_mb: Option<u32>,
    pub stage: InstallStage,
    pub progress: f32,
    pub status_text: String,
    pub selected_files: Vec<usize>,
    pub seed_override: Option<bool>,
    pub error_message: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    #[serde(default)]
    pub created_prefix_path: Option<PathBuf>,
    #[serde(default)]
    pub created_install_dir: bool,
    #[serde(default)]
    pub downloaded_bytes: u64,
    #[serde(default)]
    pub total_bytes: u64,
    #[serde(default)]
    pub download_mbps: f32,
    #[serde(default)]
    pub upload_mbps: f32,
    #[serde(default)]
    pub eta_seconds: Option<u64>,
    #[serde(default)]
    pub verified_archives: usize,
    #[serde(default)]
    pub total_archives: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fsr4Mode {
    Off,
    Rdna4,
    Rdna3,
}

impl Fsr4Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Rdna4 => "RDNA 4 (PROTON_FSR4_UPGRADE)",
            Self::Rdna3 => "RDNA 3 (PROTON_FSR4_RDNA3_UPGRADE)",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "Rdna4" => Self::Rdna4,
            "Rdna3" => Self::Rdna3,
            _ => Self::Off,
        }
    }

    pub fn to_db(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Rdna4 => "Rdna4",
            Self::Rdna3 => "Rdna3",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum GamePlatform {
    #[default]
    WindowsProton,
    LinuxNative,
}

impl GamePlatform {
    pub fn to_db(self) -> &'static str {
        match self {
            Self::WindowsProton => "windows_proton",
            Self::LinuxNative => "linux_native",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "linux_native" => Self::LinuxNative,
            _ => Self::WindowsProton,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::WindowsProton => "Windows · Proton-CachyOS",
            Self::LinuxNative => "Native Linux",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct LinuwuxConfig {
    pub enabled: bool,
    pub proton_avx: bool,
    pub syscall_hack: bool,
    pub win32u_free_guard: bool,
    pub manage_dkms_module: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DefenderExclusionRecord {
    pub id: i64,
    pub target_path: PathBuf,
    pub scope: String,
    pub owner_id: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameEntry {
    pub game_id: String,
    pub title: String,
    pub exe_path: PathBuf,
    pub install_dir: PathBuf,
    pub prefix_path: PathBuf,
    pub steam_app_id: Option<u32>,
    pub cover_path: Option<PathBuf>,
    pub hero_path: Option<PathBuf>,
    #[serde(default)]
    pub banner_path: Option<PathBuf>,
    pub runner_id: String,
    pub fsr4_mode: Fsr4Mode,
    pub fsr4_indicator: bool,
    pub mlfg_upgrade: bool,
    pub gamescope_enabled: bool,
    pub gamescope_args: String,
    pub mangohud_enabled: bool,
    pub mangohud_config: String,
    pub playtime_seconds: u64,
    pub last_played_at: Option<i64>,
    pub file_version: Option<String>,
    pub is_running: bool,
    #[serde(default)]
    pub platform: GamePlatform,
    #[serde(default)]
    pub launch_args: String,
    #[serde(default)]
    pub env_vars: Vec<(String, String)>,
    #[serde(default)]
    pub gamemode_enabled: bool,
    #[serde(default)]
    pub ld_preload: Option<String>,
    #[serde(default)]
    pub ld_library_path: Option<String>,
    #[serde(default)]
    pub lutris_slug: Option<String>,
    #[serde(default)]
    pub linuwux_config: LinuwuxConfig,
    #[serde(default)]
    pub install_origin: InstallOrigin,
    #[serde(default)]
    pub created_prefix_path: Option<PathBuf>,
    #[serde(default)]
    pub created_shortcut_path: Option<PathBuf>,
    #[serde(default)]
    pub staging_path: Option<PathBuf>,
    #[serde(default)]
    pub working_dir: Option<PathBuf>,
    #[serde(default)]
    pub is_uninstalled: bool,
    #[serde(default)]
    pub source_uri: Option<String>,
    #[serde(default)]
    pub cached_torrent_path: Option<PathBuf>,
    #[serde(default)]
    pub selected_packs: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DependencyKind {
    VcRedist,
    DirectX,
    DotNet,
    MediaFoundation,
    CustomMsi,
    CustomExe,
    DllOverride,
}

impl DependencyKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::VcRedist => "VC++ Redist",
            Self::DirectX => "DirectX",
            Self::DotNet => ".NET Runtime",
            Self::MediaFoundation => "Media Foundation",
            Self::CustomMsi => "MSI Package",
            Self::CustomExe => "EXE Installer",
            Self::DllOverride => "DLL Override",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "VcRedist" => Self::VcRedist,
            "DirectX" => Self::DirectX,
            "DotNet" => Self::DotNet,
            "MediaFoundation" => Self::MediaFoundation,
            "CustomMsi" => Self::CustomMsi,
            "CustomExe" => Self::CustomExe,
            _ => Self::DllOverride,
        }
    }

    pub fn to_db(self) -> &'static str {
        match self {
            Self::VcRedist => "VcRedist",
            Self::DirectX => "DirectX",
            Self::DotNet => "DotNet",
            Self::MediaFoundation => "MediaFoundation",
            Self::CustomMsi => "CustomMsi",
            Self::CustomExe => "CustomExe",
            Self::DllOverride => "DllOverride",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrefixDependency {
    pub id: i64,
    pub game_id: String,
    pub name: String,
    pub kind: DependencyKind,
    pub msi_product_guid: Option<String>,
    pub installed_files: Vec<String>,
    pub dll_overrides: Vec<(String, String)>,
    pub installed_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameSnapshot {
    pub id: i64,
    pub game_id: String,
    pub version: String,
    pub snapshot_dir: PathBuf,
    pub created_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RunnerKind {
    GeProton,
    ProtonCachyOs,
}

impl RunnerKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::GeProton => "GE-Proton",
            Self::ProtonCachyOs => "Proton-CachyOS",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "GeProton" => Self::GeProton,
            _ => Self::ProtonCachyOs,
        }
    }

    pub fn to_db(self) -> &'static str {
        match self {
            Self::GeProton => "GeProton",
            Self::ProtonCachyOs => "ProtonCachyOs",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunnerEntry {
    pub runner_id: String,
    pub kind: RunnerKind,
    pub version: String,
    pub install_dir: PathBuf,
    pub sha512: String,
    pub is_active: bool,
    pub is_previous: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriveSpaceInfo {
    pub mount_point: PathBuf,
    pub total_bytes: u64,
    pub available_bytes: u64,
}
