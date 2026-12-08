use crate::error::CoreError;
use crate::models::{Fsr4Mode, GameEntry, GamePlatform};
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PrefixImportMode {
    #[default]
    InPlace,
    CloneReflink,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LutrisDiscoveredGame {
    pub slug: String,
    pub name: String,
    pub platform: GamePlatform,
    pub exe_path: PathBuf,
    pub working_dir: PathBuf,
    pub prefix_path: Option<PathBuf>,
    pub launch_args: String,
    pub env_vars: Vec<(String, String)>,
    pub dll_overrides: Vec<(String, String)>,
    pub mangohud_enabled: bool,
    pub gamescope_enabled: bool,
    pub gamescope_args: String,
    pub gamemode_enabled: bool,
    pub ld_preload: Option<String>,
    pub ld_library_path: Option<String>,
    pub playtime_seconds: u64,
    pub last_played_at: Option<i64>,
    pub cover_path: Option<PathBuf>,
    pub hero_path: Option<PathBuf>,
    pub already_imported: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LutrisDiscoveryReport {
    pub games: Vec<LutrisDiscoveredGame>,
    pub checked_paths: Vec<PathBuf>,
    pub errors: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
struct LutrisYamlConfig {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    slug: Option<String>,
    #[serde(default)]
    runner: Option<String>,
    #[serde(default)]
    game: LutrisGameSection,
    #[serde(default)]
    wine: LutrisWineSection,
    #[serde(default)]
    linux: LutrisLinuxSection,
    #[serde(default)]
    system: LutrisSystemSection,
}

#[derive(Debug, Default, Deserialize)]
struct LutrisGameSection {
    exe: Option<String>,
    args: Option<String>,
    working_dir: Option<String>,
    prefix: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct LutrisWineSection {
    #[serde(default)]
    overrides: BTreeMap<String, serde_yaml_ng::Value>,
}

#[derive(Debug, Default, Deserialize)]
struct LutrisLinuxSection {
    ld_preload: Option<String>,
    ld_library_path: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct LutrisSystemSection {
    #[serde(default)]
    env: BTreeMap<String, serde_yaml_ng::Value>,
    mangohud: Option<bool>,
    gamescope: Option<bool>,
    gamescope_output_res: Option<String>,
    gamescope_game_res: Option<String>,
    gamescope_fps_limit: Option<serde_yaml_ng::Value>,
    gamescope_fsr: Option<bool>,
    gamescope_hdr: Option<bool>,
    gamemode: Option<bool>,
}

#[derive(Debug, Clone)]
pub struct LutrisLocations {
    pub data_dir: PathBuf,
    pub config_dir: PathBuf,
}

fn all_candidate_lutris_locations() -> Vec<LutrisLocations> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let xdg_data = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(|v| PathBuf::from(v).join("lutris"));
    let xdg_config = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(|v| PathBuf::from(v).join("lutris"));

    let default_data = home.as_ref().map(|h| h.join(".local/share/lutris"));
    let default_config = home.as_ref().map(|h| h.join(".config/lutris"));

    let mut raw_candidates = Vec::new();
    if let (Some(d), Some(c)) = (
        xdg_data.clone().or_else(|| default_data.clone()),
        xdg_config.clone().or_else(|| default_config.clone()),
    ) {
        raw_candidates.push(LutrisLocations {
            data_dir: d,
            config_dir: c,
        });
    }
    if let (Some(d), Some(c)) = (default_data, default_config) {
        raw_candidates.push(LutrisLocations {
            data_dir: d,
            config_dir: c,
        });
    }
    if let Some(h) = home {
        raw_candidates.push(LutrisLocations {
            data_dir: h.join(".var/app/net.lutris.Lutris/data/lutris"),
            config_dir: h.join(".var/app/net.lutris.Lutris/config/lutris"),
        });
    }

    let mut seen = HashSet::new();
    raw_candidates
        .into_iter()
        .filter(|loc| seen.insert((loc.data_dir.clone(), loc.config_dir.clone())))
        .collect()
}

/// Discovers standard native and Flatpak Lutris directories on Linux.
pub fn discover_lutris_locations() -> Vec<LutrisLocations> {
    all_candidate_lutris_locations()
        .into_iter()
        .filter(|loc| {
            loc.data_dir.join("pga.db").exists()
                || loc.data_dir.join("games").exists()
                || loc.config_dir.join("games").exists()
        })
        .collect()
}

/// Discovers Lutris games across all standard Lutris installations.
pub fn discover_all_lutris_games(
    existing_games: &[GameEntry],
) -> Result<Vec<LutrisDiscoveredGame>, CoreError> {
    let report = discover_all_lutris_with_report(existing_games);
    Ok(report.games)
}

/// Discovers Lutris games across all standard and Flatpak Lutris installations,
/// returning checked paths and any parse/open errors for diagnostic display.
pub fn discover_all_lutris_with_report(existing_games: &[GameEntry]) -> LutrisDiscoveryReport {
    let candidates = all_candidate_lutris_locations();
    let mut report = LutrisDiscoveryReport::default();
    let mut seen_slugs = HashSet::new();

    for loc in &candidates {
        report.checked_paths.push(loc.data_dir.join("pga.db"));
        report.checked_paths.push(loc.data_dir.join("games"));
        report.checked_paths.push(loc.config_dir.join("games"));
        if !loc.data_dir.join("pga.db").exists()
            && !loc.data_dir.join("games").exists()
            && !loc.config_dir.join("games").exists()
        {
            continue;
        }
        match discover_lutris_in(&loc.data_dir, &loc.config_dir, existing_games) {
            Ok(found) => {
                for game in found {
                    if seen_slugs.insert(game.slug.clone()) {
                        report.games.push(game);
                    }
                }
            }
            Err(e) => {
                report.errors.push(format!(
                    "{} / {}: {e}",
                    loc.data_dir.display(),
                    loc.config_dir.display()
                ));
            }
        }
    }

    report
}

/// Parses `pga.db`, `games/*.yml`, and `system.yml` from explicit Lutris data/config directories.
/// Runner fields (`wine.version`, `custom_wine_path`, etc.) are intentionally ignored.
pub fn discover_lutris_in(
    data_dir: &Path,
    config_dir: &Path,
    existing_games: &[GameEntry],
) -> Result<Vec<LutrisDiscoveredGame>, CoreError> {
    let db_path = data_dir.join("pga.db");
    let yaml_dirs = games_yaml_dirs(data_dir, config_dir);
    if !db_path.exists() && yaml_dirs.iter().all(|d| !d.exists()) {
        return Ok(Vec::new());
    }

    let global_sys = load_first_system_yaml(config_dir, data_dir);
    let existing_slugs: HashSet<&str> = existing_games
        .iter()
        .filter_map(|g| g.lutris_slug.as_deref())
        .collect();
    let existing_exes: HashSet<PathBuf> = existing_games
        .iter()
        .map(|g| canonical_or_raw(&g.exe_path))
        .collect();

    let mut discovered = Vec::new();
    let mut seen_slugs: HashSet<String> = HashSet::new();
    let mut seen_configpaths: HashSet<String> = HashSet::new();

    if db_path.exists() {
        let conn = Connection::open_with_flags(
            &db_path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
        )?;

        let has_hidden = table_has_column(&conn, "games", "hidden");
        let query = if has_hidden {
            "SELECT id, name, slug, runner, executable, directory, configpath, installed, playtime, lastplayed, hidden FROM games"
        } else {
            "SELECT id, name, slug, runner, executable, directory, configpath, installed, playtime, lastplayed, 0 AS hidden FROM games"
        };
        let mut stmt = conn.prepare(query)?;

        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, Option<i64>>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, Option<String>>(5)?,
                row.get::<_, Option<String>>(6)?,
                row.get::<_, Option<i64>>(7)?,
                row.get::<_, Option<f64>>(8)?,
                row.get::<_, Option<i64>>(9)?,
                row.get::<_, Option<i64>>(10)?,
            ))
        })?;

        for row in rows {
            let (
                _id,
                opt_name,
                opt_slug,
                opt_runner,
                db_exe,
                db_dir,
                configpath,
                installed,
                playtime_hrs,
                lastplayed,
                hidden,
            ) = row?;

            if hidden.unwrap_or(0) != 0 {
                if let Some(cp) = configpath.as_ref() {
                    seen_configpaths.insert(cp.clone());
                }
                if let Some(s) = opt_slug.as_ref() {
                    seen_slugs.insert(s.clone());
                }
                continue;
            }

            let game_cfg = configpath
                .as_deref()
                .and_then(|cp| find_game_yaml(&yaml_dirs, cp));

            let exe_str = game_cfg
                .as_ref()
                .and_then(|c| c.game.exe.clone())
                .or(db_exe)
                .unwrap_or_default();

            let is_installed = installed == Some(1);
            let has_valid_yaml = game_cfg.is_some();
            let has_exe_on_disk = !exe_str.is_empty() && Path::new(&exe_str).exists();
            if !is_installed && !has_valid_yaml && !has_exe_on_disk {
                continue;
            }
            if exe_str.is_empty() {
                continue;
            }

            let slug = opt_slug
                .filter(|s| !s.trim().is_empty())
                .or_else(|| configpath.as_deref().map(strip_lutris_config_suffix))
                .unwrap_or_default();
            if slug.is_empty() {
                continue;
            }
            let name = opt_name
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| title_case_slug(&slug));

            if let Some(cp) = configpath.as_ref() {
                seen_configpaths.insert(cp.clone());
            }
            if !seen_slugs.insert(slug.clone()) {
                continue;
            }

            let exe_path = PathBuf::from(&exe_str);
            let platform =
                classify_lutris_platform(opt_runner.as_deref(), game_cfg.as_ref(), &exe_path);
            let cfg = game_cfg.unwrap_or_default();

            discovered.push(build_discovered_game(
                slug,
                name,
                platform,
                exe_path,
                db_dir,
                cfg,
                &global_sys,
                data_dir,
                playtime_hrs,
                lastplayed,
                &existing_slugs,
                &existing_exes,
            ));
        }
    }

    // Also scan games/*.yml directly across data_dir/games and config_dir/games
    for games_yaml_dir in &yaml_dirs {
        if let Ok(entries) = std::fs::read_dir(games_yaml_dir) {
            let mut yaml_files: Vec<PathBuf> = entries
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("yml"))
                .collect();
            yaml_files.sort();

            for path in yaml_files {
                let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                if seen_configpaths.contains(stem) {
                    continue;
                }
                let Some(cfg) = load_game_yaml(&path) else {
                    continue;
                };
                let Some(exe_str) = cfg.game.exe.clone().filter(|s| !s.trim().is_empty()) else {
                    continue;
                };
                let slug = cfg
                    .slug
                    .clone()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| strip_lutris_config_suffix(stem));
                if !seen_slugs.insert(slug.clone()) {
                    continue;
                }
                seen_configpaths.insert(stem.to_string());

                let name = cfg
                    .name
                    .clone()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| title_case_slug(&slug));
                let exe_path = PathBuf::from(&exe_str);
                let platform =
                    classify_lutris_platform(cfg.runner.as_deref(), Some(&cfg), &exe_path);

                discovered.push(build_discovered_game(
                    slug,
                    name,
                    platform,
                    exe_path,
                    None,
                    cfg,
                    &global_sys,
                    data_dir,
                    None,
                    None,
                    &existing_slugs,
                    &existing_exes,
                ));
            }
        }
    }

    Ok(discovered)
}

#[allow(clippy::too_many_arguments)]
fn build_discovered_game(
    slug: String,
    name: String,
    platform: GamePlatform,
    exe_path: PathBuf,
    db_dir: Option<String>,
    game_cfg: LutrisYamlConfig,
    global_sys: &LutrisSystemSection,
    data_dir: &Path,
    playtime_hrs: Option<f64>,
    lastplayed: Option<i64>,
    existing_slugs: &HashSet<&str>,
    existing_exes: &HashSet<PathBuf>,
) -> LutrisDiscoveredGame {
    let working_dir = game_cfg
        .game
        .working_dir
        .clone()
        .or(db_dir)
        .map(PathBuf::from)
        .or_else(|| exe_path.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));

    let prefix_path = if platform == GamePlatform::WindowsProton {
        game_cfg.game.prefix.clone().map(PathBuf::from)
    } else {
        None
    };

    let mut env_map = BTreeMap::new();
    for (k, v) in &global_sys.env {
        env_map.insert(k.clone(), yaml_value_to_string(v));
    }
    for (k, v) in &game_cfg.system.env {
        env_map.insert(k.clone(), yaml_value_to_string(v));
    }
    let env_vars: Vec<(String, String)> = env_map.into_iter().collect();

    let dll_overrides: Vec<(String, String)> = game_cfg
        .wine
        .overrides
        .iter()
        .map(|(k, v)| (k.clone(), yaml_value_to_string(v)))
        .collect();

    let mangohud_enabled = game_cfg
        .system
        .mangohud
        .or(global_sys.mangohud)
        .unwrap_or(false);
    let gamescope_enabled = game_cfg
        .system
        .gamescope
        .or(global_sys.gamescope)
        .unwrap_or(false);
    let gamemode_enabled = game_cfg
        .system
        .gamemode
        .or(global_sys.gamemode)
        .unwrap_or(false);

    let gamescope_args = build_lutris_gamescope_args(&game_cfg.system, global_sys);

    let cover_path = find_lutris_art(&data_dir.join("coverart"), &slug);
    let hero_path = find_lutris_art(&data_dir.join("banners"), &slug)
        .filter(|p| image::image_dimensions(p).is_ok_and(|(w, _)| w >= 400));

    let already_imported = existing_slugs.contains(slug.as_str())
        || existing_exes.contains(&canonical_or_raw(&exe_path));

    let playtime_seconds = playtime_hrs
        .map(|h| (h.max(0.0) * 3600.0).round() as u64)
        .unwrap_or(0);

    LutrisDiscoveredGame {
        slug,
        name,
        platform,
        exe_path,
        working_dir,
        prefix_path,
        launch_args: game_cfg.game.args.unwrap_or_default(),
        env_vars,
        dll_overrides,
        mangohud_enabled,
        gamescope_enabled,
        gamescope_args,
        gamemode_enabled,
        ld_preload: game_cfg.linux.ld_preload,
        ld_library_path: game_cfg.linux.ld_library_path,
        playtime_seconds,
        last_played_at: lastplayed,
        cover_path,
        hero_path,
        already_imported,
    }
}

fn games_yaml_dirs(data_dir: &Path, config_dir: &Path) -> Vec<PathBuf> {
    let mut dirs = vec![data_dir.join("games")];
    let cfg_games = config_dir.join("games");
    if cfg_games != dirs[0] {
        dirs.push(cfg_games);
    }
    dirs
}

fn find_game_yaml(yaml_dirs: &[PathBuf], configpath: &str) -> Option<LutrisYamlConfig> {
    for dir in yaml_dirs {
        let candidate = dir.join(format!("{configpath}.yml"));
        if let Some(cfg) = load_game_yaml(&candidate) {
            return Some(cfg);
        }
    }
    None
}

fn load_first_system_yaml(config_dir: &Path, data_dir: &Path) -> LutrisSystemSection {
    let cfg_sys = config_dir.join("system.yml");
    if cfg_sys.exists() {
        return load_system_yaml(&cfg_sys);
    }
    load_system_yaml(&data_dir.join("system.yml"))
}

fn find_lutris_art(dir: &Path, slug: &str) -> Option<PathBuf> {
    for ext in ["jpg", "png", "jpeg", "webp"] {
        let candidate = dir.join(format!("{slug}.{ext}"));
        if candidate.exists() {
            return Some(candidate);
        }
    }
    None
}

fn table_has_column(conn: &Connection, table: &str, column: &str) -> bool {
    let Ok(mut stmt) = conn.prepare(&format!("PRAGMA table_info({table})")) else {
        return false;
    };
    let Ok(rows) = stmt.query_map([], |row| row.get::<_, String>(1)) else {
        return false;
    };
    rows.flatten().any(|name| name.eq_ignore_ascii_case(column))
}

fn classify_lutris_platform(
    runner: Option<&str>,
    cfg: Option<&LutrisYamlConfig>,
    exe_path: &Path,
) -> GamePlatform {
    let r = runner.unwrap_or_default().trim().to_ascii_lowercase();
    if r == "linux" || r.contains("native") {
        return GamePlatform::LinuxNative;
    }
    if r.contains("wine") || r.contains("proton") || r.contains("umu") {
        return GamePlatform::WindowsProton;
    }
    if cfg.is_some_and(|c| c.game.prefix.is_some() || !c.wine.overrides.is_empty()) {
        return GamePlatform::WindowsProton;
    }
    if exe_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
    {
        return GamePlatform::WindowsProton;
    }
    if r.is_empty() {
        return GamePlatform::LinuxNative;
    }
    GamePlatform::WindowsProton
}

fn strip_lutris_config_suffix(stem: &str) -> String {
    if let Some((prefix, suffix)) = stem.rsplit_once('-')
        && !prefix.is_empty()
        && suffix.chars().all(|c| c.is_ascii_digit())
    {
        return prefix.to_string();
    }
    stem.to_string()
}

fn title_case_slug(slug: &str) -> String {
    slug.split(['-', '_'])
        .filter(|s| !s.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => {
                    let mut out = first.to_uppercase().to_string();
                    out.push_str(chars.as_str());
                    out
                }
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Converts a discovered Lutris game into a Telekinesis `GameEntry`, optionally cloning
/// its Wine prefix via CoW reflink into `telekinesis_prefixes_dir`.
pub fn convert_lutris_game(
    item: &LutrisDiscoveredGame,
    prefix_mode: PrefixImportMode,
    telekinesis_prefixes_dir: &Path,
    default_proton_runner_id: &str,
) -> Result<GameEntry, CoreError> {
    let game_id = format!("lutris-{}", item.slug);
    let prefix_path = match (item.platform, &item.prefix_path, prefix_mode) {
        (GamePlatform::LinuxNative, _, _) => PathBuf::new(),
        (GamePlatform::WindowsProton, Some(src), PrefixImportMode::CloneReflink)
            if src.exists() =>
        {
            let dest = telekinesis_prefixes_dir.join(&game_id);
            copy_dir_reflink(src, &dest)?;
            dest
        }
        (GamePlatform::WindowsProton, Some(src), _) => src.clone(),
        (GamePlatform::WindowsProton, None, _) => telekinesis_prefixes_dir.join(&game_id),
    };

    let (runner_id, fsr4_mode) = match item.platform {
        GamePlatform::WindowsProton => (default_proton_runner_id.to_string(), Fsr4Mode::Rdna4),
        GamePlatform::LinuxNative => (String::new(), Fsr4Mode::Off),
    };

    Ok(GameEntry {
        game_id,
        title: item.name.clone(),
        exe_path: item.exe_path.clone(),
        install_dir: item.working_dir.clone(),
        prefix_path: prefix_path.clone(),
        steam_app_id: None,
        cover_path: item.cover_path.clone(),
        hero_path: item.hero_path.clone(),
        banner_path: item.hero_path.clone(),
        runner_id,
        fsr4_mode,
        fsr4_indicator: false,
        mlfg_upgrade: false,
        gamescope_enabled: item.gamescope_enabled,
        gamescope_args: item.gamescope_args.clone(),
        mangohud_enabled: item.mangohud_enabled,
        mangohud_config: "fps,gpu_temp,cpu_temp,ram".to_string(),
        playtime_seconds: item.playtime_seconds,
        last_played_at: item.last_played_at,
        file_version: None,
        is_running: false,
        platform: item.platform,
        launch_args: item.launch_args.clone(),
        env_vars: item.env_vars.clone(),
        gamemode_enabled: item.gamemode_enabled,
        ld_preload: item.ld_preload.clone(),
        ld_library_path: item.ld_library_path.clone(),
        lutris_slug: Some(item.slug.clone()),
        linuwux_config: Default::default(),
        install_origin: crate::models::InstallOrigin::Imported,
        created_prefix_path: if prefix_mode == PrefixImportMode::CloneReflink
            && item.platform == GamePlatform::WindowsProton
        {
            Some(prefix_path)
        } else {
            None
        },
        created_shortcut_path: None,
        staging_path: None,
        working_dir: None,
        is_uninstalled: false,
        source_uri: None,
        cached_torrent_path: None,
        selected_packs: Vec::new(),
    })
}

fn load_game_yaml(path: &Path) -> Option<LutrisYamlConfig> {
    let raw = std::fs::read_to_string(path).ok()?;
    serde_yaml_ng::from_str::<LutrisYamlConfig>(&raw).ok()
}

fn load_system_yaml(path: &Path) -> LutrisSystemSection {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return LutrisSystemSection::default();
    };
    #[derive(Deserialize, Default)]
    struct Wrapper {
        #[serde(default)]
        system: LutrisSystemSection,
    }
    serde_yaml_ng::from_str::<Wrapper>(&raw)
        .map(|w| w.system)
        .unwrap_or_default()
}

fn yaml_value_to_string(val: &serde_yaml_ng::Value) -> String {
    match val {
        serde_yaml_ng::Value::String(s) => s.clone(),
        serde_yaml_ng::Value::Number(n) => n.to_string(),
        serde_yaml_ng::Value::Bool(b) => b.to_string(),
        _ => String::new(),
    }
}

fn build_lutris_gamescope_args(
    game_sys: &LutrisSystemSection,
    global_sys: &LutrisSystemSection,
) -> String {
    let mut args = vec!["-f".to_string()];
    if let Some(out_res) = game_sys
        .gamescope_output_res
        .as_ref()
        .or(global_sys.gamescope_output_res.as_ref())
        && let Some((w, h)) = out_res.split_once('x')
    {
        args.push("-W".to_string());
        args.push(w.trim().to_string());
        args.push("-H".to_string());
        args.push(h.trim().to_string());
    }
    if let Some(game_res) = game_sys
        .gamescope_game_res
        .as_ref()
        .or(global_sys.gamescope_game_res.as_ref())
        && let Some((w, h)) = game_res.split_once('x')
    {
        args.push("-w".to_string());
        args.push(w.trim().to_string());
        args.push("-h".to_string());
        args.push(h.trim().to_string());
    }
    if let Some(fps) = game_sys
        .gamescope_fps_limit
        .as_ref()
        .or(global_sys.gamescope_fps_limit.as_ref())
    {
        let s = yaml_value_to_string(fps);
        if !s.is_empty() && s != "0" {
            args.push("-r".to_string());
            args.push(s);
        }
    }
    if game_sys.gamescope_fsr.or(global_sys.gamescope_fsr) == Some(true) {
        args.push("-F".to_string());
        args.push("fsr".to_string());
    }
    if game_sys.gamescope_hdr.or(global_sys.gamescope_hdr) == Some(true) {
        args.push("--hdr-enabled".to_string());
    }
    if args.len() == 1 {
        return "-f -W 1920 -H 1080".to_string();
    }
    args.join(" ")
}

fn canonical_or_raw(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn copy_dir_reflink(src: &Path, dst: &Path) -> Result<(), CoreError> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir_reflink(&from, &to)?;
        } else if file_type.is_symlink() {
            #[cfg(unix)]
            if let Ok(target) = std::fs::read_link(&from) {
                let _ = std::os::unix::fs::symlink(target, &to);
            }
        } else {
            reflink_copy::reflink_or_copy(&from, &to)?;
        }
    }
    Ok(())
}
