use crate::error::CoreError;
use crate::models::{
    DefenderExclusionRecord, DependencyKind, Fsr4Mode, GameEntry, GamePlatform, GameSnapshot,
    InstallJob, InstallOrigin, InstallStage, LinuwuxConfig, PrefixDependency, RunnerEntry,
    RunnerKind, Settings,
};
use rusqlite::{Connection, OptionalExtension, params};
use std::path::{Path, PathBuf};

pub struct Database {
    conn: Connection,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self, CoreError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let db = Self { conn };
        db.migrate()?;
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Self, CoreError> {
        let conn = Connection::open_in_memory()?;
        let db = Self { conn };
        db.migrate()?;
        Ok(db)
    }

    fn migrate(&self) -> Result<(), CoreError> {
        self.conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value_json TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS install_jobs (
                job_id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                source_uri TEXT NOT NULL,
                staging_dir TEXT NOT NULL,
                install_dir TEXT NOT NULL,
                auto_cleanup INTEGER NOT NULL,
                ram_cap_mb INTEGER,
                stage TEXT NOT NULL,
                progress REAL NOT NULL,
                status_text TEXT NOT NULL,
                selected_files_json TEXT NOT NULL,
                seed_override INTEGER,
                error_message TEXT,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS games (
                game_id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                exe_path TEXT NOT NULL,
                install_dir TEXT NOT NULL,
                prefix_path TEXT NOT NULL,
                steam_app_id INTEGER,
                cover_path TEXT,
                hero_path TEXT,
                runner_id TEXT NOT NULL,
                fsr4_mode TEXT NOT NULL,
                fsr4_indicator INTEGER NOT NULL DEFAULT 0,
                mlfg_upgrade INTEGER NOT NULL DEFAULT 0,
                gamescope_enabled INTEGER NOT NULL DEFAULT 0,
                gamescope_args TEXT NOT NULL DEFAULT '-f -W 1920 -H 1080',
                mangohud_enabled INTEGER NOT NULL DEFAULT 0,
                mangohud_config TEXT NOT NULL DEFAULT 'fps,gpu_temp,cpu_temp,ram',
                playtime_seconds INTEGER NOT NULL DEFAULT 0,
                last_played_at INTEGER,
                file_version TEXT
            );

            CREATE TABLE IF NOT EXISTS prefix_dependencies (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                game_id TEXT NOT NULL REFERENCES games(game_id) ON DELETE CASCADE,
                name TEXT NOT NULL,
                kind TEXT NOT NULL,
                msi_product_guid TEXT,
                installed_files_json TEXT NOT NULL,
                dll_overrides_json TEXT NOT NULL,
                installed_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS game_snapshots (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                game_id TEXT NOT NULL REFERENCES games(game_id) ON DELETE CASCADE,
                version TEXT NOT NULL,
                snapshot_dir TEXT NOT NULL,
                created_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS runners (
                runner_id TEXT PRIMARY KEY,
                kind TEXT NOT NULL,
                version TEXT NOT NULL,
                install_dir TEXT NOT NULL,
                sha512 TEXT NOT NULL,
                is_active INTEGER NOT NULL DEFAULT 0,
                is_previous INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS launch_configs (
                game_id TEXT PRIMARY KEY REFERENCES games(game_id) ON DELETE CASCADE,
                platform TEXT NOT NULL DEFAULT 'windows_proton',
                gamemode INTEGER NOT NULL DEFAULT 0,
                ld_preload TEXT,
                ld_library_path TEXT,
                linuwux_config_json TEXT NOT NULL DEFAULT '{}'
            );

            CREATE TABLE IF NOT EXISTS defender_exclusions (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                target_path TEXT NOT NULL UNIQUE,
                scope TEXT NOT NULL,
                owner_id TEXT NOT NULL,
                created_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS achievements (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                game_id TEXT NOT NULL REFERENCES games(game_id) ON DELETE CASCADE,
                achievement_key TEXT NOT NULL,
                display_name TEXT NOT NULL,
                description TEXT,
                unlocked_at TEXT NOT NULL,
                source TEXT NOT NULL,
                UNIQUE(game_id, achievement_key)
            );
            "#,
        )?;

        for (col, decl) in [
            ("platform", "TEXT NOT NULL DEFAULT 'windows_proton'"),
            ("launch_args", "TEXT NOT NULL DEFAULT ''"),
            ("env_vars_json", "TEXT NOT NULL DEFAULT '[]'"),
            ("gamemode", "INTEGER NOT NULL DEFAULT 0"),
            ("ld_preload", "TEXT"),
            ("ld_library_path", "TEXT"),
            ("lutris_slug", "TEXT"),
            ("linuwux_config_json", "TEXT NOT NULL DEFAULT '{}'"),
            ("install_origin", "TEXT NOT NULL DEFAULT 'managed'"),
            ("created_prefix_path", "TEXT"),
            ("created_shortcut_path", "TEXT"),
            ("staging_path", "TEXT"),
            ("working_dir", "TEXT"),
            ("is_uninstalled", "INTEGER NOT NULL DEFAULT 0"),
            ("source_uri", "TEXT"),
            ("cached_torrent_path", "TEXT"),
            ("selected_packs_json", "TEXT NOT NULL DEFAULT '[]'"),
            ("banner_path", "TEXT"),
        ] {
            self.ensure_column("games", col, decl)?;
        }
        for (col, decl) in [
            ("created_prefix_path", "TEXT"),
            ("created_install_dir", "INTEGER NOT NULL DEFAULT 0"),
        ] {
            self.ensure_column("install_jobs", col, decl)?;
        }
        for (col, decl) in [
            ("platform", "TEXT NOT NULL DEFAULT 'windows_proton'"),
            ("gamemode", "INTEGER NOT NULL DEFAULT 0"),
            ("ld_preload", "TEXT"),
            ("ld_library_path", "TEXT"),
            ("linuwux_config_json", "TEXT NOT NULL DEFAULT '{}'"),
            ("executable_path", "TEXT"),
            ("working_dir", "TEXT"),
        ] {
            self.ensure_column("launch_configs", col, decl)?;
        }
        Ok(())
    }

    fn ensure_column(&self, table: &str, col: &str, decl: &str) -> Result<(), CoreError> {
        let mut stmt = self.conn.prepare(&format!("PRAGMA table_info({table})"))?;
        let exists = stmt
            .query_map([], |row| row.get::<_, String>(1))?
            .filter_map(Result::ok)
            .any(|name| name == col);
        if !exists {
            self.conn
                .execute(&format!("ALTER TABLE {table} ADD COLUMN {col} {decl}"), [])?;
        }
        Ok(())
    }

    pub fn load_settings(&self, defaults: Settings) -> Result<Settings, CoreError> {
        let json: Option<String> = self
            .conn
            .query_row(
                "SELECT value_json FROM settings WHERE key = 'app_settings'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        match json {
            Some(s) => Ok(serde_json::from_str(&s)?),
            None => {
                self.save_settings(&defaults)?;
                Ok(defaults)
            }
        }
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<(), CoreError> {
        let json = serde_json::to_string(settings)?;
        self.conn.execute(
            "INSERT INTO settings (key, value_json) VALUES ('app_settings', ?1)
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json",
            params![json],
        )?;
        Ok(())
    }

    pub fn upsert_job(&self, job: &InstallJob) -> Result<(), CoreError> {
        let selected_json = serde_json::to_string(&job.selected_files)?;
        let seed_override = job.seed_override.map(i64::from);
        self.conn.execute(
            r#"
            INSERT INTO install_jobs (
                job_id, title, source_uri, staging_dir, install_dir, auto_cleanup,
                ram_cap_mb, stage, progress, status_text, selected_files_json,
                seed_override, error_message, created_at, updated_at,
                created_prefix_path, created_install_dir
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)
            ON CONFLICT(job_id) DO UPDATE SET
                title = excluded.title,
                stage = excluded.stage,
                progress = excluded.progress,
                status_text = excluded.status_text,
                selected_files_json = excluded.selected_files_json,
                seed_override = excluded.seed_override,
                error_message = excluded.error_message,
                updated_at = excluded.updated_at,
                created_prefix_path = excluded.created_prefix_path,
                created_install_dir = excluded.created_install_dir
            "#,
            params![
                job.job_id,
                job.title,
                job.source_uri,
                job.staging_dir.to_string_lossy().as_ref(),
                job.install_dir.to_string_lossy().as_ref(),
                i64::from(job.auto_cleanup),
                job.ram_cap_mb.map(i64::from),
                job.stage.as_str(),
                f64::from(job.progress),
                job.status_text,
                selected_json,
                seed_override,
                job.error_message,
                job.created_at,
                job.updated_at,
                job.created_prefix_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().to_string()),
                i64::from(job.created_install_dir),
            ],
        )?;
        Ok(())
    }

    pub fn list_jobs(&self) -> Result<Vec<InstallJob>, CoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT * FROM install_jobs ORDER BY created_at DESC")?;
        let rows = stmt.query_map([], |row| {
            let selected_json: String = row.get("selected_files_json")?;
            let selected_files: Vec<usize> =
                serde_json::from_str(&selected_json).unwrap_or_default();
            let ram_cap: Option<i64> = row.get("ram_cap_mb")?;
            let seed_ov: Option<i64> = row.get("seed_override")?;
            let stage_str: String = row.get("stage")?;
            let progress: f64 = row.get("progress")?;
            let created_pfx: Option<String> = row.get("created_prefix_path")?;
            let created_dir: i64 = row.get("created_install_dir")?;
            Ok(InstallJob {
                job_id: row.get("job_id")?,
                title: row.get("title")?,
                source_uri: row.get("source_uri")?,
                staging_dir: PathBuf::from(row.get::<_, String>("staging_dir")?),
                install_dir: PathBuf::from(row.get::<_, String>("install_dir")?),
                auto_cleanup: row.get::<_, i64>("auto_cleanup")? != 0,
                ram_cap_mb: ram_cap.and_then(|v| u32::try_from(v).ok()),
                stage: InstallStage::from_db(&stage_str),
                progress: progress as f32,
                status_text: row.get("status_text")?,
                selected_files,
                seed_override: seed_ov.map(|v| v != 0),
                error_message: row.get("error_message")?,
                created_at: row.get("created_at")?,
                updated_at: row.get("updated_at")?,
                created_prefix_path: created_pfx.map(PathBuf::from),
                created_install_dir: created_dir != 0,
                downloaded_bytes: 0,
                total_bytes: 0,
                download_mbps: 0.0,
                upload_mbps: 0.0,
                eta_seconds: None,
                verified_archives: 0,
                total_archives: 0,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn upsert_game(&self, game: &GameEntry) -> Result<(), CoreError> {
        let env_json = serde_json::to_string(&game.env_vars)?;
        let linuwux_json = serde_json::to_string(&game.linuwux_config)?;
        let selected_packs_json = serde_json::to_string(&game.selected_packs)?;
        self.conn.execute(
            r#"
            INSERT INTO games (
                game_id, title, exe_path, install_dir, prefix_path, steam_app_id,
                cover_path, hero_path, runner_id, fsr4_mode, fsr4_indicator, mlfg_upgrade,
                gamescope_enabled, gamescope_args, mangohud_enabled, mangohud_config,
                playtime_seconds, last_played_at, file_version,
                platform, launch_args, env_vars_json, gamemode, ld_preload, ld_library_path,
                lutris_slug, linuwux_config_json,
                install_origin, created_prefix_path, created_shortcut_path, staging_path,
                working_dir, is_uninstalled, source_uri, cached_torrent_path, selected_packs_json,
                banner_path
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31, ?32,
                ?33, ?34, ?35, ?36, ?37
            )
            ON CONFLICT(game_id) DO UPDATE SET
                title = excluded.title,
                exe_path = excluded.exe_path,
                install_dir = excluded.install_dir,
                prefix_path = excluded.prefix_path,
                steam_app_id = excluded.steam_app_id,
                cover_path = excluded.cover_path,
                hero_path = excluded.hero_path,
                runner_id = excluded.runner_id,
                fsr4_mode = excluded.fsr4_mode,
                fsr4_indicator = excluded.fsr4_indicator,
                mlfg_upgrade = excluded.mlfg_upgrade,
                gamescope_enabled = excluded.gamescope_enabled,
                gamescope_args = excluded.gamescope_args,
                mangohud_enabled = excluded.mangohud_enabled,
                mangohud_config = excluded.mangohud_config,
                playtime_seconds = excluded.playtime_seconds,
                last_played_at = excluded.last_played_at,
                file_version = excluded.file_version,
                platform = excluded.platform,
                launch_args = excluded.launch_args,
                env_vars_json = excluded.env_vars_json,
                gamemode = excluded.gamemode,
                ld_preload = excluded.ld_preload,
                ld_library_path = excluded.ld_library_path,
                lutris_slug = excluded.lutris_slug,
                linuwux_config_json = excluded.linuwux_config_json,
                install_origin = excluded.install_origin,
                created_prefix_path = excluded.created_prefix_path,
                created_shortcut_path = excluded.created_shortcut_path,
                staging_path = excluded.staging_path,
                working_dir = excluded.working_dir,
                is_uninstalled = excluded.is_uninstalled,
                source_uri = excluded.source_uri,
                cached_torrent_path = excluded.cached_torrent_path,
                selected_packs_json = excluded.selected_packs_json,
                banner_path = excluded.banner_path
            "#,
            params![
                game.game_id,
                game.title,
                game.exe_path.to_string_lossy().as_ref(),
                game.install_dir.to_string_lossy().as_ref(),
                game.prefix_path.to_string_lossy().as_ref(),
                game.steam_app_id.map(i64::from),
                game.cover_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().to_string()),
                game.hero_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().to_string()),
                game.runner_id,
                game.fsr4_mode.to_db(),
                i64::from(game.fsr4_indicator),
                i64::from(game.mlfg_upgrade),
                i64::from(game.gamescope_enabled),
                game.gamescope_args,
                i64::from(game.mangohud_enabled),
                game.mangohud_config,
                game.playtime_seconds as i64,
                game.last_played_at,
                game.file_version,
                game.platform.to_db(),
                game.launch_args,
                env_json,
                i64::from(game.gamemode_enabled),
                game.ld_preload,
                game.ld_library_path,
                game.lutris_slug,
                linuwux_json,
                game.install_origin.to_db(),
                game.created_prefix_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().to_string()),
                game.created_shortcut_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().to_string()),
                game.staging_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().to_string()),
                game.working_dir
                    .as_ref()
                    .map(|p| p.to_string_lossy().to_string()),
                i64::from(game.is_uninstalled),
                game.source_uri,
                game.cached_torrent_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().to_string()),
                selected_packs_json,
                game.banner_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().to_string()),
            ],
        )?;
        let effective_working_dir = game
            .working_dir
            .as_deref()
            .or_else(|| game.exe_path.parent().filter(|p| !p.as_os_str().is_empty()))
            .map(|p| p.to_string_lossy().to_string());
        self.conn.execute(
            r#"
            INSERT INTO launch_configs (
                game_id, platform, gamemode, ld_preload, ld_library_path, linuwux_config_json,
                executable_path, working_dir
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
            ON CONFLICT(game_id) DO UPDATE SET
                platform = excluded.platform,
                gamemode = excluded.gamemode,
                ld_preload = excluded.ld_preload,
                ld_library_path = excluded.ld_library_path,
                linuwux_config_json = excluded.linuwux_config_json,
                executable_path = excluded.executable_path,
                working_dir = excluded.working_dir
            "#,
            params![
                game.game_id,
                game.platform.to_db(),
                i64::from(game.gamemode_enabled),
                game.ld_preload,
                game.ld_library_path,
                linuwux_json,
                game.exe_path.to_string_lossy().as_ref(),
                effective_working_dir,
            ],
        )?;
        Ok(())
    }

    pub fn list_games(&self) -> Result<Vec<GameEntry>, CoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT * FROM games ORDER BY title COLLATE NOCASE ASC")?;
        let rows = stmt.query_map([], |row| {
            let app_id: Option<i64> = row.get("steam_app_id")?;
            let cover: Option<String> = row.get("cover_path")?;
            let hero: Option<String> = row.get("hero_path")?;
            let banner: Option<String> = row.get("banner_path")?;
            let fsr4_s: String = row.get("fsr4_mode")?;
            let playtime: i64 = row.get("playtime_seconds")?;
            let platform_s: String = row.get("platform")?;
            let env_json: String = row.get("env_vars_json")?;
            let env_vars: Vec<(String, String)> =
                serde_json::from_str(&env_json).unwrap_or_default();
            let linuwux_json: String = row.get("linuwux_config_json")?;
            let linuwux_config: LinuwuxConfig =
                serde_json::from_str(&linuwux_json).unwrap_or_default();
            let origin_s: String = row.get("install_origin")?;
            let created_pfx: Option<String> = row.get("created_prefix_path")?;
            let created_sc: Option<String> = row.get("created_shortcut_path")?;
            let staging_p: Option<String> = row.get("staging_path")?;
            let working_d: Option<String> = row.get("working_dir")?;
            let is_uninstalled: i64 = row.get("is_uninstalled").unwrap_or(0);
            let source_uri: Option<String> = row.get("source_uri")?;
            let cached_torrent_p: Option<String> = row.get("cached_torrent_path")?;
            let selected_packs_json: String = row
                .get::<_, String>("selected_packs_json")
                .unwrap_or_else(|_| "[]".to_string());
            let selected_packs: Vec<String> =
                serde_json::from_str(&selected_packs_json).unwrap_or_default();
            Ok(GameEntry {
                game_id: row.get("game_id")?,
                title: row.get("title")?,
                exe_path: PathBuf::from(row.get::<_, String>("exe_path")?),
                install_dir: PathBuf::from(row.get::<_, String>("install_dir")?),
                prefix_path: PathBuf::from(row.get::<_, String>("prefix_path")?),
                steam_app_id: app_id.and_then(|v| u32::try_from(v).ok()),
                cover_path: cover.map(PathBuf::from),
                hero_path: hero.map(PathBuf::from),
                banner_path: banner.map(PathBuf::from),
                runner_id: row.get("runner_id")?,
                fsr4_mode: Fsr4Mode::from_db(&fsr4_s),
                fsr4_indicator: row.get::<_, i64>("fsr4_indicator")? != 0,
                mlfg_upgrade: row.get::<_, i64>("mlfg_upgrade")? != 0,
                gamescope_enabled: row.get::<_, i64>("gamescope_enabled")? != 0,
                gamescope_args: row.get("gamescope_args")?,
                mangohud_enabled: row.get::<_, i64>("mangohud_enabled")? != 0,
                mangohud_config: row.get("mangohud_config")?,
                playtime_seconds: u64::try_from(playtime).unwrap_or(0),
                last_played_at: row.get("last_played_at")?,
                file_version: row.get("file_version")?,
                is_running: false,
                platform: GamePlatform::from_db(&platform_s),
                launch_args: row.get("launch_args")?,
                env_vars,
                gamemode_enabled: row.get::<_, i64>("gamemode")? != 0,
                ld_preload: row.get("ld_preload")?,
                ld_library_path: row.get("ld_library_path")?,
                lutris_slug: row.get("lutris_slug")?,
                linuwux_config,
                install_origin: InstallOrigin::from_db(&origin_s),
                created_prefix_path: created_pfx.map(PathBuf::from),
                created_shortcut_path: created_sc.map(PathBuf::from),
                staging_path: staging_p.map(PathBuf::from),
                working_dir: working_d.map(PathBuf::from),
                is_uninstalled: is_uninstalled != 0,
                source_uri,
                cached_torrent_path: cached_torrent_p.map(PathBuf::from),
                selected_packs,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn delete_job(&self, job_id: &str) -> Result<(), CoreError> {
        self.conn.execute(
            "DELETE FROM install_jobs WHERE job_id = ?1",
            params![job_id],
        )?;
        Ok(())
    }

    pub fn set_game_uninstalled(
        &self,
        game_id: &str,
        is_uninstalled: bool,
    ) -> Result<(), CoreError> {
        self.conn.execute(
            "UPDATE games SET is_uninstalled = ?2 WHERE game_id = ?1",
            params![game_id, i64::from(is_uninstalled)],
        )?;
        Ok(())
    }

    pub fn delete_game(&self, game_id: &str) -> Result<(), CoreError> {
        for table in [
            "launch_configs",
            "prefix_dependencies",
            "game_snapshots",
            "achievements",
            "games",
        ] {
            self.conn.execute(
                &format!("DELETE FROM {table} WHERE game_id = ?1"),
                params![game_id],
            )?;
        }
        Ok(())
    }

    pub fn remove_defender_exclusions_by_owner(&self, owner_id: &str) -> Result<(), CoreError> {
        self.conn.execute(
            "DELETE FROM defender_exclusions WHERE owner_id = ?1",
            params![owner_id],
        )?;
        Ok(())
    }

    pub fn add_dependency(&self, dep: &PrefixDependency) -> Result<i64, CoreError> {
        let files_json = serde_json::to_string(&dep.installed_files)?;
        let overrides_json = serde_json::to_string(&dep.dll_overrides)?;
        self.conn.execute(
            r#"
            INSERT INTO prefix_dependencies (
                game_id, name, kind, msi_product_guid,
                installed_files_json, dll_overrides_json, installed_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
            "#,
            params![
                dep.game_id,
                dep.name,
                dep.kind.to_db(),
                dep.msi_product_guid,
                files_json,
                overrides_json,
                dep.installed_at,
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn list_dependencies(&self, game_id: &str) -> Result<Vec<PrefixDependency>, CoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT * FROM prefix_dependencies WHERE game_id = ?1 ORDER BY installed_at ASC",
        )?;
        let rows = stmt.query_map(params![game_id], |row| {
            let kind_s: String = row.get("kind")?;
            let files_json: String = row.get("installed_files_json")?;
            let overrides_json: String = row.get("dll_overrides_json")?;
            Ok(PrefixDependency {
                id: row.get("id")?,
                game_id: row.get("game_id")?,
                name: row.get("name")?,
                kind: DependencyKind::from_db(&kind_s),
                msi_product_guid: row.get("msi_product_guid")?,
                installed_files: serde_json::from_str(&files_json).unwrap_or_default(),
                dll_overrides: serde_json::from_str(&overrides_json).unwrap_or_default(),
                installed_at: row.get("installed_at")?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn remove_dependency(&self, dep_id: i64) -> Result<(), CoreError> {
        self.conn.execute(
            "DELETE FROM prefix_dependencies WHERE id = ?1",
            params![dep_id],
        )?;
        Ok(())
    }

    pub fn add_snapshot(&self, snap: &GameSnapshot) -> Result<i64, CoreError> {
        self.conn.execute(
            "INSERT INTO game_snapshots (game_id, version, snapshot_dir, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![
                snap.game_id,
                snap.version,
                snap.snapshot_dir.to_string_lossy().as_ref(),
                snap.created_at,
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn list_snapshots(&self, game_id: &str) -> Result<Vec<GameSnapshot>, CoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT * FROM game_snapshots WHERE game_id = ?1 ORDER BY created_at DESC")?;
        let rows = stmt.query_map(params![game_id], |row| {
            Ok(GameSnapshot {
                id: row.get("id")?,
                game_id: row.get("game_id")?,
                version: row.get("version")?,
                snapshot_dir: PathBuf::from(row.get::<_, String>("snapshot_dir")?),
                created_at: row.get("created_at")?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn upsert_runner(&self, runner: &RunnerEntry) -> Result<(), CoreError> {
        self.conn.execute(
            r#"
            INSERT INTO runners (runner_id, kind, version, install_dir, sha512, is_active, is_previous)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
            ON CONFLICT(runner_id) DO UPDATE SET
                version = excluded.version,
                install_dir = excluded.install_dir,
                sha512 = excluded.sha512,
                is_active = excluded.is_active,
                is_previous = excluded.is_previous
            "#,
            params![
                runner.runner_id,
                runner.kind.to_db(),
                runner.version,
                runner.install_dir.to_string_lossy().as_ref(),
                runner.sha512,
                i64::from(runner.is_active),
                i64::from(runner.is_previous),
            ],
        )?;
        Ok(())
    }

    pub fn list_runners(&self) -> Result<Vec<RunnerEntry>, CoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT * FROM runners ORDER BY kind, version DESC")?;
        let rows = stmt.query_map([], |row| {
            let kind_s: String = row.get("kind")?;
            Ok(RunnerEntry {
                runner_id: row.get("runner_id")?,
                kind: RunnerKind::from_db(&kind_s),
                version: row.get("version")?,
                install_dir: PathBuf::from(row.get::<_, String>("install_dir")?),
                sha512: row.get("sha512")?,
                is_active: row.get::<_, i64>("is_active")? != 0,
                is_previous: row.get::<_, i64>("is_previous")? != 0,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn add_defender_exclusion(
        &self,
        target_path: &Path,
        scope: &str,
        owner_id: &str,
        created_at: i64,
    ) -> Result<(), CoreError> {
        self.conn.execute(
            r#"
            INSERT INTO defender_exclusions (target_path, scope, owner_id, created_at)
            VALUES (?1, ?2, ?3, ?4)
            ON CONFLICT(target_path) DO UPDATE SET
                scope = excluded.scope,
                owner_id = excluded.owner_id,
                created_at = excluded.created_at
            "#,
            params![
                target_path.to_string_lossy().as_ref(),
                scope,
                owner_id,
                created_at
            ],
        )?;
        Ok(())
    }

    pub fn list_defender_exclusions(&self) -> Result<Vec<DefenderExclusionRecord>, CoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT * FROM defender_exclusions ORDER BY created_at DESC")?;
        let rows = stmt.query_map([], |row| {
            Ok(DefenderExclusionRecord {
                id: row.get("id")?,
                target_path: PathBuf::from(row.get::<_, String>("target_path")?),
                scope: row.get("scope")?,
                owner_id: row.get("owner_id")?,
                created_at: row.get("created_at")?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn remove_defender_exclusion_by_path(&self, target_path: &Path) -> Result<(), CoreError> {
        self.conn.execute(
            "DELETE FROM defender_exclusions WHERE target_path = ?1",
            params![target_path.to_string_lossy().as_ref()],
        )?;
        Ok(())
    }

    pub fn clear_defender_exclusions(&self) -> Result<(), CoreError> {
        self.conn.execute("DELETE FROM defender_exclusions", [])?;
        Ok(())
    }

    pub fn record_playtime_delta(
        &self,
        game_id: &str,
        delta_secs: u64,
        last_played_at: Option<i64>,
    ) -> Result<u64, CoreError> {
        if let Some(ts) = last_played_at {
            self.conn.execute(
                "UPDATE games SET playtime_seconds = playtime_seconds + ?1, last_played_at = ?2 WHERE game_id = ?3",
                params![delta_secs as i64, ts, game_id],
            )?;
        } else {
            self.conn.execute(
                "UPDATE games SET playtime_seconds = playtime_seconds + ?1 WHERE game_id = ?2",
                params![delta_secs as i64, game_id],
            )?;
        }
        let total: i64 = self.conn.query_row(
            "SELECT playtime_seconds FROM games WHERE game_id = ?1",
            params![game_id],
            |r| r.get(0),
        )?;
        Ok(total.max(0) as u64)
    }

    pub fn upsert_achievements(
        &self,
        game_id: &str,
        items: &[crate::achievements::ParsedAchievement],
    ) -> Result<Vec<crate::achievements::UnlockedAchievement>, CoreError> {
        let mut newly_unlocked = Vec::new();
        for item in items {
            let inserted = self.conn.execute(
                r#"
                INSERT OR IGNORE INTO achievements (
                    game_id, achievement_key, display_name, description, unlocked_at, source
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                "#,
                params![
                    game_id,
                    item.achievement_key,
                    item.display_name,
                    item.description,
                    item.unlocked_at,
                    item.source
                ],
            )?;
            if inserted > 0 {
                let id = self.conn.last_insert_rowid();
                newly_unlocked.push(crate::achievements::UnlockedAchievement {
                    id,
                    game_id: game_id.to_string(),
                    achievement_key: item.achievement_key.clone(),
                    display_name: item.display_name.clone(),
                    description: item.description.clone(),
                    unlocked_at: item.unlocked_at.clone(),
                    source: item.source.clone(),
                });
            }
        }
        Ok(newly_unlocked)
    }

    pub fn list_achievements(
        &self,
        game_id: &str,
    ) -> Result<Vec<crate::achievements::UnlockedAchievement>, CoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, game_id, achievement_key, display_name, description, unlocked_at, source FROM achievements WHERE game_id = ?1 ORDER BY unlocked_at DESC, id DESC",
        )?;
        let rows = stmt.query_map(params![game_id], |row| {
            Ok(crate::achievements::UnlockedAchievement {
                id: row.get("id")?,
                game_id: row.get("game_id")?,
                achievement_key: row.get("achievement_key")?,
                display_name: row.get("display_name")?,
                description: row.get("description")?,
                unlocked_at: row.get("unlocked_at")?,
                source: row.get("source")?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }
}
