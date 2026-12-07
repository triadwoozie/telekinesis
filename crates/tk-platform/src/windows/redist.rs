use crate::windows::process::spawn_win32_process;
use std::path::Path;

/// Scans `install_dir/_Redist` for Visual C++, DirectX, and `.msi` redistributables
/// and runs them silently via `CreateProcessW`.
pub fn scan_and_install_redist(install_dir: &Path) -> Vec<String> {
    let redist_dir = install_dir.join("_Redist");
    if !redist_dir.is_dir() {
        return Vec::new();
    }

    let mut installed = Vec::new();
    let mut stack = vec![redist_dir];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let lower = name.to_ascii_lowercase();
            let working_dir = path.parent().unwrap_or(install_dir);

            if lower.starts_with("vc_redist") || lower.starts_with("vcredist") {
                let args = vec![
                    "/install".to_string(),
                    "/quiet".to_string(),
                    "/norestart".to_string(),
                ];
                if spawn_win32_process(&path, &args, working_dir, &[], true, true).is_ok() {
                    installed.push(name.to_string());
                }
            } else if lower == "dxsetup.exe" {
                let args = vec!["/silent".to_string()];
                if spawn_win32_process(&path, &args, working_dir, &[], true, true).is_ok() {
                    installed.push(name.to_string());
                }
            } else if lower.ends_with(".msi") {
                let args = vec![
                    "/i".to_string(),
                    path.to_string_lossy().to_string(),
                    "/qn".to_string(),
                    "/norestart".to_string(),
                ];
                if spawn_win32_process(
                    Path::new("msiexec.exe"),
                    &args,
                    working_dir,
                    &[],
                    true,
                    true,
                )
                .is_ok()
                {
                    installed.push(name.to_string());
                }
            }
        }
    }
    installed
}
