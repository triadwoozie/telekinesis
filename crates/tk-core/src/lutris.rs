use crate::error::CoreError;
use crate::models::{Fsr4Mode, GameEntry, GamePlatform};
use rusqlite::Connection;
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

#[derive(Debug, Default, Deserialize)]
struct LutrisYamlConfig {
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

/// Discovers standard native and Flatpak Lutris directories on Linux.
pub fn discover_lutris_locations() -> Vec<LutrisLocations> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return Vec::new();
    };
    let candidates = [
        LutrisLocations {
            data_dir: home.join(".local/share/lutris"),
            config_dir: home.join(".config/lutris"),
        },
        LutrisLocations {
            data_dir: home.join(".var/app/net.lutris.Lutris/data/lutris"),
            config_dir: home.join(".var/app/net.lutris.Lutris/config/lutris"),
        },
    ];
    candidates
        .into_iter()
        .filter(|loc| loc.data_dir.join("pga.db").exists())
        .collect()
}

/// Discovers Lutris games across all standard Lutris installations.
pub fn discover_all_lutris_games(
    existing_games: &[GameEntry],
) -> Result<Vec<LutrisDiscoveredGame>, CoreError> {
    let mut out = Vec::new();
    for loc in discover_lutris_locations() {
        let mut found = discover_lutris_in(&loc.data_dir, &loc.config_dir, existing_games)?;
        out.append(&mut found);
    }
    Ok(out)
}

/// Parses `pga.db`, `games/*.yml`, and `system.yml` from explicit Lutris data/config directories.
/// Runner fields (`wine.version`, `custom_wine_path`, etc.) are intentionally ignored.
pub fn discover_lutris_in(
    data_dir: &Path,
    config_dir: &Path,
    existing_games: &[GameEntry],
) -> Result<Vec<LutrisDiscoveredGame>, CoreError> {
    let db_path = data_dir.join("pga.db");
    if !db_path.exists() {
        return Ok(Vec::new());
    }

    let global_sys = load_system_yaml(&config_dir.join("system.yml"));
    let conn = Connection::open(&db_path)?;

    let mut stmt = conn.prepare(
        "SELECT name, slug, runner, executable, directory, configpath, playtime, lastplayed, installed \
         FROM games WHERE runner IN ('wine', 'linux') AND COALESCE(installed, 1) = 1",
    )?;

    let existing_slugs: HashSet<&str> = existing_games
        .iter()
        .filter_map(|g| g.lutris_slug.as_deref())
        .collect();
    let existing_exes: HashSet<PathBuf> = existing_games
        .iter()
        .map(|g| canonical_or_raw(&g.exe_path))
        .collect();

    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, Option<String>>(3)?,
            row.get::<_, Option<String>>(4)?,
            row.get::<_, Option<String>>(5)?,
            row.get::<_, Option<f64>>(6)?,
            row.get::<_, Option<i64>>(7)?,
        ))
    })?;

    let mut discovered = Vec::new();
    for row in rows {
        let (name, slug, runner, db_exe, db_dir, configpath, playtime_hrs, lastplayed) = row?;
        let platform = if runner == "linux" {
            GamePlatform::LinuxNative
        } else {
            GamePlatform::WindowsProton
        };

        let game_cfg = configpath
            .as_deref()
            .and_then(|cp| load_game_yaml(&config_dir.join("games").join(format!("{cp}.yml"))))
            .unwrap_or_default();

        let exe_str = game_cfg.game.exe.clone().or(db_exe).unwrap_or_default();
        if exe_str.is_empty() {
            continue;
        }
        let exe_path = PathBuf::from(&exe_str);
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

        let gamescope_args = build_lutris_gamescope_args(&game_cfg.system, &global_sys);

        let cover_candidate = data_dir.join("coverart").join(format!("{slug}.jpg"));
        let hero_candidate = data_dir.join("banners").join(format!("{slug}.jpg"));

        let already_imported = existing_slugs.contains(slug.as_str())
            || existing_exes.contains(&canonical_or_raw(&exe_path));

        let playtime_seconds = playtime_hrs
            .map(|h| (h.max(0.0) * 3600.0).round() as u64)
            .unwrap_or(0);

        discovered.push(LutrisDiscoveredGame {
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
            cover_path: cover_candidate.exists().then_some(cover_candidate),
            hero_path: hero_candidate.exists().then_some(hero_candidate),
            already_imported,
        });
    }

    Ok(discovered)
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
        prefix_path,
        steam_app_id: None,
        cover_path: item.cover_path.clone(),
        hero_path: item.hero_path.clone(),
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
