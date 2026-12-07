use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use sysinfo::System;
#[cfg(target_os = "linux")]
use tk_core::DependencyKind;
use tk_core::classifier::evaluate_system_ram_cap;
use tk_core::defender_scope::validate_defender_exclusion_path;
use tk_core::detect::detect_primary_executable;
use tk_core::hash::verify_fitgirl_md5_manifest;
#[cfg(target_os = "linux")]
use tk_core::linuwux::detect_and_patch_linuwux;
#[cfg(target_os = "linux")]
use tk_core::lutris::{
    LutrisDiscoveredGame, LutrisDiscoveryReport, PrefixImportMode, convert_lutris_game,
    discover_all_lutris_with_report,
};
use tk_core::paths::scoped_remove_dir_all;
use tk_core::pe::find_primary_game_exe;
use tk_core::steam::{find_lutris_coverart_replacement, is_landscape_image, resolve_steam_art};
use tk_core::{
    AppPaths, Database, DefenderExclusionRecord, DriveSpaceInfo, Fsr4Mode, GameEntry, GamePlatform,
    GameSnapshot, InstallJob, InstallStage, LinuwuxConfig, PrefixDependency, RunnerEntry,
    RunnerKind, Settings,
};
use tk_platform::defender::{
    DefenderComputerStatus, DefenderManager, DefenderStatus, QuarantineAlert,
    check_defender_status, set_defender_exclusion,
};
#[cfg(target_os = "linux")]
use tk_platform::deps::{curated_runtimes, install_dll_dependency, uninstall_dependency};
use tk_platform::dir_size_bytes;
use tk_platform::launch::{build_game_launch_plan_with_linuwux, build_repack_setup_plan};
#[cfg(target_os = "linux")]
use tk_platform::linux::{
    cpuid_audit::{CpuidAuditReport, audit_host_cpuid},
    host_setup::{
        detect_umip_bootloader_command, run_pkexec_dkms_load, run_pkexec_dkms_restore,
        run_pkexec_umip_setup,
    },
    linuwux_runtime::{install_or_update_linuwux, installed_linuwux_version, linuwux_so_path},
};
#[cfg(target_os = "linux")]
use tk_platform::prefix::prepare_prefix;
#[cfg(target_os = "linux")]
use tk_platform::runners::download_runner;
use tk_platform::snapshots::{create_build_snapshot, restore_build_snapshot};
use tk_platform::telemetry::{detect_running_game_ids, query_drive_spaces};
use tk_torrent::{PostDownloadAction, ResolvedTorrent, TorrentEngine, post_download_action};
use tokio::sync::{Mutex, mpsc};

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct StorageItemRow {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub size_bytes: u64,
    pub badge: String,
    pub path: PathBuf,
    pub is_pinned: bool,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Default)]
pub struct PrefixStats {
    pub base_template_bytes: u64,
    pub per_game_bytes: HashMap<String, u64>,
    pub installed_games_bytes: u64,
    pub staging_bytes: u64,
    pub runners_bytes: u64,
    pub prefixes_bytes: u64,
    pub snapshots_bytes: u64,
    pub art_bytes: u64,
    pub staging_items: Vec<StorageItemRow>,
    pub snapshot_items: Vec<StorageItemRow>,
    pub games_dir: PathBuf,
    pub staging_dir: PathBuf,
    pub prefixes_and_runners_dir: PathBuf,
}

#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub enum BackendCommand {
    ResolveRepack {
        source_uri: String,
    },
    StartInstall {
        title: String,
        source_uri: String,
        staging_dir: PathBuf,
        install_dir: PathBuf,
        auto_cleanup: bool,
        ram_cap_mb: Option<u32>,
        selected_files: Vec<usize>,
        add_defender_exclusions: bool,
    },
    ScanExistingGameFolder {
        folder: PathBuf,
    },
    PauseJob {
        job_id: String,
    },
    ResumeJob {
        job_id: String,
    },
    CancelJob {
        job_id: String,
    },
    ToggleJobSeed {
        job_id: String,
        seed: bool,
    },
    SaveSettings(Settings),
    LaunchGame {
        game_id: String,
    },
    UpdateGameConfig(GameEntry),
    LoadGameDetails {
        game_id: String,
    },
    #[cfg(target_os = "linux")]
    AddCuratedDependency {
        game_id: String,
        runtime_id: String,
    },
    #[cfg(target_os = "linux")]
    AddCustomDependency {
        game_id: String,
        path: PathBuf,
    },
    #[cfg(target_os = "linux")]
    RemoveDependency {
        game_id: String,
        dep_id: i64,
    },
    #[cfg(target_os = "windows")]
    RunRedistributables {
        game_id: String,
    },
    CreateSnapshot {
        game_id: String,
    },
    RestoreSnapshot {
        game_id: String,
        snapshot_id: i64,
    },
    #[cfg(target_os = "linux")]
    UpdateRunner {
        kind: RunnerKind,
    },
    #[cfg(target_os = "linux")]
    RollbackRunner {
        kind: RunnerKind,
    },
    #[allow(dead_code)]
    CheckDefender {
        game_id: String,
        path: PathBuf,
    },
    #[allow(dead_code)]
    SetDefenderExclusion {
        game_id: String,
        path: PathBuf,
        exclude: bool,
    },
    RefreshPrefixStats,
    PurgeUnusedCaches,
    RemoveStoragePath {
        path: PathBuf,
    },
    #[cfg(target_os = "linux")]
    DiscoverLutris,
    #[cfg(target_os = "linux")]
    ImportLutrisGames {
        items: Vec<LutrisDiscoveredGame>,
        prefix_mode: PrefixImportMode,
    },
    AddDefenderExclusions {
        staging_dir: PathBuf,
        install_dir: PathBuf,
        owner_id: String,
    },
    #[allow(dead_code)]
    RemoveDefenderExclusion {
        path: PathBuf,
    },
    #[allow(dead_code)]
    RemoveAllDefenderExclusions,
    #[allow(dead_code)]
    RefreshDefenderState,
    #[allow(dead_code)]
    CheckQuarantine {
        paths: Vec<PathBuf>,
    },
    #[allow(dead_code)]
    RestoreQuarantine {
        game_id: String,
        threat_name: String,
        file_path: PathBuf,
    },
    #[cfg(target_os = "linux")]
    RefreshCpuidAudit,
    #[cfg(target_os = "linux")]
    UpdateLinuwuxRuntime,
    #[cfg(target_os = "linux")]
    RunUmipBootloaderSetup {
        command: String,
    },
    #[cfg(target_os = "linux")]
    RepatchLinuwuxIni {
        game_id: String,
    },
}

#[derive(Debug, Clone)]
pub enum UiEvent {
    InitialState {
        settings: Settings,
        games: Vec<GameEntry>,
        jobs: Vec<InstallJob>,
        runners: Vec<RunnerEntry>,
        drives: Vec<DriveSpaceInfo>,
        prefix_stats: PrefixStats,
    },
    RepackResolved(Result<ResolvedTorrent, String>),
    JobsUpdated(Vec<InstallJob>),
    GamesUpdated(Vec<GameEntry>),
    #[allow(dead_code)]
    RunnersUpdated(Vec<RunnerEntry>),
    DependenciesLoaded {
        game_id: String,
        deps: Vec<PrefixDependency>,
    },
    SnapshotsLoaded {
        game_id: String,
        snaps: Vec<GameSnapshot>,
    },
    DefenderLoaded {
        game_id: String,
        status: DefenderStatus,
    },
    PrefixStatsLoaded(PrefixStats),
    TelemetryTick {
        download_mbps: f32,
        write_mbps: f32,
        upload_mbps: f32,
        total_ram_mb: u64,
        avail_ram_mb: u64,
        cpu_usage_pct: f32,
        drives: Vec<DriveSpaceInfo>,
        running_game_ids: HashSet<String>,
    },
    Toast(String),
    #[cfg(target_os = "linux")]
    LutrisDiscovered(LutrisDiscoveryReport),
    DefenderStateLoaded {
        status: DefenderComputerStatus,
        exclusions: Vec<DefenderExclusionRecord>,
        alerts: Vec<QuarantineAlert>,
    },
    #[cfg(target_os = "linux")]
    CpuidAuditLoaded {
        report: CpuidAuditReport,
        linuwux_version: Option<String>,
        umip_cmd: String,
    },
}

pub struct BackendHandle {
    pub cmd_tx: mpsc::Sender<BackendCommand>,
    pub event_rx: std::sync::Mutex<mpsc::Receiver<UiEvent>>,
    pub rt_handle: tokio::runtime::Handle,
}

pub fn spawn_backend(ctx: egui::Context) -> BackendHandle {
    let (cmd_tx, mut cmd_rx) = mpsc::channel::<BackendCommand>(64);
    let (event_tx, event_rx) = mpsc::channel::<UiEvent>(128);
    let (rt_tx, rt_rx) = std::sync::mpsc::sync_channel::<tokio::runtime::Handle>(1);

    std::thread::Builder::new()
        .name("telekinesis-tokio".to_string())
        .spawn(move || {
            let rt = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .expect("tokio runtime");
            let _ = rt_tx.send(rt.handle().clone());

            rt.block_on(async move {
                let paths = AppPaths::discover();
                let _ = paths.ensure_dirs();
                let db = Arc::new(Mutex::new(
                    Database::open(&paths.db_path).expect("open sqlite db"),
                ));

                let default_settings = Settings::with_defaults(
                    paths.default_games_dir.clone(),
                    paths.staging_dir.clone(),
                );
                let settings = {
                    let guard = db.lock().await;
                    guard
                        .load_settings(default_settings.clone())
                        .unwrap_or(default_settings)
                };

                let torrent_engine = TorrentEngine::new(
                    settings.default_staging_dir.clone(),
                    settings.max_download_kbps,
                    settings.max_upload_kbps,
                )
                .await
                .ok()
                .map(Arc::new);

                let http_client = reqwest::Client::builder()
                    .timeout(Duration::from_secs(30))
                    .build()
                    .unwrap_or_default();

                {
                    let guard = db.lock().await;
                    let games = guard.list_games().unwrap_or_default();
                    let jobs = guard.list_jobs().unwrap_or_default();
                    let runners = guard.list_runners().unwrap_or_default();
                    let drives = query_drive_spaces(&[
                        settings.default_install_dir.as_path(),
                        settings.default_staging_dir.as_path(),
                    ]);
                    let prefix_stats = compute_prefix_stats(&paths, &games);
                    let _ = event_tx
                        .send(UiEvent::InitialState {
                            settings: settings.clone(),
                            games: games.clone(),
                            jobs,
                            runners,
                            drives,
                            prefix_stats,
                        })
                        .await;
                    ctx.request_repaint();

                    // Migrate any existing Lutris banners/ covers to 2:3 coverart/ or Steam 600x900
                    let db_art = Arc::clone(&db);
                    let tx_art = event_tx.clone();
                    let ctx_art = ctx.clone();
                    let http_art = http_client.clone();
                    let art_dir = paths.art_dir.clone();
                    tokio::spawn(async move {
                        let mut needs_steam: Vec<GameEntry> = Vec::new();
                        let mut updated_local = false;

                        for mut game in games {
                            let mut replaced = false;
                            if let Some(ref cur_cover) = game.cover_path.clone()
                                && let Some(vert) = find_lutris_coverart_replacement(cur_cover)
                            {
                                if game.hero_path.is_none() {
                                    game.hero_path = Some(cur_cover.clone());
                                }
                                game.cover_path = Some(vert);
                                let g = db_art.lock().await;
                                if g.upsert_game(&game).is_ok() {
                                    updated_local = true;
                                }
                                replaced = true;
                            }
                            let still_needs_vertical = game.cover_path.is_none()
                                || (!replaced
                                    && game.cover_path.as_deref().is_some_and(is_landscape_image));
                            if still_needs_vertical {
                                needs_steam.push(game);
                            }
                        }

                        if updated_local {
                            let g = db_art.lock().await;
                            let _ = tx_art
                                .send(UiEvent::GamesUpdated(g.list_games().unwrap_or_default()))
                                .await;
                            ctx_art.request_repaint();
                        }

                        let mut updated_steam = false;
                        for mut game in needs_steam {
                            if let Ok(Some(art)) =
                                resolve_steam_art(&http_art, &game.title, &art_dir).await
                                && art.cover_path.exists()
                                && !is_landscape_image(&art.cover_path)
                            {
                                game.steam_app_id = Some(art.app_id);
                                game.cover_path = Some(art.cover_path);
                                if game.hero_path.is_none() && art.hero_path.exists() {
                                    game.hero_path = Some(art.hero_path);
                                }
                                let g = db_art.lock().await;
                                if g.upsert_game(&game).is_ok() {
                                    updated_steam = true;
                                }
                            }
                        }
                        if updated_steam {
                            let g = db_art.lock().await;
                            let _ = tx_art
                                .send(UiEvent::GamesUpdated(g.list_games().unwrap_or_default()))
                                .await;
                            ctx_art.request_repaint();
                        }
                    });
                }

                // Background 2-second telemetry & live process polling task
                let db_tel = Arc::clone(&db);
                let tx_tel = event_tx.clone();
                let ctx_tel = ctx.clone();
                let paths_tel = paths.clone();
                tokio::spawn(async move {
                    let mut sys = System::new().ok();
                    let mut interval = tokio::time::interval(Duration::from_secs(2));
                    loop {
                        interval.tick().await;
                        let (games, settings_now) = {
                            let guard = db_tel.lock().await;
                            let g = guard.list_games().unwrap_or_default();
                            let s = guard
                                .load_settings(Settings::with_defaults(
                                    paths_tel.default_games_dir.clone(),
                                    paths_tel.staging_dir.clone(),
                                ))
                                .unwrap_or_else(|_| {
                                    Settings::with_defaults(
                                        paths_tel.default_games_dir.clone(),
                                        paths_tel.staging_dir.clone(),
                                    )
                                });
                            (g, s)
                        };

                        let (running_ids, total_ram_mb, avail_ram_mb, cpu_usage_pct) =
                            if let Some(ref mut s) = sys {
                                s.refresh_memory();
                                s.refresh_cpu_usage();
                                let ids = detect_running_game_ids(s, &games);
                                (
                                    ids,
                                    s.total_memory() / (1024 * 1024),
                                    s.available_memory() / (1024 * 1024),
                                    s.global_cpu_usage(),
                                )
                            } else {
                                (HashSet::new(), 0, 0, 0.0)
                            };

                        if !running_ids.is_empty() {
                            let guard = db_tel.lock().await;
                            for mut game in games {
                                if running_ids.contains(&game.game_id) {
                                    game.playtime_seconds += 2;
                                    let _ = guard.upsert_game(&game);
                                }
                            }
                        }

                        let drives = query_drive_spaces(&[
                            settings_now.default_install_dir.as_path(),
                            settings_now.default_staging_dir.as_path(),
                        ]);

                        let _ = tx_tel
                            .send(UiEvent::TelemetryTick {
                                download_mbps: 0.0,
                                write_mbps: 0.0,
                                upload_mbps: 0.0,
                                total_ram_mb,
                                avail_ram_mb,
                                cpu_usage_pct,
                                drives,
                                running_game_ids: running_ids,
                            })
                            .await;
                        ctx_tel.request_repaint();
                    }
                });

                let job_flags: Arc<Mutex<HashMap<String, Arc<std::sync::atomic::AtomicBool>>>> =
                    Arc::new(Mutex::new(HashMap::new()));

                while let Some(cmd) = cmd_rx.recv().await {
                    match cmd {
                        BackendCommand::ResolveRepack { source_uri } => {
                            let te = torrent_engine.clone();
                            let db_c = Arc::clone(&db);
                            let tx = event_tx.clone();
                            let ctx_c = ctx.clone();
                            let p = paths.clone();
                            tokio::spawn(async move {
                                let prefs = {
                                    let g = db_c.lock().await;
                                    g.load_settings(Settings::with_defaults(
                                        p.default_games_dir.clone(),
                                        p.staging_dir.clone(),
                                    ))
                                    .map(|s| s.preferred_languages)
                                    .unwrap_or_else(|_| vec!["english".to_string()])
                                };
                                let res = match te {
                                    Some(engine) => engine
                                        .resolve_metadata(&source_uri, &prefs)
                                        .await
                                        .map_err(|e| e.to_string()),
                                    None => Err("Torrent engine unavailable".to_string()),
                                };
                                let _ = tx.send(UiEvent::RepackResolved(res)).await;
                                ctx_c.request_repaint();
                            });
                        }
                        BackendCommand::StartInstall {
                            title,
                            source_uri,
                            staging_dir,
                            install_dir,
                            auto_cleanup,
                            ram_cap_mb,
                            selected_files,
                            add_defender_exclusions,
                        } => {
                            if add_defender_exclusions {
                                let _ = set_defender_exclusion(&staging_dir, true);
                                let _ = set_defender_exclusion(&install_dir, true);
                            }
                            let now = unix_now();
                            let job_id = format!("job-{now}");
                            let ram_decision = evaluate_system_ram_cap(tk_core::RamCapMode::Auto);
                            let job = InstallJob {
                                job_id: job_id.clone(),
                                title,
                                source_uri,
                                staging_dir,
                                install_dir,
                                auto_cleanup,
                                ram_cap_mb: ram_cap_mb.or(ram_decision.effective_mb),
                                stage: InstallStage::Pending,
                                progress: 0.0,
                                status_text: "Queued".to_string(),
                                selected_files,
                                seed_override: None,
                                error_message: None,
                                created_at: now,
                                updated_at: now,
                            };
                            {
                                let g = db.lock().await;
                                let _ = g.upsert_job(&job);
                                let jobs = g.list_jobs().unwrap_or_default();
                                let _ = event_tx.send(UiEvent::JobsUpdated(jobs)).await;
                                ctx.request_repaint();
                            }

                            let cancel_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
                            job_flags
                                .lock()
                                .await
                                .insert(job_id.clone(), Arc::clone(&cancel_flag));

                            let db_c = Arc::clone(&db);
                            let tx = event_tx.clone();
                            let ctx_c = ctx.clone();
                            let te = torrent_engine.clone();
                            let client = http_client.clone();
                            let p = paths.clone();
                            tokio::spawn(async move {
                                run_install_pipeline(
                                    job,
                                    db_c,
                                    tx,
                                    ctx_c,
                                    te,
                                    client,
                                    p,
                                    cancel_flag,
                                )
                                .await;
                            });
                        }
                        BackendCommand::ScanExistingGameFolder { folder } => {
                            let db_c = Arc::clone(&db);
                            let tx = event_tx.clone();
                            let ctx_c = ctx.clone();
                            let client = http_client.clone();
                            let p = paths.clone();
                            tokio::spawn(async move {
                                match detect_primary_executable(&folder) {
                                    Some(detected) => {
                                        let exe_path = detected.path;
                                        let platform = detected.platform;
                                        let pe_meta = detected.pe_metadata;
                                        let fallback_title = folder
                                            .file_name()
                                            .and_then(|n| n.to_str())
                                            .unwrap_or("Imported Game")
                                            .to_string();
                                        let title = pe_meta
                                            .as_ref()
                                            .and_then(|m| m.product_name.clone())
                                            .unwrap_or(fallback_title);
                                        let game_id = format!("game-{}", unix_now());
                                        #[cfg(target_os = "linux")]
                                        let prefix_dir = if platform == GamePlatform::WindowsProton
                                        {
                                            let d = p.prefixes_dir.join(&game_id);
                                            let _ = prepare_prefix(&p.base_template_dir, &d);
                                            d
                                        } else {
                                            PathBuf::new()
                                        };
                                        #[cfg(not(target_os = "linux"))]
                                        let prefix_dir = PathBuf::new();
                                        let steam_art =
                                            resolve_steam_art(&client, &title, &p.art_dir)
                                                .await
                                                .ok()
                                                .flatten();
                                        let final_title = steam_art
                                            .as_ref()
                                            .map(|a| a.name.clone())
                                            .unwrap_or(title);
                                        let steam_app_id = steam_art.as_ref().map(|a| a.app_id);
                                        #[cfg(target_os = "linux")]
                                        let linuwux_config = {
                                            let linuwux_rep = detect_and_patch_linuwux(
                                                &folder,
                                                &final_title,
                                                steam_app_id,
                                            );
                                            LinuwuxConfig {
                                                enabled: linuwux_rep.detected,
                                                proton_avx: linuwux_rep.detected
                                                    && linuwux_rep.is_ac_mirage,
                                                ..Default::default()
                                            }
                                        };
                                        #[cfg(not(target_os = "linux"))]
                                        let linuwux_config = LinuwuxConfig::default();
                                        let g = db_c.lock().await;
                                        #[cfg(target_os = "linux")]
                                        let runner_id = if platform == GamePlatform::WindowsProton {
                                            g.list_runners()
                                                .unwrap_or_default()
                                                .into_iter()
                                                .find(|r| {
                                                    r.kind == RunnerKind::ProtonCachyOs
                                                        && r.is_active
                                                })
                                                .map(|r| r.runner_id)
                                                .unwrap_or_else(|| "Proton-CachyOS".to_string())
                                        } else {
                                            String::new()
                                        };
                                        #[cfg(not(target_os = "linux"))]
                                        let runner_id = "Native".to_string();
                                        let game = GameEntry {
                                            game_id,
                                            title: final_title,
                                            exe_path,
                                            install_dir: folder,
                                            prefix_path: prefix_dir,
                                            steam_app_id,
                                            cover_path: steam_art
                                                .as_ref()
                                                .map(|a| a.cover_path.clone()),
                                            hero_path: steam_art
                                                .as_ref()
                                                .map(|a| a.hero_path.clone()),
                                            runner_id,
                                            fsr4_mode: if platform == GamePlatform::WindowsProton {
                                                Fsr4Mode::Rdna4
                                            } else {
                                                Fsr4Mode::Off
                                            },
                                            fsr4_indicator: false,
                                            mlfg_upgrade: false,
                                            gamescope_enabled: false,
                                            gamescope_args: "-f -W 1920 -H 1080".to_string(),
                                            mangohud_enabled: false,
                                            mangohud_config: "fps,gpu_temp,cpu_temp,ram"
                                                .to_string(),
                                            playtime_seconds: 0,
                                            last_played_at: None,
                                            file_version: pe_meta.and_then(|m| m.file_version),
                                            is_running: false,
                                            platform,
                                            launch_args: String::new(),
                                            env_vars: Vec::new(),
                                            gamemode_enabled: false,
                                            ld_preload: None,
                                            ld_library_path: None,
                                            lutris_slug: None,
                                            linuwux_config,
                                        };
                                        let _ = g.upsert_game(&game);
                                        let _ = tx
                                            .send(UiEvent::GamesUpdated(
                                                g.list_games().unwrap_or_default(),
                                            ))
                                            .await;
                                        let _ = tx
                                            .send(UiEvent::Toast(format!(
                                                "Imported {}",
                                                game.title
                                            )))
                                            .await;
                                    }
                                    None => {
                                        let _ = tx
                                            .send(UiEvent::Toast(
                                                "No valid Windows .exe found in selected folder"
                                                    .to_string(),
                                            ))
                                            .await;
                                    }
                                }
                                ctx_c.request_repaint();
                            });
                        }
                        BackendCommand::PauseJob { job_id } => {
                            let g = db.lock().await;
                            if let Some(mut job) = g
                                .list_jobs()
                                .unwrap_or_default()
                                .into_iter()
                                .find(|j| j.job_id == job_id)
                            {
                                job.stage = InstallStage::Paused;
                                job.status_text = "Paused".to_string();
                                job.updated_at = unix_now();
                                let _ = g.upsert_job(&job);
                                let _ = event_tx
                                    .send(UiEvent::JobsUpdated(g.list_jobs().unwrap_or_default()))
                                    .await;
                                ctx.request_repaint();
                            }
                        }
                        BackendCommand::ResumeJob { job_id } => {
                            let g = db.lock().await;
                            if let Some(mut job) = g
                                .list_jobs()
                                .unwrap_or_default()
                                .into_iter()
                                .find(|j| j.job_id == job_id)
                            {
                                job.stage = InstallStage::Pending;
                                job.status_text = "Resuming".to_string();
                                job.updated_at = unix_now();
                                let _ = g.upsert_job(&job);
                                let _ = event_tx
                                    .send(UiEvent::JobsUpdated(g.list_jobs().unwrap_or_default()))
                                    .await;
                                ctx.request_repaint();
                            }
                        }
                        BackendCommand::CancelJob { job_id } => {
                            if let Some(flag) = job_flags.lock().await.get(&job_id) {
                                flag.store(true, std::sync::atomic::Ordering::Relaxed);
                            }
                            let g = db.lock().await;
                            if let Some(mut job) = g
                                .list_jobs()
                                .unwrap_or_default()
                                .into_iter()
                                .find(|j| j.job_id == job_id)
                            {
                                job.stage = InstallStage::Cancelled;
                                job.status_text = "Cancelled".to_string();
                                job.updated_at = unix_now();
                                let _ = g.upsert_job(&job);
                                let _ = event_tx
                                    .send(UiEvent::JobsUpdated(g.list_jobs().unwrap_or_default()))
                                    .await;
                                ctx.request_repaint();
                            }
                        }
                        BackendCommand::ToggleJobSeed { job_id, seed } => {
                            let g = db.lock().await;
                            if let Some(mut job) = g
                                .list_jobs()
                                .unwrap_or_default()
                                .into_iter()
                                .find(|j| j.job_id == job_id)
                            {
                                job.seed_override = Some(seed);
                                job.updated_at = unix_now();
                                let _ = g.upsert_job(&job);
                                let _ = event_tx
                                    .send(UiEvent::JobsUpdated(g.list_jobs().unwrap_or_default()))
                                    .await;
                                ctx.request_repaint();
                            }
                        }
                        BackendCommand::SaveSettings(s) => {
                            let g = db.lock().await;
                            let _ = g.save_settings(&s);
                            let _ = event_tx
                                .send(UiEvent::Toast("Settings saved".to_string()))
                                .await;
                            ctx.request_repaint();
                        }
                        BackendCommand::LaunchGame { game_id } => {
                            let (game_opt, runner_opt) = {
                                let g = db.lock().await;
                                let games = g.list_games().unwrap_or_default();
                                let runners = g.list_runners().unwrap_or_default();
                                let game = games.into_iter().find(|x| x.game_id == game_id);
                                let runner = game.as_ref().and_then(|gm| {
                                    runners
                                        .into_iter()
                                        .find(|r| r.runner_id == gm.runner_id || r.is_active)
                                });
                                (game, runner)
                            };
                            if let Some(mut game) = game_opt {
                                if !game.exe_path.exists() {
                                    let alerts = DefenderManager::query_quarantine_alerts(&[game
                                        .install_dir
                                        .as_path()]);
                                    if !alerts.is_empty() {
                                        let g = db.lock().await;
                                        let _ = event_tx
                                            .send(UiEvent::DefenderStateLoaded {
                                                status: DefenderManager::query_computer_status(),
                                                exclusions: g
                                                    .list_defender_exclusions()
                                                    .unwrap_or_default(),
                                                alerts,
                                            })
                                            .await;
                                    }
                                }

                                #[cfg(target_os = "linux")]
                                let linuwux_so = if game.linuwux_config.enabled {
                                    let so = linuwux_so_path(&paths.data_dir);
                                    if !so.exists() {
                                        let _ = install_or_update_linuwux(
                                            &http_client,
                                            &paths.data_dir,
                                        )
                                        .await;
                                    }
                                    if game.linuwux_config.manage_dkms_module {
                                        let _ = run_pkexec_dkms_load();
                                    }
                                    Some(so)
                                } else {
                                    None
                                };
                                #[cfg(not(target_os = "linux"))]
                                let linuwux_so: Option<PathBuf> = None;

                                let plan = build_game_launch_plan_with_linuwux(
                                    &game,
                                    runner_opt.as_ref(),
                                    &[],
                                    linuwux_so.as_deref(),
                                );
                                #[cfg(target_os = "windows")]
                                let spawn_res: Result<(), String> =
                                    tk_platform::windows::process::spawn_win32_process(
                                        &PathBuf::from(&plan.program),
                                        &plan.args,
                                        &plan.working_dir,
                                        &plan.envs,
                                        false,
                                        false,
                                    )
                                    .map(|_| ())
                                    .map_err(|e| e.to_string());
                                #[cfg(not(target_os = "windows"))]
                                let spawn_res: Result<(), String> =
                                    std::process::Command::new(&plan.program)
                                        .args(&plan.args)
                                        .envs(plan.envs)
                                        .current_dir(&plan.working_dir)
                                        .spawn()
                                        .map(|mut child| {
                                            #[cfg(target_os = "linux")]
                                            if game.linuwux_config.enabled
                                                && game.linuwux_config.manage_dkms_module
                                            {
                                                tokio::task::spawn_blocking(move || {
                                                    let _ = child.wait();
                                                    let _ = run_pkexec_dkms_restore();
                                                });
                                            }
                                        })
                                        .map_err(|e| e.to_string());
                                match spawn_res {
                                    Ok(()) => {
                                        game.last_played_at = Some(unix_now());
                                        let g = db.lock().await;
                                        let _ = g.upsert_game(&game);
                                        let _ = event_tx
                                            .send(UiEvent::GamesUpdated(
                                                g.list_games().unwrap_or_default(),
                                            ))
                                            .await;
                                        let _ = event_tx
                                            .send(UiEvent::Toast(format!(
                                                "Launched {}",
                                                game.title
                                            )))
                                            .await;
                                    }
                                    Err(e) => {
                                        let _ = event_tx
                                            .send(UiEvent::Toast(format!(
                                                "Failed to launch {}: {e}",
                                                game.title
                                            )))
                                            .await;
                                    }
                                }
                                ctx.request_repaint();
                            }
                        }
                        BackendCommand::UpdateGameConfig(game) => {
                            let g = db.lock().await;
                            let _ = g.upsert_game(&game);
                            let _ = event_tx
                                .send(UiEvent::GamesUpdated(g.list_games().unwrap_or_default()))
                                .await;
                            ctx.request_repaint();
                        }
                        BackendCommand::LoadGameDetails { game_id } => {
                            let g = db.lock().await;
                            let deps = g.list_dependencies(&game_id).unwrap_or_default();
                            let snaps = g.list_snapshots(&game_id).unwrap_or_default();
                            let install_dir = g
                                .list_games()
                                .unwrap_or_default()
                                .into_iter()
                                .find(|gm| gm.game_id == game_id)
                                .map(|gm| gm.install_dir);
                            drop(g);
                            let _ = event_tx
                                .send(UiEvent::DependenciesLoaded {
                                    game_id: game_id.clone(),
                                    deps,
                                })
                                .await;
                            let _ = event_tx
                                .send(UiEvent::SnapshotsLoaded {
                                    game_id: game_id.clone(),
                                    snaps,
                                })
                                .await;
                            if let Some(dir) = install_dir {
                                let status = check_defender_status(&dir);
                                let _ = event_tx
                                    .send(UiEvent::DefenderLoaded { game_id, status })
                                    .await;
                            }
                            ctx.request_repaint();
                        }
                        #[cfg(target_os = "linux")]
                        BackendCommand::AddCuratedDependency {
                            game_id,
                            runtime_id,
                        } => {
                            let g = db.lock().await;
                            if let Some(game) = g
                                .list_games()
                                .unwrap_or_default()
                                .into_iter()
                                .find(|x| x.game_id == game_id)
                                && let Some(rt) =
                                    curated_runtimes().into_iter().find(|r| r.id == runtime_id)
                            {
                                let overrides: Vec<(String, String)> = rt
                                    .dll_overrides
                                    .iter()
                                    .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                                    .collect();
                                if let Ok(dep) = install_dll_dependency(
                                    &game.prefix_path,
                                    &game_id,
                                    rt.name,
                                    rt.kind,
                                    None,
                                    Vec::new(),
                                    overrides,
                                    unix_now(),
                                ) {
                                    let _ = g.add_dependency(&dep);
                                    let deps = g.list_dependencies(&game_id).unwrap_or_default();
                                    let _ = event_tx
                                        .send(UiEvent::DependenciesLoaded { game_id, deps })
                                        .await;
                                    ctx.request_repaint();
                                }
                            }
                        }
                        #[cfg(target_os = "linux")]
                        BackendCommand::AddCustomDependency { game_id, path } => {
                            let g = db.lock().await;
                            if let Some(game) = g
                                .list_games()
                                .unwrap_or_default()
                                .into_iter()
                                .find(|x| x.game_id == game_id)
                            {
                                let name = path
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or("Custom Package")
                                    .to_string();
                                let ext = path
                                    .extension()
                                    .and_then(|e| e.to_str())
                                    .unwrap_or("")
                                    .to_ascii_lowercase();
                                let (kind, overrides) = if ext == "dll" {
                                    let stem = path
                                        .file_stem()
                                        .and_then(|s| s.to_str())
                                        .unwrap_or(&name)
                                        .to_string();
                                    (
                                        DependencyKind::DllOverride,
                                        vec![(stem, "native,builtin".to_string())],
                                    )
                                } else if ext == "msi" {
                                    (DependencyKind::CustomMsi, Vec::new())
                                } else {
                                    (DependencyKind::CustomExe, Vec::new())
                                };
                                if let Ok(dep) = install_dll_dependency(
                                    &game.prefix_path,
                                    &game_id,
                                    &name,
                                    kind,
                                    None,
                                    Vec::new(),
                                    overrides,
                                    unix_now(),
                                ) {
                                    let _ = g.add_dependency(&dep);
                                    let deps = g.list_dependencies(&game_id).unwrap_or_default();
                                    let _ = event_tx
                                        .send(UiEvent::DependenciesLoaded { game_id, deps })
                                        .await;
                                    ctx.request_repaint();
                                }
                            }
                        }
                        #[cfg(target_os = "linux")]
                        BackendCommand::DiscoverLutris => {
                            let existing = {
                                let g = db.lock().await;
                                g.list_games().unwrap_or_default()
                            };
                            let report = discover_all_lutris_with_report(&existing);
                            let _ = event_tx.send(UiEvent::LutrisDiscovered(report)).await;
                            ctx.request_repaint();
                        }
                        #[cfg(target_os = "linux")]
                        BackendCommand::ImportLutrisGames { items, prefix_mode } => {
                            let db_c = Arc::clone(&db);
                            let tx = event_tx.clone();
                            let ctx_c = ctx.clone();
                            let prefixes_dir = paths.prefixes_dir.clone();
                            let art_dir = paths.art_dir.clone();
                            let http_c = http_client.clone();
                            tokio::spawn(async move {
                                let mut imported_entries = Vec::new();
                                {
                                    let g = db_c.lock().await;
                                    let cachy_id = g
                                        .list_runners()
                                        .unwrap_or_default()
                                        .into_iter()
                                        .find(|r| {
                                            r.kind == RunnerKind::ProtonCachyOs && r.is_active
                                        })
                                        .map(|r| r.runner_id)
                                        .unwrap_or_else(|| "Proton-CachyOS".to_string());

                                    for item in items {
                                        if let Ok(entry) = convert_lutris_game(
                                            &item,
                                            prefix_mode,
                                            &prefixes_dir,
                                            &cachy_id,
                                        ) {
                                            if !item.dll_overrides.is_empty() {
                                                let _ = g.add_dependency(&PrefixDependency {
                                                    id: 0,
                                                    game_id: entry.game_id.clone(),
                                                    name: "Lutris DLL Overrides".to_string(),
                                                    kind: DependencyKind::DllOverride,
                                                    msi_product_guid: None,
                                                    installed_files: Vec::new(),
                                                    dll_overrides: item.dll_overrides.clone(),
                                                    installed_at: unix_now(),
                                                });
                                            }
                                            if g.upsert_game(&entry).is_ok() {
                                                imported_entries.push(entry);
                                            }
                                        }
                                    }
                                    let _ = tx
                                        .send(UiEvent::GamesUpdated(
                                            g.list_games().unwrap_or_default(),
                                        ))
                                        .await;
                                    let _ = tx
                                        .send(UiEvent::Toast(format!(
                                            "Imported {} game(s) from Lutris",
                                            imported_entries.len()
                                        )))
                                        .await;
                                    ctx_c.request_repaint();
                                }

                                // Enrich imported Lutris games missing a vertical 2:3 cover via Steam CDN
                                let mut any_art_updated = false;
                                for mut entry in imported_entries {
                                    if entry.cover_path.is_none()
                                        && let Ok(Some(art)) =
                                            resolve_steam_art(&http_c, &entry.title, &art_dir).await
                                    {
                                        entry.steam_app_id = Some(art.app_id);
                                        if art.cover_path.exists() {
                                            entry.cover_path = Some(art.cover_path);
                                        }
                                        if entry.hero_path.is_none() && art.hero_path.exists() {
                                            entry.hero_path = Some(art.hero_path);
                                        }
                                        let g = db_c.lock().await;
                                        if g.upsert_game(&entry).is_ok() {
                                            any_art_updated = true;
                                        }
                                    }
                                }
                                if any_art_updated {
                                    let g = db_c.lock().await;
                                    let _ = tx
                                        .send(UiEvent::GamesUpdated(
                                            g.list_games().unwrap_or_default(),
                                        ))
                                        .await;
                                    ctx_c.request_repaint();
                                }
                            });
                        }
                        #[cfg(target_os = "linux")]
                        BackendCommand::RemoveDependency { game_id, dep_id } => {
                            let g = db.lock().await;
                            if let Some(game) = g
                                .list_games()
                                .unwrap_or_default()
                                .into_iter()
                                .find(|x| x.game_id == game_id)
                                && let Some(dep) = g
                                    .list_dependencies(&game_id)
                                    .unwrap_or_default()
                                    .into_iter()
                                    .find(|d| d.id == dep_id)
                            {
                                let _ = uninstall_dependency(&game.prefix_path, &dep);
                                let _ = g.remove_dependency(dep_id);
                                let deps = g.list_dependencies(&game_id).unwrap_or_default();
                                let _ = event_tx
                                    .send(UiEvent::DependenciesLoaded { game_id, deps })
                                    .await;
                                ctx.request_repaint();
                            }
                        }
                        #[cfg(target_os = "windows")]
                        BackendCommand::RunRedistributables { game_id } => {
                            let g = db.lock().await;
                            let install_dir = g
                                .list_games()
                                .unwrap_or_default()
                                .into_iter()
                                .find(|x| x.game_id == game_id)
                                .map(|x| x.install_dir);
                            drop(g);
                            if let Some(dir) = install_dir {
                                let installed =
                                    tk_platform::windows::redist::scan_and_install_redist(&dir);
                                let msg = if installed.is_empty() {
                                    "No _Redist installers found.".to_string()
                                } else {
                                    format!("Ran redistributables: {}", installed.join(", "))
                                };
                                let _ = event_tx.send(UiEvent::Toast(msg)).await;
                                ctx.request_repaint();
                            }
                        }
                        BackendCommand::CreateSnapshot { game_id } => {
                            let g = db.lock().await;
                            if let Some(game) = g
                                .list_games()
                                .unwrap_or_default()
                                .into_iter()
                                .find(|x| x.game_id == game_id)
                            {
                                let ver = game
                                    .file_version
                                    .clone()
                                    .unwrap_or_else(|| format!("snap-{}", unix_now()));
                                if let Ok(snap_dir) = create_build_snapshot(
                                    &game.install_dir,
                                    &paths.builds_dir,
                                    &game_id,
                                    &ver,
                                ) {
                                    let snap = GameSnapshot {
                                        id: 0,
                                        game_id: game_id.clone(),
                                        version: ver,
                                        snapshot_dir: snap_dir,
                                        created_at: unix_now(),
                                    };
                                    let _ = g.add_snapshot(&snap);
                                    let snaps = g.list_snapshots(&game_id).unwrap_or_default();
                                    let _ = event_tx
                                        .send(UiEvent::SnapshotsLoaded { game_id, snaps })
                                        .await;
                                    let _ = event_tx
                                        .send(UiEvent::Toast("Snapshot created".to_string()))
                                        .await;
                                    ctx.request_repaint();
                                }
                            }
                        }
                        BackendCommand::RestoreSnapshot {
                            game_id,
                            snapshot_id,
                        } => {
                            let g = db.lock().await;
                            if let Some(game) = g
                                .list_games()
                                .unwrap_or_default()
                                .into_iter()
                                .find(|x| x.game_id == game_id)
                                && let Some(snap) = g
                                    .list_snapshots(&game_id)
                                    .unwrap_or_default()
                                    .into_iter()
                                    .find(|s| s.id == snapshot_id)
                            {
                                let msg = match restore_build_snapshot(
                                    &snap.snapshot_dir,
                                    &game.install_dir,
                                ) {
                                    Ok(()) => format!("Restored snapshot {}", snap.version),
                                    Err(e) => format!("Snapshot restore failed: {e}"),
                                };
                                let _ = event_tx.send(UiEvent::Toast(msg)).await;
                                ctx.request_repaint();
                            }
                        }
                        #[cfg(target_os = "linux")]
                        BackendCommand::UpdateRunner { kind } => {
                            let client = http_client.clone();
                            let runners_dir = paths.runners_dir.clone();
                            let db_c = Arc::clone(&db);
                            let tx = event_tx.clone();
                            let ctx_c = ctx.clone();
                            tokio::spawn(async move {
                                let _ = tx
                                    .send(UiEvent::Toast(format!(
                                        "Downloading {}...",
                                        kind.as_str()
                                    )))
                                    .await;
                                ctx_c.request_repaint();
                                match download_runner(&client, kind, &runners_dir).await {
                                    Ok(new_runner) => {
                                        let g = db_c.lock().await;
                                        for mut old in g.list_runners().unwrap_or_default() {
                                            if old.kind == kind {
                                                old.is_previous = old.is_active;
                                                old.is_active = false;
                                                let _ = g.upsert_runner(&old);
                                            }
                                        }
                                        let _ = g.upsert_runner(&new_runner);
                                        let _ = tx
                                            .send(UiEvent::RunnersUpdated(
                                                g.list_runners().unwrap_or_default(),
                                            ))
                                            .await;
                                        let _ = tx
                                            .send(UiEvent::Toast(format!(
                                                "Installed {}",
                                                new_runner.version
                                            )))
                                            .await;
                                    }
                                    Err(e) => {
                                        let _ = tx
                                            .send(UiEvent::Toast(format!(
                                                "Runner update failed: {e}"
                                            )))
                                            .await;
                                    }
                                }
                                ctx_c.request_repaint();
                            });
                        }
                        #[cfg(target_os = "linux")]
                        BackendCommand::RollbackRunner { kind } => {
                            let g = db.lock().await;
                            let mut runners = g.list_runners().unwrap_or_default();
                            for r in &mut runners {
                                if r.kind == kind {
                                    if r.is_previous {
                                        r.is_active = true;
                                        r.is_previous = false;
                                    } else if r.is_active {
                                        r.is_active = false;
                                        r.is_previous = true;
                                    }
                                    let _ = g.upsert_runner(r);
                                }
                            }
                            let _ = event_tx
                                .send(UiEvent::RunnersUpdated(
                                    g.list_runners().unwrap_or_default(),
                                ))
                                .await;
                            let _ = event_tx
                                .send(UiEvent::Toast(format!("Rolled back {}", kind.as_str())))
                                .await;
                            ctx.request_repaint();
                        }
                        BackendCommand::CheckDefender { game_id, path } => {
                            let status = check_defender_status(&path);
                            let _ = event_tx
                                .send(UiEvent::DefenderLoaded { game_id, status })
                                .await;
                            ctx.request_repaint();
                        }
                        BackendCommand::SetDefenderExclusion {
                            game_id,
                            path,
                            exclude,
                        } => {
                            match set_defender_exclusion(&path, exclude) {
                                Ok(()) => {
                                    {
                                        let g = db.lock().await;
                                        if exclude {
                                            let _ = g.add_defender_exclusion(
                                                &path,
                                                "game",
                                                &game_id,
                                                unix_now(),
                                            );
                                        } else {
                                            let _ = g.remove_defender_exclusion_by_path(&path);
                                        }
                                    }
                                    let status = check_defender_status(&path);
                                    let _ = event_tx
                                        .send(UiEvent::DefenderLoaded { game_id, status })
                                        .await;
                                }
                                Err(e) => {
                                    let _ = event_tx.send(UiEvent::Toast(e)).await;
                                }
                            }
                            ctx.request_repaint();
                        }
                        BackendCommand::AddDefenderExclusions {
                            staging_dir,
                            install_dir,
                            owner_id,
                        } => {
                            let settings_snap = {
                                let g = db.lock().await;
                                g.load_settings(Settings::with_defaults(
                                    paths.default_games_dir.clone(),
                                    paths.staging_dir.clone(),
                                ))
                                .unwrap_or_else(|_| {
                                    Settings::with_defaults(
                                        paths.default_games_dir.clone(),
                                        paths.staging_dir.clone(),
                                    )
                                })
                            };
                            let allowed = [
                                settings_snap.default_staging_dir.as_path(),
                                settings_snap.default_install_dir.as_path(),
                                paths.staging_dir.as_path(),
                                paths.default_games_dir.as_path(),
                                paths.data_dir.as_path(),
                            ];
                            let mut valid_paths = Vec::new();
                            if let Ok(p) = validate_defender_exclusion_path(&staging_dir, &allowed)
                            {
                                valid_paths.push(("staging", p));
                            }
                            if let Ok(p) = validate_defender_exclusion_path(&install_dir, &allowed)
                            {
                                valid_paths.push(("game", p));
                            }
                            let raw_paths: Vec<PathBuf> =
                                valid_paths.iter().map(|(_, p)| p.clone()).collect();
                            let res = DefenderManager::add_exclusion_paths(&raw_paths);
                            if res.ok {
                                let g = db.lock().await;
                                for (scope, p) in &valid_paths {
                                    let _ =
                                        g.add_defender_exclusion(p, scope, &owner_id, unix_now());
                                }
                                let exclusions = g.list_defender_exclusions().unwrap_or_default();
                                let _ = event_tx
                                    .send(UiEvent::DefenderStateLoaded {
                                        status: DefenderManager::query_computer_status(),
                                        exclusions,
                                        alerts: Vec::new(),
                                    })
                                    .await;
                            }
                            let _ = event_tx.send(UiEvent::Toast(res.message)).await;
                            ctx.request_repaint();
                        }
                        BackendCommand::RemoveDefenderExclusion { path } => {
                            let res = DefenderManager::remove_exclusion_paths(
                                std::slice::from_ref(&path),
                            );
                            if res.ok {
                                let g = db.lock().await;
                                let _ = g.remove_defender_exclusion_by_path(&path);
                                let exclusions = g.list_defender_exclusions().unwrap_or_default();
                                let _ = event_tx
                                    .send(UiEvent::DefenderStateLoaded {
                                        status: DefenderManager::query_computer_status(),
                                        exclusions,
                                        alerts: Vec::new(),
                                    })
                                    .await;
                            }
                            let _ = event_tx.send(UiEvent::Toast(res.message)).await;
                            ctx.request_repaint();
                        }
                        BackendCommand::RemoveAllDefenderExclusions => {
                            let paths_to_rm: Vec<PathBuf> = {
                                let g = db.lock().await;
                                g.list_defender_exclusions()
                                    .unwrap_or_default()
                                    .into_iter()
                                    .map(|e| e.target_path)
                                    .collect()
                            };
                            if !paths_to_rm.is_empty() {
                                let res = DefenderManager::remove_exclusion_paths(&paths_to_rm);
                                if res.ok {
                                    let g = db.lock().await;
                                    let _ = g.clear_defender_exclusions();
                                    let _ = event_tx
                                        .send(UiEvent::DefenderStateLoaded {
                                            status: DefenderManager::query_computer_status(),
                                            exclusions: Vec::new(),
                                            alerts: Vec::new(),
                                        })
                                        .await;
                                }
                                let _ = event_tx.send(UiEvent::Toast(res.message)).await;
                                ctx.request_repaint();
                            }
                        }
                        BackendCommand::RefreshDefenderState => {
                            let exclusions = {
                                let g = db.lock().await;
                                g.list_defender_exclusions().unwrap_or_default()
                            };
                            let _ = event_tx
                                .send(UiEvent::DefenderStateLoaded {
                                    status: DefenderManager::query_computer_status(),
                                    exclusions,
                                    alerts: Vec::new(),
                                })
                                .await;
                            ctx.request_repaint();
                        }
                        BackendCommand::CheckQuarantine { paths: q_paths } => {
                            let refs: Vec<&std::path::Path> =
                                q_paths.iter().map(PathBuf::as_path).collect();
                            let alerts = DefenderManager::query_quarantine_alerts(&refs);
                            let exclusions = {
                                let g = db.lock().await;
                                g.list_defender_exclusions().unwrap_or_default()
                            };
                            let _ = event_tx
                                .send(UiEvent::DefenderStateLoaded {
                                    status: DefenderManager::query_computer_status(),
                                    exclusions,
                                    alerts,
                                })
                                .await;
                            ctx.request_repaint();
                        }
                        BackendCommand::RestoreQuarantine {
                            game_id,
                            threat_name,
                            file_path,
                        } => {
                            let res = DefenderManager::restore_quarantine(&threat_name, &file_path);
                            if res.ok
                                && let Some(parent) = file_path.parent()
                            {
                                let g = db.lock().await;
                                let _ =
                                    g.add_defender_exclusion(parent, "game", &game_id, unix_now());
                            }
                            let _ = event_tx.send(UiEvent::Toast(res.message)).await;
                            ctx.request_repaint();
                        }
                        #[cfg(target_os = "linux")]
                        BackendCommand::RefreshCpuidAudit => {
                            let report = audit_host_cpuid();
                            let linuwux_version = installed_linuwux_version(&paths.data_dir);
                            let (_, umip_cmd) = detect_umip_bootloader_command();
                            let _ = event_tx
                                .send(UiEvent::CpuidAuditLoaded {
                                    report,
                                    linuwux_version,
                                    umip_cmd,
                                })
                                .await;
                            ctx.request_repaint();
                        }
                        #[cfg(target_os = "linux")]
                        BackendCommand::UpdateLinuwuxRuntime => {
                            let client = http_client.clone();
                            let data_dir = paths.data_dir.clone();
                            let tx = event_tx.clone();
                            let ctx_c = ctx.clone();
                            tokio::spawn(async move {
                                match install_or_update_linuwux(&client, &data_dir).await {
                                    Ok(ver) => {
                                        let report = audit_host_cpuid();
                                        let (_, umip_cmd) = detect_umip_bootloader_command();
                                        let _ = tx
                                            .send(UiEvent::CpuidAuditLoaded {
                                                report,
                                                linuwux_version: Some(ver.clone()),
                                                umip_cmd,
                                            })
                                            .await;
                                        let _ = tx
                                            .send(UiEvent::Toast(format!(
                                                "Installed LinUwUx.so ({ver})"
                                            )))
                                            .await;
                                    }
                                    Err(e) => {
                                        let _ = tx
                                            .send(UiEvent::Toast(format!(
                                                "LinUwUx download failed: {e}"
                                            )))
                                            .await;
                                    }
                                }
                                ctx_c.request_repaint();
                            });
                        }
                        #[cfg(target_os = "linux")]
                        BackendCommand::RunUmipBootloaderSetup { command } => {
                            let tx = event_tx.clone();
                            let ctx_c = ctx.clone();
                            tokio::task::spawn_blocking(move || {
                                let msg = match run_pkexec_umip_setup(&command) {
                                    Ok(()) => "UMIP kernel arg applied. Reboot to take effect."
                                        .to_string(),
                                    Err(e) => format!("UMIP setup cancelled/failed: {e}"),
                                };
                                let _ = tx.blocking_send(UiEvent::Toast(msg));
                                ctx_c.request_repaint();
                            });
                        }
                        #[cfg(target_os = "linux")]
                        BackendCommand::RepatchLinuwuxIni { game_id } => {
                            let g = db.lock().await;
                            if let Some(mut game) = g
                                .list_games()
                                .unwrap_or_default()
                                .into_iter()
                                .find(|x| x.game_id == game_id)
                            {
                                let rep = detect_and_patch_linuwux(
                                    &game.install_dir,
                                    &game.title,
                                    game.steam_app_id,
                                );
                                game.linuwux_config.enabled = true;
                                let _ = g.upsert_game(&game);
                                let _ = event_tx
                                    .send(UiEvent::GamesUpdated(g.list_games().unwrap_or_default()))
                                    .await;
                                let _ = event_tx
                                    .send(UiEvent::Toast(format!(
                                        "Patched {} INI file(s)",
                                        rep.patched_inis.len()
                                    )))
                                    .await;
                                ctx.request_repaint();
                            }
                        }
                        BackendCommand::RefreshPrefixStats => {
                            let games = {
                                let g = db.lock().await;
                                g.list_games().unwrap_or_default()
                            };
                            let stats = compute_prefix_stats(&paths, &games);
                            let _ = event_tx.send(UiEvent::PrefixStatsLoaded(stats)).await;
                            ctx.request_repaint();
                        }
                        BackendCommand::PurgeUnusedCaches => {
                            let (games, active_staging) = {
                                let g = db.lock().await;
                                let games = g.list_games().unwrap_or_default();
                                let active: HashSet<PathBuf> = g
                                    .list_jobs()
                                    .unwrap_or_default()
                                    .into_iter()
                                    .filter(|j| !j.stage.is_terminal())
                                    .map(|j| j.staging_dir)
                                    .collect();
                                (games, active)
                            };
                            let roots = paths.managed_cleanup_roots();
                            if let Ok(entries) = std::fs::read_dir(&paths.staging_dir) {
                                for entry in entries.flatten() {
                                    let p = entry.path();
                                    if p.is_dir() && !active_staging.contains(&p) {
                                        let _ = scoped_remove_dir_all(&p, &roots);
                                    }
                                }
                            }
                            let stats = compute_prefix_stats(&paths, &games);
                            let _ = event_tx.send(UiEvent::PrefixStatsLoaded(stats)).await;
                            let _ = event_tx
                                .send(UiEvent::Toast("Purged unused staging caches".to_string()))
                                .await;
                            ctx.request_repaint();
                        }
                        BackendCommand::RemoveStoragePath { path } => {
                            let roots = paths.managed_cleanup_roots();
                            let _ = scoped_remove_dir_all(&path, &roots);
                            let games = {
                                let g = db.lock().await;
                                g.list_games().unwrap_or_default()
                            };
                            let stats = compute_prefix_stats(&paths, &games);
                            let _ = event_tx.send(UiEvent::PrefixStatsLoaded(stats)).await;
                            ctx.request_repaint();
                        }
                    }
                }
            });
        })
        .expect("spawn tokio backend thread");

    let rt_handle = rt_rx.recv().expect("tokio runtime handle");
    BackendHandle {
        cmd_tx,
        event_rx: std::sync::Mutex::new(event_rx),
        rt_handle,
    }
}

fn compute_prefix_stats(paths: &AppPaths, games: &[GameEntry]) -> PrefixStats {
    let base_template_bytes = dir_size_bytes(&paths.base_template_dir);
    let mut per_game_bytes = HashMap::new();
    let mut installed_games_bytes = 0u64;
    let mut prefixes_bytes = 0u64;

    for g in games {
        let p_sz = dir_size_bytes(&g.prefix_path);
        per_game_bytes.insert(g.game_id.clone(), p_sz);
        prefixes_bytes = prefixes_bytes.saturating_add(p_sz);
        installed_games_bytes =
            installed_games_bytes.saturating_add(dir_size_bytes(&g.install_dir));
    }

    let mut staging_items = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&paths.staging_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let sz = dir_size_bytes(&p);
                let name = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("staging")
                    .to_string();
                staging_items.push(StorageItemRow {
                    id: name.clone(),
                    title: name,
                    subtitle: p.display().to_string(),
                    size_bytes: sz,
                    badge: "Cache".to_string(),
                    path: p,
                    is_pinned: false,
                });
            }
        }
    }

    let mut snapshot_items = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&paths.builds_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let sz = dir_size_bytes(&p);
                let name = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("snapshot")
                    .to_string();
                snapshot_items.push(StorageItemRow {
                    id: name.clone(),
                    title: name,
                    subtitle: p.display().to_string(),
                    size_bytes: sz,
                    badge: "CoW".to_string(),
                    path: p,
                    is_pinned: false,
                });
            }
        }
    }

    PrefixStats {
        base_template_bytes,
        per_game_bytes,
        installed_games_bytes,
        staging_bytes: dir_size_bytes(&paths.staging_dir),
        runners_bytes: dir_size_bytes(&paths.runners_dir),
        prefixes_bytes,
        snapshots_bytes: dir_size_bytes(&paths.builds_dir),
        art_bytes: dir_size_bytes(&paths.art_dir),
        staging_items,
        snapshot_items,
        games_dir: paths.default_games_dir.clone(),
        staging_dir: paths.staging_dir.clone(),
        prefixes_and_runners_dir: paths.data_dir.clone(),
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_install_pipeline(
    mut job: InstallJob,
    db: Arc<Mutex<Database>>,
    tx: mpsc::Sender<UiEvent>,
    ctx: egui::Context,
    torrent_engine: Option<Arc<TorrentEngine>>,
    http_client: reqwest::Client,
    paths: AppPaths,
    cancel_flag: Arc<std::sync::atomic::AtomicBool>,
) {
    let update_job = |job: &InstallJob,
                      db: &Arc<Mutex<Database>>,
                      tx: &mpsc::Sender<UiEvent>,
                      ctx: &egui::Context| {
        let db = Arc::clone(db);
        let tx = tx.clone();
        let ctx = ctx.clone();
        let job_clone = job.clone();
        async move {
            let g = db.lock().await;
            let _ = g.upsert_job(&job_clone);
            let _ = tx
                .send(UiEvent::JobsUpdated(g.list_jobs().unwrap_or_default()))
                .await;
            ctx.request_repaint();
        }
    };

    job.stage = InstallStage::Downloading;
    job.status_text = "Downloading selected repack files".to_string();
    job.updated_at = unix_now();
    update_job(&job, &db, &tx, &ctx).await;

    let settings = {
        let g = db.lock().await;
        g.load_settings(Settings::with_defaults(
            paths.default_games_dir.clone(),
            paths.staging_dir.clone(),
        ))
        .unwrap_or_else(|_| {
            Settings::with_defaults(paths.default_games_dir.clone(), paths.staging_dir.clone())
        })
    };

    if let Some(engine) = torrent_engine {
        match engine
            .start_selective_download(
                &job.source_uri,
                &job.staging_dir,
                job.selected_files.clone(),
                settings.max_download_kbps,
                settings.max_upload_kbps,
            )
            .await
        {
            Ok(handle) => loop {
                if cancel_flag.load(std::sync::atomic::Ordering::Relaxed) {
                    let _ = engine.pause(&handle).await;
                    return;
                }
                let tel = TorrentEngine::read_telemetry(&handle);
                job.progress = tel.progress * 0.65;
                job.status_text = format!(
                    "Downloading ({:.1}%) · {:.1} MB/s",
                    tel.progress * 100.0,
                    tel.download_mbps
                );
                job.updated_at = unix_now();
                update_job(&job, &db, &tx, &ctx).await;

                if let Some(action) = post_download_action(
                    tel.finished,
                    settings.seed_after_install,
                    job.seed_override,
                ) {
                    if action == PostDownloadAction::StopAtComplete {
                        let _ = engine.pause(&handle).await;
                    }
                    break;
                }
                tokio::time::sleep(Duration::from_secs(1)).await;
            },
            Err(e) => {
                job.stage = InstallStage::Failed;
                job.error_message = Some(e.to_string());
                job.status_text = format!("Download failed: {e}");
                update_job(&job, &db, &tx, &ctx).await;
                return;
            }
        }
    }

    job.stage = InstallStage::VerifyingBins;
    job.progress = 0.70;
    job.status_text = "Verifying MD5/fitgirl-bins.md5".to_string();
    job.updated_at = unix_now();
    update_job(&job, &db, &tx, &ctx).await;

    let md5_rel = "MD5/fitgirl-bins.md5";
    if job.staging_dir.join(md5_rel).exists() {
        match verify_fitgirl_md5_manifest(&job.staging_dir, md5_rel) {
            Ok(report) if report.failed_files.is_empty() => {}
            Ok(report) => {
                job.stage = InstallStage::Failed;
                job.error_message = Some(report.failed_files.join(", "));
                job.status_text = "MD5 verification failed".to_string();
                update_job(&job, &db, &tx, &ctx).await;
                return;
            }
            Err(e) => {
                job.stage = InstallStage::Failed;
                job.error_message = Some(e.to_string());
                job.status_text = format!("MD5 check error: {e}");
                update_job(&job, &db, &tx, &ctx).await;
                return;
            }
        }
    }

    let game_id = format!("game-{}", unix_now());
    #[cfg(target_os = "linux")]
    let prefix_dir = {
        job.stage = InstallStage::PreparingPrefix;
        job.progress = 0.78;
        job.status_text = "Preparing CoW Wine/Proton prefix".to_string();
        job.updated_at = unix_now();
        update_job(&job, &db, &tx, &ctx).await;

        let dir = paths.prefixes_dir.join(&game_id);
        if let Err(e) = prepare_prefix(&paths.base_template_dir, &dir) {
            job.stage = InstallStage::Failed;
            job.error_message = Some(e.to_string());
            job.status_text = format!("Prefix preparation failed: {e}");
            update_job(&job, &db, &tx, &ctx).await;
            return;
        }
        dir
    };
    #[cfg(not(target_os = "linux"))]
    let prefix_dir = PathBuf::new();

    job.stage = InstallStage::UnpackingRepack;
    job.progress = 0.85;
    job.status_text = "Running headless setup.exe".to_string();
    job.updated_at = unix_now();
    update_job(&job, &db, &tx, &ctx).await;

    let setup_exe = job.staging_dir.join("setup.exe");
    if setup_exe.exists() {
        let ge_dir = {
            let g = db.lock().await;
            g.list_runners()
                .unwrap_or_default()
                .into_iter()
                .find(|r| r.kind == RunnerKind::GeProton && r.is_active)
                .map(|r| r.install_dir)
        };
        let plan = build_repack_setup_plan(
            &setup_exe,
            &job.install_dir,
            &prefix_dir,
            ge_dir.as_deref(),
            job.ram_cap_mb,
        );
        #[cfg(target_os = "windows")]
        let setup_res = tk_platform::windows::process::spawn_win32_process(
            &PathBuf::from(&plan.program),
            &plan.args,
            &plan.working_dir,
            &plan.envs,
            true,
            true,
        )
        .map(|_| ());
        #[cfg(not(target_os = "windows"))]
        let setup_res = std::process::Command::new(&plan.program)
            .args(&plan.args)
            .envs(plan.envs)
            .current_dir(&plan.working_dir)
            .status()
            .map(|_| ())
            .map_err(|e| tk_platform::PlatformError::CommandFailed(e.to_string()));
        if let Err(e) = setup_res {
            let _ = e;
            let alerts = DefenderManager::query_quarantine_alerts(&[
                job.staging_dir.as_path(),
                job.install_dir.as_path(),
            ]);
            if !alerts.is_empty() {
                let g = db.lock().await;
                let _ = tx
                    .send(UiEvent::DefenderStateLoaded {
                        status: DefenderManager::query_computer_status(),
                        exclusions: g.list_defender_exclusions().unwrap_or_default(),
                        alerts,
                    })
                    .await;
            }
        }
    }

    let seed_allowed = job.seed_override.unwrap_or(settings.seed_after_install);
    if job.auto_cleanup && !seed_allowed {
        let roots = paths.managed_cleanup_roots();
        let _ = scoped_remove_dir_all(&job.staging_dir, &roots);
    }

    job.stage = InstallStage::InstallingDependencies;
    job.progress = 0.92;
    job.status_text = "Inspecting PE imports and applying runtimes".to_string();
    job.updated_at = unix_now();
    update_job(&job, &db, &tx, &ctx).await;

    let found_exe = find_primary_game_exe(&job.install_dir);
    let (exe_path, pe_meta) = match found_exe {
        Some((p, meta)) => (p, Some(meta)),
        None => (job.install_dir.join("game.exe"), None),
    };

    #[cfg(target_os = "windows")]
    {
        let _ = tk_platform::windows::redist::scan_and_install_redist(&job.install_dir);
    }

    #[cfg(target_os = "linux")]
    if let Some(ref meta) = pe_meta {
        for rt in &meta.detected_runtimes {
            let overrides = match rt {
                tk_core::pe::DetectedRuntime::VcRedist2015To2022 => vec![
                    ("vcruntime140".to_string(), "native,builtin".to_string()),
                    ("msvcp140".to_string(), "native,builtin".to_string()),
                ],
                tk_core::pe::DetectedRuntime::DirectX9 => {
                    vec![("d3dx9_43".to_string(), "native,builtin".to_string())]
                }
                tk_core::pe::DetectedRuntime::XInput => {
                    vec![("xinput1_3".to_string(), "native,builtin".to_string())]
                }
                tk_core::pe::DetectedRuntime::MediaFoundation => {
                    vec![("mfplat".to_string(), "native,builtin".to_string())]
                }
                tk_core::pe::DetectedRuntime::XAudio => {
                    vec![("xaudio2_7".to_string(), "native,builtin".to_string())]
                }
            };
            if let Ok(dep) = install_dll_dependency(
                &prefix_dir,
                &game_id,
                rt.label(),
                DependencyKind::VcRedist,
                None,
                Vec::new(),
                overrides,
                unix_now(),
            ) {
                let g = db.lock().await;
                let _ = g.add_dependency(&dep);
            }
        }
    }

    job.stage = InstallStage::FinalizingLibrary;
    job.progress = 0.97;
    job.status_text = "Resolving Steam cover art and publishing to Library".to_string();
    job.updated_at = unix_now();
    update_job(&job, &db, &tx, &ctx).await;

    let steam_art = resolve_steam_art(&http_client, &job.title, &paths.art_dir)
        .await
        .ok()
        .flatten();

    #[cfg(target_os = "linux")]
    let cachy_runner_id = {
        let g = db.lock().await;
        g.list_runners()
            .unwrap_or_default()
            .into_iter()
            .find(|r| r.kind == RunnerKind::ProtonCachyOs && r.is_active)
            .map(|r| r.runner_id)
            .unwrap_or_else(|| "Proton-CachyOS".to_string())
    };
    #[cfg(not(target_os = "linux"))]
    let cachy_runner_id = "Native".to_string();

    let final_title = steam_art
        .as_ref()
        .map(|a| a.name.clone())
        .unwrap_or_else(|| job.title.clone());
    let steam_app_id = steam_art.as_ref().map(|a| a.app_id);
    #[cfg(target_os = "linux")]
    let linuwux_config = {
        let linuwux_rep = detect_and_patch_linuwux(&job.install_dir, &final_title, steam_app_id);
        LinuwuxConfig {
            enabled: linuwux_rep.detected,
            proton_avx: linuwux_rep.detected && linuwux_rep.is_ac_mirage,
            ..Default::default()
        }
    };
    #[cfg(not(target_os = "linux"))]
    let linuwux_config = LinuwuxConfig::default();

    let game = GameEntry {
        game_id,
        title: final_title,
        exe_path,
        install_dir: job.install_dir.clone(),
        prefix_path: prefix_dir,
        steam_app_id,
        cover_path: steam_art.as_ref().map(|a| a.cover_path.clone()),
        hero_path: steam_art.as_ref().map(|a| a.hero_path.clone()),
        runner_id: cachy_runner_id,
        fsr4_mode: if cfg!(target_os = "linux") {
            Fsr4Mode::Rdna4
        } else {
            Fsr4Mode::Off
        },
        fsr4_indicator: false,
        mlfg_upgrade: false,
        gamescope_enabled: false,
        gamescope_args: "-f -W 1920 -H 1080".to_string(),
        mangohud_enabled: false,
        mangohud_config: "fps,gpu_temp,cpu_temp,ram".to_string(),
        playtime_seconds: 0,
        last_played_at: None,
        file_version: pe_meta.and_then(|m| m.file_version),
        is_running: false,
        platform: GamePlatform::WindowsProton,
        launch_args: String::new(),
        env_vars: Vec::new(),
        gamemode_enabled: false,
        ld_preload: None,
        ld_library_path: None,
        lutris_slug: None,
        linuwux_config,
    };

    {
        let g = db.lock().await;
        let _ = g.upsert_game(&game);
        let _ = tx
            .send(UiEvent::GamesUpdated(g.list_games().unwrap_or_default()))
            .await;
    }

    job.stage = InstallStage::Completed;
    job.progress = 1.0;
    job.status_text = "Installed".to_string();
    job.updated_at = unix_now();
    update_job(&job, &db, &tx, &ctx).await;
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
