use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefenderStatus {
    pub active: bool,
    pub path_excluded: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct DefenderComputerStatus {
    pub antivirus_enabled: bool,
    pub real_time_protection_enabled: bool,
    pub is_tamper_protected: bool,
    pub signature_version: String,
    pub hide_exclusions_from_local_admins: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QuarantineAlert {
    pub threat_name: String,
    pub file_path: PathBuf,
    pub detected_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ElevatedDefenderResult {
    pub ok: bool,
    pub cancelled: bool,
    pub message: String,
}

/// Discovers the highest-versioned `MpCmdRun.exe` under `<program_data>\Microsoft\Windows Defender\Platform\<version>\MpCmdRun.exe`,
/// falling back to `<program_files>\Windows Defender\MpCmdRun.exe`.
pub fn find_latest_mpcmdrun_in(
    program_data: &Path,
    program_files: Option<&Path>,
) -> Option<PathBuf> {
    let platform_root = program_data
        .join("Microsoft")
        .join("Windows Defender")
        .join("Platform");
    if let Ok(entries) = std::fs::read_dir(&platform_root) {
        let mut versions: Vec<(Vec<u64>, PathBuf)> = entries
            .flatten()
            .filter_map(|e| {
                let dir = e.path();
                if !dir.is_dir() {
                    return None;
                }
                let exe = dir.join("MpCmdRun.exe");
                if !exe.exists() {
                    return None;
                }
                let ver_str = dir.file_name()?.to_str()?;
                let parts: Vec<u64> = ver_str
                    .split('.')
                    .filter_map(|p| p.parse::<u64>().ok())
                    .collect();
                if parts.is_empty() {
                    None
                } else {
                    Some((parts, exe))
                }
            })
            .collect();
        versions.sort_by(|a, b| b.0.cmp(&a.0));
        if let Some((_, best)) = versions.into_iter().next() {
            return Some(best);
        }
    }

    if let Some(pf) = program_files {
        let fallback = pf.join("Windows Defender").join("MpCmdRun.exe");
        if fallback.exists() {
            return Some(fallback);
        }
    }
    None
}

pub struct DefenderManager;

impl DefenderManager {
    pub fn query_computer_status() -> DefenderComputerStatus {
        #[cfg(target_os = "windows")]
        {
            crate::windows::defender::query_computer_status()
        }
        #[cfg(not(target_os = "windows"))]
        {
            DefenderComputerStatus {
                signature_version: "Linux Host".to_string(),
                ..Default::default()
            }
        }
    }

    pub fn query_quarantine_alerts(filter_prefixes: &[&Path]) -> Vec<QuarantineAlert> {
        #[cfg(target_os = "windows")]
        {
            crate::windows::defender::query_quarantine_alerts(filter_prefixes)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = filter_prefixes;
            Vec::new()
        }
    }

    pub fn add_exclusion_paths(paths: &[PathBuf]) -> ElevatedDefenderResult {
        #[cfg(target_os = "windows")]
        {
            let strs: Vec<String> = paths
                .iter()
                .map(|p| p.to_string_lossy().to_string())
                .collect();
            crate::windows::defender::invoke_elevated_defender("add-paths", &strs)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = paths;
            ElevatedDefenderResult {
                ok: true,
                cancelled: false,
                message: "Windows Defender exclusions apply on Windows hosts.".to_string(),
            }
        }
    }

    pub fn remove_exclusion_paths(paths: &[PathBuf]) -> ElevatedDefenderResult {
        #[cfg(target_os = "windows")]
        {
            let strs: Vec<String> = paths
                .iter()
                .map(|p| p.to_string_lossy().to_string())
                .collect();
            crate::windows::defender::invoke_elevated_defender("remove-paths", &strs)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = paths;
            ElevatedDefenderResult {
                ok: true,
                cancelled: false,
                message: "Windows Defender exclusions apply on Windows hosts.".to_string(),
            }
        }
    }

    pub fn restore_quarantine(threat_name: &str, original_path: &Path) -> ElevatedDefenderResult {
        #[cfg(target_os = "windows")]
        {
            let args = vec![
                threat_name.to_string(),
                original_path.to_string_lossy().to_string(),
            ];
            crate::windows::defender::invoke_elevated_defender("restore-quarantine", &args)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (threat_name, original_path);
            ElevatedDefenderResult {
                ok: false,
                cancelled: false,
                message: "Unsupported on Linux".to_string(),
            }
        }
    }

    pub fn run_elevated_cli(args: &[String]) -> i32 {
        let status_file = args
            .windows(2)
            .find(|w| w[0] == "--status-file")
            .map(|w| PathBuf::from(&w[1]));

        #[cfg(target_os = "windows")]
        let result = crate::windows::defender::execute_elevated_subcommand(args);
        #[cfg(not(target_os = "windows"))]
        let result = ElevatedDefenderResult {
            ok: false,
            cancelled: false,
            message: "Windows-only subcommand".to_string(),
        };

        if let Some(sf) = status_file
            && let Ok(json) = serde_json::to_string(&result)
        {
            let _ = std::fs::write(sf, json);
        }
        if result.ok { 0 } else { 1 }
    }
}

pub fn check_defender_status(target_path: &Path) -> DefenderStatus {
    #[cfg(target_os = "windows")]
    {
        crate::windows::defender::check_defender_status(target_path)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = target_path;
        DefenderStatus {
            active: false,
            path_excluded: false,
            detail: "Linux Host".to_string(),
        }
    }
}

pub fn set_defender_exclusion(target_path: &Path, exclude: bool) -> Result<(), String> {
    let res = if exclude {
        DefenderManager::add_exclusion_paths(&[target_path.to_path_buf()])
    } else {
        DefenderManager::remove_exclusion_paths(&[target_path.to_path_buf()])
    };
    if res.ok { Ok(()) } else { Err(res.message) }
}
