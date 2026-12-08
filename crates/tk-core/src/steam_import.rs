use crate::detect::detect_primary_executable;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledSteamGame {
    pub app_id: u32,
    pub title: String,
    pub install_dir: PathBuf,
    pub size_on_disk: u64,
    pub last_updated: i64,
    pub executable_path: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppManifest {
    pub app_id: u32,
    pub name: String,
    pub install_dir_name: String,
    pub size_on_disk: u64,
    pub last_updated: i64,
}

/// Parses a Steam AppID from either a raw numeric string (`"1091500"`) or a
/// Steam Store / SteamDB / `steam://` URL.
pub fn parse_steam_appid(input: &str) -> Option<u32> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return trimmed.parse::<u32>().ok().filter(|&id| id > 0);
    }

    let lower = trimmed.to_ascii_lowercase();
    for marker in ["/app/", "rungameid/", "appid="] {
        if let Some(idx) = lower.find(marker) {
            let rest = &trimmed[idx + marker.len()..];
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(id) = digits.parse::<u32>()
                && id > 0
            {
                return Some(id);
            }
        }
    }
    None
}

/// Scans a local game folder for `steam_appid.txt`, `steam_settings/steam_appid.txt`,
/// or common Steam emulator `.ini` files (`AppId=...`).
pub fn detect_local_steam_appid(dir: &Path) -> Option<u32> {
    let base = if dir.is_file() { dir.parent()? } else { dir };

    for rel in ["steam_appid.txt", "steam_settings/steam_appid.txt"] {
        let candidate = base.join(rel);
        if let Ok(text) = std::fs::read_to_string(&candidate)
            && let Some(id) = parse_steam_appid(text.lines().next().unwrap_or(""))
        {
            return Some(id);
        }
    }

    if let Ok(entries) = std::fs::read_dir(base) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let is_ini = path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("ini"));
            if !is_ini {
                continue;
            }
            let Ok(content) = std::fs::read_to_string(&path) else {
                continue;
            };
            for line in content.lines() {
                let line = line.split([';', '#']).next().unwrap_or("").trim();
                let Some((k, v)) = line.split_once('=') else {
                    continue;
                };
                let key = k.trim().to_ascii_lowercase();
                if matches!(key.as_str(), "appid" | "app_id" | "steamappid")
                    && let Some(id) = parse_steam_appid(v)
                {
                    return Some(id);
                }
            }
        }
    }

    None
}

#[derive(Debug, Clone)]
enum KvToken {
    Str(String),
    LBrace,
    RBrace,
}

fn tokenize_vdf(text: &str) -> Vec<KvToken> {
    let mut tokens = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'{' {
            tokens.push(KvToken::LBrace);
            i += 1;
            continue;
        }
        if b == b'}' {
            tokens.push(KvToken::RBrace);
            i += 1;
            continue;
        }
        if b == b'"' {
            i += 1;
            let mut out = String::new();
            while i < bytes.len() {
                let ch = bytes[i] as char;
                if ch == '\\' && i + 1 < bytes.len() {
                    let next = bytes[i + 1] as char;
                    match next {
                        '\\' => out.push('\\'),
                        '"' => out.push('"'),
                        'n' => out.push('\n'),
                        't' => out.push('\t'),
                        other => out.push(other),
                    }
                    i += 2;
                    continue;
                }
                if ch == '"' {
                    i += 1;
                    break;
                }
                // Decode UTF-8 char properly
                let rest = &text[i..];
                if let Some(c) = rest.chars().next() {
                    out.push(c);
                    i += c.len_utf8();
                } else {
                    break;
                }
            }
            tokens.push(KvToken::Str(out));
            continue;
        }
        // Unquoted token
        let start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'{'
            && bytes[i] != b'}'
            && bytes[i] != b'"'
        {
            i += 1;
        }
        if i > start {
            tokens.push(KvToken::Str(text[start..i].to_string()));
        }
    }
    tokens
}

/// Parses `libraryfolders.vdf` and returns all Steam library root paths.
pub fn parse_library_folders_vdf(text: &str) -> Vec<PathBuf> {
    let tokens = tokenize_vdf(text);
    let mut paths = Vec::new();
    let mut depth = 0usize;
    let mut i = 0usize;
    while i < tokens.len() {
        match &tokens[i] {
            KvToken::LBrace => depth += 1,
            KvToken::RBrace => depth = depth.saturating_sub(1),
            KvToken::Str(k) => {
                if depth >= 1
                    && k.eq_ignore_ascii_case("path")
                    && let Some(KvToken::Str(val)) = tokens.get(i + 1)
                    && !val.trim().is_empty()
                {
                    paths.push(PathBuf::from(val.trim()));
                    i += 1;
                } else if depth == 1
                    && k.bytes().all(|b| b.is_ascii_digit())
                    && let Some(KvToken::Str(val)) = tokens.get(i + 1)
                    && (val.contains('/') || val.contains('\\'))
                {
                    // Legacy VDF format: "1" "D:\\SteamLibrary"
                    paths.push(PathBuf::from(val.trim()));
                    i += 1;
                }
            }
        }
        i += 1;
    }
    paths
}

/// Parses a Steam `appmanifest_<appid>.acf` file.
pub fn parse_appmanifest_acf(text: &str) -> Option<AppManifest> {
    let tokens = tokenize_vdf(text);
    let mut app_id: Option<u32> = None;
    let mut name: Option<String> = None;
    let mut install_dir_name: Option<String> = None;
    let mut size_on_disk: u64 = 0;
    let mut last_updated: i64 = 0;

    let mut depth = 0usize;
    let mut i = 0usize;
    while i < tokens.len() {
        match &tokens[i] {
            KvToken::LBrace => depth += 1,
            KvToken::RBrace => depth = depth.saturating_sub(1),
            KvToken::Str(k) if depth == 1 => {
                if let Some(KvToken::Str(val)) = tokens.get(i + 1) {
                    match k.to_ascii_lowercase().as_str() {
                        "appid" => app_id = val.trim().parse::<u32>().ok(),
                        "name" => name = Some(val.trim().to_string()),
                        "installdir" => install_dir_name = Some(val.trim().to_string()),
                        "sizeondisk" => size_on_disk = val.trim().parse::<u64>().unwrap_or(0),
                        "lastupdated" => last_updated = val.trim().parse::<i64>().unwrap_or(0),
                        _ => {}
                    }
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }

    Some(AppManifest {
        app_id: app_id?,
        name: name.filter(|s| !s.is_empty())?,
        install_dir_name: install_dir_name.filter(|s| !s.is_empty())?,
        size_on_disk,
        last_updated,
    })
}

pub fn is_filtered_steam_app(app_id: u32, name: &str) -> bool {
    if app_id == 228_980 {
        return true;
    }
    let lower = name.to_ascii_lowercase();
    lower.starts_with("proton ")
        || lower.starts_with("proton-")
        || lower == "proton experimental"
        || lower == "proton hotfix"
        || lower.starts_with("steam linux runtime")
        || lower.starts_with("steamworks common redistributables")
        || lower == "steamvr"
}

pub fn default_steam_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    #[cfg(target_os = "linux")]
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        roots.push(home.join(".local/share/Steam"));
        roots.push(home.join(".steam/steam"));
        roots.push(home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"));
    }
    #[cfg(target_os = "windows")]
    {
        roots.push(PathBuf::from(r"C:\Program Files (x86)\Steam"));
        if let Some(pf) = std::env::var_os("PROGRAMFILES(X86)") {
            roots.push(PathBuf::from(pf).join("Steam"));
        }
    }
    roots
}

/// Discovers installed Steam games across all local Steam library folders.
pub fn discover_installed_steam_games() -> Vec<InstalledSteamGame> {
    discover_steam_games_in_roots(&default_steam_roots())
}

/// Discovers installed Steam games starting from the given Steam root directories.
pub fn discover_steam_games_in_roots(initial_roots: &[PathBuf]) -> Vec<InstalledSteamGame> {
    let mut library_roots: Vec<PathBuf> = Vec::new();
    let mut seen_roots: HashSet<PathBuf> = HashSet::new();

    for root in initial_roots {
        if !root.exists() {
            continue;
        }
        let canon = std::fs::canonicalize(root).unwrap_or_else(|_| root.clone());
        if seen_roots.insert(canon.clone()) {
            library_roots.push(canon.clone());
        }
        let vdf_path = root.join("steamapps").join("libraryfolders.vdf");
        if let Ok(vdf) = std::fs::read_to_string(&vdf_path) {
            for lib in parse_library_folders_vdf(&vdf) {
                if lib.exists() {
                    let lib_canon = std::fs::canonicalize(&lib).unwrap_or(lib);
                    if seen_roots.insert(lib_canon.clone()) {
                        library_roots.push(lib_canon);
                    }
                }
            }
        }
    }

    let mut seen_appids: HashSet<u32> = HashSet::new();
    let mut games = Vec::new();

    for lib_root in library_roots {
        let steamapps = lib_root.join("steamapps");
        let Ok(entries) = std::fs::read_dir(&steamapps) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(fname) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !fname.starts_with("appmanifest_") || !fname.ends_with(".acf") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Some(manifest) = parse_appmanifest_acf(&text) else {
                continue;
            };
            if is_filtered_steam_app(manifest.app_id, &manifest.name)
                || !seen_appids.insert(manifest.app_id)
            {
                continue;
            }
            let install_dir = steamapps.join("common").join(&manifest.install_dir_name);
            if !install_dir.exists() {
                continue;
            }
            let executable_path = detect_primary_executable(&install_dir).map(|d| d.path);
            games.push(InstalledSteamGame {
                app_id: manifest.app_id,
                title: manifest.name,
                install_dir,
                size_on_disk: manifest.size_on_disk,
                last_updated: manifest.last_updated,
                executable_path,
            });
        }
    }

    games.sort_by_key(|a| a.title.to_lowercase());
    games
}
