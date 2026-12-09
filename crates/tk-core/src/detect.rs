use crate::models::GamePlatform;
use crate::pe::{PeMetadata, inspect_pe_file};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct DetectedExecutable {
    pub path: PathBuf,
    pub platform: GamePlatform,
    pub pe_metadata: Option<PeMetadata>,
}

pub fn has_elf_magic(bytes: &[u8]) -> bool {
    bytes.len() >= 4 && bytes[0..4] == [0x7f, b'E', b'L', b'F']
}

pub fn has_mz_magic(bytes: &[u8]) -> bool {
    bytes.len() >= 2 && bytes[0..2] == *b"MZ"
}

pub fn is_ignored_binary_name(file_name_lower: &str) -> bool {
    file_name_lower.starts_with("unins")
        || file_name_lower.starts_with("uninstall")
        || file_name_lower == "setup.exe"
        || file_name_lower == "setup.sh"
        || file_name_lower == "quicksfv.exe"
        || file_name_lower == "x3.exe"
        || file_name_lower.starts_with("xdelta")
        || file_name_lower == "hdiffz.exe"
        || (file_name_lower.starts_with("patch") && file_name_lower.ends_with(".exe"))
        || file_name_lower == "srep.exe"
        || file_name_lower == "lolz.exe"
        || file_name_lower == "7z.exe"
        || file_name_lower == "7za.exe"
        || file_name_lower.starts_with("unitycrashhandler")
        || file_name_lower.starts_with("crashreportclient")
        || file_name_lower.contains("crashreporter")
        || file_name_lower.contains("crashpad")
        || file_name_lower.starts_with("ue4prereqsetup")
        || file_name_lower.starts_with("ueprereqsetup")
        || file_name_lower.contains("dxsetup")
        || file_name_lower.contains("dxwebsetup")
        || file_name_lower.contains("vc_redist")
        || file_name_lower.contains("vcredist")
        || file_name_lower.starts_with("language_changer")
        || file_name_lower.ends_with(".so")
        || file_name_lower.contains(".so.")
}

fn read_header(path: &Path) -> Option<[u8; 4]> {
    let mut f = File::open(path).ok()?;
    let mut buf = [0u8; 4];
    let n = f.read(&mut buf).ok()?;
    if n < 2 {
        return None;
    }
    Some(buf)
}

#[cfg(target_os = "linux")]
fn is_executable_unix(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    (meta.permissions().mode() & 0o111) != 0
}

#[cfg(not(target_os = "linux"))]
#[allow(dead_code)]
fn is_executable_unix(_meta: &std::fs::Metadata) -> bool {
    false
}

fn classify_candidate_file(path: &Path) -> Option<(u64, DetectedExecutable)> {
    let file_name_lower = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if is_ignored_binary_name(&file_name_lower) {
        return None;
    }

    let meta = std::fs::metadata(path).ok()?;
    let size = meta.len();

    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
    {
        if let Some(hdr) = read_header(path)
            && has_mz_magic(&hdr)
            && let Ok(pe_meta) = inspect_pe_file(path)
        {
            return Some((
                size,
                DetectedExecutable {
                    path: path.to_path_buf(),
                    platform: GamePlatform::WindowsProton,
                    pe_metadata: Some(pe_meta),
                },
            ));
        }
        return None;
    }

    #[cfg(target_os = "linux")]
    {
        let is_appimage = file_name_lower.ends_with(".appimage");
        let is_sh = file_name_lower.ends_with(".sh");
        let is_exec = is_executable_unix(&meta);
        let is_elf = read_header(path).is_some_and(|hdr| has_elf_magic(&hdr));

        if (is_elf && is_exec) || is_appimage || (is_sh && is_exec) {
            let score = if is_sh { size / 4 + 1 } else { size };
            return Some((
                score,
                DetectedExecutable {
                    path: path.to_path_buf(),
                    platform: GamePlatform::LinuxNative,
                    pe_metadata: None,
                },
            ));
        }
    }

    None
}

/// Scans `install_dir` (or a single executable file) for the most likely primary game executable:
/// - `MZ` PE `.exe` -> `GamePlatform::WindowsProton`
/// - On Linux: `+x` `\x7fELF` binaries, `.AppImage`, or `.sh` entrypoints -> `GamePlatform::LinuxNative`
pub fn detect_primary_executable(install_dir: &Path) -> Option<DetectedExecutable> {
    if install_dir.is_file() {
        return classify_candidate_file(install_dir).map(|(_, d)| d);
    }

    let mut stack = vec![install_dir.to_path_buf()];
    let mut candidates: Vec<(u64, DetectedExecutable)> = Vec::new();

    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if name != "_redist"
                    && name != "redist"
                    && name != "directx"
                    && name != "commonredist"
                    && name != "__pycache__"
                    && name != "lib"
                {
                    stack.push(path);
                }
                continue;
            }
            if let Some(cand) = classify_candidate_file(&path) {
                candidates.push(cand);
            }
        }
    }

    candidates.sort_by_key(|a| std::cmp::Reverse(a.0));
    candidates.into_iter().next().map(|(_, d)| d)
}

fn collect_all_candidates(install_dir: &Path) -> Vec<(u64, DetectedExecutable)> {
    if install_dir.is_file() {
        return classify_candidate_file(install_dir).into_iter().collect();
    }
    let mut stack = vec![install_dir.to_path_buf()];
    let mut candidates = Vec::new();
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if name != "_redist"
                    && name != "redist"
                    && name != "directx"
                    && name != "commonredist"
                    && name != "__pycache__"
                    && name != "lib"
                {
                    stack.push(path);
                }
                continue;
            }
            if let Some(cand) = classify_candidate_file(&path) {
                candidates.push(cand);
            }
        }
    }
    candidates
}

/// Deterministically ranks unpacked repack executables using:
/// 1. Match against newly created non-uninstaller `.lnk` shortcut targets
/// 2. Token overlap with the sanitized game title
/// 3. Unreal Engine shipping binary (`*-Win64-Shipping.exe`) or top-level root binary
/// 4. File size tie-breaker
pub fn select_repack_executable(
    install_dir: &Path,
    title: &str,
    shortcut_targets: &[PathBuf],
) -> Option<DetectedExecutable> {
    let candidates = collect_all_candidates(install_dir);
    if candidates.is_empty() {
        return None;
    }

    let clean_title = crate::steam::normalize_game_title(title).to_ascii_lowercase();
    let title_tokens: Vec<&str> = clean_title
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| t.len() >= 2)
        .collect();

    let norm_shortcuts: Vec<String> = shortcut_targets
        .iter()
        .map(|p| p.to_string_lossy().replace('\\', "/").to_ascii_lowercase())
        .collect();

    let scored = candidates.into_iter().map(|(size_bytes, det)| {
        let mut score: i64 = 0;
        let path_lower = det
            .path
            .to_string_lossy()
            .replace('\\', "/")
            .to_ascii_lowercase();
        let file_name_lower = det
            .path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let stem_lower = det
            .path
            .file_stem()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();

        // 1. Shortcut target match
        if norm_shortcuts.iter().any(|sc| {
            sc == &path_lower
                || (!file_name_lower.is_empty() && sc.ends_with(&format!("/{file_name_lower}")))
        }) {
            score += 100_000;
        }

        // 2. Title token overlap
        let overlap = title_tokens
            .iter()
            .filter(|tok| stem_lower.contains(**tok))
            .count() as i64;
        score += overlap * 10_000;

        // 3. Unity / Unreal Engine shipping binary or top-level install_dir binary
        if file_name_lower.ends_with("-win64-shipping.exe") {
            score += 5_000;
        } else if det.path.parent().is_some_and(|p| {
            p.join("UnityPlayer.dll").is_file()
                || p.join(format!(
                    "{}_Data",
                    det.path.file_stem().and_then(|s| s.to_str()).unwrap_or("")
                ))
                .is_dir()
        }) {
            score += 7_500;
        } else if det.path.parent() == Some(install_dir) {
            score += 2_500;
        }

        // 4. File size tie-breaker (in KiB, capped to keep hierarchy deterministic)
        let size_kib = (size_bytes / 1024).min(9_999) as i64;
        (
            (score, size_kib, det.path.to_string_lossy().to_string()),
            det,
        )
    });

    scored.max_by(|a, b| a.0.cmp(&b.0)).map(|(_, det)| det)
}

/// Captures all `.lnk` files currently present in `dirs` (recursively).
pub fn snapshot_lnk_files(dirs: &[PathBuf]) -> std::collections::HashSet<PathBuf> {
    let mut out = std::collections::HashSet::new();
    let mut stack: Vec<PathBuf> = dirs.to_vec();
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) {
                out.insert(p);
            }
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedLnkShortcut {
    pub target_path: PathBuf,
    pub working_dir: Option<PathBuf>,
    pub arguments: Option<String>,
}

pub fn translate_wine_or_win_path(raw: &Path, prefix_dir: Option<&Path>) -> PathBuf {
    let raw_str = raw.to_string_lossy();
    let normalized = raw_str.replace('\\', "/");
    if let Some(pfx) = prefix_dir {
        if let Some(rest) = normalized
            .strip_prefix("C:/")
            .or_else(|| normalized.strip_prefix("c:/"))
        {
            return pfx.join("drive_c").join(rest);
        }
        if let Some(rest) = normalized
            .strip_prefix("Z:/")
            .or_else(|| normalized.strip_prefix("z:/"))
        {
            return PathBuf::from(format!("/{rest}"));
        }
    } else if let Some(rest) = normalized
        .strip_prefix("Z:/")
        .or_else(|| normalized.strip_prefix("z:/"))
        && cfg!(not(target_os = "windows"))
    {
        return PathBuf::from(format!("/{rest}"));
    }
    raw.to_path_buf()
}

/// Resolves target `.exe` paths, working directories, and arguments from `.lnk` files
/// created after `before` snapshot.
pub fn collect_new_lnk_shortcuts(
    dirs: &[PathBuf],
    before: &std::collections::HashSet<PathBuf>,
    prefix_dir: Option<&Path>,
) -> Vec<ResolvedLnkShortcut> {
    let after = snapshot_lnk_files(dirs);
    let mut shortcuts = Vec::new();
    for lnk_path in after.difference(before) {
        let Ok(parsed) = crate::win_import::parse_lnk_file(lnk_path) else {
            continue;
        };
        let Some(raw_target) = parsed.target_path else {
            continue;
        };
        let raw_str = raw_target.to_string_lossy();
        let lower_raw = raw_str.to_ascii_lowercase();
        if lower_raw.starts_with("http://")
            || lower_raw.starts_with("https://")
            || lower_raw.ends_with(".url")
            || lower_raw.ends_with(".html")
            || lower_raw.ends_with(".htm")
        {
            continue;
        }
        let normalized = raw_str.replace('\\', "/");
        let fname = Path::new(&normalized)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if is_ignored_binary_name(&fname) {
            continue;
        }
        let target_path = translate_wine_or_win_path(&raw_target, prefix_dir);
        let working_dir = parsed
            .working_dir
            .map(|wd| translate_wine_or_win_path(&wd, prefix_dir));
        let arguments = parsed.arguments.and_then(|a| {
            let trimmed = a.trim().to_string();
            (!trimmed.is_empty()).then_some(trimmed)
        });
        shortcuts.push(ResolvedLnkShortcut {
            target_path,
            working_dir,
            arguments,
        });
    }
    shortcuts
}

/// Resolves target `.exe` paths from `.lnk` files created after `before` snapshot.
pub fn collect_new_lnk_targets(
    dirs: &[PathBuf],
    before: &std::collections::HashSet<PathBuf>,
    prefix_dir: Option<&Path>,
) -> Vec<PathBuf> {
    collect_new_lnk_shortcuts(dirs, before, prefix_dir)
        .into_iter()
        .map(|s| s.target_path)
        .collect()
}

/// Recursively computes the total byte size of all files under `dir`.
pub fn dir_total_bytes(dir: &Path) -> u64 {
    let mut total = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&cur) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else if let Ok(meta) = entry.metadata() {
                total = total.saturating_add(meta.len());
            }
        }
    }
    total
}

/// Validates that `setup.exe` unpacked a plausible amount of data relative to
/// `downloaded_bytes`, catching silent `ISDone.dll` / `unarc` aborts.
pub fn check_unpacked_size_ok(unpacked_bytes: u64, downloaded_bytes: u64) -> Result<(), String> {
    if downloaded_bytes > 100 * 1024 * 1024 && unpacked_bytes < 50 * 1024 * 1024 {
        return Err(format!(
            "only unpacked {} of {} — archive extraction aborted",
            crate::classifier::format_bytes(unpacked_bytes),
            crate::classifier::format_bytes(downloaded_bytes),
        ));
    }
    if downloaded_bytes > 0 {
        let min_expected = (downloaded_bytes as f64 * 0.70) as u64;
        if unpacked_bytes < min_expected {
            return Err(format!(
                "only unpacked {} of {} — archive extraction aborted",
                crate::classifier::format_bytes(unpacked_bytes),
                crate::classifier::format_bytes(downloaded_bytes),
            ));
        }
    }
    Ok(())
}
