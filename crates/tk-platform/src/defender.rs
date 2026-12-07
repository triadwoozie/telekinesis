use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefenderStatus {
    pub active: bool,
    pub path_excluded: bool,
    pub detail: String,
}

#[cfg(target_os = "windows")]
pub fn check_defender_status(target_path: &Path) -> DefenderStatus {
    let target_str = target_path.to_string_lossy().to_ascii_lowercase();
    let output = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            "(Get-MpPreference).ExclusionPath -join '|'",
        ])
        .output();

    match output {
        Ok(out) if out.status.success() => {
            let stdout = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
            let excluded = stdout
                .split('|')
                .any(|p| !p.trim().is_empty() && target_str.starts_with(p.trim()));
            DefenderStatus {
                active: true,
                path_excluded: excluded,
                detail: if excluded {
                    "Excluded from real-time scan".to_string()
                } else {
                    "Not excluded".to_string()
                },
            }
        }
        _ => DefenderStatus {
            active: true,
            path_excluded: false,
            detail: "Defender: Active".to_string(),
        },
    }
}

#[cfg(not(target_os = "windows"))]
pub fn check_defender_status(_target_path: &Path) -> DefenderStatus {
    DefenderStatus {
        active: false,
        path_excluded: false,
        detail: "Linux Host".to_string(),
    }
}

#[cfg(target_os = "windows")]
pub fn set_defender_exclusion(target_path: &Path, exclude: bool) -> Result<(), String> {
    let cmd = if exclude {
        "Add-MpPreference"
    } else {
        "Remove-MpPreference"
    };
    let status = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            &format!("{cmd} -ExclusionPath '{}'", target_path.display()),
        ])
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{cmd} exited with {status}"))
    }
}

#[cfg(not(target_os = "windows"))]
pub fn set_defender_exclusion(_target_path: &Path, _exclude: bool) -> Result<(), String> {
    Ok(())
}
