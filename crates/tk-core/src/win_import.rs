use crate::error::CoreError;
use std::path::{Path, PathBuf};

/// Parsed metadata from a Windows `.lnk` (MS-SHLLINK) shortcut file.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ParsedLnkShortcut {
    pub target_path: Option<PathBuf>,
    pub working_dir: Option<PathBuf>,
    pub arguments: Option<String>,
    pub icon_location: Option<PathBuf>,
}

/// Pure-Rust MS-SHLLINK (`.lnk`) binary parser that extracts target path,
/// working directory, arguments, and icon location without COM dependencies.
pub fn parse_lnk_bytes(bytes: &[u8]) -> Result<ParsedLnkShortcut, CoreError> {
    if bytes.len() < 76 {
        return Err(CoreError::InvalidShortcut(
            "file smaller than 76-byte ShellLinkHeader".into(),
        ));
    }
    let header_size = u32::from_le_bytes(bytes[0..4].try_into().unwrap());
    if header_size != 0x0000_004C {
        return Err(CoreError::InvalidShortcut(
            "invalid ShellLinkHeader size".into(),
        ));
    }
    let flags = u32::from_le_bytes(bytes[20..24].try_into().unwrap());
    let has_link_target_id_list = (flags & 0x01) != 0;
    let has_link_info = (flags & 0x02) != 0;
    let has_name = (flags & 0x04) != 0;
    let has_relative_path = (flags & 0x08) != 0;
    let has_working_dir = (flags & 0x10) != 0;
    let has_arguments = (flags & 0x20) != 0;
    let has_icon_location = (flags & 0x40) != 0;
    let is_unicode = (flags & 0x80) != 0;

    let mut pos = 76usize;

    if has_link_target_id_list {
        if pos + 2 > bytes.len() {
            return Err(CoreError::InvalidShortcut("truncated IDList".into()));
        }
        let id_list_size = u16::from_le_bytes(bytes[pos..pos + 2].try_into().unwrap()) as usize;
        pos = pos.saturating_add(2 + id_list_size);
    }

    let mut out = ParsedLnkShortcut::default();

    if has_link_info {
        if pos + 4 > bytes.len() {
            return Err(CoreError::InvalidShortcut("truncated LinkInfo".into()));
        }
        let link_info_size = u32::from_le_bytes(bytes[pos..pos + 4].try_into().unwrap()) as usize;
        if link_info_size >= 28 && pos + link_info_size <= bytes.len() {
            let li = &bytes[pos..pos + link_info_size];
            let li_flags = u32::from_le_bytes(li[8..12].try_into().unwrap());
            let local_base_offset = u32::from_le_bytes(li[16..20].try_into().unwrap()) as usize;
            let suffix_offset = u32::from_le_bytes(li[24..28].try_into().unwrap()) as usize;
            if (li_flags & 0x01) != 0 && local_base_offset < li.len() {
                let base = read_cstr_ansi(&li[local_base_offset..]);
                let suffix = if suffix_offset < li.len() {
                    read_cstr_ansi(&li[suffix_offset..])
                } else {
                    String::new()
                };
                let full = format!("{base}{suffix}");
                if !full.is_empty() {
                    out.target_path = Some(PathBuf::from(full));
                }
            }
        }
        pos = pos.saturating_add(link_info_size);
    }

    if has_name {
        let (_, next) = read_string_data(bytes, pos, is_unicode)?;
        pos = next;
    }
    if has_relative_path {
        let (rel, next) = read_string_data(bytes, pos, is_unicode)?;
        if out.target_path.is_none() && !rel.is_empty() {
            out.target_path = Some(PathBuf::from(rel));
        }
        pos = next;
    }
    if has_working_dir {
        let (wd, next) = read_string_data(bytes, pos, is_unicode)?;
        if !wd.is_empty() {
            out.working_dir = Some(PathBuf::from(wd));
        }
        pos = next;
    }
    if has_arguments {
        let (args, next) = read_string_data(bytes, pos, is_unicode)?;
        if !args.is_empty() {
            out.arguments = Some(args);
        }
        pos = next;
    }
    if has_icon_location {
        let (icon, _next) = read_string_data(bytes, pos, is_unicode)?;
        if !icon.is_empty() {
            out.icon_location = Some(PathBuf::from(icon));
        }
    }

    Ok(out)
}

pub fn parse_lnk_file(path: &Path) -> Result<ParsedLnkShortcut, CoreError> {
    let bytes = std::fs::read(path)?;
    parse_lnk_bytes(&bytes)
}

pub fn is_uninstaller_or_helper_exe(path: &Path) -> bool {
    let raw = path.to_string_lossy();
    let name = raw
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    name.starts_with("unins")
        || name.contains("uninstall")
        || name == "setup.exe"
        || name == "dxsetup.exe"
        || name.starts_with("vc_redist")
        || name.starts_with("vcredist")
        || name.starts_with("unitycrashhandler")
}

#[derive(Debug, Clone)]
pub struct WindowsDiscoveredGame {
    pub title: String,
    pub exe_path: PathBuf,
    pub install_dir: PathBuf,
    pub launch_args: String,
    pub shortcut_path: Option<PathBuf>,
}

#[cfg(target_os = "windows")]
pub fn discover_windows_installed_games(
    existing_games: &[crate::models::GameEntry],
) -> Vec<WindowsDiscoveredGame> {
    use crate::pe::find_primary_game_exe;
    use std::collections::HashSet;

    let existing_exes: HashSet<PathBuf> = existing_games
        .iter()
        .map(|g| std::fs::canonicalize(&g.exe_path).unwrap_or_else(|_| g.exe_path.clone()))
        .collect();
    let existing_dirs: HashSet<PathBuf> = existing_games
        .iter()
        .map(|g| std::fs::canonicalize(&g.install_dir).unwrap_or_else(|_| g.install_dir.clone()))
        .collect();

    let mut out = Vec::new();
    let mut seen_exes = HashSet::new();
    let mut seen_dirs = HashSet::new();

    // 1. Start Menu FitGirl Repacks shortcuts
    let mut menu_roots = Vec::new();
    if let Some(appdata) = std::env::var_os("APPDATA") {
        menu_roots.push(
            PathBuf::from(appdata)
                .join("Microsoft\\Windows\\Start Menu\\Programs\\FitGirl Repacks"),
        );
    }
    if let Some(progdata) = std::env::var_os("PROGRAMDATA") {
        menu_roots.push(
            PathBuf::from(progdata)
                .join("Microsoft\\Windows\\Start Menu\\Programs\\FitGirl Repacks"),
        );
    }
    for root in menu_roots {
        if let Ok(entries) = std::fs::read_dir(&root) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
                    && let Ok(lnk) = parse_lnk_file(&p)
                    && let Some(target) = lnk.target_path
                    && target.exists()
                    && !is_uninstaller_or_helper_exe(&target)
                {
                    let canon_exe =
                        std::fs::canonicalize(&target).unwrap_or_else(|_| target.clone());
                    let install_dir = lnk
                        .working_dir
                        .unwrap_or_else(|| target.parent().unwrap_or(&target).to_path_buf());
                    let canon_dir =
                        std::fs::canonicalize(&install_dir).unwrap_or_else(|_| install_dir.clone());
                    if existing_exes.contains(&canon_exe)
                        || existing_dirs.contains(&canon_dir)
                        || !seen_exes.insert(canon_exe)
                    {
                        continue;
                    }
                    seen_dirs.insert(canon_dir);
                    let title = p
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Imported Game")
                        .to_string();
                    out.push(WindowsDiscoveredGame {
                        title,
                        exe_path: target,
                        install_dir,
                        launch_args: lnk.arguments.unwrap_or_default(),
                        shortcut_path: Some(p),
                    });
                }
            }
        }
    }

    // 2. C:\Games subdirectories
    let c_games = PathBuf::from("C:\\Games");
    if let Ok(entries) = std::fs::read_dir(&c_games) {
        for entry in entries.flatten() {
            let dir = entry.path();
            if !dir.is_dir() {
                continue;
            }
            let canon_dir = std::fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
            if existing_dirs.contains(&canon_dir) || seen_dirs.contains(&canon_dir) {
                continue;
            }
            if let Some((exe_path, pe_meta)) = find_primary_game_exe(&dir)
                && !is_uninstaller_or_helper_exe(&exe_path)
            {
                let canon_exe =
                    std::fs::canonicalize(&exe_path).unwrap_or_else(|_| exe_path.clone());
                if existing_exes.contains(&canon_exe) || !seen_exes.insert(canon_exe) {
                    continue;
                }
                seen_dirs.insert(canon_dir);
                let fallback = dir
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("Imported Game")
                    .to_string();
                let title = pe_meta.product_name.unwrap_or(fallback);
                out.push(WindowsDiscoveredGame {
                    title,
                    exe_path,
                    install_dir: dir,
                    launch_args: String::new(),
                    shortcut_path: None,
                });
            }
        }
    }

    out
}

fn read_cstr_ansi(slice: &[u8]) -> String {
    let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
    String::from_utf8_lossy(&slice[..end]).into_owned()
}

fn read_string_data(
    bytes: &[u8],
    pos: usize,
    is_unicode: bool,
) -> Result<(String, usize), CoreError> {
    if pos + 2 > bytes.len() {
        return Err(CoreError::InvalidShortcut(
            "truncated StringData length".into(),
        ));
    }
    let count = u16::from_le_bytes(bytes[pos..pos + 2].try_into().unwrap()) as usize;
    let start = pos + 2;
    let byte_len = if is_unicode { count * 2 } else { count };
    let end = start + byte_len;
    if end > bytes.len() {
        return Err(CoreError::InvalidShortcut(
            "truncated StringData payload".into(),
        ));
    }
    let text = if is_unicode {
        let units: Vec<u16> = bytes[start..end]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(&bytes[start..end]).into_owned()
    };
    Ok((text, end))
}
