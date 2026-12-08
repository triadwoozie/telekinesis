use crate::models::GameEntry;
use serde_json::Value;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedAchievement {
    pub achievement_key: String,
    pub display_name: String,
    pub description: Option<String>,
    pub unlocked_at: String,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnlockedAchievement {
    pub id: i64,
    pub game_id: String,
    pub achievement_key: String,
    pub display_name: String,
    pub description: Option<String>,
    pub unlocked_at: String,
    pub source: String,
}

fn format_unix_timestamp(ts: i64) -> String {
    let days = ts.div_euclid(86_400) + 719_468;
    let rem = ts.rem_euclid(86_400);
    let hour = rem / 3_600;
    let min = (rem % 3_600) / 60;
    let era = if days >= 0 { days } else { days - 146_096 } / 146_097;
    let doe = days - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    format!("{year:04}-{m:02}-{d:02} {hour:02}:{min:02}")
}

fn now_utc_string() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    format_unix_timestamp(secs)
}

fn format_unix_or_iso(raw: Option<&Value>) -> String {
    if let Some(v) = raw {
        if let Some(ts) = v.as_i64()
            && ts > 0
        {
            return format_unix_timestamp(ts);
        }
        if let Some(s) = v.as_str() {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                if let Ok(ts) = trimmed.parse::<i64>()
                    && ts > 0
                {
                    return format_unix_timestamp(ts);
                }
                return trimmed.to_string();
            }
        }
    }
    now_utc_string()
}

fn value_is_truthy(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0) != 0,
        Some(Value::String(s)) => {
            matches!(s.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes")
        }
        _ => false,
    }
}

/// Parses Goldberg / `gbe_fork` / generic `achievements.json` files.
pub fn parse_achievements_json(json_str: &str, source: &str) -> Vec<ParsedAchievement> {
    let Ok(val) = serde_json::from_str::<Value>(json_str) else {
        return Vec::new();
    };
    let mut out = Vec::new();

    match val {
        Value::Object(map) => {
            for (key, item) in map {
                if let Some(obj) = item.as_object() {
                    let earned = value_is_truthy(obj.get("earned"))
                        || value_is_truthy(obj.get("unlocked"))
                        || value_is_truthy(obj.get("achieved"))
                        || value_is_truthy(obj.get("Achieved"));
                    if !earned {
                        continue;
                    }
                    let display_name = obj
                        .get("displayName")
                        .or_else(|| obj.get("display_name"))
                        .or_else(|| obj.get("name"))
                        .or_else(|| obj.get("title"))
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .unwrap_or(&key)
                        .to_string();
                    let description = obj
                        .get("description")
                        .or_else(|| obj.get("desc"))
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(ToString::to_string);
                    let unlocked_at = format_unix_or_iso(
                        obj.get("earned_time")
                            .or_else(|| obj.get("unlock_time"))
                            .or_else(|| obj.get("unlocked_at")),
                    );
                    out.push(ParsedAchievement {
                        achievement_key: key,
                        display_name,
                        description,
                        unlocked_at,
                        source: source.to_string(),
                    });
                }
            }
        }
        Value::Array(arr) => {
            for item in arr {
                let Some(obj) = item.as_object() else {
                    continue;
                };
                let earned = value_is_truthy(obj.get("earned"))
                    || value_is_truthy(obj.get("unlocked"))
                    || value_is_truthy(obj.get("achieved"))
                    || value_is_truthy(obj.get("Achieved"));
                if !earned {
                    continue;
                }
                let Some(key) = obj
                    .get("id")
                    .or_else(|| obj.get("api_name"))
                    .or_else(|| obj.get("name"))
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                else {
                    continue;
                };
                let display_name = obj
                    .get("displayName")
                    .or_else(|| obj.get("display_name"))
                    .or_else(|| obj.get("title"))
                    .or_else(|| obj.get("name"))
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(key)
                    .to_string();
                let description = obj
                    .get("description")
                    .or_else(|| obj.get("desc"))
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string);
                let unlocked_at = format_unix_or_iso(
                    obj.get("earned_time")
                        .or_else(|| obj.get("unlock_time"))
                        .or_else(|| obj.get("unlocked_at")),
                );
                out.push(ParsedAchievement {
                    achievement_key: key.to_string(),
                    display_name,
                    description,
                    unlocked_at,
                    source: source.to_string(),
                });
            }
        }
        _ => {}
    }

    out
}

/// Parses CODEX / RUNE / EMPRESS / FLT / TENOKE / SmartSteamEmu `achievements.ini` / `user_stats.ini`.
pub fn parse_achievements_ini(ini_str: &str, source: &str) -> Vec<ParsedAchievement> {
    let mut out = Vec::new();
    let mut current_section: Option<String> = None;
    let mut achieved = false;
    let mut display_name: Option<String> = None;
    let mut description: Option<String> = None;
    let mut unlock_time: Option<String> = None;

    let flush = |section: Option<String>,
                 achieved: bool,
                 display_name: Option<String>,
                 description: Option<String>,
                 unlock_time: Option<String>,
                 out: &mut Vec<ParsedAchievement>| {
        if let Some(sec) = section
            && achieved
            && !sec.eq_ignore_ascii_case("SteamAchievements")
            && !sec.eq_ignore_ascii_case("General")
        {
            let ts_val = unlock_time.and_then(|raw| {
                raw.trim()
                    .parse::<i64>()
                    .ok()
                    .filter(|&t| t > 0)
                    .map(format_unix_timestamp)
                    .or_else(|| (!raw.trim().is_empty()).then(|| raw.trim().to_string()))
            });
            out.push(ParsedAchievement {
                display_name: display_name.unwrap_or_else(|| sec.clone()),
                achievement_key: sec,
                description,
                unlocked_at: ts_val.unwrap_or_else(now_utc_string),
                source: source.to_string(),
            });
        }
    };

    for raw_line in ini_str.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            flush(
                current_section.take(),
                achieved,
                display_name.take(),
                description.take(),
                unlock_time.take(),
                &mut out,
            );
            achieved = false;
            let sec = line[1..line.len() - 1].trim().to_string();
            if !sec.is_empty() {
                current_section = Some(sec);
            }
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim();
            match key.as_str() {
                "achieved" | "unlocked" | "earned" => {
                    achieved = matches!(val.to_ascii_lowercase().as_str(), "1" | "true" | "yes");
                }
                "name" | "displayname" | "title" if !val.is_empty() => {
                    display_name = Some(val.to_string());
                }
                "description" | "desc" if !val.is_empty() => {
                    description = Some(val.to_string());
                }
                "unlocktime" | "unlock_time" | "earned_time" if !val.is_empty() => {
                    unlock_time = Some(val.to_string());
                }
                _ => {}
            }
        }
    }

    flush(
        current_section,
        achieved,
        display_name,
        description,
        unlock_time,
        &mut out,
    );

    out
}

fn collect_appid_dirs(base: &Path, app_id: Option<u32>, out: &mut Vec<PathBuf>) {
    if !base.is_dir() {
        return;
    }
    if let Some(id) = app_id {
        let specific = base.join(id.to_string());
        if specific.is_dir() {
            out.push(specific);
        }
    } else if let Ok(entries) = std::fs::read_dir(base) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                out.push(p);
            }
        }
    }
}

/// Loads achievement metadata (`key -> (display_name, description)`) from
/// `steam_settings/achievements.json` (array or object schema) so emulator `.ini`
/// unlocks can display human-readable names and descriptions.
fn load_steam_settings_metadata(
    install_dir: &Path,
) -> std::collections::HashMap<String, (Option<String>, Option<String>)> {
    let mut map = std::collections::HashMap::new();
    let path = install_dir.join("steam_settings/achievements.json");
    let Ok(content) = std::fs::read_to_string(&path) else {
        return map;
    };
    let Ok(val) = serde_json::from_str::<Value>(&content) else {
        return map;
    };
    let extract = |obj: &serde_json::Map<String, Value>| -> (Option<String>, Option<String>) {
        let name = obj
            .get("displayName")
            .or_else(|| obj.get("display_name"))
            .or_else(|| obj.get("name"))
            .and_then(|v| {
                v.as_str().or_else(|| {
                    v.as_object()
                        .and_then(|m| m.get("english").or_else(|| m.values().next()))
                        .and_then(|s| s.as_str())
                })
            })
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let desc = obj
            .get("description")
            .or_else(|| obj.get("desc"))
            .and_then(|v| {
                v.as_str().or_else(|| {
                    v.as_object()
                        .and_then(|m| m.get("english").or_else(|| m.values().next()))
                        .and_then(|s| s.as_str())
                })
            })
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        (name, desc)
    };

    match val {
        Value::Array(arr) => {
            for item in arr {
                if let Some(obj) = item.as_object()
                    && let Some(key) = obj
                        .get("name")
                        .or_else(|| obj.get("id"))
                        .or_else(|| obj.get("key"))
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                {
                    map.insert(key.to_string(), extract(obj));
                }
            }
        }
        Value::Object(obj_map) => {
            for (key, item) in obj_map {
                if let Some(obj) = item.as_object() {
                    map.insert(key, extract(obj));
                }
            }
        }
        _ => {}
    }
    map
}

/// Scans Wine/Proton prefix, native Linux save dirs, and game-local Steam emu files
/// for unlocked achievements.
pub fn scan_game_achievements(game: &GameEntry) -> Vec<ParsedAchievement> {
    let mut candidate_files: Vec<(PathBuf, &'static str)> = Vec::new();
    let mut appid_dirs = Vec::new();

    let effective_app_id = game.steam_app_id.or_else(|| {
        (!game.install_dir.as_os_str().is_empty())
            .then(|| crate::steam_import::detect_local_steam_appid(&game.install_dir))
            .flatten()
    });

    // 1. Wine/Proton prefix paths (check both `prefix_path` and `prefix_path/pfx`)
    if !game.prefix_path.as_os_str().is_empty() {
        let mut drive_c_roots = Vec::new();
        for pfx_candidate in [game.prefix_path.clone(), game.prefix_path.join("pfx")] {
            let dc = pfx_candidate.join("drive_c");
            if dc.is_dir() && !drive_c_roots.contains(&dc) {
                drive_c_roots.push(dc);
            }
        }
        for drive_c in drive_c_roots {
            let roaming = drive_c.join("users/steamuser/AppData/Roaming");
            collect_appid_dirs(
                &roaming.join("GSE Saves"),
                effective_app_id,
                &mut appid_dirs,
            );
            collect_appid_dirs(
                &roaming.join("Goldberg SteamEmu Saves"),
                effective_app_id,
                &mut appid_dirs,
            );
            collect_appid_dirs(
                &roaming.join("SmartSteamEmu"),
                effective_app_id,
                &mut appid_dirs,
            );

            // CODEX / RUNE / EMPRESS / FLT / TENOKE / SmartSteamEmu under Public Documents/Steam/*/<appid>
            let public_steam = drive_c.join("users/Public/Documents/Steam");
            if let Ok(emu_dirs) = std::fs::read_dir(&public_steam) {
                for entry in emu_dirs.flatten() {
                    let p = entry.path();
                    if p.is_dir() {
                        collect_appid_dirs(&p, effective_app_id, &mut appid_dirs);
                    }
                }
            }
            collect_appid_dirs(
                &drive_c.join("users/Public/Documents/EMPRESS"),
                effective_app_id,
                &mut appid_dirs,
            );
        }
    }

    // 2. Native Linux Goldberg / gbe_fork save paths
    if let Some(data_dir) = dirs_data_home() {
        collect_appid_dirs(
            &data_dir.join("GSE Saves"),
            effective_app_id,
            &mut appid_dirs,
        );
        collect_appid_dirs(
            &data_dir.join("Goldberg SteamEmu Saves"),
            effective_app_id,
            &mut appid_dirs,
        );
    }

    for dir in appid_dirs {
        candidate_files.push((dir.join("achievements.json"), "goldberg"));
        candidate_files.push((dir.join("achievements.ini"), "steam_emu"));
        candidate_files.push((dir.join("user_stats.ini"), "steam_emu"));
    }

    // 3. Game-local steam_settings / Profile / achievements files
    let schema_meta = if !game.install_dir.as_os_str().is_empty() {
        let profile_dir = game.install_dir.join("Profile");
        if let Ok(entries) = std::fs::read_dir(&profile_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    candidate_files.push((p.join("achievements.ini"), "local_profile"));
                }
            }
        }
        candidate_files.push((
            game.install_dir.join("steam_settings/achievements.json"),
            "steam_settings",
        ));
        candidate_files.push((game.install_dir.join("achievements.json"), "local"));
        candidate_files.push((game.install_dir.join("achievements.ini"), "local"));
        load_steam_settings_metadata(&game.install_dir)
    } else {
        std::collections::HashMap::new()
    };

    let mut seen_keys = HashSet::new();
    let mut results = Vec::new();

    for (path, source) in candidate_files {
        let Ok(content) = std::fs::read_to_string(&path) else {
            continue;
        };
        let parsed = if path.extension().and_then(|e| e.to_str()) == Some("json") {
            parse_achievements_json(&content, source)
        } else {
            parse_achievements_ini(&content, source)
        };
        for mut ach in parsed {
            if let Some((meta_name, meta_desc)) = schema_meta.get(&ach.achievement_key) {
                if ach.display_name == ach.achievement_key
                    && let Some(n) = meta_name
                {
                    ach.display_name = n.clone();
                }
                if ach.description.is_none()
                    && let Some(d) = meta_desc
                {
                    ach.description = Some(d.clone());
                }
            }
            if seen_keys.insert(ach.achievement_key.clone()) {
                results.push(ach);
            }
        }
    }

    results
}

fn dirs_data_home() -> Option<PathBuf> {
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(xdg));
    }
    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(|h| PathBuf::from(h).join(".local/share"))
}
