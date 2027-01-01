use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use sysinfo::System;
#[cfg(target_os = "linux")]
use tk_core::DependencyKind;
use tk_core::classifier::evaluate_system_ram_cap;
use tk_core::cleanup::safe_delete_managed_dir;
use tk_core::defender_scope::validate_defender_exclusion_path;
use tk_core::detect::detect_primary_executable;
use tk_core::hash::{parse_fitgirl_md5_file, verify_fitgirl_md5_manifest, verify_single_file_md5};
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
#[cfg(target_os = "windows")]
use tk_core::win_import::{WindowsDiscoveredGame, discover_windows_installed_games};
use tk_core::{
    AppPaths, Database, DefenderExclusionRecord, DriveSpaceInfo, Fsr4Mode, GameEntry, GamePlatform,
    GameSnapshot, InstallJob, InstallOrigin, InstallStage, LinuwuxConfig, PrefixDependency,
    RunnerEntry, RunnerKind, Settings,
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
use tk_platform::runners::{discover_proton_runners, download_runner};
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
        #[allow(dead_code)]
        selected_packs: Vec<String>,
        add_defender_exclusions: bool,
    },
    ScanExistingGameFolder {
        folder: PathBuf,
    },
    DiscoverSteamGames,
    ResolveSteamAppMetadata {
        app_id: u32,
    },
    ScanLocalFolderPreview {
        folder: PathBuf,
    },
    AddSteamGame {
        app_id: u32,
        title: String,
        install_dir: PathBuf,
        exe_path: Option<PathBuf>,
        launch_args: String,
    },
    AddLocalGame {
        folder: PathBuf,
        exe_path: PathBuf,
        title: Option<String>,
        steam_app_id: Option<u32>,
        launch_args: String,
    },
    StopGame {
        game_id: String,
    },
    RefreshGameSteamArt {
        game_id: String,
        app_id: u32,
    },
    RemoveGameEntryOnly {
        game_id: String,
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
    RetryJob {
        job_id: String,
    },
    DismissJob {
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
    QuickDeleteGame {
        game_id: String,
        delete_disk_files: bool,
    },
    UninstallGameKeepMetadata {
        game_id: String,
    },
    ReinstallGame {
        game_id: String,
    },
    #[cfg(target_os = "windows")]
    DiscoverWindowsGames,
    #[cfg(target_os = "windows")]
    ImportWindowsGames {
        items: Vec<WindowsDiscoveredGame>,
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
    ClearTemporaryDownloads,
}

#[allow(clippy::large_enum_variant)]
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
    AchievementsLoaded {
        game_id: String,
        achievements: Vec<tk_core::achievements::UnlockedAchievement>,
    },
    AchievementUnlocked {
        game_id: String,
        game_title: String,
        achievement: tk_core::achievements::UnlockedAchievement,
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
    #[cfg(target_os = "windows")]
    WindowsGamesDiscovered(Vec<WindowsDiscoveredGame>),
    DefenderStateLoaded {
        status: DefenderComputerStatus,
        exclusions: Vec<DefenderExclusionRecord>,
        alerts: Vec<QuarantineAlert>,
    },
    LaunchFailed {
        game_id: String,
        error: String,
    },
    LaunchCleared {
        game_id: String,
    },
    ExitForLaunchedGame,
    #[cfg(target_os = "linux")]
    CpuidAuditLoaded {
        report: CpuidAuditReport,
        linuwux_version: Option<String>,
        umip_cmd: String,
    },
    SteamGamesDiscovered(Vec<tk_core::steam_import::InstalledSteamGame>),
    SteamAppMetadataResolved(Option<tk_core::steam::SteamArt>),
    LocalFolderScanned {
        folder: PathBuf,
        exe_path: Option<PathBuf>,
        steam_app_id: Option<u32>,
        title: String,
    },
}

pub struct BackendHandle {
    pub cmd_tx: mpsc::Sender<BackendCommand>,
    pub event_rx: std::sync::Mutex<mpsc::Receiver<UiEvent>>,
    pub rt_handle: tokio::runtime::Handle,
    pub(crate) updates: crate::updates::Handle,
}

pub fn spawn_backend(ctx: egui::Context) -> BackendHandle {
    let (cmd_tx, mut cmd_rx) = mpsc::channel::<BackendCommand>(64);
    let (event_tx, event_rx) = mpsc::channel::<UiEvent>(128);
    let (rt_tx, rt_rx) = std::sync::mpsc::sync_channel::<tokio::runtime::Handle>(1);
    let (updates, updater) = crate::updates::channel(ctx.clone());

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
                tokio::spawn(updater.run(
                    settings.auto_check_updates,
                    paths.updates_dir.clone(),
                    paths.data_dir.clone(),
                ));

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
                    #[cfg(target_os = "linux")]
                    {
                        let existing = guard.list_runners().unwrap_or_default();
                        for mut d in discover_proton_runners(&paths.runners_dir) {
                            let already = existing.iter().find(|r| {
                                r.install_dir == d.install_dir || r.runner_id == d.runner_id
                            });
                            if already.is_none() {
                                if existing.iter().any(|r| r.kind == d.kind && r.is_active) {
                                    d.is_active = false;
                                }
                                let _ = guard.upsert_runner(&d);
                            }
                        }
                    }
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
                            let hero_high_res = is_high_res_banner(game.hero_path.as_deref());
                            if !hero_high_res && game.hero_path.is_some() {
                                game.hero_path = None;
                            }
                            if !is_high_res_banner(game.banner_path.as_deref()) {
                                if hero_high_res {
                                    game.banner_path = game.hero_path.clone();
                                    let g = db_art.lock().await;
                                    if g.upsert_game(&game).is_ok() {
                                        updated_local = true;
                                    }
                                } else {
                                    game.banner_path = None;
                                }
                            }
                            let cover_missing = game
                                .cover_path
                                .as_deref()
                                .is_none_or(|p| !p.exists() || std::fs::metadata(p).is_ok_and(|m| m.len() == 0));
                            let banner_missing = !is_high_res_banner(game.banner_path.as_deref());
                            let still_needs_vertical = cover_missing
                                || banner_missing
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
                            let had_existing_cover = game
                                .cover_path
                                .as_deref()
                                .is_some_and(|p| p.exists() && std::fs::metadata(p).is_ok_and(|m| m.len() > 0));
                            let resolved_art = if let Some(aid) = game.steam_app_id {
                                match tk_core::steam::resolve_steam_art_by_appid(
                                    &http_art, aid, &art_dir,
                                )
                                .await
                                .ok()
                                .flatten()
                                {
                                    Some(a) => Some(a),
                                    None => resolve_steam_art(&http_art, &game.title, &art_dir)
                                        .await
                                        .ok()
                                        .flatten(),
                                }
                            } else {
                                resolve_steam_art(&http_art, &game.title, &art_dir)
                                    .await
                                    .ok()
                                    .flatten()
                            };
                            if let Some(art) = resolved_art {
                                let mut changed = false;
                                if art.cover_path.exists()
                                    && (!had_existing_cover || !is_landscape_image(&art.cover_path))
                                {
                                    if game.steam_app_id.is_none() {
                                        game.steam_app_id = Some(art.app_id);
                                    }
                                    game.cover_path = Some(art.cover_path);
                                    changed = true;
                                }
                                if is_high_res_banner(Some(&art.hero_path)) {
                                    if !is_high_res_banner(game.hero_path.as_deref()) {
                                        game.hero_path = Some(art.hero_path.clone());
                                        changed = true;
                                    }
                                    if !is_high_res_banner(game.banner_path.as_deref()) {
                                        game.banner_path = Some(art.hero_path);
                                        changed = true;
                                    }
                                }
                                if changed {
                                    let g = db_art.lock().await;
                                    if g.upsert_game(&game).is_ok() {
                                        updated_steam = true;
                                    }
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

                type RunningSessionsMap = Arc<
                    Mutex<
                        HashMap<
                            String,
                            (
                                tk_platform::game_process::RunningGameHandle,
                                tokio::sync::mpsc::Sender<()>,
                            ),
                        >,
                    >,
                >;
                let running_sessions: RunningSessionsMap = Arc::new(Mutex::new(HashMap::new()));

                // Background 2-second telemetry & live process polling task
                let db_tel = Arc::clone(&db);
                let tx_tel = event_tx.clone();
                let ctx_tel = ctx.clone();
                let paths_tel = paths.clone();
                let sessions_tel = Arc::clone(&running_sessions);
                tokio::spawn(async move {
                    let mut sys = System::new().ok();
                    let mut awake_guard = tk_platform::awake::ScreenAwakeGuard::new();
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

                        let (mut running_ids, total_ram_mb, avail_ram_mb, cpu_usage_pct) =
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
                        {
                            let guard = sessions_tel.lock().await;
                            for gid in guard.keys() {
                                running_ids.insert(gid.clone());
                            }
                        }

                        if !running_ids.is_empty() {
                            let guard = db_tel.lock().await;
                            for mut game in games {
                                if running_ids.contains(&game.game_id) {
                                    game.playtime_seconds += 2;
                                    let _ = guard.upsert_game(&game);
                                }
                            }
                        }

                        let (has_active_job, live_dl_mbps, live_write_mbps, live_ul_mbps) = {
                            let guard = db_tel.lock().await;
                            let jobs = guard.list_jobs().unwrap_or_default();
                            let active = jobs.iter().any(|j| {
                                matches!(
                                    j.stage,
                                    InstallStage::Pending
                                        | InstallStage::Downloading
                                        | InstallStage::VerifyingBins
                                        | InstallStage::PreparingPrefix
                                        | InstallStage::UnpackingRepack
                                        | InstallStage::InstallingDependencies
                                        | InstallStage::FinalizingLibrary
                                )
                            });
                            let dl: f32 = jobs
                                .iter()
                                .filter(|j| j.stage == InstallStage::Downloading)
                                .map(|j| j.download_mbps)
                                .sum();
                            let wr: f32 = jobs
                                .iter()
                                .filter(|j| {
                                    matches!(
                                        j.stage,
                                        InstallStage::VerifyingBins | InstallStage::UnpackingRepack
                                    )
                                })
                                .map(|j| j.download_mbps)
                                .sum();
                            let ul: f32 = jobs
                                .iter()
                                .filter(|j| j.stage == InstallStage::Downloading)
                                .map(|j| j.upload_mbps)
                                .sum();
                            (active, dl, wr, ul)
                        };
                        awake_guard.set_active(settings_now.keep_screen_awake && has_active_job);

                        let drives = query_drive_spaces(&[
                            settings_now.default_install_dir.as_path(),
                            settings_now.default_staging_dir.as_path(),
                        ]);

                        let _ = tx_tel
                            .send(UiEvent::TelemetryTick {
                                download_mbps: crate::widgets::install_verbs::sanitize_mbps(live_dl_mbps),
                                write_mbps: crate::widgets::install_verbs::sanitize_mbps(live_write_mbps),
                                upload_mbps: crate::widgets::install_verbs::sanitize_mbps(live_ul_mbps),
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
                let active_torrents: Arc<Mutex<HashMap<String, usize>>> =
                    Arc::new(Mutex::new(HashMap::new()));
                let active_child_pids: Arc<Mutex<HashMap<String, u32>>> =
                    Arc::new(Mutex::new(HashMap::new()));

                #[cfg(target_os = "windows")]
                if settings.prompt_windows_import {
                    let existing = {
                        let g = db.lock().await;
                        g.list_games().unwrap_or_default()
                    };
                    let tx_w = event_tx.clone();
                    let ctx_w = ctx.clone();
                    tokio::spawn(async move {
                        let found = tokio::task::spawn_blocking(move || {
                            discover_windows_installed_games(&existing)
                        })
                        .await
                        .unwrap_or_default();
                        if !found.is_empty() {
                            let _ = tx_w.send(UiEvent::WindowsGamesDiscovered(found)).await;
                            ctx_w.request_repaint();
                        }
                    });
                }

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
                            selected_packs,
                            add_defender_exclusions,
                        } => {
                            if add_defender_exclusions {
                                let _ = set_defender_exclusion(&staging_dir, true);
                                let _ = set_defender_exclusion(&install_dir, true);
                            }
                            let now = unix_now();
                            let job_id = format!("job-{now}");
                            let created_install_dir = !install_dir.exists();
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
                                created_prefix_path: None,
                                created_install_dir,
                                downloaded_bytes: 0,
                                total_bytes: 0,
                                download_mbps: 0.0,
                                upload_mbps: 0.0,
                                eta_seconds: None,
                                verified_archives: 0,
                                total_archives: 0,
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
                            let at = Arc::clone(&active_torrents);
                            let ap = Arc::clone(&active_child_pids);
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
                                    at,
                                    ap,
                                    None,
                                    selected_packs,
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
                                        let game_dir = if folder.is_file() {
                                            folder.parent().unwrap_or(&folder).to_path_buf()
                                        } else {
                                            folder.clone()
                                        };
                                        let exe_path = detected.path;
                                        let platform = detected.platform;
                                        let pe_meta = detected.pe_metadata;
                                        let fallback_title = game_dir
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
                                                &game_dir,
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
                                            install_dir: game_dir,
                                            prefix_path: prefix_dir.clone(),
                                            steam_app_id,
                                            cover_path: steam_art
                                                .as_ref()
                                                .map(|a| a.cover_path.clone()),
                                            hero_path: steam_art
                                                .as_ref()
                                                .map(|a| a.hero_path.clone()),
                                            banner_path: steam_art
                                                .as_ref()
                                                .map(|a| a.hero_path.clone())
                                                .filter(|p| p.exists()),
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
                                            install_origin: InstallOrigin::Imported,
                                            created_prefix_path: if prefix_dir
                                                .as_os_str()
                                                .is_empty()
                                            {
                                                None
                                            } else {
                                                Some(prefix_dir.clone())
                                            },
                                            created_shortcut_path: None,
                                            staging_path: None,
                                            working_dir: None,
                                            is_uninstalled: false,
                                            source_uri: None,
                                            cached_torrent_path: None,
                                            selected_packs: Vec::new(),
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
                            if let Some(pid) = active_child_pids.lock().await.remove(&job_id) {
                                kill_process_tree(pid);
                            }
                            if let Some(tid) = active_torrents.lock().await.remove(&job_id)
                                && let Some(ref engine) = torrent_engine
                            {
                                let _ = engine.delete_torrent(tid, true).await;
                            }
                            let g = db.lock().await;
                            let job_opt = g
                                .list_jobs()
                                .unwrap_or_default()
                                .into_iter()
                                .find(|j| j.job_id == job_id);
                            if let Some(job) = job_opt {
                                let settings = g
                                    .load_settings(Settings::with_defaults(
                                        paths.default_games_dir.clone(),
                                        paths.staging_dir.clone(),
                                    ))
                                    .unwrap_or_else(|_| {
                                        Settings::with_defaults(
                                            paths.default_games_dir.clone(),
                                            paths.staging_dir.clone(),
                                        )
                                    });
                                let roots = paths
                                    .managed_cleanup_roots_with_games(&settings.default_install_dir);
                                if job.created_install_dir {
                                    let _ = safe_delete_managed_dir(&job.install_dir, &roots);
                                }
                                if let Some(ref pfx) = job.created_prefix_path {
                                    let _ = safe_delete_managed_dir(pfx, &roots);
                                }
                                cleanup_job_staging_and_torrents(
                                    &job,
                                    &paths,
                                    &settings,
                                    &active_torrents,
                                    &torrent_engine,
                                )
                                .await;
                                let _ = g.remove_defender_exclusions_by_owner(&job_id);
                                let _ = g.delete_job(&job_id);
                                let games = g.list_games().unwrap_or_default();
                                let _ = event_tx
                                    .send(UiEvent::JobsUpdated(g.list_jobs().unwrap_or_default()))
                                    .await;
                                drop(g);
                                let stats = compute_prefix_stats(&paths, &games);
                                let _ = event_tx.send(UiEvent::PrefixStatsLoaded(stats)).await;
                                let _ = event_tx
                                    .send(UiEvent::Toast("Install cancelled and temporary files removed".to_string()))
                                    .await;
                                ctx.request_repaint();
                            }
                        }
                        BackendCommand::DismissJob { job_id } => {
                            let g = db.lock().await;
                            let _ = g.remove_defender_exclusions_by_owner(&job_id);
                            let _ = g.delete_job(&job_id);
                            let _ = event_tx
                                .send(UiEvent::JobsUpdated(g.list_jobs().unwrap_or_default()))
                                .await;
                            ctx.request_repaint();
                        }
                        BackendCommand::RetryJob { job_id } => {
                            let job_opt = {
                                let g = db.lock().await;
                                g.list_jobs()
                                    .unwrap_or_default()
                                    .into_iter()
                                    .find(|j| j.job_id == job_id)
                            };
                            if let Some(mut job) = job_opt {
                                if let Some(tid) = active_torrents.lock().await.remove(&job_id)
                                    && let Some(ref engine) = torrent_engine
                                {
                                    let _ = engine.delete_torrent(tid, false).await;
                                }
                                let has_staged_setup = job.staging_dir.exists()
                                    && find_file_named(&job.staging_dir, "setup.exe", 3).is_some();
                                job.error_message = None;
                                job.download_mbps = 0.0;
                                job.upload_mbps = 0.0;
                                job.eta_seconds = None;
                                job.updated_at = unix_now();
                                if has_staged_setup {
                                    job.stage = InstallStage::VerifyingBins;
    job.download_mbps = 0.0;
    job.upload_mbps = 0.0;
    job.eta_seconds = None;
                                    job.progress = 0.65;
                                    job.status_text = "Resuming from verification".to_string();
                                } else {
                                    job.stage = InstallStage::Downloading;
                                    job.progress = 0.0;
                                    job.status_text = "Retrying download".to_string();
                                }
                                {
                                    let g = db.lock().await;
                                    let _ = g.upsert_job(&job);
                                    let _ = event_tx
                                        .send(UiEvent::JobsUpdated(
                                            g.list_jobs().unwrap_or_default(),
                                        ))
                                        .await;
                                }
                                ctx.request_repaint();

                                let cancel_flag =
                                    Arc::new(std::sync::atomic::AtomicBool::new(false));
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
                                let at = Arc::clone(&active_torrents);
                                let ap = Arc::clone(&active_child_pids);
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
                                        at,
                                        ap,
                                        None,
                                        Vec::new(),
                                    )
                                    .await;
                                });
                            }
                        }
                        BackendCommand::ClearTemporaryDownloads => {
                            let (active_staging, games) = {
                                let g = db.lock().await;
                                let active: HashSet<PathBuf> = g
                                    .list_jobs()
                                    .unwrap_or_default()
                                    .into_iter()
                                    .filter(|j| {
                                        matches!(
                                            j.stage,
                                            InstallStage::Pending
                                                | InstallStage::Downloading
                                                | InstallStage::VerifyingBins
                                                | InstallStage::PreparingPrefix
                                                | InstallStage::UnpackingRepack
                                                | InstallStage::InstallingDependencies
                                                | InstallStage::FinalizingLibrary
                                                | InstallStage::Paused
                                        )
                                    })
                                    .map(|j| j.staging_dir)
                                    .collect();
                                let games = g.list_games().unwrap_or_default();
                                (active, games)
                            };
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
    let roots = paths.managed_cleanup_roots_with_games(&settings.default_install_dir);
                            let mut freed = 0u64;
                            if let Ok(entries) = std::fs::read_dir(&paths.staging_dir) {
                                for entry in entries.flatten() {
                                    let p = entry.path();
                                    if active_staging.contains(&p) {
                                        continue;
                                    }
                                    freed += dir_size_bytes(&p);
                                    let _ = safe_delete_managed_dir(&p, &roots);
                                }
                            }
                            let stats = compute_prefix_stats(&paths, &games);
                            let _ = event_tx.send(UiEvent::PrefixStatsLoaded(stats)).await;
                            let _ = event_tx
                                .send(UiEvent::Toast(format!(
                                    "Cleared {} of temporary downloads",
                                    tk_core::classifier::format_bytes(freed)
                                )))
                                .await;
                            ctx.request_repaint();
                        }
                        BackendCommand::QuickDeleteGame {
                            game_id,
                            delete_disk_files,
                        } => {
                            let db_c = Arc::clone(&db);
                            let tx = event_tx.clone();
                            let ctx_c = ctx.clone();
                            let p = paths.clone();
                            tokio::spawn(async move {
                                quick_delete_game(
                                    &game_id,
                                    delete_disk_files,
                                    &db_c,
                                    &p,
                                    &tx,
                                    &ctx_c,
                                )
                                .await;
                            });
                        }
                        BackendCommand::UninstallGameKeepMetadata { game_id } => {
                            let db_c = Arc::clone(&db);
                            let tx = event_tx.clone();
                            let ctx_c = ctx.clone();
                            let p = paths.clone();
                            tokio::spawn(async move {
                                uninstall_game_keep_metadata_task(
                                    &game_id,
                                    &db_c,
                                    &p,
                                    &tx,
                                    &ctx_c,
                                )
                                .await;
                            });
                        }
                        BackendCommand::ReinstallGame { game_id } => {
                            let db_c = Arc::clone(&db);
                            let tx = event_tx.clone();
                            let ctx_c = ctx.clone();
                            let te = torrent_engine.clone();
                            let client = http_client.clone();
                            let p = paths.clone();
                            let jf = Arc::clone(&job_flags);
                            let at = Arc::clone(&active_torrents);
                            let ap = Arc::clone(&active_child_pids);
                            tokio::spawn(async move {
                                reinstall_game_task(
                                    &game_id,
                                    db_c,
                                    tx,
                                    ctx_c,
                                    te,
                                    client,
                                    p,
                                    jf,
                                    at,
                                    ap,
                                )
                                .await;
                            });
                        }
                        #[cfg(target_os = "windows")]
                        BackendCommand::DiscoverWindowsGames => {
                            let existing = {
                                let g = db.lock().await;
                                g.list_games().unwrap_or_default()
                            };
                            let tx = event_tx.clone();
                            let ctx_c = ctx.clone();
                            tokio::spawn(async move {
                                let found = tokio::task::spawn_blocking(move || {
                                    discover_windows_installed_games(&existing)
                                })
                                .await
                                .unwrap_or_default();
                                let _ = tx.send(UiEvent::WindowsGamesDiscovered(found)).await;
                                ctx_c.request_repaint();
                            });
                        }
                        #[cfg(target_os = "windows")]
                        BackendCommand::ImportWindowsGames { items } => {
                            let db_c = Arc::clone(&db);
                            let tx = event_tx.clone();
                            let ctx_c = ctx.clone();
                            let http_c = http_client.clone();
                            let art_dir = paths.art_dir.clone();
                            tokio::spawn(async move {
                                let mut imported = Vec::new();
                                {
                                    let g = db_c.lock().await;
                                    for (idx, item) in items.into_iter().enumerate() {
                                        let game_id = format!("win-{}-{idx}", unix_now());
                                        let entry = GameEntry {
                                            game_id,
                                            title: item.title,
                                            exe_path: item.exe_path,
                                            install_dir: item.install_dir,
                                            prefix_path: PathBuf::new(),
                                            steam_app_id: None,
                                            cover_path: None,
                                            hero_path: None,
                                            banner_path: None,
                                            runner_id: "Native".to_string(),
                                            fsr4_mode: Fsr4Mode::Off,
                                            fsr4_indicator: false,
                                            mlfg_upgrade: false,
                                            gamescope_enabled: false,
                                            gamescope_args: String::new(),
                                            mangohud_enabled: false,
                                            mangohud_config: String::new(),
                                            playtime_seconds: 0,
                                            last_played_at: None,
                                            file_version: None,
                                            is_running: false,
                                            platform: GamePlatform::WindowsProton,
                                            launch_args: item.launch_args,
                                            env_vars: Vec::new(),
                                            gamemode_enabled: false,
                                            ld_preload: None,
                                            ld_library_path: None,
                                            lutris_slug: None,
                                            linuwux_config: LinuwuxConfig::default(),
                                            install_origin: InstallOrigin::Imported,
                                            created_prefix_path: None,
                                            created_shortcut_path: item.shortcut_path,
                                            staging_path: None,
                                            working_dir: None,
                                            is_uninstalled: false,
                                            source_uri: None,
                                            cached_torrent_path: None,
                                            selected_packs: Vec::new(),
                                        };
                                        if g.upsert_game(&entry).is_ok() {
                                            imported.push(entry);
                                        }
                                    }
                                    let _ = tx
                                        .send(UiEvent::GamesUpdated(
                                            g.list_games().unwrap_or_default(),
                                        ))
                                        .await;
                                    let _ = tx
                                        .send(UiEvent::Toast(format!(
                                            "Imported {} installed game(s)",
                                            imported.len()
                                        )))
                                        .await;
                                    ctx_c.request_repaint();
                                }

                                let mut updated_art = false;
                                for mut entry in imported {
                                    if let Ok(Some(art)) =
                                        resolve_steam_art(&http_c, &entry.title, &art_dir).await
                                    {
                                        entry.steam_app_id = Some(art.app_id);
                                        if art.cover_path.exists() {
                                            entry.cover_path = Some(art.cover_path);
                                        }
                                        if art.hero_path.exists() {
                                            entry.hero_path = Some(art.hero_path);
                                        }
                                        let g = db_c.lock().await;
                                        if g.upsert_game(&entry).is_ok() {
                                            updated_art = true;
                                        }
                                    }
                                }
                                if updated_art {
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
                            let message = match g.save_settings(&s) {
                                Ok(()) => "Settings saved".to_owned(),
                                Err(err) => format!("Could not save settings: {err}"),
                            };
                            let _ = event_tx.send(UiEvent::Toast(message)).await;
                            ctx.request_repaint();
                        }
                        BackendCommand::DiscoverSteamGames => {
                            let tx = event_tx.clone();
                            let ctx_c = ctx.clone();
                            tokio::spawn(async move {
                                let games = tokio::task::spawn_blocking(
                                    tk_core::steam_import::discover_installed_steam_games,
                                )
                                .await
                                .unwrap_or_default();
                                let _ = tx.send(UiEvent::SteamGamesDiscovered(games)).await;
                                ctx_c.request_repaint();
                            });
                        }
                        BackendCommand::ResolveSteamAppMetadata { app_id } => {
                            let tx = event_tx.clone();
                            let ctx_c = ctx.clone();
                            let client = http_client.clone();
                            let art_dir = paths.art_dir.clone();
                            tokio::spawn(async move {
                                let art = tk_core::steam::resolve_steam_art_by_appid(
                                    &client, app_id, &art_dir,
                                )
                                .await
                                .ok()
                                .flatten();
                                let _ = tx.send(UiEvent::SteamAppMetadataResolved(art)).await;
                                ctx_c.request_repaint();
                            });
                        }
                        BackendCommand::ScanLocalFolderPreview { folder } => {
                            let tx = event_tx.clone();
                            let ctx_c = ctx.clone();
                            tokio::spawn(async move {
                                let folder_c = folder.clone();
                                let (exe_path, steam_app_id, title) =
                                    tokio::task::spawn_blocking(move || {
                                        let detected = detect_primary_executable(&folder_c);
                                        let exe = detected.as_ref().map(|d| d.path.clone());
                                        let appid =
                                            tk_core::steam_import::detect_local_steam_appid(
                                                &folder_c,
                                            );
                                        let dir_name = if folder_c.is_file() {
                                            folder_c
                                                .parent()
                                                .and_then(|p| p.file_name())
                                                .and_then(|n| n.to_str())
                                                .unwrap_or("Imported Game")
                                        } else {
                                            folder_c
                                                .file_name()
                                                .and_then(|n| n.to_str())
                                                .unwrap_or("Imported Game")
                                        };
                                        let title = detected
                                            .as_ref()
                                            .and_then(|d| d.pe_metadata.as_ref())
                                            .and_then(|m| m.product_name.clone())
                                            .unwrap_or_else(|| dir_name.to_string());
                                        (exe, appid, title)
                                    })
                                    .await
                                    .unwrap_or((None, None, "Imported Game".to_string()));
                                let _ = tx
                                    .send(UiEvent::LocalFolderScanned {
                                        folder,
                                        exe_path,
                                        steam_app_id,
                                        title,
                                    })
                                    .await;
                                ctx_c.request_repaint();
                            });
                        }
                        BackendCommand::AddSteamGame {
                            app_id,
                            title,
                            install_dir,
                            exe_path,
                            launch_args,
                        } => {
                            let db_c = Arc::clone(&db);
                            let tx = event_tx.clone();
                            let ctx_c = ctx.clone();
                            let client = http_client.clone();
                            let p = paths.clone();
                            tokio::spawn(async move {
                                let mut steam_art = tk_core::steam::resolve_steam_art_by_appid(
                                    &client, app_id, &p.art_dir,
                                )
                                .await
                                .ok()
                                .flatten();
                                if steam_art.is_none() && !title.trim().is_empty() {
                                    steam_art = resolve_steam_art(&client, &title, &p.art_dir)
                                        .await
                                        .ok()
                                        .flatten();
                                }
                                let final_title = if title.trim().is_empty() {
                                    steam_art
                                        .as_ref()
                                        .map(|a| a.name.clone())
                                        .unwrap_or_else(|| format!("Steam App {app_id}"))
                                } else {
                                    title
                                };
                                let resolved_exe = exe_path.unwrap_or_default();
                                let working_dir = resolved_exe
                                    .parent()
                                    .filter(|p| !p.as_os_str().is_empty())
                                    .map(PathBuf::from)
                                    .or_else(|| {
                                        (!install_dir.as_os_str().is_empty())
                                            .then(|| install_dir.clone())
                                    });
                                let platform = if cfg!(target_os = "linux")
                                    && !resolved_exe.as_os_str().is_empty()
                                    && resolved_exe
                                        .extension()
                                        .is_none_or(|e| !e.eq_ignore_ascii_case("exe"))
                                {
                                    GamePlatform::LinuxNative
                                } else {
                                    GamePlatform::WindowsProton
                                };
                                let game = GameEntry {
                                    game_id: format!("steam-{app_id}-{}", unix_now()),
                                    title: final_title.clone(),
                                    exe_path: resolved_exe,
                                    install_dir,
                                    prefix_path: PathBuf::new(),
                                    steam_app_id: Some(app_id),
                                    cover_path: steam_art.as_ref().map(|a| a.cover_path.clone()),
                                    hero_path: steam_art.as_ref().map(|a| a.hero_path.clone()),
                                    banner_path: steam_art
                                        .as_ref()
                                        .map(|a| a.hero_path.clone())
                                        .filter(|p| p.exists()),
                                    runner_id: if cfg!(target_os = "windows") {
                                        "Native".to_string()
                                    } else {
                                        "Steam".to_string()
                                    },
                                    fsr4_mode: Fsr4Mode::Off,
                                    fsr4_indicator: false,
                                    mlfg_upgrade: false,
                                    gamescope_enabled: false,
                                    gamescope_args: "-f -W 1920 -H 1080".to_string(),
                                    mangohud_enabled: false,
                                    mangohud_config: "fps,gpu_temp,cpu_temp,ram".to_string(),
                                    playtime_seconds: 0,
                                    last_played_at: None,
                                    file_version: None,
                                    is_running: false,
                                    platform,
                                    launch_args,
                                    env_vars: Vec::new(),
                                    gamemode_enabled: false,
                                    ld_preload: None,
                                    ld_library_path: None,
                                    lutris_slug: None,
                                    linuwux_config: LinuwuxConfig::default(),
                                    install_origin: InstallOrigin::Steam,
                                    created_prefix_path: None,
                                    created_shortcut_path: None,
                                    staging_path: None,
                                    working_dir,
                                    is_uninstalled: false,
                                    source_uri: None,
                                    cached_torrent_path: None,
                                    selected_packs: Vec::new(),
                                };
                                let g = db_c.lock().await;
                                if let Err(e) = g.upsert_game(&game) {
                                    let _ = tx
                                        .send(UiEvent::Toast(format!("Failed to add Steam game: {e}")))
                                        .await;
                                } else {
                                    let _ = tx
                                        .send(UiEvent::GamesUpdated(
                                            g.list_games().unwrap_or_default(),
                                        ))
                                        .await;
                                    let _ = tx
                                        .send(UiEvent::Toast(format!("Added {final_title}")))
                                        .await;
                                }
                                ctx_c.request_repaint();
                            });
                        }
                        BackendCommand::AddLocalGame {
                            folder,
                            exe_path,
                            title,
                            steam_app_id,
                            launch_args,
                        } => {
                            let db_c = Arc::clone(&db);
                            let tx = event_tx.clone();
                            let ctx_c = ctx.clone();
                            let client = http_client.clone();
                            let p = paths.clone();
                            tokio::spawn(async move {
                                let game_dir = if folder.as_os_str().is_empty() {
                                    exe_path
                                        .parent()
                                        .unwrap_or_else(|| std::path::Path::new("."))
                                        .to_path_buf()
                                } else if folder.is_file() {
                                    folder.parent().unwrap_or(&folder).to_path_buf()
                                } else {
                                    folder
                                };
                                let detected = detect_primary_executable(&exe_path)
                                    .or_else(|| detect_primary_executable(&game_dir));
                                let final_exe = if exe_path.as_os_str().is_empty() {
                                    detected
                                        .as_ref()
                                        .map(|d| d.path.clone())
                                        .unwrap_or_else(|| game_dir.join("game.exe"))
                                } else {
                                    exe_path
                                };
                                let platform = if cfg!(target_os = "linux")
                                    && final_exe
                                        .extension()
                                        .is_none_or(|e| !e.eq_ignore_ascii_case("exe"))
                                {
                                    GamePlatform::LinuxNative
                                } else {
                                    GamePlatform::WindowsProton
                                };
                                let fallback_title = title
                                    .filter(|t| !t.trim().is_empty())
                                    .or_else(|| {
                                        detected
                                            .as_ref()
                                            .and_then(|d| d.pe_metadata.as_ref())
                                            .and_then(|m| m.product_name.clone())
                                    })
                                    .unwrap_or_else(|| {
                                        game_dir
                                            .file_name()
                                            .and_then(|n| n.to_str())
                                            .unwrap_or("Imported Game")
                                            .to_string()
                                    });
                                let detected_appid = steam_app_id.or_else(|| {
                                    tk_core::steam_import::detect_local_steam_appid(&game_dir)
                                });
                                let mut steam_art = if let Some(aid) = detected_appid {
                                    tk_core::steam::resolve_steam_art_by_appid(
                                        &client, aid, &p.art_dir,
                                    )
                                    .await
                                    .ok()
                                    .flatten()
                                } else {
                                    None
                                };
                                if steam_art.is_none() {
                                    steam_art =
                                        resolve_steam_art(&client, &fallback_title, &p.art_dir)
                                            .await
                                            .ok()
                                            .flatten();
                                }
                                let final_title = steam_art
                                    .as_ref()
                                    .map(|a| a.name.clone())
                                    .unwrap_or(fallback_title);
                                let final_appid =
                                    detected_appid.or_else(|| steam_art.as_ref().map(|a| a.app_id));
                                let game_id = format!("game-{}", unix_now());
                                #[cfg(target_os = "linux")]
                                let prefix_dir = if platform == GamePlatform::WindowsProton {
                                    let d = p.prefixes_dir.join(&game_id);
                                    let _ = prepare_prefix(&p.base_template_dir, &d);
                                    d
                                } else {
                                    PathBuf::new()
                                };
                                #[cfg(not(target_os = "linux"))]
                                let prefix_dir = PathBuf::new();
                                #[cfg(target_os = "linux")]
                                let linuwux_config = {
                                    let linuwux_rep = detect_and_patch_linuwux(
                                        &game_dir,
                                        &final_title,
                                        final_appid,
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
                                            r.kind == RunnerKind::ProtonCachyOs && r.is_active
                                        })
                                        .map(|r| r.runner_id)
                                        .unwrap_or_else(|| "Proton-CachyOS".to_string())
                                } else {
                                    String::new()
                                };
                                #[cfg(not(target_os = "linux"))]
                                let runner_id = "Native".to_string();

                                let working_dir = final_exe
                                    .parent()
                                    .filter(|p| !p.as_os_str().is_empty())
                                    .map(PathBuf::from)
                                    .or_else(|| Some(game_dir.clone()));

                                let game = GameEntry {
                                    game_id,
                                    title: final_title.clone(),
                                    exe_path: final_exe,
                                    install_dir: game_dir,
                                    prefix_path: prefix_dir.clone(),
                                    steam_app_id: final_appid,
                                    cover_path: steam_art.as_ref().map(|a| a.cover_path.clone()),
                                    hero_path: steam_art.as_ref().map(|a| a.hero_path.clone()),
                                    banner_path: steam_art
                                        .as_ref()
                                        .map(|a| a.hero_path.clone())
                                        .filter(|p| p.exists()),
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
                                    mangohud_config: "fps,gpu_temp,cpu_temp,ram".to_string(),
                                    playtime_seconds: 0,
                                    last_played_at: None,
                                    file_version: detected
                                        .and_then(|d| d.pe_metadata)
                                        .and_then(|m| m.file_version),
                                    is_running: false,
                                    platform,
                                    launch_args,
                                    env_vars: Vec::new(),
                                    gamemode_enabled: false,
                                    ld_preload: None,
                                    ld_library_path: None,
                                    lutris_slug: None,
                                    linuwux_config,
                                    install_origin: InstallOrigin::Imported,
                                    created_prefix_path: if prefix_dir.as_os_str().is_empty() {
                                        None
                                    } else {
                                        Some(prefix_dir)
                                    },
                                    created_shortcut_path: None,
                                    staging_path: None,
                                    working_dir,
                                    is_uninstalled: false,
                                    source_uri: None,
                                    cached_torrent_path: None,
                                    selected_packs: Vec::new(),
                                };
                                if let Err(e) = g.upsert_game(&game) {
                                    let _ = tx
                                        .send(UiEvent::Toast(format!("Failed to add game: {e}")))
                                        .await;
                                } else {
                                    let _ = tx
                                        .send(UiEvent::GamesUpdated(
                                            g.list_games().unwrap_or_default(),
                                        ))
                                        .await;
                                    let _ = tx
                                        .send(UiEvent::Toast(format!("Added {final_title}")))
                                        .await;
                                }
                                ctx_c.request_repaint();
                            });
                        }
                        BackendCommand::RefreshGameSteamArt { game_id, app_id } => {
                            let db_c = Arc::clone(&db);
                            let tx = event_tx.clone();
                            let ctx_c = ctx.clone();
                            let client = http_client.clone();
                            let art_dir = paths.art_dir.clone();
                            tokio::spawn(async move {
                                if let Ok(Some(art)) = tk_core::steam::resolve_steam_art_by_appid(
                                    &client, app_id, &art_dir,
                                )
                                .await
                                {
                                    let g = db_c.lock().await;
                                    if let Some(mut entry) = g
                                        .list_games()
                                        .unwrap_or_default()
                                        .into_iter()
                                        .find(|x| x.game_id == game_id)
                                    {
                                        entry.steam_app_id = Some(app_id);
                                        entry.cover_path = Some(art.cover_path);
                                        entry.hero_path = Some(art.hero_path);
                                        let _ = g.upsert_game(&entry);
                                        let _ = tx
                                            .send(UiEvent::GamesUpdated(
                                                g.list_games().unwrap_or_default(),
                                            ))
                                            .await;
                                        ctx_c.request_repaint();
                                    }
                                }
                            });
                        }
                        BackendCommand::RemoveGameEntryOnly { game_id } => {
                            let db_c = Arc::clone(&db);
                            let tx = event_tx.clone();
                            let ctx_c = ctx.clone();
                            let p = paths.clone();
                            let sessions = Arc::clone(&running_sessions);
                            tokio::spawn(async move {
                                if let Some((handle, stop_tx)) =
                                    sessions.lock().await.remove(&game_id)
                                {
                                    let _ = tokio::task::spawn_blocking(move || {
                                        tk_platform::game_process::stop_managed_game_process(&handle)
                                    })
                                    .await;
                                    let _ = stop_tx.send(()).await;
                                }
                                let g = db_c.lock().await;
                                let title = g
                                    .list_games()
                                    .unwrap_or_default()
                                    .into_iter()
                                    .find(|x| x.game_id == game_id)
                                    .map(|x| x.title)
                                    .unwrap_or_else(|| game_id.clone());
                                match tk_core::cleanup::remove_game_entry_only(
                                    &g,
                                    &game_id,
                                    &p.art_dir,
                                    &p.builds_dir,
                                ) {
                                    Ok(()) => {
                                        let _ = tx
                                            .send(UiEvent::GamesUpdated(
                                                g.list_games().unwrap_or_default(),
                                            ))
                                            .await;
                                        let _ = tx
                                            .send(UiEvent::Toast(format!(
                                                "Removed {title} from library (files preserved)"
                                            )))
                                            .await;
                                    }
                                    Err(e) => {
                                        let _ = tx
                                            .send(UiEvent::Toast(format!(
                                                "Failed to remove {title}: {e}"
                                            )))
                                            .await;
                                    }
                                }
                                ctx_c.request_repaint();
                            });
                        }
                        BackendCommand::StopGame { game_id } => {
                            let sessions = Arc::clone(&running_sessions);
                            let tx = event_tx.clone();
                            let ctx_c = ctx.clone();
                            tokio::spawn(async move {
                                if let Some((handle, stop_tx)) =
                                    sessions.lock().await.remove(&game_id)
                                {
                                    let res = tokio::task::spawn_blocking(move || {
                                        let out = tk_platform::game_process::stop_managed_game_process(&handle);
                                        #[cfg(target_os = "linux")]
                                        tk_platform::game_process::clear_active_game_state(Some(handle.pid));
                                        out
                                    })
                                    .await;
                                    let _ = stop_tx.send(()).await;
                                    match res {
                                        Ok(Ok(())) => {
                                            let _ = tx
                                                .send(UiEvent::Toast(
                                                    "Stopped game process".to_string(),
                                                ))
                                                .await;
                                        }
                                        Ok(Err(e)) => {
                                            let _ = tx
                                                .send(UiEvent::Toast(format!(
                                                    "Stop warning: {e}"
                                                )))
                                                .await;
                                        }
                                        Err(e) => {
                                            let _ = tx
                                                .send(UiEvent::Toast(format!(
                                                    "Stop task failed: {e}"
                                                )))
                                                .await;
                                        }
                                    }
                                }
                                ctx_c.request_repaint();
                            });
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
                                if game.install_origin == InstallOrigin::Steam
                                    && game.exe_path.as_os_str().is_empty()
                                    && let Some(app_id) = game.steam_app_id
                                {
                                    if let Err(e) = tk_platform::game_process::launch_steam_uri(
                                        app_id,
                                        &game.launch_args,
                                    ) {
                                        let _ = event_tx
                                            .send(UiEvent::Toast(format!(
                                                "Steam launch failed: {e}"
                                            )))
                                            .await;
                                    } else {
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
                                                "Launched {} via Steam",
                                                game.title
                                            )))
                                            .await;
                                    }
                                    ctx.request_repaint();
                                    continue;
                                }

                                if !game.exe_path.is_file() {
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
                                    let err_msg = format!(
                                        "Game executable not found: {}",
                                        game.exe_path.display()
                                    );
                                    let _ = event_tx
                                        .send(UiEvent::LaunchFailed {
                                            game_id: game.game_id.clone(),
                                            error: err_msg.clone(),
                                        })
                                        .await;
                                    let _ = event_tx.send(UiEvent::Toast(err_msg)).await;
                                    ctx.request_repaint();
                                    continue;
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
                                let pfx_arg = if game.prefix_path.as_os_str().is_empty() {
                                    None
                                } else {
                                    Some(game.prefix_path.join("pfx"))
                                };
                                let runner_dir_arg = runner_opt.as_ref().map(|r| r.install_dir.clone());
                                let spawn_res = tk_platform::game_process::spawn_managed_game_process(
                                    &plan,
                                    pfx_arg.as_deref(),
                                    runner_dir_arg.as_deref(),
                                )
                                .map_err(|e| e.to_string());
                                match spawn_res {
                                    Ok((proc_handle, child)) => {
                                        let _ = event_tx
                                            .send(UiEvent::LaunchCleared {
                                                game_id: game.game_id.clone(),
                                            })
                                            .await;
                                        let mut child_opt = Some(child);
                                        let (stop_tx, mut stop_rx) =
                                            tokio::sync::mpsc::channel::<()>(1);
                                        #[cfg(target_os = "linux")]
                                        let launched_pid = proc_handle.pid;
                                        #[cfg(target_os = "linux")]
                                        tk_platform::game_process::write_active_game_state(
                                            &tk_platform::game_process::ActiveGameState {
                                                game_id: game.game_id.clone(),
                                                title: game.title.clone(),
                                                pid: proc_handle.pid,
                                                pgid: proc_handle.pgid,
                                                prefix_path: proc_handle
                                                    .prefix_path
                                                    .as_ref()
                                                    .map(|p| p.to_string_lossy().to_string()),
                                                runner_dir: proc_handle
                                                    .runner_dir
                                                    .as_ref()
                                                    .map(|p| p.to_string_lossy().to_string()),
                                                freeze_on_overlay: false,
                                            },
                                        );
                                        running_sessions.lock().await.insert(
                                            game.game_id.clone(),
                                            (proc_handle, stop_tx),
                                        );
                                        game.last_played_at = Some(unix_now());
                                        {
                                            let g = db.lock().await;
                                            let _ = g.upsert_game(&game);
                                            let _ = event_tx
                                                .send(UiEvent::GamesUpdated(
                                                    g.list_games().unwrap_or_default(),
                                                ))
                                                .await;
                                        }
                                        let _ = event_tx
                                            .send(UiEvent::Toast(format!(
                                                "Launched {}",
                                                game.title
                                            )))
                                            .await;

                                        // Gaming-session RAM optimization: when TELEKINESIS_EXIT_ON_LAUNCH=1,
                                        // exit cleanly after the detached game has started and its active-game
                                        // JSON has been flushed. Do NOT clear the JSON or kill the game group.
                                        if std::env::var("TELEKINESIS_EXIT_ON_LAUNCH").as_deref() == Ok("1") {
                                            let _ = event_tx.send(UiEvent::ExitForLaunchedGame).await;
                                            ctx.request_repaint();
                                            continue;
                                        }

                                        let db_mon = Arc::clone(&db);
                                        let tx_mon = event_tx.clone();
                                        let ctx_mon = ctx.clone();
                                        let game_mon = game.clone();
                                        let sessions_mon = Arc::clone(&running_sessions);
                                        tokio::spawn(async move {
                                            let mut sys_opt = sysinfo::System::new().ok();
                                            let mut last_checkpoint = std::time::Instant::now();
                                            let mut last_ach_scan = std::time::Instant::now();
                                            let mut child_alive = child_opt.is_some();

                                            loop {
                                                tokio::select! {
                                                    _ = stop_rx.recv() => {
                                                        break;
                                                    }
                                                    _ = tokio::time::sleep(Duration::from_secs(2)) => {}
                                                }

                                                if let Some(ch) = child_opt.as_mut() {
                                                    match ch.try_wait() {
                                                        Ok(Some(_)) | Err(_) => {
                                                            child_alive = false;
                                                            child_opt = None;
                                                        }
                                                        Ok(None) => child_alive = true,
                                                    }
                                                }

                                                let proc_alive = sys_opt
                                                    .as_mut()
                                                    .map(|sys| {
                                                        !tk_platform::telemetry::detect_running_game_ids(
                                                            sys,
                                                            std::slice::from_ref(&game_mon),
                                                        )
                                                        .is_empty()
                                                    })
                                                    .unwrap_or(false);

                                                if last_ach_scan.elapsed() >= Duration::from_secs(5) {
                                                    last_ach_scan = std::time::Instant::now();
                                                    let parsed = tk_core::achievements::scan_game_achievements(&game_mon);
                                                    if !parsed.is_empty() {
                                                        let g = db_mon.lock().await;
                                                        if let Ok(newly) = g.upsert_achievements(&game_mon.game_id, &parsed)
                                                            && !newly.is_empty()
                                                        {
                                                            let all = g.list_achievements(&game_mon.game_id).unwrap_or_default();
                                                            drop(g);
                                                            for ach in newly {
                                                                let _ = tx_mon
                                                                    .send(UiEvent::AchievementUnlocked {
                                                                        game_id: game_mon.game_id.clone(),
                                                                        game_title: game_mon.title.clone(),
                                                                        achievement: ach,
                                                                    })
                                                                    .await;
                                                            }
                                                            let _ = tx_mon
                                                                .send(UiEvent::AchievementsLoaded {
                                                                    game_id: game_mon.game_id.clone(),
                                                                    achievements: all,
                                                                })
                                                                .await;
                                                            ctx_mon.request_repaint();
                                                        }
                                                    }
                                                }

                                                if last_checkpoint.elapsed() >= Duration::from_secs(60) {
                                                    let delta = last_checkpoint.elapsed().as_secs();
                                                    last_checkpoint = std::time::Instant::now();
                                                    let g = db_mon.lock().await;
                                                    let _ = g.record_playtime_delta(
                                                        &game_mon.game_id,
                                                        delta,
                                                        Some(unix_now()),
                                                    );
                                                    let games = g.list_games().unwrap_or_default();
                                                    drop(g);
                                                    let _ = tx_mon.send(UiEvent::GamesUpdated(games)).await;
                                                    ctx_mon.request_repaint();
                                                }

                                                if !child_alive && !proc_alive {
                                                    break;
                                                }
                                            }
                                            sessions_mon.lock().await.remove(&game_mon.game_id);
                                            #[cfg(target_os = "linux")]
                                            tk_platform::game_process::clear_active_game_state(Some(launched_pid));

                                            #[cfg(target_os = "linux")]
                                            if game_mon.linuwux_config.enabled
                                                && game_mon.linuwux_config.manage_dkms_module
                                            {
                                                let _ = run_pkexec_dkms_restore();
                                            }

                                            let remaining = last_checkpoint.elapsed().as_secs();
                                            let parsed = tk_core::achievements::scan_game_achievements(&game_mon);
                                            let g = db_mon.lock().await;
                                            if remaining > 0 {
                                                let _ = g.record_playtime_delta(
                                                    &game_mon.game_id,
                                                    remaining,
                                                    Some(unix_now()),
                                                );
                                            }
                                            let newly = if !parsed.is_empty() {
                                                g.upsert_achievements(&game_mon.game_id, &parsed)
                                                    .unwrap_or_default()
                                            } else {
                                                Vec::new()
                                            };
                                            let all_ach = g.list_achievements(&game_mon.game_id).unwrap_or_default();
                                            let games = g.list_games().unwrap_or_default();
                                            drop(g);

                                            for ach in newly {
                                                let _ = tx_mon
                                                    .send(UiEvent::AchievementUnlocked {
                                                        game_id: game_mon.game_id.clone(),
                                                        game_title: game_mon.title.clone(),
                                                        achievement: ach,
                                                    })
                                                    .await;
                                            }
                                            let _ = tx_mon
                                                .send(UiEvent::AchievementsLoaded {
                                                    game_id: game_mon.game_id.clone(),
                                                    achievements: all_ach,
                                                })
                                                .await;
                                            let _ = tx_mon.send(UiEvent::GamesUpdated(games)).await;
                                            ctx_mon.request_repaint();
                                        });
                                    }
                                    Err(e) => {
                                        let err_msg = format!("Failed to launch {}: {e}", game.title);
                                        let _ = event_tx
                                            .send(UiEvent::LaunchFailed {
                                                game_id: game.game_id.clone(),
                                                error: err_msg.clone(),
                                            })
                                            .await;
                                        let _ = event_tx.send(UiEvent::Toast(err_msg)).await;
                                    }
                                }
                                ctx.request_repaint();
                            }
                        }
                        BackendCommand::UpdateGameConfig(game) => {
                            let prev_appid = {
                                let g = db.lock().await;
                                g.list_games()
                                    .unwrap_or_default()
                                    .into_iter()
                                    .find(|x| x.game_id == game.game_id)
                                    .and_then(|x| x.steam_app_id)
                            };
                            {
                                let g = db.lock().await;
                                let _ = g.upsert_game(&game);
                                let _ = event_tx
                                    .send(UiEvent::GamesUpdated(g.list_games().unwrap_or_default()))
                                    .await;
                            }
                            ctx.request_repaint();

                            let appid_changed = game.steam_app_id != prev_appid;
                            let cover_missing = game
                                .cover_path
                                .as_ref()
                                .is_none_or(|p| !p.exists());
                            let banner_missing = !is_high_res_banner(game.banner_path.as_deref());
                            if (appid_changed && game.steam_app_id.is_some())
                                || cover_missing
                                || banner_missing
                            {
                                let db_c = Arc::clone(&db);
                                let tx = event_tx.clone();
                                let ctx_c = ctx.clone();
                                let client = http_client.clone();
                                let art_dir = paths.art_dir.clone();
                                let game_id = game.game_id.clone();
                                let steam_app_id = game.steam_app_id;
                                let title = game.title.clone();
                                tokio::spawn(async move {
                                    let art = if let Some(aid) = steam_app_id {
                                        match tk_core::steam::resolve_steam_art_by_appid(
                                            &client, aid, &art_dir,
                                        )
                                        .await
                                        .ok()
                                        .flatten()
                                        {
                                            Some(a) => Some(a),
                                            None => resolve_steam_art(&client, &title, &art_dir)
                                                .await
                                                .ok()
                                                .flatten(),
                                        }
                                    } else {
                                        resolve_steam_art(&client, &title, &art_dir)
                                            .await
                                            .ok()
                                            .flatten()
                                    };
                                    if let Some(art) = art {
                                        let g = db_c.lock().await;
                                        if let Some(mut updated) = g
                                            .list_games()
                                            .unwrap_or_default()
                                            .into_iter()
                                            .find(|x| x.game_id == game_id)
                                        {
                                            if updated.cover_path.as_deref().is_none_or(|p| !p.exists()) {
                                                updated.cover_path = Some(art.cover_path);
                                            }
                                            if is_high_res_banner(Some(&art.hero_path)) {
                                                updated.hero_path = Some(art.hero_path.clone());
                                                updated.banner_path = Some(art.hero_path);
                                            }
                                            if updated.steam_app_id.is_none() {
                                                updated.steam_app_id = Some(art.app_id);
                                            }
                                            let _ = g.upsert_game(&updated);
                                            let _ = tx
                                                .send(UiEvent::GamesUpdated(
                                                    g.list_games().unwrap_or_default(),
                                                ))
                                                .await;
                                            ctx_c.request_repaint();
                                        }
                                    }
                                });
                            }
                        }
                        BackendCommand::LoadGameDetails { game_id } => {
                            let (deps, snaps, game_opt) = {
                                let g = db.lock().await;
                                let deps = g.list_dependencies(&game_id).unwrap_or_default();
                                let snaps = g.list_snapshots(&game_id).unwrap_or_default();
                                let game_opt = g
                                    .list_games()
                                    .unwrap_or_default()
                                    .into_iter()
                                    .find(|gm| gm.game_id == game_id);
                                (deps, snaps, game_opt)
                            };
                            if let Some(ref gm) = game_opt {
                                let parsed = tk_core::achievements::scan_game_achievements(gm);
                                let g = db.lock().await;
                                if !parsed.is_empty() {
                                    let _ = g.upsert_achievements(&game_id, &parsed);
                                }
                                let achievements = g.list_achievements(&game_id).unwrap_or_default();
                                drop(g);
                                let _ = event_tx
                                    .send(UiEvent::AchievementsLoaded {
                                        game_id: game_id.clone(),
                                        achievements,
                                    })
                                    .await;
                            }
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
                            if let Some(gm) = game_opt {
                                let status = check_defender_status(&gm.install_dir);
                                let _ = event_tx
                                    .send(UiEvent::DefenderLoaded {
                                        game_id: game_id.clone(),
                                        status,
                                    })
                                    .await;
                                if !is_high_res_banner(gm.banner_path.as_deref()) {
                                    let db_c = Arc::clone(&db);
                                    let tx = event_tx.clone();
                                    let ctx_c = ctx.clone();
                                    let client = http_client.clone();
                                    let art_dir = paths.art_dir.clone();
                                    let steam_app_id = gm.steam_app_id;
                                    let title = gm.title.clone();
                                    tokio::spawn(async move {
                                        let art = if let Some(aid) = steam_app_id {
                                            match tk_core::steam::resolve_steam_art_by_appid(
                                                &client, aid, &art_dir,
                                            )
                                            .await
                                            .ok()
                                            .flatten()
                                            {
                                                Some(a) => Some(a),
                                                None => resolve_steam_art(&client, &title, &art_dir)
                                                    .await
                                                    .ok()
                                                    .flatten(),
                                            }
                                        } else {
                                            resolve_steam_art(&client, &title, &art_dir)
                                                .await
                                                .ok()
                                                .flatten()
                                        };
                                        if let Some(art) = art
                                            && is_high_res_banner(Some(&art.hero_path))
                                        {
                                            let g = db_c.lock().await;
                                            if let Some(mut updated) = g
                                                .list_games()
                                                .unwrap_or_default()
                                                .into_iter()
                                                .find(|x| x.game_id == game_id)
                                            {
                                                updated.hero_path = Some(art.hero_path.clone());
                                                updated.banner_path = Some(art.hero_path);
                                                if updated.steam_app_id.is_none() {
                                                    updated.steam_app_id = Some(art.app_id);
                                                }
                                                let _ = g.upsert_game(&updated);
                                                let _ = tx
                                                    .send(UiEvent::GamesUpdated(
                                                        g.list_games().unwrap_or_default(),
                                                    ))
                                                    .await;
                                                ctx_c.request_repaint();
                                            }
                                        }
                                    });
                                }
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
    let roots = paths.managed_cleanup_roots_with_games(&settings.default_install_dir);
    let root_refs: Vec<&std::path::Path> = roots.iter().map(PathBuf::as_path).collect();
                            if let Ok(entries) = std::fs::read_dir(&paths.staging_dir) {
                                for entry in entries.flatten() {
                                    let p = entry.path();
                                    if p.is_dir() && !active_staging.contains(&p) {
                                        let _ = scoped_remove_dir_all_with_retry(&p, &root_refs)
                                            .await;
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
    let roots = paths.managed_cleanup_roots_with_games(&settings.default_install_dir);
    let root_refs: Vec<&std::path::Path> = roots.iter().map(PathBuf::as_path).collect();
                            let _ = scoped_remove_dir_all_with_retry(&path, &root_refs).await;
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
        updates,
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
    active_torrents: Arc<Mutex<HashMap<String, usize>>>,
    active_child_pids: Arc<Mutex<HashMap<String, u32>>>,
    existing_game: Option<GameEntry>,
    selected_packs: Vec<String>,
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

    if job.stage != InstallStage::VerifyingBins {
        job.stage = InstallStage::Downloading;
        job.status_text = "Downloading selected repack files".to_string();
    }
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

    let game_id = existing_game
        .as_ref()
        .map(|g| g.game_id.clone())
        .unwrap_or_else(|| format!("game-{}", unix_now()));
    let cached_torrent_path = existing_game
        .as_ref()
        .and_then(|g| g.cached_torrent_path.clone())
        .filter(|p| p.exists())
        .or_else(|| {
            let src = std::path::Path::new(&job.source_uri);
            if !job.source_uri.starts_with("magnet:") && src.is_file() {
                let dst = paths.torrents_dir.join(format!("{game_id}.torrent"));
                if let Some(parent) = dst.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if std::fs::copy(src, &dst).is_ok() {
                    return Some(dst);
                }
            }
            None
        });
    let _ = std::fs::create_dir_all(&job.install_dir);

    // Overlapped prep during download: CoW prefix cloning (Linux) + Steam 600x900 art lookup
    let prep_prefix_fut = {
        let base = paths.base_template_dir.clone();
        let pfx = existing_game
            .as_ref()
            .map(|g| g.prefix_path.clone())
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| {
                tk_core::paths::game_title_prefix_dir(&settings.default_install_dir, &job.title)
            });
        async move {
            #[cfg(target_os = "linux")]
            {
                if pfx.join("pfx").exists() {
                    Ok(pfx)
                } else {
                    let pfx_c = pfx.clone();
                    let res =
                        tokio::task::spawn_blocking(move || prepare_prefix(&base, &pfx_c)).await;
                    match res {
                        Ok(Ok(_)) => Ok(pfx),
                        Ok(Err(e)) => Err(e.to_string()),
                        Err(e) => Err(e.to_string()),
                    }
                }
            }
            #[cfg(not(target_os = "linux"))]
            {
                let _ = (base, pfx);
                Ok::<PathBuf, String>(PathBuf::new())
            }
        }
    };
    let art_fut = {
        let client_c = http_client.clone();
        let title_c = job.title.clone();
        let art_dir_c = paths.art_dir.clone();
        async move {
            resolve_steam_art(&client_c, &title_c, &art_dir_c)
                .await
                .ok()
                .flatten()
        }
    };

    let mut prep_prefix_handle = tokio::spawn(prep_prefix_fut);
    let mut art_handle = tokio::spawn(art_fut);
    let mut verified_rel_paths: HashSet<String> = HashSet::new();
    let mut incremental_md5_failed: Option<String> = None;
    let skip_download = job.stage == InstallStage::VerifyingBins
        && job.staging_dir.exists()
        && find_file_named(&job.staging_dir, "setup.exe", 3).is_some();

    if !skip_download && let Some(ref engine) = torrent_engine {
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
            Ok(handle) => {
                active_torrents
                    .lock()
                    .await
                    .insert(job.job_id.clone(), handle.id());

                let mut manifest_entries: Option<Vec<(String, String)>> = None;
                let mut md5_tasks: Vec<tokio::task::JoinHandle<Result<(String, bool), String>>> =
                    Vec::new();
                let mut last_sample_time = std::time::Instant::now();
                let mut last_progress_bytes: u64 = 0;
                let mut ema_dl_mbps: f32 = 0.0;

                loop {
                    if cancel_flag.load(std::sync::atomic::Ordering::Relaxed) {
                        let _ = engine.pause(&handle).await;
                        let tid = handle.id();
                        drop(handle);
                        active_torrents.lock().await.remove(&job.job_id);
                        let _ = engine.delete_torrent(tid, false).await;
                        return;
                    }
                    let tel = TorrentEngine::read_telemetry(&handle);
                    let elapsed_secs = last_sample_time.elapsed().as_secs_f64();
                    if elapsed_secs >= 0.2 {
                        let delta_bytes = tel.downloaded_bytes.saturating_sub(last_progress_bytes);
                        let fallback_mbps =
                            (delta_bytes as f64 / elapsed_secs / (1024.0 * 1024.0)) as f32;
                        let raw_mbps = if tel.download_mbps > 0.01 {
                            tel.download_mbps
                        } else if delta_bytes > 0 {
                            fallback_mbps
                        } else {
                            0.0
                        };
                        ema_dl_mbps = if ema_dl_mbps <= 0.01 {
                            raw_mbps
                        } else {
                            ema_dl_mbps * 0.65 + raw_mbps * 0.35
                        };
                        last_sample_time = std::time::Instant::now();
                        last_progress_bytes = tel.downloaded_bytes;
                    }
                    let clean_dl = crate::widgets::install_verbs::sanitize_mbps(ema_dl_mbps);
                    let clean_ul = crate::widgets::install_verbs::sanitize_mbps(tel.upload_mbps);
                    job.progress = tel.progress * 0.65;
                    job.downloaded_bytes = tel.downloaded_bytes;
                    job.total_bytes = tel.total_bytes;
                    job.download_mbps = clean_dl;
                    job.upload_mbps = clean_ul;
                    job.eta_seconds = if tel.total_bytes > tel.downloaded_bytes && clean_dl >= 0.05
                    {
                        let remaining = (tel.total_bytes - tel.downloaded_bytes) as f64;
                        let bps = f64::from(clean_dl) * 1024.0 * 1024.0;
                        Some((remaining / bps).ceil().max(1.0) as u64)
                    } else {
                        None
                    };
                    job.status_text = format!("Downloading ({:.1}%)", tel.progress * 100.0,);

                    // Incremental per-file MD5 check as individual files hit 100%
                    let mut md5_base_dir = job.staging_dir.clone();
                    if manifest_entries.is_none()
                        && let Some(md5_file) =
                            find_file_named(&job.staging_dir, "fitgirl-bins.md5", 3)
                    {
                        let base = md5_file
                            .parent()
                            .and_then(|p| {
                                if p.file_name().is_some_and(|n| {
                                    n.to_string_lossy().eq_ignore_ascii_case("md5")
                                }) {
                                    p.parent()
                                } else {
                                    Some(p)
                                }
                            })
                            .unwrap_or(&job.staging_dir)
                            .to_path_buf();
                        if let Ok(rel_md5) = md5_file.strip_prefix(&base)
                            && let Ok(entries) =
                                parse_fitgirl_md5_file(&base, &rel_md5.to_string_lossy())
                        {
                            md5_base_dir = base;
                            job.total_archives = entries.len();
                            manifest_entries = Some(entries);
                        }
                    }
                    if let Some(ref entries) = manifest_entries {
                        let _fp = TorrentEngine::read_file_progress(&handle);
                        for (expected_hex, rel) in entries {
                            if verified_rel_paths.contains(rel) {
                                continue;
                            }
                            let full_p = md5_base_dir.join(rel);
                            if full_p.exists() && tel.finished {
                                verified_rel_paths.insert(rel.clone());
                                let base_c = md5_base_dir.clone();
                                let rel_c = rel.clone();
                                let hex_c = expected_hex.clone();
                                md5_tasks.push(tokio::task::spawn_blocking(move || {
                                    verify_single_file_md5(&base_c, &rel_c, &hex_c)
                                        .map(|ok| (rel_c, ok))
                                        .map_err(|e| e.to_string())
                                }));
                            }
                        }
                    }

                    // Drain completed incremental MD5 tasks
                    let mut remaining = Vec::new();
                    for t in md5_tasks {
                        if t.is_finished() {
                            if let Ok(Ok((rel, ok))) = t.await {
                                if ok {
                                    job.verified_archives += 1;
                                } else {
                                    incremental_md5_failed = Some(rel);
                                }
                            }
                        } else {
                            remaining.push(t);
                        }
                    }
                    md5_tasks = remaining;

                    if let Some(ref bad) = incremental_md5_failed {
                        let _ = engine.pause(&handle).await;
                        let tid = handle.id();
                        drop(handle);
                        active_torrents.lock().await.remove(&job.job_id);
                        let _ = engine.delete_torrent(tid, false).await;
                        job.stage = InstallStage::Failed;
                        job.error_message = Some(bad.clone());
                        job.status_text = format!("MD5 mismatch: {bad}");
                        update_job(&job, &db, &tx, &ctx).await;
                        return;
                    }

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
                }

                for t in md5_tasks {
                    if let Ok(Ok((rel, ok))) = t.await {
                        if ok {
                            job.verified_archives += 1;
                        } else {
                            incremental_md5_failed = Some(rel);
                        }
                    }
                }
                let tid = handle.id();
                drop(handle);
                active_torrents.lock().await.remove(&job.job_id);
                let _ = engine.delete_torrent(tid, false).await;
            }
            Err(e) => {
                job.stage = InstallStage::Failed;
                job.error_message = Some(e.to_string());
                job.status_text = format!("Download failed: {e}");
                update_job(&job, &db, &tx, &ctx).await;
                return;
            }
        }
    }

    if let Some(bad) = incremental_md5_failed {
        job.stage = InstallStage::Failed;
        job.error_message = Some(bad.clone());
        job.status_text = format!("MD5 mismatch: {bad}");
        update_job(&job, &db, &tx, &ctx).await;
        return;
    }

    job.stage = InstallStage::VerifyingBins;
    job.download_mbps = 0.0;
    job.upload_mbps = 0.0;
    job.eta_seconds = None;
    job.progress = 0.70;
    job.status_text = "Verifying MD5/fitgirl-bins.md5".to_string();
    job.updated_at = unix_now();
    update_job(&job, &db, &tx, &ctx).await;

    let md5_rel = "MD5/fitgirl-bins.md5";
    if job.staging_dir.join(md5_rel).exists() && verified_rel_paths.is_empty() {
        match verify_fitgirl_md5_manifest(&job.staging_dir, md5_rel) {
            Ok(report) if report.failed_files.is_empty() => {
                job.verified_archives = report.verified_files;
                job.total_archives = report.total_entries;
            }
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

    #[cfg(target_os = "linux")]
    let prefix_dir = {
        job.stage = InstallStage::PreparingPrefix;
        job.progress = 0.78;
        job.status_text = "Preparing CoW Wine/Proton prefix".to_string();
        job.updated_at = unix_now();
        update_job(&job, &db, &tx, &ctx).await;

        match (&mut prep_prefix_handle).await {
            Ok(Ok(dir)) => {
                job.created_prefix_path = Some(dir.clone());
                dir
            }
            Ok(Err(msg)) => {
                job.stage = InstallStage::Failed;
                job.error_message = Some(msg.clone());
                job.status_text = format!("Prefix preparation failed: {msg}");
                update_job(&job, &db, &tx, &ctx).await;
                return;
            }
            Err(e) => {
                let msg = e.to_string();
                job.stage = InstallStage::Failed;
                job.error_message = Some(msg.clone());
                job.status_text = format!("Prefix preparation failed: {msg}");
                update_job(&job, &db, &tx, &ctx).await;
                return;
            }
        }
    };
    #[cfg(not(target_os = "linux"))]
    let prefix_dir = {
        let _ = (&mut prep_prefix_handle).await;
        PathBuf::new()
    };

    // Ensure no active librqbit torrent holds open file handles to setup.exe or
    // fg-*.bin before invoking setup.exe (especially on Windows where it causes
    // ERROR_SHARING_VIOLATION / os error 32).
    if let Some(tid) = active_torrents.lock().await.remove(&job.job_id)
        && let Some(ref engine) = torrent_engine
    {
        let _ = engine.delete_torrent(tid, false).await;
    }

    job.stage = InstallStage::UnpackingRepack;
    job.download_mbps = 0.0;
    job.upload_mbps = 0.0;
    job.eta_seconds = None;
    job.progress = 0.85;
    job.status_text = "Running headless setup.exe".to_string();
    job.updated_at = unix_now();
    update_job(&job, &db, &tx, &ctx).await;

    let setup_exe = find_file_named(&job.staging_dir, "setup.exe", 3);
    let Some(setup_exe) = setup_exe else {
        let msg = format!(
            "setup.exe not found in staging directory {}",
            job.staging_dir.display()
        );
        job.stage = InstallStage::Failed;
        job.error_message = Some(msg.clone());
        job.status_text = msg;
        job.updated_at = unix_now();
        update_job(&job, &db, &tx, &ctx).await;
        return;
    };

    let shortcut_targets_after = {
        let ge_dir = {
            let g = db.lock().await;
            g.list_runners()
                .unwrap_or_default()
                .into_iter()
                .find(|r| r.kind == RunnerKind::GeProton && r.is_active)
                .map(|r| r.install_dir)
        };
        let lnk_dirs: Vec<PathBuf> = {
            #[cfg(target_os = "linux")]
            {
                let pfx_root = prefix_dir.join("pfx/drive_c");
                let mut dirs = vec![
                    pfx_root.join("users/steamuser/AppData/Roaming/Microsoft/Windows/Start Menu"),
                    pfx_root.join("users/steamuser/Desktop"),
                    pfx_root.join("users/Public/Desktop"),
                    pfx_root.join("ProgramData/Microsoft/Windows/Start Menu"),
                ];
                if let Ok(users) = std::fs::read_dir(pfx_root.join("users")) {
                    for u in users.flatten() {
                        let up = u.path();
                        if up.is_dir() {
                            dirs.push(up.join("AppData/Roaming/Microsoft/Windows/Start Menu"));
                            dirs.push(up.join("Desktop"));
                        }
                    }
                }
                dirs
            }
            #[cfg(target_os = "windows")]
            {
                let mut dirs = Vec::new();
                if let Some(app_data) = std::env::var_os("APPDATA") {
                    dirs.push(PathBuf::from(app_data).join(r"Microsoft\Windows\Start Menu"));
                }
                if let Some(prog_data) = std::env::var_os("ProgramData") {
                    dirs.push(PathBuf::from(prog_data).join(r"Microsoft\Windows\Start Menu"));
                }
                if let Some(profile) = std::env::var_os("USERPROFILE") {
                    dirs.push(PathBuf::from(profile).join("Desktop"));
                }
                if let Some(public) = std::env::var_os("PUBLIC") {
                    dirs.push(PathBuf::from(public).join("Desktop"));
                }
                dirs
            }
        };
        let lnk_before = tk_core::detect::snapshot_lnk_files(&lnk_dirs);

        let _ = std::fs::create_dir_all(&job.install_dir);
        if !prefix_dir.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(&prefix_dir);
            #[cfg(not(target_os = "windows"))]
            {
                let user_dir = prefix_dir.join("pfx/drive_c/users/steamuser");
                let _ = std::fs::create_dir_all(user_dir.join("Temp"));
                let _ = std::fs::create_dir_all(user_dir.join("AppData/Local/Temp"));
            }
        }
        let plan = build_repack_setup_plan(
            &setup_exe,
            &job.install_dir,
            &prefix_dir,
            ge_dir.as_deref(),
            job.ram_cap_mb,
        );
        #[cfg(target_os = "windows")]
        let setup_res = {
            let prog = PathBuf::from(&plan.program);
            let args = plan.args.clone();
            let wdir = setup_exe.parent().unwrap_or(&job.staging_dir).to_path_buf();
            tokio::task::spawn_blocking(move || {
                tk_platform::windows::process::run_elevated_setup_and_wait(&prog, &args, &wdir)
            })
            .await
            .unwrap_or_else(|e| Err(tk_platform::PlatformError::CommandFailed(e.to_string())))
        };
        #[cfg(not(target_os = "windows"))]
        let setup_res = {
            let out = tokio::process::Command::new(&plan.program)
                .args(&plan.args)
                .envs(plan.envs)
                .env("PULSE_SERVER", "unix:/nonexistent")
                .env("PIPEWIRE_RUNTIME_DIR", "/nonexistent")
                .env("PIPEWIRE_REMOTE", "nonexistent")
                .env("ALSA_CONFIG_PATH", "/nonexistent")
                .current_dir(setup_exe.parent().unwrap_or(&plan.working_dir))
                .output()
                .await
                .map_err(|e| tk_platform::PlatformError::CommandFailed(e.to_string()));
            match out {
                Ok(o) if o.status.success() => Ok(()),
                Ok(o) => {
                    let stderr_tail = String::from_utf8_lossy(&o.stderr);
                    let stdout_tail = String::from_utf8_lossy(&o.stdout);
                    let combined = format!("{stdout_tail}\n{stderr_tail}");
                    let tail: String = combined
                        .chars()
                        .rev()
                        .take(500)
                        .collect::<String>()
                        .chars()
                        .rev()
                        .collect();
                    Err(tk_platform::PlatformError::CommandFailed(format!(
                        "setup.exe exited with status {} ({})",
                        o.status,
                        tail.trim()
                    )))
                }
                Err(e) => Err(e),
            }
        };
        if let Err(e) = setup_res {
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
            let log_tail = read_setup_log_tail(&setup_exe);
            let msg = if log_tail.is_empty() {
                format!("Setup failed: {e}")
            } else {
                format!("Setup failed: {e} ({log_tail})")
            };
            job.stage = InstallStage::Failed;
            job.error_message = Some(msg.clone());
            job.status_text = msg;
            job.updated_at = unix_now();
            update_job(&job, &db, &tx, &ctx).await;
            return;
        }

        let unpacked_bytes = tk_core::detect::dir_total_bytes(&job.install_dir);
        if let Err(size_err) =
            tk_core::detect::check_unpacked_size_ok(unpacked_bytes, job.downloaded_bytes)
        {
            let log_tail = read_setup_log_tail(&setup_exe);
            let msg = if log_tail.is_empty() {
                format!("Setup exited 0 but {size_err}")
            } else {
                format!("Setup exited 0 but {size_err} ({log_tail})")
            };
            job.stage = InstallStage::Failed;
            job.error_message = Some(msg.clone());
            job.status_text = msg;
            job.updated_at = unix_now();
            update_job(&job, &db, &tx, &ctx).await;
            return;
        }

        let pfx_dir = prefix_dir.join("pfx");
        tk_core::detect::collect_new_lnk_shortcuts(
            &lnk_dirs,
            &lnk_before,
            if cfg!(target_os = "linux") {
                Some(&pfx_dir)
            } else {
                None
            },
        )
    };

    job.stage = InstallStage::InstallingDependencies;
    job.progress = 0.92;
    job.status_text = "Inspecting PE imports and applying runtimes".to_string();
    job.updated_at = unix_now();
    update_job(&job, &db, &tx, &ctx).await;

    let install_dir_canon =
        std::fs::canonicalize(&job.install_dir).unwrap_or_else(|_| job.install_dir.clone());
    let matched_shortcut = shortcut_targets_after.iter().find(|sc| {
        if !sc.target_path.is_file() {
            return false;
        }
        let target_canon =
            std::fs::canonicalize(&sc.target_path).unwrap_or_else(|_| sc.target_path.clone());
        target_canon.starts_with(&install_dir_canon) || sc.target_path.starts_with(&job.install_dir)
    });

    let (verified_exe, shortcut_work_dir, shortcut_launch_args) = if let Some(sc) = matched_shortcut
    {
        let meta = tk_core::pe::inspect_pe_file(&sc.target_path).ok();
        let wd = sc.working_dir.clone().filter(|d| d.is_dir());
        (
            Some((sc.target_path.clone(), meta)),
            wd,
            sc.arguments.clone(),
        )
    } else {
        let targets_only: Vec<PathBuf> = shortcut_targets_after
            .iter()
            .map(|s| s.target_path.clone())
            .collect();
        let ranked_exe =
            tk_core::detect::select_repack_executable(&job.install_dir, &job.title, &targets_only);
        let verified = match ranked_exe {
            Some(det) if det.path.is_file() => Some((det.path, det.pe_metadata)),
            _ => find_primary_game_exe(&job.install_dir)
                .filter(|(p, _)| p.is_file())
                .map(|(p, meta)| (p, Some(meta))),
        };
        (verified, None, None)
    };
    let Some((exe_path, pe_meta)) = verified_exe else {
        let msg = format!(
            "Setup exited without installing a game executable into {}",
            job.install_dir.display()
        );
        job.stage = InstallStage::Failed;
        job.error_message = Some(msg.clone());
        job.status_text = msg;
        job.updated_at = unix_now();
        update_job(&job, &db, &tx, &ctx).await;
        return;
    };

    let seed_allowed = job.seed_override.unwrap_or(settings.seed_after_install);
    if job.auto_cleanup && !seed_allowed {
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
        cleanup_job_staging_and_torrents(
            &job,
            &paths,
            &settings,
            &active_torrents,
            &torrent_engine,
        )
        .await;
    }
    let working_dir = shortcut_work_dir
        .or_else(|| {
            exe_path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .map(PathBuf::from)
        })
        .or_else(|| Some(job.install_dir.clone()));

    #[cfg(target_os = "windows")]
    {
        let _ = tk_platform::windows::redist::scan_and_install_redist(&job.install_dir);
    }

    #[cfg(target_os = "linux")]
    {
        // Inspect setup.exe Inno Setup metadata + _Redist/ and always skip DirectX on Linux
        let inno_runtimes =
            tk_core::pe::inspect_repack_dependencies(&job.staging_dir, &job.install_dir, true);
        for rt in inno_runtimes {
            let overrides = match rt {
                tk_core::pe::InnoRedistRuntime::VcRedist2015To2022 => vec![
                    ("vcruntime140".to_string(), "native,builtin".to_string()),
                    ("msvcp140".to_string(), "native,builtin".to_string()),
                ],
                _ => Vec::new(),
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
        if let Some(ref meta) = pe_meta {
            for rt in &meta.detected_runtimes {
                if matches!(rt, tk_core::pe::DetectedRuntime::DirectX9) {
                    continue;
                }
                let overrides = match rt {
                    tk_core::pe::DetectedRuntime::VcRedist2015To2022 => vec![
                        ("vcruntime140".to_string(), "native,builtin".to_string()),
                        ("msvcp140".to_string(), "native,builtin".to_string()),
                    ],
                    tk_core::pe::DetectedRuntime::XInput => {
                        vec![("xinput1_3".to_string(), "native,builtin".to_string())]
                    }
                    tk_core::pe::DetectedRuntime::MediaFoundation => {
                        vec![("mfplat".to_string(), "native,builtin".to_string())]
                    }
                    tk_core::pe::DetectedRuntime::XAudio => {
                        vec![("xaudio2_7".to_string(), "native,builtin".to_string())]
                    }
                    tk_core::pe::DetectedRuntime::DirectX9 => continue,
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
    }

    job.stage = InstallStage::FinalizingLibrary;
    job.progress = 0.97;
    job.status_text = "Resolving Steam cover art and publishing to Library".to_string();
    job.updated_at = unix_now();
    update_job(&job, &db, &tx, &ctx).await;

    let mut steam_art = (&mut art_handle).await.ok().flatten();
    if steam_art.is_none()
        && let Some(detected_aid) =
            tk_core::steam_import::detect_local_steam_appid(&job.install_dir)
    {
        steam_art =
            tk_core::steam::resolve_steam_art_by_appid(&http_client, detected_aid, &paths.art_dir)
                .await
                .ok()
                .flatten();
    }
    if steam_art.is_none()
        && let Some(prod_name) = pe_meta
            .as_ref()
            .and_then(|m| m.product_name.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != job.title)
    {
        steam_art = resolve_steam_art(&http_client, prod_name, &paths.art_dir)
            .await
            .ok()
            .flatten();
    }
    let _ = &active_child_pids;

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

    let game = if let Some(prev) = existing_game {
        GameEntry {
            game_id,
            title: final_title,
            exe_path,
            install_dir: job.install_dir.clone(),
            prefix_path: if prefix_dir.as_os_str().is_empty() {
                prev.prefix_path
            } else {
                prefix_dir.clone()
            },
            steam_app_id: prev.steam_app_id.or(steam_app_id),
            cover_path: prev
                .cover_path
                .or_else(|| steam_art.as_ref().map(|a| a.cover_path.clone())),
            hero_path: prev
                .hero_path
                .or_else(|| steam_art.as_ref().map(|a| a.hero_path.clone())),
            banner_path: prev.banner_path.or_else(|| {
                steam_art
                    .as_ref()
                    .map(|a| a.hero_path.clone())
                    .filter(|p| p.exists())
            }),
            runner_id: if prev.runner_id.is_empty() {
                cachy_runner_id
            } else {
                prev.runner_id
            },
            fsr4_mode: prev.fsr4_mode,
            fsr4_indicator: prev.fsr4_indicator,
            mlfg_upgrade: prev.mlfg_upgrade,
            gamescope_enabled: prev.gamescope_enabled,
            gamescope_args: prev.gamescope_args,
            mangohud_enabled: prev.mangohud_enabled,
            mangohud_config: prev.mangohud_config,
            playtime_seconds: prev.playtime_seconds,
            last_played_at: prev.last_played_at,
            file_version: pe_meta.and_then(|m| m.file_version).or(prev.file_version),
            is_running: false,
            platform: prev.platform,
            launch_args: prev.launch_args,
            env_vars: prev.env_vars,
            gamemode_enabled: prev.gamemode_enabled,
            ld_preload: prev.ld_preload,
            ld_library_path: prev.ld_library_path,
            lutris_slug: prev.lutris_slug,
            linuwux_config: prev.linuwux_config,
            install_origin: prev.install_origin,
            created_prefix_path: prev.created_prefix_path.or_else(|| {
                if prefix_dir.as_os_str().is_empty() {
                    None
                } else {
                    Some(prefix_dir.clone())
                }
            }),
            created_shortcut_path: prev.created_shortcut_path,
            staging_path: if seed_allowed {
                Some(job.staging_dir.clone())
            } else {
                None
            },
            working_dir,
            is_uninstalled: false,
            source_uri: prev.source_uri.or_else(|| Some(job.source_uri.clone())),
            cached_torrent_path: cached_torrent_path.or(prev.cached_torrent_path),
            selected_packs: if selected_packs.is_empty() {
                prev.selected_packs
            } else {
                selected_packs
            },
        }
    } else {
        GameEntry {
            game_id,
            title: final_title,
            exe_path,
            install_dir: job.install_dir.clone(),
            prefix_path: prefix_dir.clone(),
            steam_app_id,
            cover_path: steam_art.as_ref().map(|a| a.cover_path.clone()),
            hero_path: steam_art.as_ref().map(|a| a.hero_path.clone()),
            banner_path: steam_art
                .as_ref()
                .map(|a| a.hero_path.clone())
                .filter(|p| p.exists()),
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
            launch_args: shortcut_launch_args.unwrap_or_default(),
            env_vars: Vec::new(),
            gamemode_enabled: false,
            ld_preload: None,
            ld_library_path: None,
            lutris_slug: None,
            linuwux_config,
            install_origin: InstallOrigin::Managed,
            created_prefix_path: if prefix_dir.as_os_str().is_empty() {
                None
            } else {
                Some(prefix_dir.clone())
            },
            created_shortcut_path: None,
            staging_path: if seed_allowed {
                Some(job.staging_dir.clone())
            } else {
                None
            },
            working_dir,
            is_uninstalled: false,
            source_uri: Some(job.source_uri.clone()),
            cached_torrent_path,
            selected_packs,
        }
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

fn kill_process_tree(pid: u32) {
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .status();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = std::process::Command::new("kill")
            .args(["-9", &pid.to_string()])
            .status();
    }
}

async fn quick_delete_game(
    game_id: &str,
    delete_disk_files: bool,
    db: &Arc<Mutex<Database>>,
    paths: &AppPaths,
    tx: &mpsc::Sender<UiEvent>,
    ctx: &egui::Context,
) {
    let game_opt = {
        let g = db.lock().await;
        g.list_games()
            .unwrap_or_default()
            .into_iter()
            .find(|x| x.game_id == game_id)
    };
    let Some(game) = game_opt else {
        return;
    };

    // 1. Stop game if currently running
    if let Ok(mut sys) = System::new() {
        sys.refresh_all();
        for (pid, proc_) in sys.processes() {
            if let Some(exe) = proc_.exe()
                && (exe == game.exe_path || exe.starts_with(&game.install_dir))
            {
                kill_process_tree(pid.as_u32());
            }
        }
    }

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
    let roots = paths.managed_cleanup_roots_with_games(&settings.default_install_dir);

    // 2. Delete install_dir for Managed or explicitly requested Imported games
    if game.install_origin == InstallOrigin::Managed || delete_disk_files {
        let _ = safe_delete_managed_dir(&game.install_dir, &roots);
    }

    // 3. Delete leftover staging, snapshots, art, and shortcut
    if let Some(ref st) = game.staging_path {
        let _ = safe_delete_managed_dir(st, &roots);
    }
    let snap_dir = paths.builds_dir.join(&game.game_id);
    let _ = safe_delete_managed_dir(&snap_dir, &roots);
    if let Some(ref sc) = game.created_shortcut_path
        && sc.exists()
    {
        let _ = std::fs::remove_file(sc);
    }

    if let Some(ref tor) = game.cached_torrent_path
        && tor.exists()
    {
        let _ = std::fs::remove_file(tor);
    }

    // 4. Delete Telekinesis-owned prefix on Linux
    #[cfg(target_os = "linux")]
    if let Some(ref pfx) = game.created_prefix_path {
        let _ = safe_delete_managed_dir(pfx, &roots);
    }

    // 5. Remove Windows Defender exclusion if tracked
    #[cfg(target_os = "windows")]
    {
        let _ = set_defender_exclusion(&game.install_dir, false);
        let g = db.lock().await;
        let _ = g.remove_defender_exclusion_by_path(&game.install_dir);
    }

    // 6. Delete SQLite rows and refresh library
    let g = db.lock().await;
    let _ = g.delete_game(&game.game_id);
    let _ = tx
        .send(UiEvent::GamesUpdated(g.list_games().unwrap_or_default()))
        .await;
    let _ = tx
        .send(UiEvent::Toast(format!("Removed {}", game.title)))
        .await;
    ctx.request_repaint();
}

async fn uninstall_game_keep_metadata_task(
    game_id: &str,
    db: &Arc<Mutex<Database>>,
    paths: &AppPaths,
    tx: &mpsc::Sender<UiEvent>,
    ctx: &egui::Context,
) {
    let (game_opt, settings) = {
        let g = db.lock().await;
        let game = g
            .list_games()
            .unwrap_or_default()
            .into_iter()
            .find(|x| x.game_id == game_id);
        let settings = g
            .load_settings(Settings::with_defaults(
                paths.default_games_dir.clone(),
                paths.staging_dir.clone(),
            ))
            .unwrap_or_else(|_| {
                Settings::with_defaults(paths.default_games_dir.clone(), paths.staging_dir.clone())
            });
        (game, settings)
    };
    let Some(game) = game_opt else {
        return;
    };

    if let Ok(mut sys) = System::new() {
        sys.refresh_all();
        for (pid, proc_) in sys.processes() {
            if let Some(exe) = proc_.exe()
                && (exe == game.exe_path || exe.starts_with(&game.install_dir))
            {
                kill_process_tree(pid.as_u32());
            }
        }
    }

    let roots = paths.managed_cleanup_roots_with_games(&settings.default_install_dir);
    let g = db.lock().await;
    match tk_core::cleanup::uninstall_game_keep_metadata(&g, &game.game_id, &roots) {
        Ok(()) => {
            let _ = tx
                .send(UiEvent::GamesUpdated(g.list_games().unwrap_or_default()))
                .await;
            let _ = tx
                .send(UiEvent::Toast(format!(
                    "Uninstalled {} (saves & metadata kept)",
                    game.title
                )))
                .await;
        }
        Err(e) => {
            let _ = tx
                .send(UiEvent::Toast(format!(
                    "Uninstall failed for {}: {e}",
                    game.title
                )))
                .await;
        }
    }
    ctx.request_repaint();
}

#[allow(clippy::too_many_arguments)]
async fn reinstall_game_task(
    game_id: &str,
    db: Arc<Mutex<Database>>,
    tx: mpsc::Sender<UiEvent>,
    ctx: egui::Context,
    torrent_engine: Option<Arc<TorrentEngine>>,
    http_client: reqwest::Client,
    paths: AppPaths,
    job_flags: Arc<Mutex<HashMap<String, Arc<std::sync::atomic::AtomicBool>>>>,
    active_torrents: Arc<Mutex<HashMap<String, usize>>>,
    active_child_pids: Arc<Mutex<HashMap<String, u32>>>,
) {
    let (game_opt, settings) = {
        let g = db.lock().await;
        let game = g
            .list_games()
            .unwrap_or_default()
            .into_iter()
            .find(|x| x.game_id == game_id);
        let settings = g
            .load_settings(Settings::with_defaults(
                paths.default_games_dir.clone(),
                paths.staging_dir.clone(),
            ))
            .unwrap_or_else(|_| {
                Settings::with_defaults(paths.default_games_dir.clone(), paths.staging_dir.clone())
            });
        (game, settings)
    };
    let Some(game) = game_opt else {
        return;
    };

    let source_uri = game
        .cached_torrent_path
        .as_ref()
        .filter(|p| p.exists())
        .map(|p| p.to_string_lossy().to_string())
        .or_else(|| game.source_uri.clone());

    let Some(source_uri) = source_uri else {
        let _ = tx
            .send(UiEvent::Toast(format!(
                "No saved repack source found for {}",
                game.title
            )))
            .await;
        ctx.request_repaint();
        return;
    };

    let mut selected_files = Vec::new();
    let mut info_hash = format!("reinstall-{}", unix_now());
    if let Some(ref engine) = torrent_engine
        && let Ok(resolved) = engine
            .resolve_metadata(&source_uri, &settings.preferred_languages)
            .await
    {
        info_hash = resolved.info_hash;
        if !game.selected_packs.is_empty() {
            selected_files = resolved
                .files
                .iter()
                .filter(|f| game.selected_packs.contains(&f.relative_path))
                .map(|f| f.index)
                .collect();
        }
        if selected_files.is_empty() {
            selected_files = resolved
                .files
                .iter()
                .filter(|f| f.selected)
                .map(|f| f.index)
                .collect();
        }
    }

    let now = unix_now();
    let job_id = format!("job-{now}");
    let staging_dir = settings.default_staging_dir.join(&info_hash);
    let ram_decision = evaluate_system_ram_cap(tk_core::RamCapMode::Auto);
    let job = InstallJob {
        job_id: job_id.clone(),
        title: game.title.clone(),
        source_uri,
        staging_dir,
        install_dir: game.install_dir.clone(),
        auto_cleanup: true,
        ram_cap_mb: ram_decision.effective_mb,
        stage: InstallStage::Pending,
        progress: 0.0,
        status_text: format!("Reinstalling {}", game.title),
        selected_files,
        seed_override: None,
        error_message: None,
        created_at: now,
        updated_at: now,
        created_prefix_path: if game.prefix_path.as_os_str().is_empty() {
            None
        } else {
            Some(game.prefix_path.clone())
        },
        created_install_dir: !game.install_dir.exists(),
        downloaded_bytes: 0,
        total_bytes: 0,
        download_mbps: 0.0,
        upload_mbps: 0.0,
        eta_seconds: None,
        verified_archives: 0,
        total_archives: 0,
    };

    {
        let g = db.lock().await;
        let _ = g.upsert_job(&job);
        let _ = tx
            .send(UiEvent::JobsUpdated(g.list_jobs().unwrap_or_default()))
            .await;
        let _ = tx
            .send(UiEvent::Toast(format!("Reinstalling {}", game.title)))
            .await;
        ctx.request_repaint();
    }

    let cancel_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
    job_flags
        .lock()
        .await
        .insert(job_id.clone(), Arc::clone(&cancel_flag));
    let selected_packs = game.selected_packs.clone();

    run_install_pipeline(
        job,
        db,
        tx,
        ctx,
        torrent_engine,
        http_client,
        paths,
        cancel_flag,
        active_torrents,
        active_child_pids,
        Some(game),
        selected_packs,
    )
    .await;
}

fn find_file_named(
    root: &std::path::Path,
    filename_lower: &str,
    max_depth: usize,
) -> Option<PathBuf> {
    if !root.is_dir() {
        return None;
    }
    let entries = std::fs::read_dir(root).ok()?;
    let mut subdirs = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file()
            && let Some(name) = p.file_name().and_then(|n| n.to_str())
            && name.to_ascii_lowercase() == filename_lower
        {
            return Some(p);
        } else if p.is_dir() && max_depth > 0 {
            subdirs.push(p);
        }
    }
    for sub in subdirs {
        if let Some(found) = find_file_named(&sub, filename_lower, max_depth - 1) {
            return Some(found);
        }
    }
    None
}

fn is_retryable_cleanup_error(err: &tk_core::CoreError) -> bool {
    if let tk_core::CoreError::Io(io_err) = err {
        if io_err.kind() == std::io::ErrorKind::PermissionDenied {
            return true;
        }
        if io_err.raw_os_error() == Some(32) {
            // Windows ERROR_SHARING_VIOLATION (os error 32)
            return true;
        }
    }
    false
}

async fn scoped_remove_dir_all_with_retry(
    target: &std::path::Path,
    allowed_roots: &[&std::path::Path],
) -> Result<(), tk_core::CoreError> {
    const MAX_ATTEMPTS: usize = 5;
    for attempt in 0..MAX_ATTEMPTS {
        match scoped_remove_dir_all(target, allowed_roots) {
            Ok(()) => return Ok(()),
            Err(err) if attempt + 1 < MAX_ATTEMPTS && is_retryable_cleanup_error(&err) => {
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
            Err(err) => return Err(err),
        }
    }
    Ok(())
}

async fn cleanup_job_staging_and_torrents(
    job: &InstallJob,
    paths: &AppPaths,
    settings: &Settings,
    active_torrents: &Arc<Mutex<HashMap<String, usize>>>,
    torrent_engine: &Option<Arc<TorrentEngine>>,
) {
    if let Some(tid) = active_torrents.lock().await.remove(&job.job_id)
        && let Some(engine) = torrent_engine
    {
        let _ = engine.delete_torrent(tid, true).await;
    }

    let mut roots = paths.managed_cleanup_roots_with_games(&settings.default_install_dir);
    let legacy_torrents = paths.data_dir.join("torrents");
    let cache_torrents = paths.torrents_dir.clone();
    roots.push(legacy_torrents.clone());
    roots.push(cache_torrents.clone());
    let root_refs: Vec<&std::path::Path> = roots.iter().map(PathBuf::as_path).collect();
    let _ = scoped_remove_dir_all_with_retry(&job.staging_dir, &root_refs).await;

    if let Some(hash_name) = job.staging_dir.file_name() {
        for base in [&legacy_torrents, &cache_torrents] {
            let candidate = base.join(hash_name);
            if candidate.is_dir() {
                let _ = scoped_remove_dir_all_with_retry(&candidate, &root_refs).await;
            }
        }
    }
    if !job.title.trim().is_empty() {
        let sanitized = tk_core::paths::sanitize_game_dir_name(&job.title);
        for base in [&legacy_torrents, &cache_torrents] {
            let by_title = base.join(&job.title);
            if by_title.is_dir() {
                let _ = scoped_remove_dir_all_with_retry(&by_title, &root_refs).await;
            }
            let by_sanitized = base.join(&sanitized);
            if by_sanitized.is_dir() {
                let _ = scoped_remove_dir_all_with_retry(&by_sanitized, &root_refs).await;
            }
        }
    }
}

fn is_high_res_banner(path: Option<&std::path::Path>) -> bool {
    path.is_some_and(|p| image::image_dimensions(p).is_ok_and(|(w, _)| w >= 400))
}

fn read_setup_log_tail(setup_exe: &std::path::Path) -> String {
    let Some(dir) = setup_exe.parent() else {
        return String::new();
    };
    let log_path = dir.join("setup.log");
    let Ok(raw) = std::fs::read(&log_path) else {
        return String::new();
    };
    let text = if raw.starts_with(&[0xFF, 0xFE]) {
        let units: Vec<u16> = raw[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(&raw).into_owned()
    };
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let start = lines.len().saturating_sub(6);
    lines[start..].join(" | ")
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
