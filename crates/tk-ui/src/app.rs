use crate::art_cache::{ArtCache, ArtKind};
use crate::backend::{BackendCommand, BackendHandle, PrefixStats, UiEvent, spawn_backend};
use crate::view_model::{
    InspectorTab, LibraryCategory, LibraryFilter, NavHistory, NavRoute, PreFlightState, SortBy,
    StorageCategory, ViewMode, active_jobs, filter_and_sort_games,
};
use crate::{icons, theme, widgets};
use egui::{
    Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, Rect, RichText, ScrollArea, Sense,
    Stroke, StrokeKind, Ui, pos2, vec2,
};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
#[cfg(target_os = "windows")]
use tk_core::DefenderPromptMode;
use tk_core::classifier::{FitGirlFileCategory, evaluate_system_ram_cap, format_bytes};
#[cfg(target_os = "linux")]
use tk_core::lutris::{LutrisDiscoveredGame, PrefixImportMode};
#[cfg(target_os = "windows")]
use tk_core::win_import::WindowsDiscoveredGame;
use tk_core::{
    AppPaths, DefenderExclusionRecord, DriveSpaceInfo, GameEntry, GameSnapshot, InstallJob,
    InstallStage, PrefixDependency, RamCapMode, RunnerEntry, Settings,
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
    backend: BackendHandle,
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

    preflight: Option<PreFlightState>,
    pub(crate) deps_modal_game_id: Option<String>,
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
    defender_consent: Option<DefenderConsentState>,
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

        Self {
            backend,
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
        self.preflight = Some(state);
    }

    fn drain_events(&mut self) {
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
                                modal.install_dir =
                                    self.settings.default_install_dir.join(&resolved.title);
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
                UiEvent::GamesUpdated(games) => self.games = games,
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
        if self.screenshot_frames >= 4 && !self.screenshot_requested {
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

    /// Top Navigation Bar (54px height, Longshot v1.3.1 stacked icon-above-label tabs).
    fn render_top_chrome(&mut self, ctx: &egui::Context, root_ui: &mut Ui) {
        let active_count = active_jobs(&self.jobs).len();

        egui::Panel::top("tk_top_chrome")
            .exact_size(60.0)
            .frame(Frame::NONE.inner_margin(Margin::symmetric(24, 0)))
            .show_inside(root_ui, |ui| {
                ui.set_clip_rect(ui.max_rect());
                let header_rect = ui.max_rect();
                let mid_y = header_rect.center().y;
                let tabs_total_w = 84.0 * 4.0 + 8.0 * 3.0; // 360px
                let center_rect = Rect::from_center_size(
                    pos2(header_rect.center().x, mid_y),
                    vec2(tabs_total_w, 48.0),
                );

                // Left Header (header_rect.min.x): Telekinesis (16px SemiBold) + 8px gap + v0.1.0 (11.5px #7e808a)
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
                        ui.label(
                            RichText::new("Telekinesis")
                                .size(16.0)
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        );
                        ui.add_space(8.0);
                        ui.label(RichText::new("v0.1.0").size(11.5).color(theme::TEXT_FAINT));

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
                            (NavRoute::Library, icons::SQUARES_FOUR, "Library"),
                            (NavRoute::Downloads, icons::DOWNLOAD_SIMPLE, "Downloads"),
                            (NavRoute::RunnersAndPrefixes, icons::HARD_DRIVES, "Storage"),
                            (NavRoute::Settings, icons::GEAR, "Settings"),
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

                        if widgets::primary_button(ui, Some(icons::PLUS), "Add Repack", None, 34.0)
                            .clicked()
                        {
                            self.open_preflight_with(None);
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
        if !self.right_dock_open {
            return;
        }

        egui::Panel::right("tk_inspector_dock")
            .exact_size(300.0)
            .frame(
                Frame::new()
                    .fill(theme::CARD_BG)
                    .inner_margin(Margin::same(16))
                    .stroke(Stroke::new(1.0_f32, theme::BORDER)),
            )
            .show_inside(root_ui, |ui| {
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
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::icon_button(ui, vec2(26.0, 26.0), false, "Close Dock", icons::X)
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
                    pos2(sub_outer.min.x + 24.0, sub_outer.min.y),
                    pos2(sub_outer.max.x - 24.0, sub_outer.min.y + 48.0),
                );
                ui.scope_builder(egui::UiBuilder::new().max_rect(sub_rect), |ui| {
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        for (idx, (cat, label)) in [
                            (LibraryCategory::AllGames, "All Games"),
                            (LibraryCategory::Favorites, "Favorites"),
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
                        pos2(sub_outer.min.x + 24.0, sub_rect.max.y),
                        pos2(sub_outer.max.x - 24.0, sub_rect.max.y),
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
                    active_jobs(&self.jobs).into_iter().cloned().collect()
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
                            .inner_margin(Margin::symmetric(24, 20))
                            .show(ui, |ui| {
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
                                                    } else if let Some(j) = j_opt
                                                        && render_installing_card(
                                                            ui,
                                                            j,
                                                            metrics.cover_w,
                                                            metrics.cover_h,
                                                        )
                                                    {
                                                        self.send_cmd(
                                                            BackendCommand::CancelJob {
                                                                job_id: j.job_id.clone(),
                                                            },
                                                        );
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
                            ui.set_width(220.0);
                            ui.label(
                                RichText::new("Card Size")
                                    .size(theme::FONT_SECTION)
                                    .strong()
                                    .color(theme::TEXT_SECTION),
                            );
                            let slider_resp = ui.add(
                                egui::Slider::new(
                                    &mut self.settings.library_tile_width,
                                    130.0..=260.0,
                                )
                                .suffix(" px"),
                            );
                            if slider_resp.drag_stopped() {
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
            if !clicked_toggle && area_resp.response.clicked_elsewhere() {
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
                            if widgets::primary_button(
                                ui,
                                Some(icons::PLAY),
                                if is_running { "Running" } else { "Play" },
                                Some(82.0),
                                28.0,
                            )
                            .clicked()
                                && !is_running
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
                                            vec2(full_w, 64.0),
                                            theme::ACCENT_PRIMARY,
                                            theme::ACCENT_TELEMETRY,
                                            "Download & Unpack",
                                            &format!(
                                                "{:.1} / {:.1} MB/s",
                                                dl_vec.last().copied().unwrap_or(0.0),
                                                wr_vec.last().copied().unwrap_or(0.0)
                                            ),
                                        );
                                        ui.add_space(8.0);
                                        widgets::dual_area_sparkline(
                                            ui,
                                            &ul_vec,
                                            &[],
                                            vec2(full_w, 64.0),
                                            theme::STATUS_OK,
                                            theme::STATUS_OK,
                                            "Upload (Active / Seed)",
                                            &format!("{:.1} MB/s", ul_vec.last().copied().unwrap_or(0.0)),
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

                    // Centered vertical progress block: 44x44 spoon + rotating verb + 8px bar
                    ui.vertical_centered(|ui| {
                        widgets::spoon_anim::render_spoon_widget(ui, 44.0, is_active);
                        ui.add_space(8.0);

                        let verb = widgets::install_verbs::install_status_verb(job.stage, elapsed);
                        let pulse = if is_active {
                            0.70 + 0.30 * ((elapsed as f32 * 3.0).sin() * 0.5 + 0.5)
                        } else {
                            0.85
                        };
                        let verb_col = Color32::from_rgba_unmultiplied(
                            theme::ACCENT_TELEMETRY.r(),
                            theme::ACCENT_TELEMETRY.g(),
                            theme::ACCENT_TELEMETRY.b(),
                            (255.0 * pulse).round() as u8,
                        );
                        let mut job_line = egui::text::LayoutJob::default();
                        job_line.append(
                            &format!("{verb}..."),
                            0.0,
                            egui::TextFormat {
                                font_id: egui::FontId::proportional(13.5),
                                color: verb_col,
                                ..Default::default()
                            },
                        );
                        job_line.append(
                            &format!(" · {} ({:.0}%)", job.status_text, job.progress * 100.0),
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
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if !job.stage.is_terminal() {
                                if widgets::secondary_button(ui, None, "Cancel", None, 26.0)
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
                                        26.0,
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
                                    26.0,
                                )
                                .clicked()
                                {
                                    self.send_cmd(BackendCommand::PauseJob {
                                        job_id: job.job_id.clone(),
                                    });
                                }
                            }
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
                    });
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
                                        "Install 10-26",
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
        let Some(mut modal) = self.preflight.take() else {
            return;
        };
        let mut keep_open = true;
        let mut trigger_resolve: Option<String> = None;
        let mut trigger_install = false;

        let screen_rect = ctx.content_rect();
        let modal_w = (screen_rect.width() - 48.0).clamp(480.0, 920.0);
        let modal_h = (screen_rect.height() - 48.0).clamp(360.0, 580.0);

        let offset_y = modal_backdrop_and_offset(ctx, "preflight_modal");
        egui::Window::new("Add Repack")
            .order(egui::Order::Foreground)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, offset_y))
            .fixed_size(vec2(modal_w, modal_h))
            .frame(
                Frame::new()
                    .fill(theme::CARD_BG)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                    .corner_radius(theme::RADIUS_CARD)
                    .inner_margin(Margin::same(24)),
            )
            .show(ctx, |ui| {
                // Header row: title left, 28x28 close button flush top-right
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Install Repack")
                            .size(theme::FONT_TITLE)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::icon_button(ui, vec2(28.0, 28.0), false, "Close", icons::X)
                            .clicked()
                        {
                            keep_open = false;
                        }
                    });
                });
                ui.add_space(12.0);

                // Top Source Bar: full-width TextEdit + two uniform 88x30 buttons (Browse, Resolve)
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let input_w = (ui.available_width() - 88.0 * 2.0 - 16.0).max(160.0);
                    ui.add_sized(
                        vec2(input_w, 30.0),
                        egui::TextEdit::singleline(&mut modal.source_input)
                            .hint_text("magnet:?xt=urn:btih:... or path to .torrent")
                            .vertical_align(Align::Center)
                            .margin(Margin::symmetric(10, 5)),
                    );
                    if widgets::secondary_button(
                        ui,
                        Some(icons::FOLDER_OPEN),
                        "Browse",
                        Some(88.0),
                        30.0,
                    )
                    .clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .add_filter("Torrent", &["torrent"])
                            .pick_file()
                    {
                        modal.source_input = path.to_string_lossy().to_string();
                    }
                    if widgets::primary_button(ui, None, "Resolve", Some(88.0), 30.0).clicked()
                        && !modal.source_input.trim().is_empty()
                    {
                        modal.resolving = true;
                        modal.error = None;
                        trigger_resolve = Some(modal.source_input.trim().to_string());
                    }
                });

                if modal.resolving {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("Resolving torrent metadata...")
                            .color(theme::ACCENT_TELEMETRY),
                    );
                }
                if let Some(err) = &modal.error {
                    ui.add_space(8.0);
                    ui.label(RichText::new(err).color(theme::STATUS_ERR));
                }

                if let Some(resolved) = &modal.resolved {
                    ui.add_space(12.0);
                    let has_warning = resolved.verification.has_warning();
                    let total_selected: u64 = modal
                        .files
                        .iter()
                        .filter(|f| f.selected)
                        .map(|f| f.size_bytes)
                        .sum();
                    let total_all: u64 = modal.files.iter().map(|f| f.size_bytes).sum();
                    let free_space = self
                        .drives
                        .first()
                        .map(|d| format_bytes(d.available_bytes))
                        .unwrap_or_else(|| "Unknown".to_string());

                    let footer_reserve = 42.0;
                    let body_h = (ui.available_height() - footer_reserve).max(160.0);

                    ui.allocate_ui(vec2(ui.available_width(), body_h), |ui| {
                        egui_extras::StripBuilder::new(ui)
                            .size(egui_extras::Size::relative(0.52))
                            .size(egui_extras::Size::exact(12.0))
                            .size(egui_extras::Size::remainder())
                            .horizontal(|mut strip| {
                                strip.cell(|ui| {
                                    let left_w = ui.available_width();
                                    ScrollArea::vertical()
                                        .id_salt("pf_left_scroll")
                                        .max_height(body_h)
                                        .auto_shrink([false, false])
                                        .show(ui, |ui| {
                                            ui.set_width(left_w);
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&resolved.title)
                                                    .size(theme::FONT_SECTION)
                                                    .strong()
                                                    .color(theme::TEXT_PRIMARY),
                                            )
                                            .wrap(),
                                        );
                                        ui.add_space(2.0);
                                        ui.label(
                                            RichText::new(format!(
                                                "Selected: {} · Target drive free: {}",
                                                format_bytes(total_selected),
                                                free_space
                                            ))
                                            .size(theme::FONT_CAPTION)
                                            .color(theme::TEXT_MUTED),
                                        );
                                        ui.add_space(10.0);

                                        if has_warning {
                                            Frame::new()
                                                .fill(Color32::from_rgb(0x2a, 0x1b, 0x19))
                                                .stroke(Stroke::new(
                                                    1.0_f32,
                                                    Color32::from_rgb(0x96, 0x44, 0x3a),
                                                ))
                                                .corner_radius(theme::RADIUS_CONTROL)
                                                .inner_margin(Margin::same(10))
                                                .show(ui, |ui| {
                                                    ui.label(
                                                        RichText::new("Unverified Repack Source")
                                                            .size(theme::FONT_SECTION)
                                                            .strong()
                                                            .color(theme::TEXT_PRIMARY),
                                                    );
                                                    ui.add_space(3.0);
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(
                                                                "Missing core repack files or contains non-standard executables. Verify before installing.",
                                                            )
                                                            .size(11.5)
                                                            .color(theme::TEXT_BODY),
                                                        )
                                                        .wrap(),
                                                    );
                                                    for w in &resolved.verification.structure_warnings {
                                                        ui.label(
                                                            RichText::new(format!("• {w}"))
                                                                .size(11.5)
                                                                .color(Color32::from_rgb(
                                                                    0xf0, 0xb8, 0xb0,
                                                                )),
                                                        );
                                                    }
                                                    for s in &resolved.verification.suspicious_files {
                                                        ui.label(
                                                            RichText::new(format!(
                                                                "• Suspicious file: {s}"
                                                            ))
                                                            .size(11.5)
                                                            .color(Color32::from_rgb(
                                                                0xf0, 0xb8, 0xb0,
                                                            )),
                                                        );
                                                    }
                                                    ui.add_space(4.0);
                                                    widgets::checkbox(
                                                        ui,
                                                        &mut modal.unverified_acknowledged,
                                                        "I understand and want to install anyway",
                                                    );
                                                });
                                            ui.add_space(10.0);
                                        }

                                        widgets::checkbox(
                                            ui,
                                            &mut modal.use_temp_staging,
                                            "Use Temporary Staging Directory (Auto-delete installer files after setup)",
                                        );
                                        #[cfg(target_os = "windows")]
                                        widgets::checkbox(
                                            ui,
                                            &mut modal.add_defender_exclusions,
                                            "Add Windows Defender Exclusions for Staging & Game Folder",
                                        );
                                        ui.add_space(8.0);

                                        // Uniform Staging: and Install To: rows (74px label | truncated path | 76x28 Change)
                                        let path_col_w = (left_w - 74.0 - 76.0 - 16.0).max(80.0);
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 8.0;
                                            ui.allocate_ui_with_layout(
                                                vec2(74.0, 28.0),
                                                Layout::left_to_right(Align::Center),
                                                |ui| {
                                                    ui.label(
                                                        RichText::new("Staging:")
                                                            .color(theme::TEXT_BODY),
                                                    );
                                                },
                                            );
                                            ui.allocate_ui_with_layout(
                                                vec2(path_col_w, 28.0),
                                                Layout::left_to_right(Align::Center),
                                                |ui| {
                                                    let p = modal.staging_dir.to_string_lossy();
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(p.as_ref())
                                                                .color(theme::TEXT_MUTED),
                                                        )
                                                        .truncate(),
                                                    )
                                                    .on_hover_text(p.as_ref());
                                                },
                                            );
                                            if ui
                                                .add_sized(
                                                    [76.0, 28.0],
                                                    egui::Button::new("Change"),
                                                )
                                                .clicked()
                                                && let Some(dir) =
                                                    rfd::FileDialog::new().pick_folder()
                                            {
                                                modal.staging_dir = dir;
                                            }
                                        });
                                        ui.add_space(4.0);
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 8.0;
                                            ui.allocate_ui_with_layout(
                                                vec2(74.0, 28.0),
                                                Layout::left_to_right(Align::Center),
                                                |ui| {
                                                    ui.label(
                                                        RichText::new("Install To:")
                                                            .color(theme::TEXT_BODY),
                                                    );
                                                },
                                            );
                                            ui.allocate_ui_with_layout(
                                                vec2(path_col_w, 28.0),
                                                Layout::left_to_right(Align::Center),
                                                |ui| {
                                                    let p = modal.install_dir.to_string_lossy();
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(p.as_ref())
                                                                .color(theme::TEXT_MUTED),
                                                        )
                                                        .truncate(),
                                                    )
                                                    .on_hover_text(p.as_ref());
                                                },
                                            );
                                            if ui
                                                .add_sized(
                                                    [76.0, 28.0],
                                                    egui::Button::new("Change"),
                                                )
                                                .clicked()
                                                && let Some(dir) =
                                                    rfd::FileDialog::new().pick_folder()
                                            {
                                                modal.install_dir = dir;
                                            }
                                        });
                                        ui.add_space(8.0);

                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 8.0;
                                            ui.allocate_ui_with_layout(
                                                vec2(74.0, 28.0),
                                                Layout::left_to_right(Align::Center),
                                                |ui| {
                                                    ui.label(
                                                        RichText::new("RAM Limit:")
                                                            .color(theme::TEXT_BODY),
                                                    );
                                                },
                                            );
                                            egui::ComboBox::from_id_salt("pf_ram_limit")
                                                .selected_text(modal.ram_cap_mode.label())
                                                .show_ui(ui, |ui| {
                                                    for m in [
                                                        RamCapMode::Auto,
                                                        RamCapMode::Limit2Gb,
                                                        RamCapMode::Limit4Gb,
                                                        RamCapMode::Uncapped,
                                                    ] {
                                                        ui.selectable_value(
                                                            &mut modal.ram_cap_mode,
                                                            m,
                                                            m.label(),
                                                        );
                                                    }
                                                });
                                        });
                                    });
                                });

                                strip.empty();

                                // Right Pane: Dedicated Full-Height File & Optional Pack Selector
                                strip.cell(|ui| {
                                    let right_w = ui.available_width();
                                    Frame::new()
                                        .fill(theme::INSET_BG)
                                        .stroke(Stroke::new(1.0_f32, theme::BORDER))
                                        .corner_radius(theme::RADIUS_CONTROL)
                                        .inner_margin(Margin::same(12))
                                        .show(ui, |ui| {
                                            let panel_inner_w = (right_w - 24.0).max(160.0);
                                            let panel_inner_h = (body_h - 24.0).max(120.0);
                                            ui.set_width(panel_inner_w);
                                            ui.set_height(panel_inner_h);

                                let mut all_opt = modal
                                    .files
                                    .iter()
                                    .filter(|f| !matches!(f.category, FitGirlFileCategory::CoreRequired))
                                    .all(|f| f.selected);
                                if widgets::checkbox(
                                    ui,
                                    &mut all_opt,
                                    "Select All Languages & Optional Packs",
                                )
                                .clicked()
                                {
                                    for f in &mut modal.files {
                                        if !matches!(f.category, FitGirlFileCategory::CoreRequired) {
                                            f.selected = all_opt;
                                        }
                                    }
                                }

                                let langs: Vec<String> = modal
                                    .files
                                    .iter()
                                    .filter(|f| f.selected)
                                    .filter_map(|f| match &f.category {
                                        FitGirlFileCategory::Language { label, .. } => {
                                            Some(label.clone())
                                        }
                                        _ => None,
                                    })
                                    .collect();
                                let lang_summary = if langs.is_empty() {
                                    "Core only".to_string()
                                } else {
                                    format!("{} selected", langs.join(", "))
                                };
                                ui.label(
                                    RichText::new(format!(
                                        "{lang_summary} · {} / {}",
                                        format_bytes(total_selected),
                                        format_bytes(total_all)
                                    ))
                                    .size(theme::FONT_CAPTION)
                                    .color(theme::TEXT_MUTED),
                                );
                                ui.add_space(6.0);
                                ui.separator();
                                ui.add_space(4.0);

                                let list_h = ui.available_height().max(80.0);
                                ScrollArea::vertical()
                                    .id_salt("repack_files_scroll")
                                    .max_height(list_h)
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        ui.set_width(panel_inner_w);
                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing.y = 4.0;
                                        for f in &mut modal.files {
                                            let is_core = matches!(
                                                f.category,
                                                FitGirlFileCategory::CoreRequired
                                            );
                                            let display_name = match &f.category {
                                                FitGirlFileCategory::Language { label, .. } => {
                                                    format!("Language: {label}")
                                                }
                                                FitGirlFileCategory::Optional { label, .. } => {
                                                    format!("Optional: {label}")
                                                }
                                                FitGirlFileCategory::CoreRequired => f
                                                    .relative_path
                                                    .rsplit(['/', '\\'])
                                                    .next()
                                                    .unwrap_or(&f.relative_path)
                                                    .to_string(),
                                            };
                                            ui.horizontal(|ui| {
                                                let size_str = format_bytes(f.size_bytes);
                                                let name_w = (panel_inner_w - 76.0).max(90.0);
                                                ui.allocate_ui(vec2(name_w, 22.0), |ui| {
                                                    if is_core {
                                                        let mut locked = true;
                                                        ui.add_enabled_ui(false, |ui| {
                                                            widgets::checkbox(
                                                                ui,
                                                                &mut locked,
                                                                &display_name,
                                                            );
                                                        });
                                                    } else {
                                                        widgets::checkbox(
                                                            ui,
                                                            &mut f.selected,
                                                            &display_name,
                                                        );
                                                    }
                                                });
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        ui.label(
                                                            RichText::new(size_str)
                                                                .size(theme::FONT_CAPTION)
                                                                .color(theme::TEXT_MUTED),
                                                        );
                                                    },
                                                );
                                            });
                                        }
                                        });
                                    });
                            });
                            });
                        });
                    });

                    ui.add_space(4.0);
                    ui.separator();
                    let can_install =
                        !resolved.verification.has_warning() || modal.unverified_acknowledged;
                    ui.allocate_ui_with_layout(
                        vec2(ui.available_width(), 34.0),
                        Layout::right_to_left(Align::Center),
                        |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.add_enabled_ui(can_install, |ui| {
                            if widgets::primary_button(
                                ui,
                                Some(icons::DOWNLOAD_SIMPLE),
                                "Install",
                                Some(112.0),
                                32.0,
                            )
                            .clicked()
                            {
                                trigger_install = true;
                            }
                        });
                        if widgets::secondary_button(ui, None, "Cancel", Some(96.0), 32.0)
                            .clicked()
                        {
                            keep_open = false;
                        }
                        },
                    );
                }
            });

        if let Some(uri) = trigger_resolve {
            self.send_cmd(BackendCommand::ResolveRepack { source_uri: uri });
        }
        if trigger_install {
            if let Some(resolved) = &modal.resolved {
                let ram_decision = evaluate_system_ram_cap(modal.ram_cap_mode);
                let selected_files: Vec<usize> = modal
                    .files
                    .iter()
                    .filter(|f| f.selected)
                    .map(|f| f.index)
                    .collect();
                #[cfg(target_os = "windows")]
                let ask_defender = self.settings.defender_prompt_mode
                    == DefenderPromptMode::AskBeforeRepackInstalls;
                #[cfg(not(target_os = "windows"))]
                let ask_defender = false;

                if ask_defender {
                    self.defender_consent = Some(DefenderConsentState {
                        title: resolved.title.clone(),
                        source_uri: modal.source_input.trim().to_string(),
                        staging_dir: modal.staging_dir.clone(),
                        install_dir: modal.install_dir.clone(),
                        auto_cleanup: modal.use_temp_staging,
                        ram_cap_mb: ram_decision.effective_mb,
                        selected_files,
                    });
                } else {
                    self.send_cmd(BackendCommand::StartInstall {
                        title: resolved.title.clone(),
                        source_uri: modal.source_input.trim().to_string(),
                        staging_dir: modal.staging_dir.clone(),
                        install_dir: modal.install_dir.clone(),
                        auto_cleanup: modal.use_temp_staging,
                        ram_cap_mb: ram_decision.effective_mb,
                        selected_files,
                        add_defender_exclusions: modal.add_defender_exclusions,
                    });
                    self.nav.push(NavRoute::Downloads);
                }
            }
            keep_open = false;
        }
        if keep_open {
            self.preflight = Some(modal);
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
        self.drain_events();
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

        let active = active_jobs(&self.jobs);
        match widgets::bottom_dock::render_bottom_dock(&ctx, &active) {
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

fn render_installing_card(ui: &mut Ui, job: &InstallJob, width: f32, cover_h: f32) -> bool {
    let mut cancel_clicked = false;
    let elapsed = ui.ctx().input(|i| i.time);
    let is_active = !job.stage.is_terminal() && job.stage != InstallStage::Paused;

    ui.vertical(|ui| {
        ui.set_width(width);
        let (rect, _) = ui.allocate_exact_size(vec2(width, cover_h), Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect, theme::RADIUS_COVER, theme::CARD_BG);
        p.rect_stroke(
            rect,
            theme::RADIUS_COVER,
            Stroke::new(1.0_f32, theme::BORDER),
            StrokeKind::Inside,
        );

        let overlay_rect = Rect::from_center_size(rect.center(), vec2(width - 16.0, 96.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(overlay_rect), |ui| {
            ui.vertical_centered(|ui| {
                widgets::spoon_anim::render_spoon_widget(ui, 28.0, is_active);
                ui.add_space(6.0);
                let verb = widgets::install_verbs::install_status_verb(job.stage, elapsed);
                let pill_text = format!("{verb}... {:.0}%", job.progress * 100.0);
                widgets::status_pill(ui, &pill_text, theme::GOLD_TINT_BG, theme::ACCENT_TELEMETRY);
                ui.add_space(6.0);
                if widgets::secondary_button(ui, None, "Cancel", None, 22.0).clicked() {
                    cancel_clicked = true;
                }
            });
        });

        let bar = Rect::from_min_max(
            pos2(rect.min.x + 1.0, rect.max.y - 5.0),
            pos2(rect.max.x - 1.0, rect.max.y - 1.0),
        );
        ui.painter()
            .rect_filled(bar, CornerRadius::ZERO, theme::TRACK_BG);
        let fill_w = bar.width() * job.progress.clamp(0.0, 1.0);
        if fill_w > 0.5 {
            ui.painter().rect_filled(
                Rect::from_min_size(bar.min, vec2(fill_w, bar.height())),
                CornerRadius::ZERO,
                theme::ACCENT_PRIMARY,
            );
        }

        ui.add_space(6.0);
        ui.add(
            egui::Label::new(
                RichText::new(&job.title)
                    .size(13.0)
                    .strong()
                    .color(theme::TEXT_PRIMARY),
            )
            .truncate(),
        );
        ui.label(
            RichText::new(format!("Installing {:.0}%", job.progress * 100.0))
                .size(11.0)
                .color(theme::ACCENT_TELEMETRY),
        );
    });
    cancel_clicked
}

fn modal_backdrop_and_offset(ctx: &egui::Context, id: &str) -> f32 {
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
