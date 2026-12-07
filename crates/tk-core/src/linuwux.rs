use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default)]
pub struct LinuwuxPatchReport {
    pub detected: bool,
    pub is_ac_mirage: bool,
    pub patched_inis: Vec<PathBuf>,
    pub marker_files: Vec<PathBuf>,
}

const MARKER_FILES: &[&str] = &[
    "denuvowo.ini",
    "reflex.ini",
    "denuvowo.dll",
    "reflex64.dll",
    "artifact",
];

pub fn is_assassins_creed_mirage(title: &str, steam_app_id: Option<u32>) -> bool {
    if steam_app_id == Some(3035570) {
        return true;
    }
    let lower = title.to_ascii_lowercase();
    lower.contains("mirage") && (lower.contains("assassin") || lower.contains("ac "))
}

/// Rewrites `AutoLoad` and `AutoLoadHV` INI keys (case-insensitive) to `false`,
/// returning `(updated_content, changed)`.
pub fn patch_ini_content(raw: &str) -> (String, bool) {
    let mut changed = false;
    let mut out_lines = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with(';')
            && !trimmed.starts_with('#')
            && !trimmed.starts_with('[')
            && let Some((lhs, rhs)) = trimmed.split_once('=')
        {
            let key = lhs.trim();
            if key.eq_ignore_ascii_case("AutoLoad") || key.eq_ignore_ascii_case("AutoLoadHV") {
                let val_part = rhs.split(';').next().unwrap_or("").trim();
                if !val_part.eq_ignore_ascii_case("false") {
                    out_lines.push(format!("{key}=false"));
                    changed = true;
                    continue;
                }
            }
        }
        out_lines.push(line.to_string());
    }
    let mut joined = out_lines.join("\n");
    if raw.ends_with('\n') && !joined.ends_with('\n') {
        joined.push('\n');
    }
    (joined, changed)
}

/// Scans `install_dir` for bypass artifacts (`DenuvOwO.ini`, `Reflex.ini`, `DenuvOwO.dll`,
/// `reflex64.dll`, `artifact`), backs up matching `.ini` files to `.bak`, and patches
/// `AutoLoad`/`AutoLoadHV` to `false`.
pub fn detect_and_patch_linuwux(
    install_dir: &Path,
    title: &str,
    steam_app_id: Option<u32>,
) -> LinuwuxPatchReport {
    let mut report = LinuwuxPatchReport {
        is_ac_mirage: is_assassins_creed_mirage(title, steam_app_id),
        ..Default::default()
    };
    if !install_dir.exists() {
        return report;
    }

    let mut stack = vec![(install_dir.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        if depth > 4 {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push((path, depth + 1));
                continue;
            }
            let name_lower = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if MARKER_FILES.contains(&name_lower.as_str()) {
                report.detected = true;
                report.marker_files.push(path.clone());
                if name_lower == "denuvowo.ini" || name_lower == "reflex.ini" {
                    let bak_path = PathBuf::from(format!("{}.bak", path.display()));
                    if !bak_path.exists() {
                        let _ = std::fs::copy(&path, &bak_path);
                    }
                    if let Ok(raw) = std::fs::read_to_string(&path) {
                        let (patched, changed) = patch_ini_content(&raw);
                        if changed && std::fs::write(&path, patched).is_ok() {
                            report.patched_inis.push(path);
                        }
                    }
                }
            }
        }
    }

    report
}
