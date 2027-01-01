use crate::art_cache::{ArtCache, ArtKind};
use crate::backend::{BackendCommand, BackendHandle, PrefixStats, UiEvent, spawn_backend};
use crate::view_model::{
    InspectorTab, LibraryCategory, LibraryFilter, NavHistory, NavRoute, PreFlightState, SortBy,
    StorageCategory, ViewMode, active_jobs, dock_or_failed_jobs, filter_and_sort_games,
};
use crate::{icons, theme, updates, widgets};
use egui::{
    Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, Rect, RichText, ScrollArea, Sense,
    Stroke, StrokeKind, Ui, pos2, vec2,
};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use tk_core::classifier::{evaluate_system_ram_cap, format_bytes};
#[cfg(target_os = "linux")]
use tk_core::lutris::{LutrisDiscoveredGame, PrefixImportMode};
#[cfg(target_os = "windows")]
use tk_core::win_import::WindowsDiscoveredGame;
use tk_core::{
    AppPaths, DefenderExclusionRecord, DriveSpaceInfo, GameEntry, GameSnapshot, InstallJob,
    InstallStage, PrefixDependency, RunnerEntry, Settings,
};
#[cfg(target_os = "linux")]
use tk_core::{GamePlatform, RunnerKind};
use tk_platform::defender::{DefenderComputerStatus, DefenderStatus, QuarantineAlert};
#[cfg(target_os = "linux")]
use tk_platform::deps::curated_runtimes;
#[cfg(target_os = "linux")]
use tk_platform::linux::cpuid_audit::CpuidAuditReport;

#[derive(Clone)]
pub(crate) struct DefenderConsentState {
    pub title: String,
    pub source_uri: String,
    pub staging_dir: PathBuf,
    pub install_dir: PathBuf,
    pub auto_cleanup: bool,
    pub ram_cap_mb: Option<u32>,
    pub selected_files: Vec<usize>,
    pub selected_packs: Vec<String>,
}

#[cfg(target_os = "windows")]
pub struct WindowsImportModalState {
    pub items: Vec<WindowsDiscoveredGame>,
    pub selected: Vec<bool>,
    pub dont_ask_again: bool,
}

#[cfg(target_os = "linux")]
pub struct LutrisImportModalState {
    pub loading: bool,
    pub items: Vec<LutrisDiscoveredGame>,
    pub selected: Vec<bool>,
    pub prefix_mode: PrefixImportMode,
    pub checked_paths: Vec<PathBuf>,
    pub errors: Vec<String>,
}

pub struct TelekinesisApp {
    pub(crate) backend: BackendHandle,
    nav: NavHistory,
    pub(crate) right_dock_open: bool,
    pub(crate) inspector_tab: InspectorTab,

    category: LibraryCategory,
    view_mode: ViewMode,
    sort_by: SortBy,
    filter: LibraryFilter,
    search_query: String,
    pub(crate) favorites: HashSet<String>,

    pub(crate) storage_cat: StorageCategory,
    pub(crate) keep_base_template: bool,
    pub(crate) keep_previous_runner: bool,

    pub(crate) settings: Settings,
    pub(crate) games: Vec<GameEntry>,
    jobs: Vec<InstallJob>,
    pub(crate) runners: Vec<RunnerEntry>,
    pub(crate) drives: Vec<DriveSpaceInfo>,
    pub(crate) running_ids: HashSet<String>,
    pub(crate) prefix_stats: PrefixStats,

    pub(crate) inspector_game_id: Option<String>,
    pub(crate) deps_cache: HashMap<String, Vec<PrefixDependency>>,
    pub(crate) snaps_cache: HashMap<String, Vec<GameSnapshot>>,
    pub(crate) defender_cache: HashMap<String, DefenderStatus>,
    pub(crate) achievements_cache: HashMap<String, Vec<tk_core::achievements::UnlockedAchievement>>,

    pub(crate) preflight: Option<PreFlightState>,
    pub(crate) deps_modal_game_id: Option<String>,
    pub(crate) browse_tx:
        tokio::sync::mpsc::UnboundedSender<(crate::views::install_modal::BrowseTarget, PathBuf)>,
    browse_rx:
        tokio::sync::mpsc::UnboundedReceiver<(crate::views::install_modal::BrowseTarget, PathBuf)>,
    filter_popover_open: bool,
    quick_magnet_input: String,

    dl_history: VecDeque<f32>,
    write_history: VecDeque<f32>,
    ul_history: VecDeque<f32>,
    perf_details_open: bool,
    total_ram_mb: u64,
    avail_ram_mb: u64,
    cpu_usage_pct: f32,

    art_cache: ArtCache,
    pub(crate) toast_text: Option<String>,
    pub(crate) preferred_lang_buf: String,
    default_install_buf: String,
    max_dl_mbps_buf: f32,
    max_ul_mbps_buf: f32,
    #[cfg(target_os = "linux")]
    pub(crate) settings_proton_cachyos: bool,
    #[cfg(target_os = "linux")]
    pub(crate) settings_default_fsr4: bool,
    #[cfg(target_os = "linux")]
    pub(crate) settings_default_mangohud: bool,
    #[cfg(target_os = "linux")]
    pub(crate) settings_default_gamescope: bool,
    #[cfg(target_os = "windows")]
    #[allow(dead_code)]
    pub(crate) settings_defender_auto: bool,
    #[cfg(target_os = "linux")]
    lutris_modal: Option<LutrisImportModalState>,
    #[cfg(target_os = "windows")]
    windows_import_modal: Option<WindowsImportModalState>,
    pub(crate) quick_delete_confirm: Option<(String, bool)>,
    pub(crate) defender_status: DefenderComputerStatus,
    pub(crate) defender_exclusions: Vec<DefenderExclusionRecord>,
    pub(crate) quarantine_alerts: Vec<QuarantineAlert>,
    pub(crate) defender_consent: Option<DefenderConsentState>,
    pub(crate) launch_errors: HashMap<String, String>,
    #[cfg(target_os = "linux")]
    pub(crate) cpuid_audit: Option<CpuidAuditReport>,
    #[cfg(target_os = "linux")]
    pub(crate) linuwux_version: Option<String>,
    #[cfg(target_os = "linux")]
    pub(crate) umip_cmd: String,
    #[cfg(target_os = "linux")]
    pub(crate) umip_modal_open: bool,

    screenshot_path: Option<PathBuf>,
    screenshot_frames: u32,
    screenshot_requested: bool,
    pub(crate) scroll_to_app_updates: bool,
    gamepad: crate::gamepad::GamepadManager,
    pub(crate) gamepad_mode: bool,
    gamepad_focus_idx: usize,
    gamepad_grid_cols: usize,
    gamepad_cooldown_until: Option<std::time::Instant>,
    exit_for_game: bool,
}

impl TelekinesisApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        screenshot_path: Option<PathBuf>,
        initial_tab: Option<&str>,
    ) -> Self {
        theme::install_fonts(&cc.egui_ctx);
        theme::apply(&cc.egui_ctx);
        egui_extras::install_image_loaders(&cc.egui_ctx);

        let paths = AppPaths::discover();
        let default_settings =
            Settings::with_defaults(paths.default_games_dir.clone(), paths.staging_dir.clone());
        let preferred_lang_buf = default_settings.preferred_languages.join(", ");
        let default_install_buf = default_settings
            .default_install_dir
            .to_string_lossy()
            .to_string();
        let backend = spawn_backend(cc.egui_ctx.clone());

        let mut nav = NavHistory::default();
        if let Some(tab) = initial_tab {
            match tab {
                "downloads" => nav.push(NavRoute::Downloads),
                "storage" | "runners" => nav.push(NavRoute::RunnersAndPrefixes),
                "settings" => nav.push(NavRoute::Settings),
                _ => {}
            }
        }

        #[cfg(target_os = "linux")]
        let _ = backend.cmd_tx.try_send(BackendCommand::RefreshCpuidAudit);
        #[cfg(target_os = "windows")]
        let _ = backend
            .cmd_tx
            .try_send(BackendCommand::RefreshDefenderState);

        let (browse_tx, browse_rx) = tokio::sync::mpsc::unbounded_channel();

        Self {
            backend,
            browse_tx,
            browse_rx,
            nav,
            right_dock_open: false,
            inspector_tab: InspectorTab::Inspector,
            category: LibraryCategory::AllGames,
            view_mode: ViewMode::Grid,
            sort_by: SortBy::RecentlyPlayed,
            filter: LibraryFilter::default(),
            search_query: String::new(),
            favorites: HashSet::new(),
            storage_cat: StorageCategory::ProtonRunners,
            keep_base_template: true,
            keep_previous_runner: true,
            settings: default_settings,
            games: Vec::new(),
            jobs: Vec::new(),
            runners: Vec::new(),
            drives: Vec::new(),
            running_ids: HashSet::new(),
            prefix_stats: PrefixStats::default(),
            inspector_game_id: None,
            deps_cache: HashMap::new(),
            snaps_cache: HashMap::new(),
            defender_cache: HashMap::new(),
            achievements_cache: HashMap::new(),
            preflight: None,
            deps_modal_game_id: None,
            filter_popover_open: false,
            quick_magnet_input: String::new(),
            dl_history: VecDeque::from(vec![0.0; 48]),
            write_history: VecDeque::from(vec![0.0; 48]),
            ul_history: VecDeque::from(vec![0.0; 48]),
            perf_details_open: false,
            total_ram_mb: 0,
            avail_ram_mb: 0,
            cpu_usage_pct: 0.0,
            art_cache: ArtCache::new(),
            toast_text: None,
            preferred_lang_buf,
            default_install_buf,
            max_dl_mbps_buf: 0.0,
            max_ul_mbps_buf: 0.0,
            #[cfg(target_os = "linux")]
            settings_proton_cachyos: true,
            #[cfg(target_os = "linux")]
            settings_default_fsr4: true,
            #[cfg(target_os = "linux")]
            settings_default_mangohud: false,
            #[cfg(target_os = "linux")]
            settings_default_gamescope: false,
            #[cfg(target_os = "windows")]
            settings_defender_auto: true,
            #[cfg(target_os = "linux")]
            lutris_modal: None,
            #[cfg(target_os = "windows")]
            windows_import_modal: None,
            quick_delete_confirm: None,
            defender_status: DefenderComputerStatus::default(),
            defender_exclusions: Vec::new(),
            quarantine_alerts: Vec::new(),
            defender_consent: None,
            launch_errors: HashMap::new(),
            #[cfg(target_os = "linux")]
            cpuid_audit: None,
            #[cfg(target_os = "linux")]
            linuwux_version: None,
            #[cfg(target_os = "linux")]
            umip_cmd: String::new(),
            #[cfg(target_os = "linux")]
            umip_modal_open: false,
            screenshot_path,
            screenshot_frames: 0,
            screenshot_requested: false,
            scroll_to_app_updates: false,
            gamepad: crate::gamepad::GamepadManager::new(),
            gamepad_mode: false,
            gamepad_focus_idx: 0,
            gamepad_grid_cols: 4,
            gamepad_cooldown_until: None,
            exit_for_game: false,
        }
    }

    pub fn active_dock_clearance(&self) -> f32 {
        if active_jobs(&self.jobs).is_empty() {
            0.0
        } else {
            164.0
        }
    }

    pub(crate) fn send_cmd(&self, cmd: BackendCommand) {
        let _ = self.backend.cmd_tx.try_send(cmd);
    }

    pub(crate) fn lang(&self) -> crate::i18n::AppLang {
        crate::i18n::AppLang::from_code(&self.settings.ui_language)
    }

    pub(crate) fn tr(&self, key: crate::i18n::TextKey) -> &'static str {
        crate::i18n::tr(self.lang(), key)
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn open_lutris_import_modal(&mut self) {
        self.lutris_modal = Some(LutrisImportModalState {
            loading: true,
            items: Vec::new(),
            selected: Vec::new(),
            prefix_mode: PrefixImportMode::InPlace,
            checked_paths: Vec::new(),
            errors: Vec::new(),
        });
        self.send_cmd(BackendCommand::DiscoverLutris);
    }

    fn open_preflight_with(&mut self, uri: Option<String>) {
        let decision = evaluate_system_ram_cap(self.settings.ram_cap_mode);
        let mut state = PreFlightState::new(
            &self.settings,
            decision.total_ram_mb * 1024 * 1024,
            decision.available_ram_mb * 1024 * 1024,
        );
        if let Some(u) = uri {
            state.source_input = u.clone();
            state.resolving = true;
            self.send_cmd(BackendCommand::ResolveRepack { source_uri: u });
        }
        state.steam_games_loading = true;
        self.send_cmd(BackendCommand::DiscoverSteamGames);
        self.preflight = Some(state);
    }

    fn is_overlay_open() -> bool {
        let dir = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/tmp"));
        let path = dir.join("tk-overlay-open");
        if !path.exists() {
            return false;
        }
        // Clear stale flag if the recorded overlay PID is no longer alive.
        #[cfg(target_os = "linux")]
        if let Ok(raw) = std::fs::read_to_string(&path)
            && let Ok(pid) = raw.trim().parse::<i32>()
            && pid > 1
            && unsafe { libc::kill(pid, 0) != 0 }
        {
            let _ = std::fs::remove_file(&path);
            return false;
        }
        true
    }

    fn poll_gamepad(&mut self, ctx: &egui::Context) {
        let now = std::time::Instant::now();
        let window_focused = ctx.input(|i| i.viewport().focused.unwrap_or(false));
        let overlay_open = Self::is_overlay_open();

        // While the overlay is open OR Telekinesis is unfocused, drain and reset
        // ALL gilrs events/state and extend a 350ms post-close cooldown so the
        // button press that closes the overlay never leaks into Telekinesis.
        if overlay_open || !window_focused {
            self.gamepad.drain_and_reset();
            self.gamepad_cooldown_until = Some(now + std::time::Duration::from_millis(350));
            return;
        }

        if let Some(until) = self.gamepad_cooldown_until {
            if now < until {
                self.gamepad.drain_and_reset();
                ctx.request_repaint_after(std::time::Duration::from_millis(32));
                return;
            }
            self.gamepad_cooldown_until = None;
        }

        let actions = self.gamepad.poll();

        // Suspend normal Telekinesis gamepad navigation whenever a child game process
        // is actively running.
        if !self.running_ids.is_empty() && !window_focused {
            return;
        }

        if self.gamepad.has_connected_gamepad() && window_focused {
            ctx.request_repaint_after(std::time::Duration::from_millis(32));
        }
        if actions.is_empty() {
            return;
        }

        // Guard editable text fields (exe path, working dir, launch args, search) so
        // controller navigation never gets trapped inside them.
        if ctx.egui_wants_keyboard_input() {
            if actions
                .iter()
                .any(|a| matches!(a, crate::gamepad::GamepadAction::Back))
            {
                ctx.memory_mut(|m| {
                    if let Some(id) = m.focused() {
                        m.surrender_focus(id);
                    }
                });
            }
            return;
        }

        self.gamepad_mode = true;
        let empty_overrides = HashSet::new();
        let filtered = filter_and_sort_games(
            &self.games,
            self.category,
            &self.search_query,
            self.sort_by,
            &self.filter,
            &self.favorites,
            &empty_overrides,
        );
        let count = filtered.len();
        let cols = self.gamepad_grid_cols.max(1);

        // If a game is actively running while Telekinesis is focused, allow normal
        // browsing ONLY via keyboard/mouse; keep gamepad nav suspended except Back/Confirm
        // to resume the active game if the user explicitly presses Confirm on the banner.
        if !self.running_ids.is_empty() {
            for act in actions {
                if act == crate::gamepad::GamepadAction::Confirm {
                    self.resume_active_game_window();
                }
            }
            return;
        }

        for act in actions {
            match act {
                crate::gamepad::GamepadAction::Move(dir) => {
                    if count == 0 {
                        continue;
                    }
                    let mut idx = self.gamepad_focus_idx.min(count.saturating_sub(1));
                    idx = match dir {
                        crate::gamepad::GamepadDir::Left => idx.saturating_sub(1),
                        crate::gamepad::GamepadDir::Right => (idx + 1).min(count - 1),
                        crate::gamepad::GamepadDir::Up => idx.saturating_sub(cols),
                        crate::gamepad::GamepadDir::Down => (idx + cols).min(count - 1),
                    };
                    self.gamepad_focus_idx = idx;
                    if let Some(g) = filtered.get(idx) {
                        self.inspector_game_id = Some(g.game_id.clone());
                    }
                }
                crate::gamepad::GamepadAction::Confirm => {
                    if self.preflight.is_some()
                        || self.deps_modal_game_id.is_some()
                        || self.quick_delete_confirm.is_some()
                    {
                        continue;
                    }
                    if self.nav.current() == NavRoute::Library
                        && let Some(gid) = self.inspector_game_id.clone().or_else(|| {
                            filtered
                                .get(self.gamepad_focus_idx.min(count.saturating_sub(1)))
                                .map(|g| g.game_id.clone())
                        })
                        && let Some(g) = self.games.iter().find(|x| x.game_id == gid)
                    {
                        if g.is_uninstalled {
                            self.send_cmd(BackendCommand::ReinstallGame {
                                game_id: gid,
                            });
                        } else {
                            self.send_cmd(BackendCommand::LaunchGame { game_id: gid });
                        }
                    }
                }
                crate::gamepad::GamepadAction::Back => {
                    if self.quick_delete_confirm.is_some() {
                        self.quick_delete_confirm = None;
                    } else if self.deps_modal_game_id.is_some() {
                        self.deps_modal_game_id = None;
                    } else if self.preflight.is_some() {
                        self.preflight = None;
                    } else if self.right_dock_open {
                        self.right_dock_open = false;
                    } else if self.filter_popover_open {
                        self.filter_popover_open = false;
                    } else if self.nav.current() != NavRoute::Library {
                        self.nav.push(NavRoute::Library);
                    }
                }
                crate::gamepad::GamepadAction::Options => {
                    if self.nav.current() == NavRoute::Library && count > 0 {
                        if self.inspector_game_id.is_none()
                            && let Some(g) = filtered.get(self.gamepad_focus_idx.min(count - 1))
                        {
                            self.inspector_game_id = Some(g.game_id.clone());
                        }
                        self.right_dock_open = !self.right_dock_open;
                        self.inspector_tab = InspectorTab::Inspector;
                    }
                }
                crate::gamepad::GamepadAction::PrevSection => {
                    let prev = match self.nav.current() {
                        NavRoute::Library => NavRoute::Settings,
                        NavRoute::Downloads => NavRoute::Library,
                        NavRoute::RunnersAndPrefixes => NavRoute::Downloads,
                        NavRoute::Settings => NavRoute::RunnersAndPrefixes,
                    };
                    self.nav.push(prev);
                }
                crate::gamepad::GamepadAction::NextSection => {
                    let next = match self.nav.current() {
                        NavRoute::Library => NavRoute::Downloads,
                        NavRoute::Downloads => NavRoute::RunnersAndPrefixes,
                        NavRoute::RunnersAndPrefixes => NavRoute::Settings,
                        NavRoute::Settings => NavRoute::Library,
                    };
                    self.nav.push(next);
                }
            }
        }
    }

    fn saved_gaming_window_id(&self) -> Option<String> {
        let path = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/tmp"))
            .join("telekinesis-gaming-state.json");
        let raw = std::fs::read_to_string(path).ok()?;
        let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
        val.get("active_game_window_id")
            .and_then(|v| v.as_str().map(str::to_string).or_else(|| v.as_u64().map(|n| n.to_string())))
            .filter(|s| !s.is_empty())
    }

    fn resume_active_game_window(&self) {
        if let Some(win_id) = self.saved_gaming_window_id() {
            let _ = std::process::Command::new("niri")
                .args(["msg", "action", "focus-window", "--id", &win_id])
                .spawn();
        }
    }

    fn render_resume_game_banner(&mut self, ui: &mut Ui) {
        let Some(active_id) = self.running_ids.iter().next().cloned() else {
            return;
        };
        let title = self
            .games
            .iter()
            .find(|g| g.game_id == active_id)
            .map(|g| g.title.clone())
            .unwrap_or_else(|| "Active Game".to_string());
        let has_win_id = self.saved_gaming_window_id().is_some();

        Frame::NONE
            .fill(theme::GOLD_TINT_BG)
            .stroke(Stroke::new(1.0_f32, theme::GOLD_TINT_BORDER))
            .corner_radius(theme::RADIUS_INSET)
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("Running: {title}"))
                            .color(theme::TEXT_PRIMARY)
                            .strong(),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Stop Game").clicked() {
                            self.send_cmd(BackendCommand::StopGame {
                                game_id: active_id.clone(),
                            });
                        }
                        if has_win_id
                            && ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Resume Game (A)")
                                            .color(theme::ON_GOLD_INK)
                                            .strong(),
                                    )
                                    .fill(theme::ACCENT_PRIMARY),
                                )
                                .clicked()
                        {
                            self.resume_active_game_window();
                        }
                    });
                });
            });
        ui.add_space(10.0);
    }

    fn drain_events(&mut self) {
        let mut scan_local_folder: Option<PathBuf> = None;
        while let Ok((target, path)) = self.browse_rx.try_recv() {
            match target {
                crate::views::install_modal::BrowseTarget::Source => {
                    if let Some(modal) = self.preflight.as_mut() {
                        modal.source_input = path.to_string_lossy().to_string();
                    }
                }
                crate::views::install_modal::BrowseTarget::LocalGame => {
                    if let Some(modal) = self.preflight.as_mut() {
                        modal.local_game_input = path.to_string_lossy().to_string();
                    }
                    scan_local_folder = Some(path);
                }
                crate::views::install_modal::BrowseTarget::LocalExe => {
                    if let Some(modal) = self.preflight.as_mut() {
                        modal.local_exe_input = path.to_string_lossy().to_string();
                    }
                }
                crate::views::install_modal::BrowseTarget::SteamExe => {
                    if let Some(modal) = self.preflight.as_mut() {
                        modal.steam_exe_input = path.to_string_lossy().to_string();
                    }
                }
                crate::views::install_modal::BrowseTarget::Staging => {
                    if let Some(modal) = self.preflight.as_mut() {
                        modal.staging_dir = path;
                    }
                }
                crate::views::install_modal::BrowseTarget::InstallDir => {
                    if let Some(modal) = self.preflight.as_mut() {
                        modal.install_dir = path;
                    }
                }
                crate::views::install_modal::BrowseTarget::InspectorExe(game_id) => {
                    if let Some(game) = self.games.iter_mut().find(|g| g.game_id == game_id) {
                        game.exe_path = path.clone();
                        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
                            game.working_dir = Some(parent.to_path_buf());
                        }
                        let updated = game.clone();
                        self.send_cmd(BackendCommand::UpdateGameConfig(updated));
                    }
                }
                crate::views::install_modal::BrowseTarget::InspectorWorkDir(game_id) => {
                    if let Some(game) = self.games.iter_mut().find(|g| g.game_id == game_id) {
                        game.working_dir = Some(path);
                        let updated = game.clone();
                        self.send_cmd(BackendCommand::UpdateGameConfig(updated));
                    }
                }
            }
        }
        if let Some(folder) = scan_local_folder {
            self.send_cmd(BackendCommand::ScanLocalFolderPreview { folder });
        }
        let mut events = Vec::new();
        if let Ok(mut rx) = self.backend.event_rx.lock() {
            while let Ok(ev) = rx.try_recv() {
                events.push(ev);
            }
        }

        for ev in events {
            match ev {
                UiEvent::InitialState {
                    settings,
                    games,
                    jobs,
                    runners,
                    drives,
                    prefix_stats,
                } => {
                    self.preferred_lang_buf = settings.preferred_languages.join(", ");
                    self.default_install_buf =
                        settings.default_install_dir.to_string_lossy().to_string();
                    self.max_dl_mbps_buf = settings.max_download_kbps as f32 / 1024.0;
                    self.max_ul_mbps_buf = settings.max_upload_kbps as f32 / 1024.0;
                    self.settings = settings;
                    self.games = games;
                    self.jobs = jobs;
                    self.runners = runners;
                    self.drives = drives;
                    self.prefix_stats = prefix_stats;
                }
                UiEvent::RepackResolved(res) => {
                    if let Some(modal) = self.preflight.as_mut() {
                        modal.resolving = false;
                        match res {
                            Ok(resolved) => {
                                modal.error = None;
                                modal.unverified_acknowledged = false;
                                modal.files = resolved.files.clone();
                                modal.install_dir = tk_core::paths::game_title_install_dir(
                                    &self.settings.default_install_dir,
                                    &resolved.title,
                                );
                                modal.staging_dir =
                                    self.settings.default_staging_dir.join(&resolved.info_hash);
                                modal.resolved = Some(resolved);
                            }
                            Err(e) => {
                                modal.error = Some(e);
                            }
                        }
                    }
                }
                UiEvent::JobsUpdated(jobs) => self.jobs = jobs,
                UiEvent::GamesUpdated(games) => {
                    self.games = games;
                    self.art_cache.clear_failed();
                }
                UiEvent::RunnersUpdated(runners) => self.runners = runners,
                UiEvent::DependenciesLoaded { game_id, deps } => {
                    self.deps_cache.insert(game_id, deps);
                }
                UiEvent::SnapshotsLoaded { game_id, snaps } => {
                    self.snaps_cache.insert(game_id, snaps);
                }
                UiEvent::DefenderLoaded { game_id, status } => {
                    self.defender_cache.insert(game_id, status);
                }
                UiEvent::AchievementsLoaded {
                    game_id,
                    achievements,
                } => {
                    self.achievements_cache.insert(game_id, achievements);
                }
                UiEvent::AchievementUnlocked {
                    game_id,
                    game_title,
                    achievement,
                } => {
                    self.toast_text = Some(format!(
                        "Achievement Unlocked ({}): {}",
                        game_title, achievement.display_name
                    ));
                    let entry = self.achievements_cache.entry(game_id).or_default();
                    if !entry
                        .iter()
                        .any(|a| a.achievement_key == achievement.achievement_key)
                    {
                        entry.insert(0, achievement);
                    }
                }
                UiEvent::PrefixStatsLoaded(stats) => self.prefix_stats = stats,
                UiEvent::TelemetryTick {
                    download_mbps,
                    write_mbps,
                    upload_mbps,
                    total_ram_mb,
                    avail_ram_mb,
                    cpu_usage_pct,
                    drives,
                    running_game_ids,
                } => {
                    push_sample(&mut self.dl_history, download_mbps);
                    push_sample(&mut self.write_history, write_mbps);
                    push_sample(&mut self.ul_history, upload_mbps);
                    self.total_ram_mb = total_ram_mb;
                    self.avail_ram_mb = avail_ram_mb;
                    self.cpu_usage_pct = cpu_usage_pct;
                    self.drives = drives;
                    self.running_ids = running_game_ids;
                }
                UiEvent::Toast(msg) => self.toast_text = Some(msg),
                #[cfg(target_os = "linux")]
                UiEvent::LutrisDiscovered(report) => {
                    let selected = report.games.iter().map(|i| !i.already_imported).collect();
                    self.lutris_modal = Some(LutrisImportModalState {
                        loading: false,
                        items: report.games,
                        selected,
                        prefix_mode: PrefixImportMode::InPlace,
                        checked_paths: report.checked_paths,
                        errors: report.errors,
                    });
                }
                #[cfg(target_os = "windows")]
                UiEvent::WindowsGamesDiscovered(items) => {
                    let selected = vec![true; items.len()];
                    self.windows_import_modal = Some(WindowsImportModalState {
                        items,
                        selected,
                        dont_ask_again: false,
                    });
                }
                UiEvent::DefenderStateLoaded {
                    status,
                    exclusions,
                    alerts,
                } => {
                    self.defender_status = status;
                    self.defender_exclusions = exclusions;
                    if !alerts.is_empty() {
                        self.quarantine_alerts = alerts;
                    }
                }
                UiEvent::LaunchFailed { game_id, error } => {
                    self.launch_errors.insert(game_id, error);
                }
                UiEvent::LaunchCleared { game_id } => {
                    self.launch_errors.remove(&game_id);
                }
                UiEvent::ExitForLaunchedGame => {
                    self.exit_for_game = true;
                }
                #[cfg(target_os = "linux")]
                UiEvent::CpuidAuditLoaded {
                    report,
                    linuwux_version,
                    umip_cmd,
                } => {
                    self.cpuid_audit = Some(report);
                    self.linuwux_version = linuwux_version;
                    self.umip_cmd = umip_cmd;
                }
                UiEvent::SteamGamesDiscovered(games) => {
                    if let Some(modal) = self.preflight.as_mut() {
                        modal.steam_games = Some(games);
                        modal.steam_games_loading = false;
                    }
                }
                UiEvent::SteamAppMetadataResolved(art) => {
                    if let Some(modal) = self.preflight.as_mut() {
                        modal.steam_resolving = false;
                        if let Some(ref a) = art
                            && modal.steam_title.trim().is_empty()
                        {
                            modal.steam_title = a.name.clone();
                        }
                        modal.steam_art_preview = art;
                    }
                }
                UiEvent::LocalFolderScanned {
                    folder,
                    exe_path,
                    steam_app_id,
                    title,
                } => {
                    if let Some(modal) = self.preflight.as_mut() {
                        modal.local_game_input = folder.to_string_lossy().to_string();
                        if let Some(exe) = exe_path {
                            modal.local_exe_input = exe.to_string_lossy().to_string();
                        }
                        if let Some(aid) = steam_app_id {
                            modal.local_appid_input = aid.to_string();
                        }
                        if modal.local_title_input.trim().is_empty() {
                            modal.local_title_input = title;
                        }
                    }
                }
            }
        }
    }

    fn handle_screenshot_hook(&mut self, ctx: &egui::Context) {
        let Some(ref out_path) = self.screenshot_path else {
            return;
        };
        let captured = ctx.input(|i| {
            i.events.iter().find_map(|ev| match ev {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(color_img) = captured {
            let w = color_img.width() as u32;
            let h = color_img.height() as u32;
            let raw: Vec<u8> = color_img
                .pixels
                .iter()
                .flat_map(|c| [c.r(), c.g(), c.b(), c.a()])
                .collect();
            if let Some(buf) = image::RgbaImage::from_raw(w, h, raw) {
                let _ = buf.save(out_path);
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        self.screenshot_frames += 1;
        if self.screenshot_frames >= 45 && !self.screenshot_requested {
            self.screenshot_requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }
        ctx.request_repaint();
    }

    pub(crate) fn load_cover_texture(
        &mut self,
        ctx: &egui::Context,
        game: &GameEntry,
    ) -> Option<egui::TextureHandle> {
        let path = game.cover_path.as_ref()?;
        self.art_cache.get_or_request(
            &self.backend.rt_handle,
            ctx,
            &game.game_id,
            ArtKind::Cover,
            path,
        )
    }

    #[allow(dead_code)]
    pub(crate) fn load_hero_texture(
        &mut self,
        ctx: &egui::Context,
        game: &GameEntry,
    ) -> Option<egui::TextureHandle> {
        let path = game.hero_path.as_ref()?;
        self.art_cache.get_or_request(
            &self.backend.rt_handle,
            ctx,
            &game.game_id,
            ArtKind::Hero,
            path,
        )
    }

    pub(crate) fn load_banner_texture(
        &mut self,
        ctx: &egui::Context,
        game: &GameEntry,
    ) -> Option<egui::TextureHandle> {
        let path = game
            .banner_path
            .as_ref()
            .filter(|p| p.exists())
            .or_else(|| game.hero_path.as_ref().filter(|p| p.exists()))
            .or_else(|| game.cover_path.as_ref().filter(|p| p.exists()))?;
        self.art_cache.get_or_request(
            &self.backend.rt_handle,
            ctx,
            &game.game_id,
            ArtKind::Banner,
            path,
        )
    }

    /// Top Navigation Bar (54px height, Longshot v1.3.1 stacked icon-above-label tabs).
    fn render_top_chrome(&mut self, ctx: &egui::Context, root_ui: &mut Ui) {
        let active_count = active_jobs(&self.jobs).len();
        let update_label = self
            .backend
            .updates
            .state
            .borrow()
            .release()
            .map(|release| format!("Update v{}", release.version));

        egui::Panel::top("tk_top_chrome")
            .exact_size(60.0)
            .frame(Frame::NONE.inner_margin(Margin {
                left: 18,
                right: 24,
                top: 0,
                bottom: 0,
            }))
            .show_inside(root_ui, |ui| {
                ui.set_clip_rect(ui.max_rect());
                let header_rect = ui.max_rect();
                let mid_y = header_rect.center().y;
                let tabs_total_w = 84.0 * 4.0 + 8.0 * 3.0; // 360px
                let mut tabs_x = header_rect.center().x;
                if let Some(label) = &update_label {
                    let pill_width = ui
                        .painter()
                        .layout_no_wrap(
                            label.clone(),
                            theme::update_pill_font(),
                            theme::updates::GOLD_TEXT,
                        )
                        .size()
                        .x
                        .min(130.0)
                        + 22.0;
                    let actions_width = 3.0 * 28.0 + 2.0 * 6.0 + 25.0 + 34.0;
                    tabs_x = tabs_x.min(
                        header_rect.max.x
                            - actions_width
                            - 10.0
                            - pill_width
                            - 12.0
                            - tabs_total_w / 2.0,
                    );
                }
                let center_rect =
                    Rect::from_center_size(pos2(tabs_x, mid_y), vec2(tabs_total_w, 48.0));

                // Left Header: icons/iconinsidetheapp.svg (target_h = 28px, max_w = 180px)
                let left_rect = Rect::from_min_max(
                    pos2(header_rect.min.x, mid_y - 24.0),
                    pos2(
                        (center_rect.min.x - 12.0).max(header_rect.min.x),
                        mid_y + 24.0,
                    ),
                );
                ui.scope_builder(egui::UiBuilder::new().max_rect(left_rect), |ui| {
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        widgets::spoon_anim::render_header_logo(ui, left_rect.width().min(180.0));

                        let drag_w = ui.available_width().max(0.0);
                        if drag_w > 4.0 {
                            let (_, drag_resp) =
                                ui.allocate_exact_size(vec2(drag_w, 48.0), Sense::drag());
                            if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                                ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                            }
                        }
                    });
                });

                // Center: 4 equal 84x48px stacked nav tabs centered on (header_rect.center().x, mid_y)
                ui.scope_builder(egui::UiBuilder::new().max_rect(center_rect), |ui| {
                    let active_idx = match self.nav.current() {
                        NavRoute::Library => 0,
                        NavRoute::Downloads => 1,
                        NavRoute::RunnersAndPrefixes => 2,
                        NavRoute::Settings => 3,
                    };
                    let target_x = center_rect.min.x + active_idx as f32 * (84.0 + 8.0);
                    let nav_x =
                        ctx.animate_value_with_time(egui::Id::new("nav_pill_x"), target_x, 0.15);
                    let pill_rect =
                        Rect::from_min_size(pos2(nav_x, center_rect.min.y), vec2(84.0, 48.0));
                    ui.painter().rect_filled(
                        pill_rect,
                        CornerRadius::same(10),
                        Color32::from_rgb(0x28, 0x22, 0x1c),
                    );

                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        for (route, glyph, label) in [
                            (
                                NavRoute::Library,
                                icons::SQUARES_FOUR,
                                self.tr(crate::i18n::TextKey::NavLibrary),
                            ),
                            (
                                NavRoute::Downloads,
                                icons::DOWNLOAD_SIMPLE,
                                self.tr(crate::i18n::TextKey::NavDownloads),
                            ),
                            (
                                NavRoute::RunnersAndPrefixes,
                                icons::HARD_DRIVES,
                                self.tr(crate::i18n::TextKey::NavStorage),
                            ),
                            (
                                NavRoute::Settings,
                                icons::GEAR,
                                self.tr(crate::i18n::TextKey::NavSettings),
                            ),
                        ] {
                            let active = self.nav.current() == route;
                            let resp = widgets::stacked_nav_tab(ui, glyph, label, active);
                            if route == NavRoute::Downloads && active_count > 0 {
                                ui.painter().circle_filled(
                                    pos2(resp.rect.max.x - 12.0, resp.rect.min.y + 10.0),
                                    3.5,
                                    theme::ACCENT_TELEMETRY,
                                );
                            }
                            if resp.clicked() {
                                self.nav.push(route);
                                if route == NavRoute::RunnersAndPrefixes {
                                    self.send_cmd(BackendCommand::RefreshPrefixStats);
                                }
                            }
                        }
                    });
                });

                // Right Header (header_rect.max.x, right-to-left on mid_y)
                let right_rect = Rect::from_min_max(
                    pos2(
                        (center_rect.max.x + 12.0).min(header_rect.max.x),
                        mid_y - 24.0,
                    ),
                    pos2(header_rect.max.x, mid_y + 24.0),
                );
                ui.scope_builder(egui::UiBuilder::new().max_rect(right_rect), |ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;

                        if widgets::circle_caption_button(ui, icons::X, true, "Close").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        ui.add_space(6.0);
                        if widgets::circle_caption_button(ui, icons::SQUARE, false, "Maximize")
                            .clicked()
                        {
                            let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_max));
                        }
                        ui.add_space(6.0);
                        if widgets::circle_caption_button(ui, icons::MINUS, false, "Minimize")
                            .clicked()
                        {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }

                        ui.add_space(12.0);
                        let (div_rect, _) = ui.allocate_exact_size(vec2(1.0, 22.0), Sense::hover());
                        ui.painter()
                            .rect_filled(div_rect, CornerRadius::ZERO, theme::BORDER);
                        ui.add_space(12.0);

                        let add_galley = ui.painter().layout_no_wrap(
                            self.tr(crate::i18n::TextKey::AddAGame).to_string(),
                            egui::FontId::proportional(12.5),
                            Color32::from_rgb(0x14, 0x14, 0x16),
                        );
                        let add_w = 12.0 + 12.0 + 6.0 + add_galley.size().x + 12.0;
                        let (add_rect, add_resp) =
                            ui.allocate_exact_size(vec2(add_w, 34.0), Sense::click());
                        let add_bg = if add_resp.hovered() {
                            Color32::from_rgb(0xd9, 0xaa, 0x32)
                        } else {
                            Color32::from_rgb(0xc9, 0x9a, 0x26)
                        };
                        let ap = ui.painter();
                        ap.rect_filled(add_rect, CornerRadius::same(8), add_bg);
                        let plus_cx = add_rect.min.x + 12.0 + 6.0;
                        let plus_cy = add_rect.center().y;
                        let plus_stroke =
                            Stroke::new(1.75_f32, Color32::from_rgb(0x14, 0x14, 0x16));
                        ap.line_segment(
                            [pos2(plus_cx - 6.0, plus_cy), pos2(plus_cx + 6.0, plus_cy)],
                            plus_stroke,
                        );
                        ap.line_segment(
                            [pos2(plus_cx, plus_cy - 6.0), pos2(plus_cx, plus_cy + 6.0)],
                            plus_stroke,
                        );
                        ap.galley(
                            pos2(
                                add_rect.min.x + 12.0 + 12.0 + 6.0,
                                add_rect.center().y - add_galley.size().y * 0.5,
                            ),
                            add_galley,
                            Color32::from_rgb(0x14, 0x14, 0x16),
                        );
                        if add_resp
                            .on_hover_text("Add Repack, Steam, or Local Game")
                            .clicked()
                        {
                            self.open_preflight_with(None);
                        }

                        if let Some(label) = &update_label {
                            ui.add_space(10.0);
                            let button = egui::Button::new(
                                RichText::new(label)
                                    .font(theme::update_pill_font())
                                    .color(theme::updates::GOLD_TEXT),
                            )
                            .truncate()
                            .min_size(vec2(0.0, 26.0))
                            .fill(theme::updates::GOLD_BG)
                            .stroke(Stroke::new(1.0_f32, theme::updates::GOLD_BORDER))
                            .corner_radius(theme::RADIUS_PILL);
                            if ui
                                .scope(|ui| {
                                    ui.set_max_width(ui.available_width().min(152.0));
                                    ui.spacing_mut().button_padding = vec2(11.0, 3.0);
                                    ui.add(button)
                                })
                                .inner
                                .on_hover_text(format!("{label} - view App Updates in Settings"))
                                .clicked()
                            {
                                self.nav.push(NavRoute::Settings);
                                self.scroll_to_app_updates = true;
                            }
                        }

                        let drag_w = ui.available_width().max(0.0);
                        if drag_w > 4.0 {
                            let (_, drag_resp) =
                                ui.allocate_exact_size(vec2(drag_w, 48.0), Sense::drag());
                            if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                                ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                            }
                        }
                    });
                });
            });
    }

    fn render_right_dock(&mut self, ctx: &egui::Context, root_ui: &mut Ui) {
        let drawer_t = ctx.animate_bool_with_time(
            egui::Id::new("inspector_drawer_t"),
            self.right_dock_open,
            0.18,
        );
        if drawer_t <= 0.001 {
            return;
        }
        let ease = 1.0 - (1.0 - drawer_t).powi(3);
        let current_w = (340.0 * ease).round().max(1.0);

        egui::Panel::right("tk_inspector_dock")
            .exact_size(current_w)
            .frame(
                Frame::new()
                    .fill(theme::CARD_BG)
                    .inner_margin(Margin::same(16))
                    .stroke(Stroke::new(1.0_f32, theme::BORDER)),
            )
            .show_inside(root_ui, |ui| {
                let drawer_clip = ui.clip_rect().intersect(ui.max_rect());
                let fixed_inner =
                    Rect::from_min_size(ui.max_rect().min, vec2(308.0, ui.max_rect().height()));
                ui.scope_builder(egui::UiBuilder::new().max_rect(fixed_inner), |ui| {
                    ui.set_clip_rect(drawer_clip);
                    ui.multiply_opacity(ease);
                    ui.set_width(308.0);
                    ui.horizontal(|ui| {
                        if widgets::sub_tab(
                            ui,
                            "Inspector",
                            self.inspector_tab == InspectorTab::Inspector,
                        )
                        .clicked()
                        {
                            self.inspector_tab = InspectorTab::Inspector;
                        }
                        ui.add_space(12.0);
                        if widgets::sub_tab(
                            ui,
                            "Achievements",
                            self.inspector_tab == InspectorTab::Achievements,
                        )
                        .clicked()
                        {
                            self.inspector_tab = InspectorTab::Achievements;
                            if let Some(gid) = self.inspector_game_id.clone() {
                                self.send_cmd(BackendCommand::LoadGameDetails { game_id: gid });
                            }
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if widgets::icon_button(
                                ui,
                                vec2(26.0, 26.0),
                                false,
                                "Close Dock",
                                icons::X,
                            )
                            .clicked()
                            {
                                self.right_dock_open = false;
                            }
                        });
                    });
                    ui.separator();

                    ScrollArea::vertical().show(ui, |ui| match self.inspector_tab {
                        InspectorTab::Inspector => {
                            crate::views::inspector::render_inspector_tab(self, ctx, ui)
                        }
                        InspectorTab::Achievements => self.render_achievements_tab(ui),
                    });
                });
            });
    }

    fn render_achievements_tab(&mut self, ui: &mut Ui) {
        ui.label(
            RichText::new("Unlocked Achievements")
                .size(theme::FONT_SECTION)
                .strong()
                .color(theme::TEXT_SECTION),
        );
        ui.add_space(8.0);
        let Some(selected_id) = self.inspector_game_id.as_ref() else {
            ui.label(
                RichText::new("Select a game to view unlocked achievements.")
                    .size(theme::FONT_BODY)
                    .color(theme::TEXT_MUTED),
            );
            return;
        };
        let list = self
            .achievements_cache
            .get(selected_id)
            .cloned()
            .unwrap_or_default();
        if list.is_empty() {
            Frame::new()
                .fill(theme::INSET_BG)
                .stroke(Stroke::new(1.0_f32, theme::BORDER))
                .corner_radius(theme::RADIUS_INSET)
                .inner_margin(Margin::same(14))
                .show(ui, |ui| {
                    ui.set_width((ui.available_width() - 28.0).max(120.0));
                    ui.label(
                        RichText::new("No achievements unlocked yet")
                            .size(theme::FONT_BODY)
                            .color(theme::TEXT_MUTED),
                    );
                });
        } else {
            ScrollArea::vertical()
                .id_salt("achievements_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for ach in &list {
                        Frame::new()
                            .fill(theme::INSET_BG)
                            .stroke(Stroke::new(1.0_f32, theme::BORDER))
                            .corner_radius(theme::RADIUS_INSET)
                            .inner_margin(Margin::same(12))
                            .show(ui, |ui| {
                                ui.set_width((ui.available_width() - 24.0).max(120.0));
                                ui.horizontal(|ui| {
                                    icons::paint_star_icon(
                                        ui.painter(),
                                        ui.next_widget_position() + vec2(7.0, 8.0),
                                        6.0,
                                        true,
                                        theme::ACCENT_PRIMARY,
                                    );
                                    ui.add_space(18.0);
                                    ui.vertical(|ui| {
                                        ui.label(
                                            RichText::new(&ach.display_name)
                                                .strong()
                                                .size(theme::FONT_BODY)
                                                .color(theme::TEXT_PRIMARY),
                                        );
                                        if let Some(desc) = &ach.description {
                                            ui.label(
                                                RichText::new(desc)
                                                    .size(theme::FONT_CAPTION)
                                                    .color(theme::TEXT_BODY),
                                            );
                                        }
                                        ui.label(
                                            RichText::new(&ach.unlocked_at)
                                                .size(10.5)
                                                .color(theme::TEXT_FAINT),
                                        );
                                    });
                                });
                            });
                        ui.add_space(6.0);
                    }
                });
        }
    }

    fn render_library_view(&mut self, ctx: &egui::Context, root_ui: &mut Ui) {
        let mut filter_btn_rect = Rect::NOTHING;

        egui::CentralPanel::default()
            .frame(Frame::NONE)
            .show_inside(root_ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                // Sub-Header (48px height, 24px L/R padding, 1px bottom border)
                let (sub_outer, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 49.0), Sense::hover());
                let sub_rect = Rect::from_min_max(
                    pos2(sub_outer.min.x + 18.0, sub_outer.min.y),
                    pos2(sub_outer.max.x - 18.0, sub_outer.min.y + 48.0),
                );
                ui.scope_builder(egui::UiBuilder::new().max_rect(sub_rect), |ui| {
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        for (idx, (cat, label)) in [
                            (
                                LibraryCategory::AllGames,
                                self.tr(crate::i18n::TextKey::AllGames),
                            ),
                            (
                                LibraryCategory::Favorites,
                                self.tr(crate::i18n::TextKey::Favorites),
                            ),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            if idx > 0 {
                                ui.add_space(20.0);
                            }
                            if widgets::sub_tab(ui, label, self.category == cat).clicked() {
                                self.category = cat;
                            }
                        }

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            let active_filters = usize::from(self.filter.fsr4_only)
                                + usize::from(self.filter.has_prefix_overrides)
                                + usize::from(self.filter.installing_only)
                                + usize::from(self.category == LibraryCategory::Installed);
                            let filter_label = if active_filters > 0 {
                                format!("Filter & Sort ({active_filters})")
                            } else {
                                "Filter & Sort".to_string()
                            };
                            let resp = widgets::secondary_button(
                                ui,
                                Some(icons::SLIDERS_HORIZONTAL),
                                &filter_label,
                                None,
                                32.0,
                            );
                            filter_btn_rect = resp.rect;
                            let filter_btn_clicked = resp.clicked();
                            if filter_btn_clicked {
                                self.filter_popover_open = !self.filter_popover_open;
                            }

                            // Single-container 68x32px List / Grid segmented toggle
                            let (list_resp, grid_resp) = widgets::segmented_view_toggle(
                                ui,
                                self.view_mode == ViewMode::Grid,
                            );
                            if list_resp.clicked() {
                                self.view_mode = ViewMode::List;
                            }
                            if grid_resp.clicked() {
                                self.view_mode = ViewMode::Grid;
                            }

                            widgets::pill_search_bar(
                                ui,
                                &mut self.search_query,
                                240.0,
                                "Search library",
                            );
                        });
                    });
                });
                ui.painter().line_segment(
                    [
                        pos2(sub_outer.min.x + 18.0, sub_rect.max.y),
                        pos2(sub_outer.max.x - 18.0, sub_rect.max.y),
                    ],
                    Stroke::new(1.0_f32, theme::BORDER),
                );

                let override_ids: HashSet<String> = self
                    .deps_cache
                    .iter()
                    .filter(|(_, deps)| !deps.is_empty())
                    .map(|(id, _)| id.clone())
                    .collect();

                let filtered_games: Vec<GameEntry> = filter_and_sort_games(
                    &self.games,
                    self.category,
                    &self.search_query,
                    self.sort_by,
                    &self.filter,
                    &self.favorites,
                    &override_ids,
                )
                .into_iter()
                .cloned()
                .collect();

                let installing: Vec<InstallJob> = if self.category == LibraryCategory::Favorites {
                    Vec::new()
                } else {
                    dock_or_failed_jobs(&self.jobs)
                        .into_iter()
                        .cloned()
                        .collect()
                };

                if filtered_games.is_empty() && installing.is_empty() {
                    Frame::NONE
                        .inner_margin(Margin::symmetric(24, 20))
                        .show(ui, |ui| {
                            self.render_onboarding_card(ctx, ui);
                        });
                    return;
                }

                let scroll_out = ScrollArea::vertical()
                    .id_salt("library_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let viewport_clip = ui.clip_rect().intersect(ui.max_rect());
                        ui.set_clip_rect(viewport_clip);
                        Frame::NONE
                            .inner_margin(Margin {
                                left: 18,
                                right: 18,
                                top: 14,
                                bottom: 16,
                            })
                            .show(ui, |ui| {
                                self.render_resume_game_banner(ui);
                                match self.view_mode {
                                    ViewMode::Grid => {
                                        let avail = ui.available_width();
                                        let metrics =
                                            crate::views::library::compute_poster_grid_metrics(
                                                avail,
                                                self.settings.library_tile_width,
                                            );

                                        let mut items: Vec<(
                                            Option<GameEntry>,
                                            Option<InstallJob>,
                                        )> = installing
                                            .into_iter()
                                            .map(|j| (None, Some(j)))
                                            .collect();
                                        items.extend(
                                            filtered_games.into_iter().map(|g| (Some(g), None)),
                                        );

                                        self.gamepad_grid_cols = metrics.cols;
                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing.y = metrics.gutter;
                                            for row in items.chunks(metrics.cols) {
                                                ui.horizontal_top(|ui| {
                                                    ui.spacing_mut().item_spacing.x = metrics.gutter;
                                                    for (g_opt, j_opt) in row {
                                                        if let Some(g) = g_opt {
                                                            crate::views::library::render_cover_card(
                                                                self, ctx, ui, g, metrics,
                                                            );
                                                        } else if let Some(j) = j_opt {
                                                            match render_installing_card(
                                                                ui,
                                                                j,
                                                                metrics.cover_w,
                                                                metrics.cover_h,
                                                            ) {
                                                                InstallingCardAction::Cancel => {
                                                                    self.send_cmd(
                                                                        BackendCommand::CancelJob {
                                                                            job_id: j.job_id.clone(),
                                                                        },
                                                                    );
                                                                }
                                                                InstallingCardAction::Retry => {
                                                                    self.send_cmd(
                                                                        BackendCommand::RetryJob {
                                                                            job_id: j.job_id.clone(),
                                                                        },
                                                                    );
                                                                }
                                                                InstallingCardAction::None => {}
                                                            }
                                                        }
                                                    }
                                                });
                                            }
                                        });
                                    }
                                    ViewMode::List => {
                                        self.render_list_header(ui);
                                        ui.add_space(6.0);
                                        for g in &filtered_games {
                                            self.render_list_row(ctx, ui, g);
                                            ui.add_space(6.0);
                                        }
                                    }
                                }
                                let clearance = self.active_dock_clearance();
                                if clearance > 0.0 {
                                    ui.add_space(clearance);
                                }
                            });
                    });
                if self.view_mode == ViewMode::Grid
                    && ui.rect_contains_pointer(scroll_out.inner_rect)
                {
                    let zoom_delta = ctx.input(|i| {
                        if i.modifiers.ctrl {
                            i.smooth_scroll_delta.y
                        } else {
                            0.0
                        }
                    });
                    if zoom_delta.abs() > 0.1 {
                        self.settings.library_tile_width = (self.settings.library_tile_width
                            + zoom_delta * 0.25)
                            .clamp(130.0, 260.0);
                        self.send_cmd(BackendCommand::SaveSettings(self.settings.clone()));
                    }
                }
            });

        if self.filter_popover_open {
            let area_resp = egui::Area::new(egui::Id::new("library_filter_popover"))
                .order(egui::Order::Foreground)
                .pivot(Align2::RIGHT_TOP)
                .fixed_pos(pos2(filter_btn_rect.max.x, filter_btn_rect.max.y + 6.0))
                .show(ctx, |ui| {
                    Frame::new()
                        .fill(theme::CARD_BG)
                        .stroke(Stroke::new(1.0_f32, theme::BORDER))
                        .corner_radius(theme::RADIUS_CARD)
                        .inner_margin(Margin::same(14))
                        .show(ui, |ui| {
                            ui.set_width(268.0);
                            let (_, size_stopped) = render_card_size_slider_row(
                                ui,
                                &mut self.settings.library_tile_width,
                            );
                            if size_stopped {
                                self.send_cmd(BackendCommand::SaveSettings(self.settings.clone()));
                            }
                            ui.separator();
                            ui.label(
                                RichText::new("Sort By")
                                    .size(theme::FONT_SECTION)
                                    .strong()
                                    .color(theme::TEXT_SECTION),
                            );
                            for s in [
                                SortBy::RecentlyPlayed,
                                SortBy::Alphabetical,
                                SortBy::InstallSize,
                                SortBy::DateAdded,
                            ] {
                                if ui.selectable_label(self.sort_by == s, s.label()).clicked() {
                                    self.sort_by = s;
                                }
                            }
                            ui.separator();
                            ui.label(
                                RichText::new("Filters")
                                    .size(theme::FONT_SECTION)
                                    .strong()
                                    .color(theme::TEXT_SECTION),
                            );
                            let mut installed_only = self.category == LibraryCategory::Installed;
                            if widgets::checkbox(ui, &mut installed_only, "Installed Only")
                                .clicked()
                            {
                                self.category = if installed_only {
                                    LibraryCategory::Installed
                                } else {
                                    LibraryCategory::AllGames
                                };
                            }
                            widgets::checkbox(ui, &mut self.filter.fsr4_only, "FSR 4 Enabled");
                            widgets::checkbox(
                                ui,
                                &mut self.filter.has_prefix_overrides,
                                "Has Prefix Overrides",
                            );
                            widgets::checkbox(
                                ui,
                                &mut self.filter.installing_only,
                                "Installing Only",
                            );
                            #[cfg(target_os = "linux")]
                            {
                                ui.separator();
                                if widgets::secondary_button(
                                    ui,
                                    Some(icons::DOWNLOAD_SIMPLE),
                                    "Import from Lutris",
                                    Some(192.0),
                                    28.0,
                                )
                                .clicked()
                                {
                                    self.filter_popover_open = false;
                                    self.open_lutris_import_modal();
                                }
                            }
                        });
                });
            let clicked_toggle = ctx.input(|i| {
                i.pointer.primary_clicked()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|p| filter_btn_rect.contains(p))
            });
            if !ctx.egui_is_using_pointer()
                && !clicked_toggle
                && area_resp.response.clicked_elsewhere()
            {
                self.filter_popover_open = false;
            }
        }
    }

    /// Centered 480px-wide #232428 card (12px radius, 24px padding).
    fn render_onboarding_card(&mut self, ctx: &egui::Context, ui: &mut Ui) {
        let dropped_torrent = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .find_map(|f| f.path.clone())
                .filter(|p| {
                    p.extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("torrent"))
                })
        });
        if let Some(path) = dropped_torrent {
            self.open_preflight_with(Some(path.to_string_lossy().to_string()));
            return;
        }

        let card_w = 520.0;
        let avail_rect = ui.available_rect_before_wrap();
        let top_pad = ((avail_rect.height() - 236.0) * 0.5).max(16.0);
        let left_pad = ((avail_rect.width() - card_w) * 0.5).max(0.0);

        ui.add_space(top_pad);
        ui.horizontal(|ui| {
            ui.add_space(left_pad);
            Frame::new()
                .fill(theme::CARD_BG)
                .stroke(Stroke::new(1.0_f32, theme::BORDER))
                .corner_radius(theme::RADIUS_CARD)
                .inner_margin(Margin::same(28))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        let inner_w = card_w - 56.0;
                        ui.set_width(inner_w);

                        ui.label(
                            RichText::new("Add a Repack")
                                .size(theme::FONT_TITLE)
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(
                                "Paste a magnet URI, select a .torrent file, or scan an existing game folder.",
                            )
                            .size(theme::FONT_BODY)
                            .color(theme::TEXT_MUTED),
                        );
                        ui.add_space(16.0);

                        ui.allocate_ui_with_layout(
                            vec2(inner_w, 36.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                let resolve_w = 92.0;
                                let input_w = inner_w - resolve_w - 8.0;
                                let (in_rect, _) =
                                    ui.allocate_exact_size(vec2(input_w, 36.0), Sense::hover());
                                ui.painter().rect_filled(
                                    in_rect,
                                    theme::RADIUS_CONTROL,
                                    theme::INSET_BG,
                                );
                                ui.painter().rect_stroke(
                                    in_rect,
                                    theme::RADIUS_CONTROL,
                                    Stroke::new(1.0_f32, theme::BORDER),
                                    StrokeKind::Inside,
                                );
                                let edit_rect = Rect::from_min_max(
                                    pos2(in_rect.min.x + 12.0, in_rect.center().y - 9.0),
                                    pos2(in_rect.max.x - 10.0, in_rect.center().y + 9.0),
                                );

                                if widgets::primary_button(
                                    ui,
                                    None,
                                    "Install",
                                    Some(resolve_w),
                                    36.0,
                                )
                                .clicked()
                                    && !self.quick_magnet_input.trim().is_empty()
                                {
                                    let uri = self.quick_magnet_input.trim().to_string();
                                    self.quick_magnet_input.clear();
                                    self.open_preflight_with(Some(uri));
                                }

                                ui.scope_builder(
                                    egui::UiBuilder::new().max_rect(edit_rect),
                                    |ui| {
                                        ui.add_sized(
                                            edit_rect.size(),
                                            egui::TextEdit::singleline(
                                                &mut self.quick_magnet_input,
                                            )
                                            .frame(egui::Frame::NONE)
                                            .hint_text("magnet:?xt=urn:btih:..."),
                                        );
                                    },
                                );
                            },
                        );

                        ui.add_space(16.0);

                        let (div_rect, _) =
                            ui.allocate_exact_size(vec2(inner_w, 16.0), Sense::hover());
                        let p = ui.painter();
                        let cy = div_rect.center().y;
                        p.line_segment(
                            [pos2(div_rect.min.x, cy), pos2(div_rect.center().x - 16.0, cy)],
                            Stroke::new(1.0_f32, theme::BORDER),
                        );
                        p.line_segment(
                            [pos2(div_rect.center().x + 16.0, cy), pos2(div_rect.max.x, cy)],
                            Stroke::new(1.0_f32, theme::BORDER),
                        );
                        p.text(
                            div_rect.center(),
                            Align2::CENTER_CENTER,
                            "or",
                            theme::caption_font(),
                            theme::TEXT_MUTED,
                        );

                        ui.add_space(16.0);

                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            let btn_w = (inner_w - 10.0) * 0.5;
                            if widgets::secondary_button(
                                ui,
                                Some(icons::FOLDER_OPEN),
                                "Browse .torrent",
                                Some(btn_w),
                                36.0,
                            )
                            .clicked()
                                && let Some(path) = rfd::FileDialog::new()
                                    .add_filter("Torrent", &["torrent"])
                                    .pick_file()
                            {
                                self.open_preflight_with(Some(path.to_string_lossy().to_string()));
                            }

                            if widgets::secondary_button(
                                ui,
                                Some(icons::MAGNIFYING_GLASS),
                                "Scan Existing Folder",
                                Some(btn_w),
                                36.0,
                            )
                            .clicked()
                                && let Some(folder) = rfd::FileDialog::new().pick_folder()
                            {
                                self.send_cmd(BackendCommand::ScanExistingGameFolder { folder });
                            }
                        });
                    });
                });
        });
    }

    fn render_list_header(&self, ui: &mut Ui) {
        let total_w = ui.available_width();
        let actions_w = 204.0;
        let size_w = 88.0;
        let runner_w = 136.0;
        let playtime_w = 96.0;
        let game_w = (total_w - actions_w - size_w - runner_w - playtime_w - 48.0).max(160.0);

        Frame::NONE
            .inner_margin(Margin::symmetric(14, 4))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.allocate_ui(vec2(game_w, 18.0), |ui| {
                        ui.label(
                            RichText::new("GAME")
                                .size(11.0)
                                .strong()
                                .color(theme::TEXT_FAINT),
                        );
                    });
                    ui.allocate_ui(vec2(playtime_w, 18.0), |ui| {
                        ui.label(
                            RichText::new("PLAYTIME")
                                .size(11.0)
                                .strong()
                                .color(theme::TEXT_FAINT),
                        );
                    });
                    ui.allocate_ui(vec2(runner_w, 18.0), |ui| {
                        ui.label(
                            RichText::new("RUNNER")
                                .size(11.0)
                                .strong()
                                .color(theme::TEXT_FAINT),
                        );
                    });
                    ui.allocate_ui(vec2(size_w, 18.0), |ui| {
                        ui.label(
                            RichText::new("SIZE")
                                .size(11.0)
                                .strong()
                                .color(theme::TEXT_FAINT),
                        );
                    });
                    ui.allocate_ui(vec2(actions_w, 18.0), |ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new("ACTIONS")
                                    .size(11.0)
                                    .strong()
                                    .color(theme::TEXT_FAINT),
                            );
                        });
                    });
                });
            });
    }

    fn render_list_row(&mut self, ctx: &egui::Context, ui: &mut Ui, game: &GameEntry) {
        let tex = self.load_cover_texture(ctx, game);
        let is_selected = self.inspector_game_id.as_deref() == Some(&game.game_id);
        let is_running = self.running_ids.contains(&game.game_id);
        let is_fav = self.favorites.contains(&game.game_id);

        Frame::new()
            .fill(theme::CARD_BG)
            .stroke(Stroke::new(
                1.0_f32,
                if is_selected {
                    theme::ACCENT_TELEMETRY
                } else {
                    theme::BORDER
                },
            ))
            .corner_radius(theme::RADIUS_INSET)
            .inner_margin(Margin::symmetric(14, 10))
            .show(ui, |ui| {
                let inner_w = ui.available_width();
                let actions_w = 204.0;
                let size_w = 88.0;
                let runner_w = 136.0;
                let playtime_w = 96.0;
                let game_w =
                    (inner_w - actions_w - size_w - runner_w - playtime_w - 32.0).max(140.0);

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;

                    // 1. Game: 36x54 2:3 thumbnail + title + optional version
                    ui.allocate_ui_with_layout(
                        vec2(game_w, 54.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            let (thumb_rect, _) =
                                ui.allocate_exact_size(vec2(36.0, 54.0), Sense::hover());
                            ui.painter().rect_filled(
                                thumb_rect,
                                CornerRadius::same(4),
                                theme::INSET_BG,
                            );
                            if let Some(t) = tex {
                                egui::Image::new((t.id(), thumb_rect.size()))
                                    .corner_radius(CornerRadius::same(4))
                                    .paint_at(ui, thumb_rect);
                            }
                            ui.vertical(|ui| {
                                ui.set_max_width((game_w - 46.0).max(80.0));
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&game.title)
                                            .size(theme::FONT_BODY)
                                            .strong()
                                            .color(theme::TEXT_PRIMARY),
                                    )
                                    .truncate(),
                                );
                                if let Some(ver) = game
                                    .file_version
                                    .as_deref()
                                    .map(str::trim)
                                    .filter(|v| !v.is_empty())
                                {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(format!("v{ver}"))
                                                .size(theme::FONT_CAPTION)
                                                .color(theme::TEXT_MUTED),
                                        )
                                        .truncate(),
                                    );
                                }
                            });
                        },
                    );

                    // 2. Playtime
                    ui.allocate_ui_with_layout(
                        vec2(playtime_w, 54.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.label(
                                RichText::new(tk_core::format_playtime(game.playtime_seconds))
                                    .size(theme::FONT_BODY)
                                    .color(theme::TEXT_BODY),
                            );
                        },
                    );

                    // 3. Runner
                    ui.allocate_ui_with_layout(
                        vec2(runner_w, 54.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            let runner_label =
                                if game.platform == tk_core::GamePlatform::LinuxNative {
                                    "Native"
                                } else if !game.runner_id.trim().is_empty() {
                                    game.runner_id.as_str()
                                } else {
                                    "—"
                                };
                            widgets::status_pill(
                                ui,
                                runner_label,
                                theme::CONTROL_BG,
                                theme::TEXT_BODY,
                            );
                        },
                    );

                    // 4. Size
                    ui.allocate_ui_with_layout(
                        vec2(size_w, 54.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            let size_str = self
                                .prefix_stats
                                .per_game_bytes
                                .get(&game.game_id)
                                .copied()
                                .map(format_bytes)
                                .unwrap_or_else(|| "—".to_string());
                            ui.label(
                                RichText::new(size_str)
                                    .size(theme::FONT_BODY)
                                    .color(theme::TEXT_MUTED),
                            );
                        },
                    );

                    // 5. Actions: Favorite star + Inspect + Play (uniform 28px height)
                    ui.allocate_ui_with_layout(
                        vec2(actions_w, 54.0),
                        Layout::right_to_left(Align::Center),
                        |ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            if is_running {
                                if crate::views::inspector::stop_game_button(ui, 82.0, 28.0)
                                    .clicked()
                                {
                                    self.send_cmd(BackendCommand::StopGame {
                                        game_id: game.game_id.clone(),
                                    });
                                }
                            } else if game.is_uninstalled {
                                if widgets::primary_button(ui, None, "Install", Some(82.0), 28.0)
                                    .clicked()
                                {
                                    self.send_cmd(BackendCommand::ReinstallGame {
                                        game_id: game.game_id.clone(),
                                    });
                                    self.nav.push(NavRoute::Downloads);
                                }
                            } else if widgets::primary_button(
                                ui,
                                Some(icons::PLAY),
                                "Play",
                                Some(82.0),
                                28.0,
                            )
                            .clicked()
                            {
                                self.send_cmd(BackendCommand::LaunchGame {
                                    game_id: game.game_id.clone(),
                                });
                            }
                            if widgets::secondary_button(ui, None, "Inspect", Some(76.0), 28.0)
                                .clicked()
                            {
                                self.inspector_game_id = Some(game.game_id.clone());
                                self.right_dock_open = true;
                                self.send_cmd(BackendCommand::LoadGameDetails {
                                    game_id: game.game_id.clone(),
                                });
                            }
                            let (star_rect, star_resp) =
                                ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
                            let star_col = if is_fav {
                                theme::ACCENT_PRIMARY_HOVER
                            } else if star_resp.hovered() {
                                theme::TEXT_PRIMARY
                            } else {
                                theme::TEXT_MUTED
                            };
                            icons::paint_star_icon(
                                ui.painter(),
                                star_rect.center(),
                                6.5,
                                is_fav,
                                star_col,
                            );
                            if star_resp
                                .on_hover_text(if is_fav {
                                    "Remove from Favorites"
                                } else {
                                    "Add to Favorites"
                                })
                                .clicked()
                            {
                                if is_fav {
                                    self.favorites.remove(&game.game_id);
                                } else {
                                    self.favorites.insert(game.game_id.clone());
                                }
                            }
                        },
                    );
                });
            });
    }

    fn render_downloads_view(&mut self, root_ui: &mut Ui) {
        egui::CentralPanel::default()
            .frame(Frame::NONE.inner_margin(Margin::symmetric(0, 18)))
            .show_inside(root_ui, |ui| {
                let body_h = ui.available_height();
                centered_container(ui, 1040.0, |ui| {
                    let total_w = ui.available_width();
                    let left_w = (total_w * 0.60 - 8.0).max(320.0);
                    let right_w = (total_w - left_w - 16.0).max(260.0);

                    ui.horizontal_top(|ui| {
                        ui.allocate_ui_with_layout(
                            vec2(left_w, body_h),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ScrollArea::vertical()
                                    .id_salt("dl_left_col")
                                    .max_height(body_h)
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                    let col_w = ui.available_width();
                                    ui.label(
                                        RichText::new("Active Downloads")
                                            .size(11.0)
                                            .strong()
                                            .color(theme::TEXT_FAINT),
                                    );
                                    ui.add_space(8.0);
                                    if self.jobs.is_empty() {
                                        Frame::new()
                                            .fill(theme::CARD_BG)
                                            .stroke(Stroke::new(1.0_f32, theme::BORDER))
                                            .corner_radius(theme::RADIUS_CARD)
                                            .inner_margin(Margin::same(18))
                                            .show(ui, |ui| {
                                                ui.set_width((col_w - 36.0).max(200.0));
                                                ui.label(
                                                    RichText::new("No active or recent repack jobs.")
                                                        .size(theme::FONT_BODY)
                                                        .color(theme::TEXT_MUTED),
                                                );
                                            });
                                    } else {
                                        for job in self.jobs.clone() {
                                            self.render_job_card(ui, &job, col_w);
                                            ui.add_space(14.0);
                                        }
                                    }

                                    #[cfg(target_os = "linux")]
                                    {
                                        ui.add_space(14.0);
                                        ui.label(
                                            RichText::new("Proton Runners")
                                                .size(11.0)
                                                .strong()
                                                .color(theme::TEXT_FAINT),
                                        );
                                        ui.add_space(8.0);
                                        self.render_runner_cards(ui, col_w);

                                        ui.add_space(14.0);
                                        Frame::new()
                                            .fill(theme::CARD_BG)
                                            .stroke(Stroke::new(1.0_f32, theme::BORDER))
                                            .corner_radius(theme::RADIUS_CARD)
                                            .inner_margin(Margin::same(18))
                                            .show(ui, |ui| {
                                                ui.vertical(|ui| {
                                                    ui.set_width((col_w - 36.0).max(200.0));
                                                    ui.label(
                                                        RichText::new("Prefix Storage")
                                                            .size(theme::FONT_SECTION)
                                                            .strong()
                                                            .color(theme::TEXT_SECTION),
                                                    );
                                                    ui.add_space(4.0);
                                                    let delta_sum: u64 = self
                                                        .prefix_stats
                                                        .per_game_bytes
                                                        .values()
                                                        .sum();
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "_base_template: {} · {} active prefixes ({} total)",
                                                            format_bytes(
                                                                self.prefix_stats
                                                                    .base_template_bytes
                                                            ),
                                                            self.prefix_stats.per_game_bytes.len(),
                                                            format_bytes(delta_sum)
                                                        ))
                                                        .size(theme::FONT_BODY)
                                                        .color(theme::TEXT_MUTED),
                                                    );
                                                });
                                            });
                                    }
                                    #[cfg(target_os = "windows")]
                                    {
                                        ui.add_space(14.0);
                                        ui.label(
                                            RichText::new("WINDOWS DEFENDER PROTECTION SUMMARY")
                                                .size(11.0)
                                                .strong()
                                                .color(theme::TEXT_FAINT),
                                        );
                                        ui.add_space(8.0);
                                        Frame::new()
                                            .fill(theme::CARD_BG)
                                            .stroke(Stroke::new(1.0_f32, theme::BORDER))
                                            .corner_radius(theme::RADIUS_CARD)
                                            .inner_margin(Margin::same(18))
                                            .show(ui, |ui| {
                                                ui.vertical(|ui| {
                                                    ui.set_width((col_w - 36.0).max(200.0));
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "Real-Time Protection: {} · Managed Exclusions: {}",
                                                            if self.defender_status.real_time_protection_enabled {
                                                                "Active"
                                                            } else {
                                                                "Off"
                                                            },
                                                            self.defender_exclusions.len()
                                                        ))
                                                        .size(theme::FONT_BODY)
                                                        .color(theme::TEXT_PRIMARY),
                                                    );
                                                    ui.add_space(4.0);
                                                    ui.label(
                                                        RichText::new(
                                                            "Exclusions are scoped only to Telekinesis staging and game folders.",
                                                        )
                                                        .size(theme::FONT_CAPTION)
                                                        .color(theme::TEXT_MUTED),
                                                    );
                                                });
                                            });
                                    }
                                    ui.add_space(self.active_dock_clearance());
                                });
                            },
                        );

                        ui.add_space(16.0);

                        Frame::new()
                            .fill(theme::CARD_BG)
                            .stroke(Stroke::new(1.0_f32, theme::BORDER))
                            .corner_radius(theme::RADIUS_CARD)
                            .inner_margin(Margin::same(18))
                            .show(ui, |ui| {
                                ui.vertical(|ui| {
                                    let inner_w = (right_w - 36.0).max(200.0);
                                    ui.set_width(inner_w);
                                    ScrollArea::vertical()
                                        .id_salt("dl_right_col")
                                        .max_height((body_h - 38.0).max(200.0))
                                        .auto_shrink([false, false])
                                        .show(ui, |ui| {
                                        Frame::new()
                                            .inner_margin(Margin {
                                                left: 0,
                                                right: 12,
                                                top: 0,
                                                bottom: 0,
                                            })
                                            .show(ui, |ui| {
                                        let full_w = ui.available_width();
                                        ui.label(
                                            RichText::new("DOWNLOAD SPEED")
                                                .size(11.0)
                                                .strong()
                                                .color(theme::TEXT_FAINT),
                                        );
                                        ui.add_space(8.0);

                                        let dl_vec: Vec<f32> = self.dl_history.iter().copied().collect();
                                        let wr_vec: Vec<f32> = self.write_history.iter().copied().collect();
                                        let ul_vec: Vec<f32> = self.ul_history.iter().copied().collect();

                                        widgets::dual_area_sparkline(
                                            ui,
                                            &dl_vec,
                                            &wr_vec,
                                            vec2(full_w, 82.0),
                                            Color32::from_rgb(0xde, 0xb0, 0x32),
                                            theme::ACCENT_PRIMARY,
                                            "Download / Unpack",
                                            &format!(
                                                "{:.1} / {:.1} MB/s",
                                                widgets::install_verbs::sanitize_mbps(
                                                    dl_vec.last().copied().unwrap_or(0.0)
                                                ),
                                                widgets::install_verbs::sanitize_mbps(
                                                    wr_vec.last().copied().unwrap_or(0.0)
                                                )
                                            ),
                                        );
                                        ui.add_space(8.0);
                                        widgets::dual_area_sparkline(
                                            ui,
                                            &ul_vec,
                                            &[],
                                            vec2(full_w, 82.0),
                                            Color32::from_rgb(0x4e, 0xa6, 0x7a),
                                            Color32::from_rgb(0x4e, 0xa6, 0x7a),
                                            "Upload (Active / Seed)",
                                            &format!(
                                                "{:.1} MB/s",
                                                widgets::install_verbs::sanitize_mbps(
                                                    ul_vec.last().copied().unwrap_or(0.0)
                                                )
                                            ),
                                        );

                                    ui.add_space(14.0);
                                    ui.painter().line_segment(
                                        [
                                            pos2(ui.min_rect().min.x, ui.cursor().min.y),
                                            pos2(ui.min_rect().min.x + full_w, ui.cursor().min.y),
                                        ],
                                        Stroke::new(1.0_f32, theme::BORDER),
                                    );
                                    ui.add_space(14.0);

                                    widgets::disclosure_row(
                                        ui,
                                        &mut self.perf_details_open,
                                        "Performance details",
                                    );
                                    if self.perf_details_open {
                                        let ram_dec =
                                            evaluate_system_ram_cap(self.settings.ram_cap_mode);
                                        ui.label(
                                            RichText::new(format!(
                                                "RAM: {} / {} MiB free · CPU: {:.0}%",
                                                self.avail_ram_mb,
                                                self.total_ram_mb,
                                                self.cpu_usage_pct
                                            ))
                                            .size(theme::FONT_CAPTION)
                                            .color(theme::TEXT_BODY),
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "unarc.dll Cap: {}",
                                                ram_dec
                                                    .effective_mb
                                                    .map(|m| format!("{m} MB"))
                                                    .unwrap_or_else(|| "Uncapped".to_string())
                                            ))
                                            .size(theme::FONT_CAPTION)
                                            .color(theme::TEXT_MUTED),
                                        );
                                    }

                                    ui.add_space(14.0);
                                    ui.painter().line_segment(
                                        [
                                            pos2(ui.min_rect().min.x, ui.cursor().min.y),
                                            pos2(ui.min_rect().min.x + full_w, ui.cursor().min.y),
                                        ],
                                        Stroke::new(1.0_f32, theme::BORDER),
                                    );
                                    ui.add_space(14.0);

                                    let mut changed = false;
                                    widgets::form_row(ui, "Max Download (MB/s)", |ui| {
                                        Frame::new()
                                            .fill(theme::INSET_BG)
                                            .stroke(Stroke::new(1.0_f32, theme::BORDER))
                                            .corner_radius(CornerRadius::same(6))
                                            .show(ui, |ui| {
                                                if widgets::frameless_drag_value(
                                                    ui,
                                                    &mut self.max_dl_mbps_buf,
                                                    0.5,
                                                    0.0..=1000.0,
                                                    vec2(68.0, 28.0),
                                                )
                                                .changed()
                                                {
                                                    self.settings.max_download_kbps =
                                                        (self.max_dl_mbps_buf * 1024.0) as u64;
                                                    changed = true;
                                                }
                                            });
                                    });
                                    ui.add_space(6.0);
                                    widgets::form_row(ui, "Max Upload (MB/s)", |ui| {
                                        Frame::new()
                                            .fill(theme::INSET_BG)
                                            .stroke(Stroke::new(1.0_f32, theme::BORDER))
                                            .corner_radius(CornerRadius::same(6))
                                            .show(ui, |ui| {
                                                if widgets::frameless_drag_value(
                                                    ui,
                                                    &mut self.max_ul_mbps_buf,
                                                    0.5,
                                                    0.0..=1000.0,
                                                    vec2(68.0, 28.0),
                                                )
                                                .changed()
                                                {
                                                    self.settings.max_upload_kbps =
                                                        (self.max_ul_mbps_buf * 1024.0) as u64;
                                                    changed = true;
                                                }
                                            });
                                    });
                                    ui.add_space(6.0);
                                    if widgets::toggle_switch(
                                        ui,
                                        &mut self.settings.keep_screen_awake,
                                        "Keep Screen Awake",
                                    )
                                    .clicked()
                                    {
                                        changed = true;
                                    }
                                    ui.add_space(6.0);
                                    if widgets::toggle_switch(
                                        ui,
                                        &mut self.settings.seed_after_install,
                                        "Seed After Install",
                                    )
                                    .clicked()
                                    {
                                        changed = true;
                                    }
                                    ui.label(
                                        RichText::new("Uploads normally while downloading; stops automatically once 100% complete unless enabled.")
                                            .size(11.0)
                                            .color(theme::TEXT_MUTED),
                                    );
                                    ui.add_space(6.0);
                                    widgets::form_row(ui, "Stop-at-Ratio Cap", |ui| {
                                        Frame::new()
                                            .fill(theme::INSET_BG)
                                            .stroke(Stroke::new(1.0_f32, theme::BORDER))
                                            .corner_radius(CornerRadius::same(6))
                                            .show(ui, |ui| {
                                                changed |= widgets::frameless_drag_value(
                                                    ui,
                                                    &mut self.settings.seed_ratio_cap,
                                                    0.1,
                                                    0.0..=10.0,
                                                    vec2(68.0, 28.0),
                                                )
                                                .changed();
                                            });
                                    });
                                    if changed {
                                        self.send_cmd(BackendCommand::SaveSettings(
                                            self.settings.clone(),
                                        ));
                                    }

                                    ui.add_space(14.0);
                                    ui.painter().line_segment(
                                        [
                                            pos2(ui.min_rect().min.x, ui.cursor().min.y),
                                            pos2(ui.min_rect().min.x + full_w, ui.cursor().min.y),
                                        ],
                                        Stroke::new(1.0_f32, theme::BORDER),
                                    );
                                    ui.add_space(14.0);
                                    ui.label(
                                        RichText::new("STORAGE")
                                            .size(11.0)
                                            .strong()
                                            .color(theme::TEXT_FAINT),
                                    );
                                    ui.add_space(6.0);
                                    for d in &self.drives {
                                        let used = d.total_bytes.saturating_sub(d.available_bytes);
                                        let frac = if d.total_bytes > 0 {
                                            used as f32 / d.total_bytes as f32
                                        } else {
                                            0.0
                                        };
                                        ui.label(
                                            RichText::new(format!(
                                                "{} · {} free / {}",
                                                d.mount_point.display(),
                                                format_bytes(d.available_bytes),
                                                format_bytes(d.total_bytes)
                                            ))
                                            .size(theme::FONT_CAPTION)
                                            .color(theme::TEXT_BODY),
                                        );
                                        let anim_frac = ui.ctx().animate_value_with_time(
                                            egui::Id::new(("drive_bar", &d.mount_point)),
                                            frac,
                                            0.14,
                                        );
                                        widgets::progress_bar(
                                            ui,
                                            anim_frac,
                                            full_w,
                                            8.0,
                                            theme::ACCENT_TELEMETRY,
                                        );
                                        ui.add_space(8.0);
                                    }

                                    ui.label(
                                        RichText::new("Default install location")
                                            .size(theme::FONT_CAPTION)
                                            .color(theme::TEXT_MUTED),
                                    );
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 8.0;
                                        let change_btn_w = 78.0;
                                        let path_w =
                                            (ui.available_width() - change_btn_w - 8.0).max(110.0);
                                        ui.add_sized(
                                            vec2(path_w, 32.0),
                                            egui::TextEdit::singleline(&mut self.default_install_buf)
                                                .margin(Margin::symmetric(10, 7)),
                                        );
                                        if widgets::secondary_button(
                                            ui,
                                            None,
                                            "Change",
                                            Some(change_btn_w),
                                            32.0,
                                        )
                                        .clicked()
                                            && let Some(dir) = rfd::FileDialog::new().pick_folder()
                                        {
                                            self.default_install_buf =
                                                dir.to_string_lossy().to_string();
                                            self.settings.default_install_dir = dir;
                                            self.send_cmd(BackendCommand::SaveSettings(
                                                self.settings.clone(),
                                            ));
                                        }
                                    });
                                        });
                                });
                            });
                    });
                });
                });
            });
    }

    fn render_job_card(&self, ui: &mut Ui, job: &InstallJob, width: f32) {
        let elapsed = ui.ctx().input(|i| i.time);
        let is_active = !job.stage.is_terminal() && job.stage != InstallStage::Paused;

        Frame::new()
            .fill(theme::CARD_BG)
            .stroke(Stroke::new(1.0_f32, theme::BORDER))
            .corner_radius(theme::RADIUS_CARD)
            .inner_margin(Margin::same(20))
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    let inner_w = (width - 40.0).max(120.0);
                    ui.set_width(inner_w);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(&job.title)
                                .size(theme::FONT_SECTION)
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(job.stage.as_str())
                                    .size(theme::FONT_CAPTION)
                                    .color(theme::ACCENT_TELEMETRY),
                            );
                        });
                    });
                    ui.add_space(12.0);

                    // Centered vertical progress block: 68x68 spoon + rotating verb + 8px bar
                    ui.vertical_centered(|ui| {
                        widgets::spoon_anim::render_spoon_widget(ui, 68.0, is_active);
                        ui.add_space(8.0);

                        let is_failed = job.stage == InstallStage::Failed;
                        let verb = widgets::install_verbs::format_install_verb_animated(
                            job.stage, elapsed, is_active,
                        );
                        let pulse = if is_active {
                            0.70 + 0.30 * ((elapsed as f32 * 3.0).sin() * 0.5 + 0.5)
                        } else {
                            0.95
                        };
                        let verb_col = if is_failed {
                            theme::STATUS_ERR
                        } else {
                            Color32::from_rgba_unmultiplied(
                                theme::ACCENT_TELEMETRY.r(),
                                theme::ACCENT_TELEMETRY.g(),
                                theme::ACCENT_TELEMETRY.b(),
                                (255.0 * pulse).round() as u8,
                            )
                        };
                        let mut job_line = egui::text::LayoutJob::default();
                        job_line.append(
                            &verb,
                            0.0,
                            egui::TextFormat {
                                font_id: egui::FontId::proportional(13.5),
                                color: verb_col,
                                ..Default::default()
                            },
                        );
                        let status_suffix = if is_failed {
                            let err = job
                                .error_message
                                .as_deref()
                                .filter(|s| !s.trim().is_empty())
                                .unwrap_or(&job.status_text);
                            format!(" · {err}")
                        } else {
                            let dl = widgets::install_verbs::sanitize_mbps(job.download_mbps);
                            let speed_part = if job.stage == InstallStage::Downloading && dl >= 0.05
                            {
                                format!(" · {:.1} MB/s", dl)
                            } else {
                                String::new()
                            };
                            let bytes_part =
                                if job.stage == InstallStage::Downloading && job.total_bytes > 0 {
                                    format!(
                                        " · Downloaded {} / {}",
                                        tk_core::classifier::format_bytes(job.downloaded_bytes),
                                        tk_core::classifier::format_bytes(job.total_bytes)
                                    )
                                } else {
                                    String::new()
                                };
                            let eta_part = job
                                .eta_seconds
                                .map(|s| format!(" · {}", widgets::install_verbs::format_eta(s)))
                                .unwrap_or_default();
                            format!(
                                " · {} ({:.1}%){bytes_part}{speed_part}{eta_part}",
                                job.status_text,
                                job.progress * 100.0
                            )
                        };
                        job_line.append(
                            &status_suffix,
                            0.0,
                            egui::TextFormat {
                                font_id: egui::FontId::proportional(12.5),
                                color: Color32::from_rgb(0xb4, 0xb4, 0xbc),
                                ..Default::default()
                            },
                        );
                        ui.label(job_line);
                        ui.add_space(10.0);

                        let anim_prog = ui.ctx().animate_value_with_time(
                            egui::Id::new(("dl_prog", &job.job_id)),
                            job.progress.clamp(0.0, 1.0),
                            0.15,
                        );
                        let (bar_rect, _) =
                            ui.allocate_exact_size(vec2(inner_w, 8.0), Sense::hover());
                        let p = ui.painter();
                        p.rect_filled(
                            bar_rect,
                            CornerRadius::same(4),
                            Color32::from_rgb(0x16, 0x17, 0x1a),
                        );
                        p.rect_stroke(
                            bar_rect,
                            CornerRadius::same(4),
                            Stroke::new(1.0_f32, theme::BORDER),
                            StrokeKind::Inside,
                        );
                        if anim_prog > 0.005 {
                            p.rect_filled(
                                Rect::from_min_size(
                                    bar_rect.min,
                                    vec2((bar_rect.width() * anim_prog).max(8.0), 8.0),
                                ),
                                CornerRadius::same(4),
                                theme::ACCENT_PRIMARY,
                            );
                        }
                    });

                    ui.add_space(10.0);
                    ui.allocate_ui_with_layout(
                        vec2(inner_w, 28.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.scope(|ui| {
                                ui.set_width(90.0);
                                let mut seed = job
                                    .seed_override
                                    .unwrap_or(self.settings.seed_after_install);
                                if widgets::checkbox(ui, &mut seed, "Seed").clicked() {
                                    self.send_cmd(BackendCommand::ToggleJobSeed {
                                        job_id: job.job_id.clone(),
                                        seed,
                                    });
                                }
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                if job.stage == InstallStage::Failed {
                                    if widgets::secondary_button(
                                        ui,
                                        None,
                                        "Dismiss",
                                        Some(84.0),
                                        28.0,
                                    )
                                    .clicked()
                                    {
                                        self.send_cmd(BackendCommand::DismissJob {
                                            job_id: job.job_id.clone(),
                                        });
                                    }
                                    if widgets::primary_button(ui, None, "Retry", Some(84.0), 28.0)
                                        .clicked()
                                    {
                                        self.send_cmd(BackendCommand::RetryJob {
                                            job_id: job.job_id.clone(),
                                        });
                                    }
                                } else if !job.stage.is_terminal() {
                                    if widgets::secondary_button(ui, None, "Cancel", None, 28.0)
                                        .clicked()
                                    {
                                        self.send_cmd(BackendCommand::CancelJob {
                                            job_id: job.job_id.clone(),
                                        });
                                    }
                                    if job.stage == InstallStage::Paused {
                                        if widgets::primary_button(
                                            ui,
                                            Some(icons::PLAY),
                                            "Resume",
                                            None,
                                            28.0,
                                        )
                                        .clicked()
                                        {
                                            self.send_cmd(BackendCommand::ResumeJob {
                                                job_id: job.job_id.clone(),
                                            });
                                        }
                                    } else if widgets::secondary_button(
                                        ui,
                                        Some(icons::PAUSE),
                                        "Pause",
                                        None,
                                        28.0,
                                    )
                                    .clicked()
                                    {
                                        self.send_cmd(BackendCommand::PauseJob {
                                            job_id: job.job_id.clone(),
                                        });
                                    }
                                }
                            });
                        },
                    );
                });
            });
    }

    #[cfg(target_os = "linux")]
    fn render_runner_cards(&self, ui: &mut Ui, width: f32) {
        for (kind, title, role_subtitle) in [
            (RunnerKind::GeProton, "GE-Proton10-26", "Installer runner"),
            (
                RunnerKind::ProtonCachyOs,
                "Proton-CachyOS",
                "Gameplay runner",
            ),
        ] {
            let active = self
                .runners
                .iter()
                .find(|r| r.kind == kind && r.is_active)
                .or_else(|| self.runners.iter().find(|r| r.kind == kind));
            let has_prev = self.runners.iter().any(|r| r.kind == kind && r.is_previous);

            Frame::new()
                .fill(theme::CARD_BG)
                .stroke(Stroke::new(1.0_f32, theme::BORDER))
                .corner_radius(theme::RADIUS_CARD)
                .inner_margin(Margin::same(20))
                .show(ui, |ui| {
                    let inner_w = (width - 40.0).max(200.0);
                    ui.set_width(inner_w);
                    let btn_reserve = match kind {
                        RunnerKind::GeProton => {
                            if active.is_none() {
                                130.0
                            } else {
                                16.0
                            }
                        }
                        RunnerKind::ProtonCachyOs => {
                            if has_prev {
                                230.0
                            } else {
                                144.0
                            }
                        }
                    };
                    let text_w = (inner_w - btn_reserve).max(120.0);

                    ui.horizontal(|ui| {
                        ui.allocate_ui_with_layout(
                            vec2(text_w, 0.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_max_width(text_w);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    ui.label(
                                        RichText::new(title)
                                            .size(theme::FONT_BODY)
                                            .strong()
                                            .color(theme::TEXT_PRIMARY),
                                    );
                                    if active.is_some() {
                                        let badge_label = if kind == RunnerKind::GeProton {
                                            "Pinned · Ready"
                                        } else {
                                            "Ready"
                                        };
                                        widgets::status_pill(
                                            ui,
                                            badge_label,
                                            theme::BADGE_OK_BG,
                                            theme::BADGE_OK_FG,
                                        );
                                    }
                                });
                                let subtitle_text = active
                                    .map(|r| {
                                        format!("{role_subtitle} · {}", r.install_dir.display())
                                    })
                                    .unwrap_or_else(|| format!("{role_subtitle} · Not installed"));
                                let sub_resp = ui.add(
                                    egui::Label::new(
                                        RichText::new(&subtitle_text)
                                            .size(theme::FONT_CAPTION)
                                            .color(theme::TEXT_MUTED),
                                    )
                                    .truncate(),
                                );
                                if let Some(r) = active {
                                    sub_resp.on_hover_text(r.install_dir.display().to_string());
                                }
                            },
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| match kind {
                            RunnerKind::GeProton => {
                                if active.is_none()
                                    && widgets::primary_button(
                                        ui,
                                        Some(icons::DOWNLOAD_SIMPLE),
                                        "Install",
                                        None,
                                        28.0,
                                    )
                                    .clicked()
                                {
                                    self.send_cmd(BackendCommand::UpdateRunner { kind });
                                }
                            }
                            RunnerKind::ProtonCachyOs => {
                                if widgets::secondary_button(
                                    ui,
                                    Some(icons::ARROWS_CLOCKWISE),
                                    "Check Updates",
                                    None,
                                    28.0,
                                )
                                .clicked()
                                {
                                    self.send_cmd(BackendCommand::UpdateRunner { kind });
                                }
                                if has_prev
                                    && widgets::secondary_button(ui, None, "Rollback", None, 28.0)
                                        .clicked()
                                {
                                    self.send_cmd(BackendCommand::RollbackRunner { kind });
                                }
                            }
                        });
                    });
                });
            ui.add_space(12.0);
        }
    }

    fn render_storage_view(&mut self, root_ui: &mut Ui) {
        crate::views::storage::render_storage_view(self, root_ui);
    }

    fn render_settings_view(&mut self, root_ui: &mut Ui) {
        crate::views::settings::render(self, root_ui);
    }

    fn render_preflight_modal(&mut self, ctx: &egui::Context) {
        crate::views::install_modal::render_install_modal(self, ctx);
        self.render_remove_game_modal(ctx);
    }

    fn render_remove_game_modal(&mut self, ctx: &egui::Context) {
        let Some((game_id, _)) = self.quick_delete_confirm.clone() else {
            return;
        };
        let game_opt = self.games.iter().find(|g| g.game_id == game_id).cloned();
        let game_title = game_opt
            .as_ref()
            .map(|g| g.title.clone())
            .unwrap_or_else(|| "this game".to_string());
        let can_uninstall = game_opt.as_ref().is_some_and(|g| !g.is_uninstalled);

        let offset_y = modal_backdrop_and_offset(ctx, "remove_game_modal");
        let mut keep_open = true;
        egui::Window::new("Remove Game")
            .order(egui::Order::Foreground)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, offset_y))
            .max_width(440.0)
            .frame(
                Frame::new()
                    .fill(theme::CARD_BG)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                    .corner_radius(theme::RADIUS_CARD)
                    .inner_margin(Margin::same(24)),
            )
            .show(ctx, |ui| {
                ui.set_width(392.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("Remove {game_title}"))
                            .size(16.0)
                            .strong()
                            .color(Color32::from_rgb(0xf0, 0xed, 0xe6)),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::icon_button(ui, vec2(26.0, 26.0), false, "Close", icons::X)
                            .clicked()
                        {
                            keep_open = false;
                        }
                    });
                });
                ui.add_space(6.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            "Uninstall game files while preserving saves and reinstall metadata, remove only the library entry, or delete everything from disk.",
                        )
                        .size(12.0)
                        .color(Color32::from_rgb(0xb4, 0xb4, 0xbc)),
                    )
                    .wrap(),
                );
                ui.add_space(16.0);

                let full_w = ui.available_width();
                // 1. Uninstall (Keep Saves & Metadata) (#28292e, 1px #c99a26 border, 34px height)
                let (uninst_rect, uninst_resp) = ui.allocate_exact_size(
                    vec2(full_w, 34.0),
                    if can_uninstall {
                        Sense::click()
                    } else {
                        Sense::hover()
                    },
                );
                let uninst_bg = if !can_uninstall {
                    Color32::from_rgb(0x1f, 0x20, 0x24)
                } else if uninst_resp.hovered() {
                    Color32::from_rgb(0x34, 0x35, 0x3c)
                } else {
                    Color32::from_rgb(0x28, 0x29, 0x2e)
                };
                let uninst_border = if can_uninstall {
                    theme::ACCENT_PRIMARY
                } else {
                    theme::BORDER
                };
                let uninst_fg = if can_uninstall {
                    Color32::from_rgb(0xf0, 0xed, 0xe6)
                } else {
                    theme::TEXT_MUTED
                };
                ui.painter().rect(
                    uninst_rect,
                    CornerRadius::same(8),
                    uninst_bg,
                    Stroke::new(1.0_f32, uninst_border),
                    StrokeKind::Inside,
                );
                ui.painter().text(
                    uninst_rect.center(),
                    Align2::CENTER_CENTER,
                    "Uninstall (Keep Saves & Metadata)",
                    theme::body_font(),
                    uninst_fg,
                );
                if can_uninstall && uninst_resp.clicked() {
                    self.send_cmd(BackendCommand::UninstallGameKeepMetadata {
                        game_id: game_id.clone(),
                    });
                    keep_open = false;
                }

                ui.add_space(8.0);
                // 2. Remove Entry Only (#28292e, 1px #2e3036, 34px height)
                let (entry_rect, entry_resp) =
                    ui.allocate_exact_size(vec2(full_w, 34.0), Sense::click());
                let entry_bg = if entry_resp.hovered() {
                    Color32::from_rgb(0x34, 0x35, 0x3c)
                } else {
                    Color32::from_rgb(0x28, 0x29, 0x2e)
                };
                ui.painter().rect(
                    entry_rect,
                    CornerRadius::same(8),
                    entry_bg,
                    Stroke::new(1.0_f32, Color32::from_rgb(0x2e, 0x30, 0x36)),
                    StrokeKind::Inside,
                );
                ui.painter().text(
                    entry_rect.center(),
                    Align2::CENTER_CENTER,
                    "Remove Entry Only",
                    theme::body_font(),
                    Color32::from_rgb(0xf0, 0xed, 0xe6),
                );
                if entry_resp.clicked() {
                    self.send_cmd(BackendCommand::RemoveGameEntryOnly {
                        game_id: game_id.clone(),
                    });
                    if self.inspector_game_id.as_deref() == Some(game_id.as_str()) {
                        self.right_dock_open = false;
                        self.inspector_game_id = None;
                    }
                    keep_open = false;
                }

                ui.add_space(8.0);
                // 3. Delete Everything (#96443a destructive, 34px height)
                if widgets::coral_destructive_button(ui, "Delete Everything", full_w, 34.0)
                    .clicked()
                {
                    self.send_cmd(BackendCommand::QuickDeleteGame {
                        game_id: game_id.clone(),
                        delete_disk_files: true,
                    });
                    if self.inspector_game_id.as_deref() == Some(game_id.as_str()) {
                        self.right_dock_open = false;
                        self.inspector_game_id = None;
                    }
                    keep_open = false;
                }

                ui.add_space(8.0);
                if widgets::secondary_button(ui, None, "Cancel", Some(full_w), 30.0).clicked() {
                    keep_open = false;
                }
            });
        if !keep_open {
            self.quick_delete_confirm = None;
        }
    }

    #[cfg(target_os = "linux")]
    fn render_deps_modal(&mut self, ctx: &egui::Context) {
        let Some(game_id) = self.deps_modal_game_id.clone() else {
            return;
        };
        let mut keep_open = true;
        let offset_y = modal_backdrop_and_offset(ctx, "deps_modal");
        egui::Window::new("Native Wine Dependency Manager")
            .order(egui::Order::Foreground)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, offset_y))
            .fixed_size(vec2(480.0, 380.0))
            .frame(
                Frame::new()
                    .fill(theme::CARD_BG)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                    .corner_radius(theme::RADIUS_CARD)
                    .inner_margin(Margin::same(20)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Wine Prefix Dependencies")
                            .size(theme::FONT_TITLE)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::circle_caption_button(ui, icons::X, true, "Close").clicked() {
                            keep_open = false;
                        }
                    });
                });
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    for rt in curated_runtimes() {
                        if widgets::secondary_button(ui, Some(icons::PLUS), rt.id, None, 26.0)
                            .clicked()
                        {
                            self.send_cmd(BackendCommand::AddCuratedDependency {
                                game_id: game_id.clone(),
                                runtime_id: rt.id.to_string(),
                            });
                        }
                    }
                });
                ui.add_space(6.0);
                if widgets::secondary_button(
                    ui,
                    Some(icons::PACKAGE),
                    "Add Custom .exe / .msi / .dll",
                    None,
                    28.0,
                )
                .clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter("Package", &["exe", "msi", "dll"])
                        .pick_file()
                {
                    self.send_cmd(BackendCommand::AddCustomDependency {
                        game_id: game_id.clone(),
                        path,
                    });
                }

                ui.separator();
                let deps = self.deps_cache.get(&game_id).cloned().unwrap_or_default();
                ScrollArea::vertical().show(ui, |ui| {
                    if deps.is_empty() {
                        ui.label(
                            RichText::new("No dependencies tracked for this prefix.")
                                .size(theme::FONT_BODY)
                                .color(theme::TEXT_MUTED),
                        );
                    } else {
                        for dep in deps {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&dep.name).strong());
                                ui.label(
                                    RichText::new(dep.kind.as_str())
                                        .size(theme::FONT_CAPTION)
                                        .color(theme::TEXT_MUTED),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if widgets::secondary_button(
                                        ui,
                                        Some(icons::TRASH),
                                        "Remove",
                                        None,
                                        24.0,
                                    )
                                    .clicked()
                                    {
                                        self.send_cmd(BackendCommand::RemoveDependency {
                                            game_id: game_id.clone(),
                                            dep_id: dep.id,
                                        });
                                    }
                                });
                            });
                        }
                    }
                });
            });

        if !keep_open {
            self.deps_modal_game_id = None;
        }
    }

    #[cfg(target_os = "linux")]
    fn render_lutris_modal(&mut self, ctx: &egui::Context) {
        let Some(ref mut modal) = self.lutris_modal else {
            return;
        };
        let mut close_modal = false;
        let mut import_items: Option<(Vec<LutrisDiscoveredGame>, PrefixImportMode)> = None;

        let offset_y = modal_backdrop_and_offset(ctx, "lutris_modal");
        egui::Window::new("Import from Lutris")
            .order(egui::Order::Foreground)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, offset_y))
            .fixed_size(vec2(560.0, 440.0))
            .frame(
                Frame::new()
                    .fill(theme::CARD_BG)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                    .corner_radius(theme::RADIUS_CARD)
                    .inner_margin(Margin::same(22)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Import from Lutris")
                            .size(theme::FONT_TITLE)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::icon_button(ui, vec2(28.0, 28.0), false, "Close", icons::X)
                            .clicked()
                        {
                            close_modal = true;
                        }
                    });
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Wine games use Telekinesis Proton-CachyOS; native Linux games run directly.")
                        .size(12.0)
                        .color(theme::TEXT_MUTED),
                );
                ui.add_space(12.0);

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    if ui
                        .selectable_label(
                            modal.prefix_mode == PrefixImportMode::InPlace,
                            "Use Lutris prefix in-place",
                        )
                        .clicked()
                    {
                        modal.prefix_mode = PrefixImportMode::InPlace;
                    }
                    if ui
                        .selectable_label(
                            modal.prefix_mode == PrefixImportMode::CloneReflink,
                            "Clone prefix via reflink",
                        )
                        .clicked()
                    {
                        modal.prefix_mode = PrefixImportMode::CloneReflink;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::secondary_button(ui, None, "Select All", None, 28.0).clicked() {
                            modal.selected.fill(true);
                        }
                    });
                });

                ui.add_space(10.0);
                ScrollArea::vertical()
                    .id_salt("lutris_import_list")
                    .max_height(250.0)
                    .show(ui, |ui| {
                        if modal.loading {
                            ui.label(
                                RichText::new("Scanning Lutris database...")
                                    .size(theme::FONT_BODY)
                                    .color(theme::TEXT_MUTED),
                            );
                        } else if modal.items.is_empty() {
                            ui.label(
                                RichText::new("No installed Wine or Linux games found in Lutris.")
                                    .size(theme::FONT_BODY)
                                    .color(theme::TEXT_MUTED),
                            );
                            if !modal.checked_paths.is_empty() {
                                ui.add_space(8.0);
                                ui.label(
                                    RichText::new("Paths checked:")
                                        .size(11.5)
                                        .strong()
                                        .color(theme::TEXT_FAINT),
                                );
                                for p in &modal.checked_paths {
                                    ui.label(
                                        RichText::new(format!("  • {}", p.display()))
                                            .size(11.0)
                                            .color(theme::TEXT_MUTED),
                                    );
                                }
                            }
                            if !modal.errors.is_empty() {
                                ui.add_space(8.0);
                                ui.label(
                                    RichText::new("Errors:")
                                        .size(11.5)
                                        .strong()
                                        .color(theme::STATUS_ERR),
                                );
                                for err in &modal.errors {
                                    ui.label(
                                        RichText::new(format!("  • {err}"))
                                            .size(11.0)
                                            .color(theme::STATUS_ERR),
                                    );
                                }
                            }
                        } else {
                            for (idx, item) in modal.items.iter().enumerate() {
                                let sel = modal.selected.get_mut(idx);
                                Frame::new()
                                    .fill(theme::INSET_BG)
                                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                                    .corner_radius(theme::RADIUS_CONTROL)
                                    .inner_margin(Margin::symmetric(12, 8))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            if let Some(checked) = sel {
                                                widgets::checkbox(ui, checked, &item.name);
                                            }
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    widgets::status_pill(
                                                        ui,
                                                        item.platform.label(),
                                                        if item.platform == GamePlatform::LinuxNative
                                                        {
                                                            theme::BADGE_OK_BG
                                                        } else {
                                                            theme::GOLD_TINT_BG
                                                        },
                                                        if item.platform == GamePlatform::LinuxNative
                                                        {
                                                            theme::BADGE_OK_FG
                                                        } else {
                                                            theme::ACCENT_TELEMETRY
                                                        },
                                                    );
                                                    let meta_cnt = item.env_vars.len()
                                                        + item.dll_overrides.len();
                                                    if meta_cnt > 0 {
                                                        ui.label(
                                                            RichText::new(format!(
                                                                "{meta_cnt} env/overrides"
                                                            ))
                                                            .size(11.0)
                                                            .color(theme::TEXT_MUTED),
                                                        );
                                                    }
                                                },
                                            );
                                        });
                                    });
                                ui.add_space(6.0);
                            }
                        }
                    });

                ui.add_space(14.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let chosen: Vec<LutrisDiscoveredGame> = modal
                        .items
                        .iter()
                        .zip(modal.selected.iter())
                        .filter(|&(_, &ok)| ok)
                        .map(|(item, _)| item.clone())
                        .collect();
                    if widgets::primary_button(
                        ui,
                        Some(icons::CHECK),
                        &format!("Import Selected ({})", chosen.len()),
                        None,
                        32.0,
                    )
                    .clicked()
                        && !chosen.is_empty()
                    {
                        import_items = Some((chosen, modal.prefix_mode));
                        close_modal = true;
                    }
                });
            });

        if let Some((items, prefix_mode)) = import_items {
            self.send_cmd(BackendCommand::ImportLutrisGames { items, prefix_mode });
        }
        if close_modal {
            self.lutris_modal = None;
        }
    }

    fn render_defender_consent_modal(&mut self, ctx: &egui::Context) {
        let Some(consent) = self.defender_consent.clone() else {
            return;
        };
        let mut decision: Option<bool> = None;

        let offset_y = modal_backdrop_and_offset(ctx, "defender_consent_modal");
        egui::Window::new("Configure Windows Defender Exclusions?")
            .order(egui::Order::Foreground)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, offset_y))
            .fixed_size(vec2(540.0, 360.0))
            .frame(
                Frame::new()
                    .fill(theme::CARD_BG)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                    .corner_radius(theme::RADIUS_CARD)
                    .inner_margin(Margin::same(24)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    icons::paint_glyph(
                        ui.painter(),
                        pos2(ui.cursor().min.x + 8.0, ui.cursor().min.y + 10.0),
                        icons::SHIELD_CHECK,
                        18.0,
                        theme::ACCENT_TELEMETRY,
                    );
                    ui.add_space(22.0);
                    ui.label(
                        RichText::new("Configure Windows Defender Exclusions?")
                            .size(theme::FONT_TITLE)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                });
                ui.add_space(8.0);
                ui.label(
                    RichText::new(
                        "Adding these two folders prevents real-time scanning from throttling unarc.dll decompression or quarantining setup.exe and repacked binaries.",
                    )
                    .size(theme::FONT_BODY)
                    .color(theme::TEXT_MUTED),
                );
                ui.add_space(14.0);

                for (label, path, note) in [
                    (
                        "TEMPORARY STAGING DIRECTORY",
                        &consent.staging_dir,
                        "Prevents MsMpEng.exe from throttling decompression or quarantining setup.exe.",
                    ),
                    (
                        "TARGET GAME DIRECTORY",
                        &consent.install_dir,
                        "Prevents false-positive quarantines on repacked executables and DLLs.",
                    ),
                ] {
                    ui.label(
                        RichText::new(label)
                            .size(11.0)
                            .strong()
                            .color(theme::TEXT_FAINT),
                    );
                    ui.add_space(4.0);
                    Frame::new()
                        .fill(theme::INSET_BG)
                        .stroke(Stroke::new(1.0_f32, theme::BORDER))
                        .corner_radius(theme::RADIUS_CONTROL)
                        .inner_margin(Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.set_width(468.0);
                            ui.label(
                                RichText::new(path.display().to_string())
                                    .size(12.0)
                                    .color(theme::TEXT_PRIMARY),
                            );
                        });
                    ui.add_space(3.0);
                    ui.label(RichText::new(note).size(11.5).color(theme::TEXT_MUTED));
                    ui.add_space(10.0);
                }

                ui.label(
                    RichText::new(
                        "Clicking Allow & Continue opens one Windows Administrator (UAC) prompt. Telekinesis records both paths locally so you can inspect or remove them in Settings.",
                    )
                    .size(11.5)
                    .color(theme::TEXT_MUTED),
                );
                ui.add_space(16.0);

                ui.horizontal(|ui| {
                    if widgets::secondary_button(
                        ui,
                        None,
                        "Skip (Install Without Exclusions)",
                        None,
                        34.0,
                    )
                    .clicked()
                    {
                        decision = Some(false);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::primary_button(
                            ui,
                            Some(icons::CHECK),
                            "Allow & Continue",
                            None,
                            34.0,
                        )
                        .clicked()
                        {
                            decision = Some(true);
                        }
                    });
                });
            });

        if let Some(allow) = decision {
            self.defender_consent = None;
            if allow {
                self.send_cmd(BackendCommand::AddDefenderExclusions {
                    staging_dir: consent.staging_dir.clone(),
                    install_dir: consent.install_dir.clone(),
                    owner_id: consent.title.clone(),
                });
            } else {
                self.toast_text = Some("Defender exclusions skipped".to_string());
            }
            self.send_cmd(BackendCommand::StartInstall {
                title: consent.title,
                source_uri: consent.source_uri,
                staging_dir: consent.staging_dir,
                install_dir: consent.install_dir,
                auto_cleanup: consent.auto_cleanup,
                ram_cap_mb: consent.ram_cap_mb,
                selected_files: consent.selected_files,
                selected_packs: consent.selected_packs,
                add_defender_exclusions: allow,
            });
            self.nav.push(NavRoute::Downloads);
        }
    }

    #[cfg(target_os = "linux")]
    fn render_umip_modal(&mut self, ctx: &egui::Context) {
        if !self.umip_modal_open {
            return;
        }
        let mut close = false;
        let cmd = self.umip_cmd.clone();

        let offset_y = modal_backdrop_and_offset(ctx, "umip_modal");
        egui::Window::new("Disable UMIP in Bootloader")
            .order(egui::Order::Foreground)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, offset_y))
            .fixed_size(vec2(520.0, 220.0))
            .frame(
                Frame::new()
                    .fill(theme::CARD_BG)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                    .corner_radius(theme::RADIUS_CARD)
                    .inner_margin(Margin::same(22)),
            )
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("Disable UMIP in Bootloader")
                        .size(theme::FONT_TITLE)
                        .strong()
                        .color(theme::TEXT_PRIMARY),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new(
                        "Telekinesis will run the following command via pkexec to append clearcpuid=umip to your kernel parameters:",
                    )
                    .size(12.0)
                    .color(theme::TEXT_MUTED),
                );
                ui.add_space(10.0);
                Frame::new()
                    .fill(theme::INSET_BG)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                    .corner_radius(theme::RADIUS_CONTROL)
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(452.0);
                        ui.label(RichText::new(&cmd).size(11.5).color(theme::TEXT_PRIMARY));
                    });
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    if widgets::secondary_button(ui, None, "Cancel", None, 32.0).clicked() {
                        close = true;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::primary_button(
                            ui,
                            Some(icons::CHECK),
                            "Apply & Reboot Later",
                            None,
                            32.0,
                        )
                        .clicked()
                        {
                            self.send_cmd(BackendCommand::RunUmipBootloaderSetup {
                                command: cmd.clone(),
                            });
                            close = true;
                        }
                    });
                });
            });

        if close {
            self.umip_modal_open = false;
        }
    }
}

impl eframe::App for TelekinesisApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        egui::Rgba::TRANSPARENT.to_array()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.exit_for_game
            || matches!(
                *self.backend.updates.state.borrow(),
                updates::State::Relaunching
            )
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        self.drain_events();
        self.poll_gamepad(&ctx);
        self.art_cache.poll_decoded(&ctx);
        if !active_jobs(&self.jobs).is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }

        let rad = CornerRadius::same(theme::WINDOW_RADIUS);
        egui::CentralPanel::default()
            .frame(Frame::NONE)
            .show_inside(ui, |root_ui| {
                let win_rect = root_ui.max_rect();
                paint_canvas_gradient(root_ui.painter(), win_rect, f32::from(theme::WINDOW_RADIUS));

                self.render_top_chrome(&ctx, root_ui);
                self.render_right_dock(&ctx, root_ui);

                match self.nav.current() {
                    NavRoute::Library => self.render_library_view(&ctx, root_ui),
                    NavRoute::Downloads => self.render_downloads_view(root_ui),
                    NavRoute::RunnersAndPrefixes => self.render_storage_view(root_ui),
                    NavRoute::Settings => self.render_settings_view(root_ui),
                }

                let border_painter = ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Foreground,
                    egui::Id::new("window_border"),
                ));
                border_painter.rect_stroke(
                    win_rect,
                    rad,
                    Stroke::new(1.0_f32, theme::BORDER),
                    StrokeKind::Inside,
                );
            });

        self.render_preflight_modal(&ctx);
        #[cfg(target_os = "linux")]
        self.render_deps_modal(&ctx);
        #[cfg(target_os = "linux")]
        self.render_lutris_modal(&ctx);
        #[cfg(target_os = "windows")]
        self.render_windows_import_modal(&ctx);
        self.render_defender_consent_modal(&ctx);
        #[cfg(target_os = "linux")]
        self.render_umip_modal(&ctx);

        let active = dock_or_failed_jobs(&self.jobs);
        let inspector_w = if self.right_dock_open && self.nav.current() == NavRoute::Library {
            340.0
        } else {
            0.0
        };
        match widgets::bottom_dock::render_bottom_dock(&ctx, &active, inspector_w) {
            widgets::bottom_dock::BottomDockAction::None => {}
            widgets::bottom_dock::BottomDockAction::OpenDownloads => {
                self.nav.push(NavRoute::Downloads);
            }
            widgets::bottom_dock::BottomDockAction::Pause(id) => {
                self.send_cmd(BackendCommand::PauseJob { job_id: id });
            }
            widgets::bottom_dock::BottomDockAction::Resume(id) => {
                self.send_cmd(BackendCommand::ResumeJob { job_id: id });
            }
            widgets::bottom_dock::BottomDockAction::Cancel(id) => {
                self.send_cmd(BackendCommand::CancelJob { job_id: id });
            }
            widgets::bottom_dock::BottomDockAction::Retry(id) => {
                self.send_cmd(BackendCommand::RetryJob { job_id: id });
            }
            widgets::bottom_dock::BottomDockAction::Dismiss(id) => {
                self.send_cmd(BackendCommand::DismissJob { job_id: id });
            }
        }
        self.handle_screenshot_hook(&ctx);
    }
}

#[cfg(target_os = "windows")]
impl TelekinesisApp {
    fn render_windows_import_modal(&mut self, ctx: &egui::Context) {
        let Some(ref mut modal) = self.windows_import_modal else {
            return;
        };
        let mut close_modal = false;
        let mut import_chosen: Option<Vec<WindowsDiscoveredGame>> = None;
        let mut save_dont_ask = false;

        let offset_y = modal_backdrop_and_offset(ctx, "win_import_modal");
        egui::Window::new("Import Installed Games")
            .order(egui::Order::Foreground)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, offset_y))
            .fixed_size(vec2(520.0, 400.0))
            .frame(
                Frame::new()
                    .fill(theme::CARD_BG)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                    .corner_radius(theme::RADIUS_CARD)
                    .inner_margin(Margin::same(22)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Import Installed Games")
                            .size(theme::FONT_TITLE)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::secondary_button(ui, None, "Select All", None, 26.0).clicked() {
                            modal.selected.fill(true);
                        }
                    });
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Detected installed games in C:\\Games and Start Menu.")
                        .size(12.0)
                        .color(theme::TEXT_MUTED),
                );
                ui.add_space(10.0);

                ScrollArea::vertical()
                    .id_salt("win_import_list")
                    .max_height(220.0)
                    .show(ui, |ui| {
                        for (idx, item) in modal.items.iter().enumerate() {
                            if let Some(checked) = modal.selected.get_mut(idx) {
                                widgets::checkbox(ui, checked, &item.title);
                            }
                        }
                    });

                ui.add_space(10.0);
                widgets::checkbox(ui, &mut modal.dont_ask_again, "Don't ask again on startup");
                ui.add_space(10.0);

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let chosen: Vec<WindowsDiscoveredGame> = modal
                        .items
                        .iter()
                        .zip(modal.selected.iter())
                        .filter(|&(_, &ok)| ok)
                        .map(|(item, _)| item.clone())
                        .collect();
                    if widgets::primary_button(
                        ui,
                        Some(icons::CHECK),
                        &format!("Import Selected ({})", chosen.len()),
                        None,
                        32.0,
                    )
                    .clicked()
                        && !chosen.is_empty()
                    {
                        import_chosen = Some(chosen);
                        save_dont_ask = modal.dont_ask_again;
                        close_modal = true;
                    }
                    if widgets::secondary_button(ui, None, "Not Now", None, 32.0).clicked() {
                        save_dont_ask = modal.dont_ask_again;
                        close_modal = true;
                    }
                });
            });

        if save_dont_ask {
            self.settings.prompt_windows_import = false;
            self.send_cmd(BackendCommand::SaveSettings(self.settings.clone()));
        }
        if let Some(items) = import_chosen {
            self.send_cmd(BackendCommand::ImportWindowsGames { items });
        }
        if close_modal {
            self.windows_import_modal = None;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InstallingCardAction {
    None,
    Cancel,
    Retry,
}

fn render_installing_card(
    ui: &mut Ui,
    job: &InstallJob,
    width: f32,
    cover_h: f32,
) -> InstallingCardAction {
    let mut action = InstallingCardAction::None;
    let elapsed = ui.ctx().input(|i| i.time);
    let is_failed = job.stage == InstallStage::Failed;
    let is_active = !job.stage.is_terminal() && job.stage != InstallStage::Paused;
    if is_active {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(450));
    }

    let (rect, _) = ui.allocate_exact_size(vec2(width, cover_h), Sense::hover());
    let p = ui.painter();
    p.rect_filled(
        rect,
        CornerRadius::same(8),
        Color32::from_rgb(0x1e, 0x1f, 0x22),
    );
    p.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(
            1.0_f32,
            if is_failed {
                Color32::from_rgb(0x96, 0x44, 0x3a)
            } else {
                Color32::from_rgb(0x2e, 0x30, 0x36)
            },
        ),
        StrokeKind::Inside,
    );

    let inner = rect.shrink(12.0);
    // Bottom footer area (title + 6px gap + 5px progress bar, 10px above bottom edge)
    let bar_h = 5.0_f32;
    let footer_h = 18.0 + 6.0 + bar_h;
    let footer_rect = Rect::from_min_max(
        pos2(inner.min.x, rect.max.y - 10.0 - footer_h),
        pos2(inner.max.x, rect.max.y - 10.0),
    );

    // Upper-middle area: 56x56 spoon + 10px + verb pill + buttons
    let upper_rect = Rect::from_min_max(inner.min, pos2(inner.max.x, footer_rect.min.y - 8.0));
    let content_h = if is_failed {
        56.0 + 8.0 + 24.0 + 8.0 + 28.0 + 6.0 + 28.0
    } else {
        56.0 + 10.0 + 24.0 + 10.0 + 28.0
    };
    let top_y = (upper_rect.center().y - content_h * 0.5).max(upper_rect.min.y);
    let center_block = Rect::from_min_max(
        pos2(upper_rect.min.x, top_y),
        pos2(upper_rect.max.x, upper_rect.max.y),
    );
    ui.scope_builder(egui::UiBuilder::new().max_rect(center_block), |ui| {
        ui.vertical_centered(|ui| {
            widgets::spoon_anim::render_spoon_widget(ui, 56.0, is_active);
            ui.add_space(if is_failed { 8.0 } else { 10.0 });

            let pill_text = if is_failed {
                "Setup Failed".to_string()
            } else {
                let verb = widgets::install_verbs::format_install_verb_animated(
                    job.stage, elapsed, is_active,
                );
                format!("{verb} {:.0}%", job.progress * 100.0)
            };
            let pill_fg = if is_failed {
                Color32::from_rgb(0xf0, 0xed, 0xe6)
            } else {
                Color32::from_rgb(0xde, 0xb0, 0x32)
            };
            let pill_galley =
                ui.painter()
                    .layout_no_wrap(pill_text, egui::FontId::proportional(12.0), pill_fg);
            let pill_w = (pill_galley.size().x + 20.0).min(upper_rect.width());
            let (pill_rect, _) = ui.allocate_exact_size(vec2(pill_w, 24.0), Sense::hover());
            ui.painter().rect(
                pill_rect,
                CornerRadius::same(255),
                if is_failed {
                    Color32::from_rgb(0x2a, 0x1b, 0x19)
                } else {
                    Color32::from_rgb(0x25, 0x22, 0x16)
                },
                Stroke::new(
                    1.0_f32,
                    if is_failed {
                        Color32::from_rgb(0x96, 0x44, 0x3a)
                    } else {
                        Color32::from_rgb(0x59, 0x43, 0x1b)
                    },
                ),
                StrokeKind::Inside,
            );
            ui.painter().galley(
                pos2(
                    pill_rect.center().x - pill_galley.size().x * 0.5,
                    pill_rect.center().y - pill_galley.size().y * 0.5,
                ),
                pill_galley,
                pill_fg,
            );

            if is_failed {
                ui.add_space(8.0);
                let (retry_rect, retry_resp) =
                    ui.allocate_exact_size(vec2(84.0, 28.0), Sense::click());
                let retry_bg = if retry_resp.hovered() {
                    Color32::from_rgb(0xd9, 0xaa, 0x32)
                } else {
                    Color32::from_rgb(0xc9, 0x9a, 0x26)
                };
                ui.painter()
                    .rect_filled(retry_rect, CornerRadius::same(6), retry_bg);
                ui.painter().text(
                    retry_rect.center(),
                    Align2::CENTER_CENTER,
                    "Retry",
                    egui::FontId::proportional(12.0),
                    Color32::from_rgb(0x14, 0x14, 0x16),
                );
                if retry_resp.clicked() {
                    action = InstallingCardAction::Retry;
                }
                ui.add_space(6.0);
            } else {
                ui.add_space(10.0);
            }
            let (cancel_rect, cancel_resp) =
                ui.allocate_exact_size(vec2(84.0, 28.0), Sense::click());
            let cancel_bg = if cancel_resp.hovered() {
                Color32::from_rgb(0x96, 0x44, 0x3a)
            } else {
                Color32::from_rgb(0x28, 0x29, 0x2e)
            };
            ui.painter()
                .rect_filled(cancel_rect, CornerRadius::same(6), cancel_bg);
            ui.painter().text(
                cancel_rect.center(),
                Align2::CENTER_CENTER,
                "Cancel",
                egui::FontId::proportional(12.0),
                Color32::from_rgb(0xf0, 0xed, 0xe6),
            );
            if cancel_resp.clicked() {
                action = InstallingCardAction::Cancel;
            }
        });
    });

    ui.scope_builder(egui::UiBuilder::new().max_rect(footer_rect), |ui| {
        ui.set_width(footer_rect.width());
        ui.add(
            egui::Label::new(
                RichText::new(&job.title)
                    .size(12.5)
                    .strong()
                    .color(Color32::from_rgb(0xf0, 0xed, 0xe6)),
            )
            .truncate(),
        );
    });
    let bar_y = footer_rect.max.y - bar_h;
    let bar_rect = Rect::from_min_max(
        pos2(rect.left() + 12.0, bar_y),
        pos2(rect.right() - 12.0, bar_y + bar_h),
    );
    ui.painter().rect_filled(
        bar_rect,
        CornerRadius::same(3),
        Color32::from_rgb(0x16, 0x17, 0x1a),
    );
    let fill_w = (bar_rect.width() * job.progress.clamp(0.0, 1.0)).min(bar_rect.width());
    if fill_w > 0.5 {
        ui.painter().rect_filled(
            Rect::from_min_size(
                bar_rect.min,
                vec2(fill_w.max(5.0).min(bar_rect.width()), bar_h),
            ),
            CornerRadius::same(3),
            if is_failed {
                Color32::from_rgb(0x96, 0x44, 0x3a)
            } else {
                Color32::from_rgb(0xc9, 0x9a, 0x26)
            },
        );
    }

    action
}

pub(crate) fn modal_backdrop_and_offset(ctx: &egui::Context, id: &str) -> f32 {
    let dim_t = ctx.animate_bool_with_time(egui::Id::new((id, "dim")), true, 0.12);
    let settle_t = ctx.animate_bool_with_time(egui::Id::new((id, "settle")), true, 0.14);
    let alpha = (150.0 * dim_t).round().clamp(0.0, 255.0) as u8;
    ctx.layer_painter(egui::LayerId::new(
        egui::Order::Middle,
        egui::Id::new("modal_scrim"),
    ))
    .rect_filled(
        ctx.content_rect(),
        CornerRadius::ZERO,
        Color32::from_black_alpha(alpha),
    );
    8.0 * (1.0 - settle_t)
}

fn render_card_size_slider_row(ui: &mut Ui, value: &mut f32) -> (bool, bool) {
    let mut changed = false;
    let mut drag_stopped = false;
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), 28.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(
                RichText::new("Card Size")
                    .size(theme::FONT_CAPTION)
                    .strong()
                    .color(theme::TEXT_SECTION),
            );

            let slider_w = 130.0_f32;
            let (track_hit, resp) =
                ui.allocate_exact_size(vec2(slider_w, 20.0), Sense::click_and_drag());
            if (resp.dragged() || resp.clicked())
                && let Some(pos) = resp.interact_pointer_pos()
            {
                let t = ((pos.x - track_hit.min.x) / track_hit.width()).clamp(0.0, 1.0);
                *value = (130.0 + t * (260.0 - 130.0)).round();
                changed = true;
            }
            if resp.drag_stopped() || resp.clicked() {
                drag_stopped = true;
            }

            let (pill_rect, _) = ui.allocate_exact_size(vec2(52.0, 24.0), Sense::hover());

            let t = ((*value - 130.0) / (260.0 - 130.0)).clamp(0.0, 1.0);
            let track_rect = Rect::from_center_size(track_hit.center(), vec2(slider_w, 4.0));
            let p = ui.painter();
            p.rect_filled(
                track_rect,
                CornerRadius::same(2),
                Color32::from_rgb(0x2e, 0x30, 0x36),
            );
            let fill_w = (track_rect.width() * t).max(0.0);
            if fill_w > 0.5 {
                p.rect_filled(
                    Rect::from_min_size(track_rect.min, vec2(fill_w, 4.0)),
                    CornerRadius::same(2),
                    Color32::from_rgb(0xde, 0xb0, 0x32),
                );
            }
            let thumb_x = track_rect.min.x + fill_w;
            p.circle_filled(
                pos2(thumb_x, track_rect.center().y),
                6.0,
                Color32::from_rgb(0xf0, 0xed, 0xe6),
            );

            p.rect_filled(pill_rect, CornerRadius::same(255), theme::INSET_BG);
            p.rect_stroke(
                pill_rect,
                CornerRadius::same(255),
                Stroke::new(1.0_f32, theme::BORDER),
                StrokeKind::Inside,
            );
            p.text(
                pill_rect.center(),
                Align2::CENTER_CENTER,
                format!("{} px", value.round() as i32),
                egui::FontId::monospace(10.5),
                theme::TEXT_PRIMARY,
            );
        },
    );
    (changed, drag_stopped)
}

fn push_sample(buf: &mut VecDeque<f32>, val: f32) {
    if buf.len() >= 48 {
        buf.pop_front();
    }
    buf.push_back(val);
}

fn paint_canvas_gradient(p: &egui::Painter, rect: Rect, radius: f32) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let r = radius.min(rect.width() * 0.5).min(rect.height() * 0.5);
    let lerp_color = |u: f32, v: f32| -> Color32 {
        let lerp_ch =
            |a: u8, b: u8, t: f32| -> f32 { f32::from(a) + (f32::from(b) - f32::from(a)) * t };
        let sample = |tl: u8, tr: u8, bl: u8, br: u8| -> u8 {
            let top = lerp_ch(tl, tr, u);
            let bot = lerp_ch(bl, br, u);
            (top + (bot - top) * v).round().clamp(0.0, 255.0) as u8
        };
        let tl = theme::GRADIENT_TOP_LEFT;
        let mid = theme::GRADIENT_MID;
        let br = theme::CANVAS_BG;
        Color32::from_rgb(
            sample(tl.r(), mid.r(), mid.r(), br.r()),
            sample(tl.g(), mid.g(), mid.g(), br.g()),
            sample(tl.b(), mid.b(), mid.b(), br.b()),
        )
    };

    let mut mesh = egui::Mesh::default();
    let center = rect.center();
    mesh.colored_vertex(center, lerp_color(0.5, 0.5));

    let corners = [
        (
            pos2(rect.max.x - r, rect.min.y + r),
            -std::f32::consts::FRAC_PI_2,
            0.0,
        ),
        (
            pos2(rect.max.x - r, rect.max.y - r),
            0.0,
            std::f32::consts::FRAC_PI_2,
        ),
        (
            pos2(rect.min.x + r, rect.max.y - r),
            std::f32::consts::FRAC_PI_2,
            std::f32::consts::PI,
        ),
        (
            pos2(rect.min.x + r, rect.min.y + r),
            std::f32::consts::PI,
            std::f32::consts::PI * 1.5,
        ),
    ];

    let steps = 8usize;
    let mut ring_start = None;
    for (c, a0, a1) in corners {
        for s in 0..=steps {
            let t = s as f32 / steps as f32;
            let ang = a0 + (a1 - a0) * t;
            let pt = pos2(c.x + r * ang.cos(), c.y + r * ang.sin());
            let u = ((pt.x - rect.min.x) / rect.width()).clamp(0.0, 1.0);
            let v = ((pt.y - rect.min.y) / rect.height()).clamp(0.0, 1.0);
            let idx = mesh.vertices.len() as u32;
            mesh.colored_vertex(pt, lerp_color(u, v));
            if ring_start.is_none() {
                ring_start = Some(idx);
            }
        }
    }

    let first = ring_start.unwrap_or(1);
    let last = (mesh.vertices.len() as u32) - 1;
    for i in first..last {
        mesh.add_triangle(0, i, i + 1);
    }
    mesh.add_triangle(0, last, first);
    p.add(egui::Shape::mesh(mesh));
}

fn centered_container(ui: &mut Ui, max_w: f32, add_contents: impl FnOnce(&mut Ui)) {
    let avail_w = ui.available_width();
    let content_w = (avail_w - 48.0).clamp(320.0, max_w);
    let side_pad = ((avail_w - content_w) * 0.5).max(24.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(side_pad);
        ui.vertical(|ui| {
            ui.set_width(content_w);
            add_contents(ui);
        });
    });
}
