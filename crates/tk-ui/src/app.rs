use crate::backend::{BackendCommand, BackendHandle, PrefixStats, UiEvent, spawn_backend};
use crate::view_model::{
    InspectorTab, LibraryCategory, LibraryFilter, NavHistory, NavRoute, PreFlightState, SortBy,
    StorageCategory, ViewMode, active_jobs, filter_and_sort_games,
};
use crate::{icons, theme, widgets};
use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Rect, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
#[cfg(target_os = "windows")]
use tk_core::DefenderPromptMode;
use tk_core::classifier::{FitGirlFileCategory, evaluate_system_ram_cap, format_bytes};
#[cfg(target_os = "linux")]
use tk_core::lutris::{LutrisDiscoveredGame, PrefixImportMode};
use tk_core::{
    AppPaths, DefenderExclusionRecord, DriveSpaceInfo, Fsr4Mode, GameEntry, GamePlatform,
    GameSnapshot, InstallJob, InstallStage, PrefixDependency, RamCapMode, RunnerEntry, RunnerKind,
    Settings,
};
use tk_platform::defender::{DefenderComputerStatus, DefenderStatus, QuarantineAlert};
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
    right_dock_open: bool,
    inspector_tab: InspectorTab,

    category: LibraryCategory,
    view_mode: ViewMode,
    sort_by: SortBy,
    filter: LibraryFilter,
    search_query: String,
    favorites: HashSet<String>,

    storage_cat: StorageCategory,
    keep_base_template: bool,
    keep_previous_runner: bool,

    pub(crate) settings: Settings,
    games: Vec<GameEntry>,
    jobs: Vec<InstallJob>,
    runners: Vec<RunnerEntry>,
    drives: Vec<DriveSpaceInfo>,
    running_ids: HashSet<String>,
    pub(crate) prefix_stats: PrefixStats,

    inspector_game_id: Option<String>,
    deps_cache: HashMap<String, Vec<PrefixDependency>>,
    snaps_cache: HashMap<String, Vec<GameSnapshot>>,
    defender_cache: HashMap<String, DefenderStatus>,

    preflight: Option<PreFlightState>,
    deps_modal_game_id: Option<String>,
    filter_popover_open: bool,
    quick_magnet_input: String,

    dl_history: VecDeque<f32>,
    write_history: VecDeque<f32>,
    ul_history: VecDeque<f32>,
    perf_details_open: bool,
    total_ram_mb: u64,
    avail_ram_mb: u64,
    cpu_usage_pct: f32,

    cover_textures: HashMap<String, egui::TextureHandle>,
    hero_textures: HashMap<String, egui::TextureHandle>,
    pub(crate) toast_text: Option<String>,
    pub(crate) preferred_lang_buf: String,
    default_install_buf: String,
    max_dl_mbps_buf: f32,
    max_ul_mbps_buf: f32,
    pub(crate) settings_proton_cachyos: bool,
    pub(crate) settings_default_fsr4: bool,
    pub(crate) settings_default_mangohud: bool,
    pub(crate) settings_default_gamescope: bool,
    #[cfg(target_os = "windows")]
    pub(crate) settings_defender_auto: bool,
    #[cfg(target_os = "linux")]
    lutris_modal: Option<LutrisImportModalState>,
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
            cover_textures: HashMap::new(),
            hero_textures: HashMap::new(),
            toast_text: None,
            preferred_lang_buf,
            default_install_buf,
            max_dl_mbps_buf: 0.0,
            max_ul_mbps_buf: 0.0,
            settings_proton_cachyos: true,
            settings_default_fsr4: true,
            settings_default_mangohud: false,
            settings_default_gamescope: false,
            #[cfg(target_os = "windows")]
            settings_defender_auto: true,
            #[cfg(target_os = "linux")]
            lutris_modal: None,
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

    fn load_cover_texture(
        &mut self,
        ctx: &egui::Context,
        game: &GameEntry,
    ) -> Option<egui::TextureHandle> {
        if let Some(tex) = self.cover_textures.get(&game.game_id) {
            return Some(tex.clone());
        }
        let path = game.cover_path.as_ref()?;
        let tex = load_image_texture(ctx, &format!("cover-{}", game.game_id), path)?;
        self.cover_textures
            .insert(game.game_id.clone(), tex.clone());
        Some(tex)
    }

    fn load_hero_texture(
        &mut self,
        ctx: &egui::Context,
        game: &GameEntry,
    ) -> Option<egui::TextureHandle> {
        if let Some(tex) = self.hero_textures.get(&game.game_id) {
            return Some(tex.clone());
        }
        let path = game.hero_path.as_ref()?;
        let tex = load_image_texture(ctx, &format!("hero-{}", game.game_id), path)?;
        self.hero_textures.insert(game.game_id.clone(), tex.clone());
        Some(tex)
    }

    /// Top Navigation Bar (54px height, Longshot v1.3.1 stacked icon-above-label tabs).
    fn render_top_chrome(&mut self, ctx: &egui::Context, root_ui: &mut Ui) {
        let active_count = active_jobs(&self.jobs).len();

        egui::Panel::top("tk_top_chrome")
            .exact_size(60.0)
            .frame(Frame::NONE.inner_margin(Margin::symmetric(24, 0)))
            .show_inside(root_ui, |ui| {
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
                        "Activity",
                        self.inspector_tab == InspectorTab::Activity,
                    )
                    .clicked()
                    {
                        self.inspector_tab = InspectorTab::Activity;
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
                    InspectorTab::Inspector => self.render_inspector_tab(ctx, ui),
                    InspectorTab::Activity => self.render_activity_tab(ui),
                });
            });
    }

    fn render_inspector_tab(&mut self, ctx: &egui::Context, ui: &mut Ui) {
        let Some(selected_id) = self.inspector_game_id.clone() else {
            ui.add_space(20.0);
            ui.label(
                RichText::new("Select a game card to inspect its Proton runner, FSR 4 flags, Wine dependencies, and CoW snapshots.")
                    .size(theme::FONT_BODY)
                    .color(theme::TEXT_MUTED),
            );
            return;
        };

        let Some(mut game) = self
            .games
            .iter()
            .find(|g| g.game_id == selected_id)
            .cloned()
        else {
            return;
        };

        if let Some(hero) = self.load_hero_texture(ctx, &game) {
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 92.0), Sense::hover());
            ui.painter().image(
                hero.id(),
                rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
            ui.painter().rect_stroke(
                rect,
                theme::RADIUS_INSET,
                Stroke::new(1.0_f32, theme::BORDER),
                StrokeKind::Inside,
            );
            ui.add_space(8.0);
        }

        ui.horizontal(|ui| {
            ui.label(
                RichText::new(&game.title)
                    .size(theme::FONT_TITLE)
                    .strong()
                    .color(theme::TEXT_PRIMARY),
            );
            if game.platform == GamePlatform::LinuxNative {
                widgets::status_pill(ui, "Native", theme::BADGE_OK_BG, theme::BADGE_OK_FG);
            }
        });
        ui.label(
            RichText::new(format!(
                "v{} · AppID {}",
                game.file_version.as_deref().unwrap_or("1.0"),
                game.steam_app_id
                    .map(|id| id.to_string())
                    .unwrap_or_else(|| "Local".to_string())
            ))
            .size(theme::FONT_CAPTION)
            .color(theme::TEXT_MUTED),
        );
        ui.add_space(10.0);

        let is_running = self.running_ids.contains(&game.game_id);
        ui.horizontal(|ui| {
            let play_w = (ui.available_width() - 36.0).max(120.0);
            if widgets::primary_button(
                ui,
                Some(icons::PLAY),
                if is_running { "Running" } else { "Play" },
                Some(play_w),
                32.0,
            )
            .clicked()
                && !is_running
            {
                self.send_cmd(BackendCommand::LaunchGame {
                    game_id: game.game_id.clone(),
                });
            }
            if widgets::icon_button(
                ui,
                vec2(30.0, 32.0),
                false,
                "Open Install Folder",
                icons::FOLDER_OPEN,
            )
            .clicked()
            {
                let _ = std::process::Command::new(if cfg!(target_os = "windows") {
                    "explorer"
                } else {
                    "xdg-open"
                })
                .arg(&game.install_dir)
                .spawn();
            }
        });

        let mut fav = self.favorites.contains(&game.game_id);
        if widgets::checkbox(ui, &mut fav, "Favorite").clicked() {
            if fav {
                self.favorites.insert(game.game_id.clone());
            } else {
                self.favorites.remove(&game.game_id);
            }
        }

        if game.platform == GamePlatform::WindowsProton {
            ui.add_space(10.0);
            Frame::new()
                .fill(theme::INSET_BG)
                .corner_radius(theme::RADIUS_INSET)
                .inner_margin(Margin::same(14))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("RUNTIME & FSR 4")
                                .size(11.0)
                                .strong()
                                .color(theme::TEXT_FAINT),
                        );
                        ui.add_space(6.0);
                        let mut changed = false;
                        egui::ComboBox::from_id_salt("insp_runner")
                            .selected_text(&game.runner_id)
                            .width(ui.available_width())
                            .show_ui(ui, |ui| {
                                for r in &self.runners {
                                    if ui
                                        .selectable_value(
                                            &mut game.runner_id,
                                            r.runner_id.clone(),
                                            format!("{} ({})", r.kind.as_str(), r.version),
                                        )
                                        .changed()
                                    {
                                        changed = true;
                                    }
                                }
                            });

                        let mut fsr4_on = game.fsr4_mode != Fsr4Mode::Off;
                        if widgets::toggle_switch(ui, &mut fsr4_on, "FSR 4 Upgrade").clicked() {
                            game.fsr4_mode = if fsr4_on {
                                Fsr4Mode::Rdna4
                            } else {
                                Fsr4Mode::Off
                            };
                            changed = true;
                        }
                        if fsr4_on {
                            egui::ComboBox::from_id_salt("insp_fsr4_arch")
                                .selected_text(game.fsr4_mode.as_str())
                                .width(ui.available_width())
                                .show_ui(ui, |ui| {
                                    for m in [Fsr4Mode::Rdna4, Fsr4Mode::Rdna3] {
                                        if ui
                                            .selectable_value(&mut game.fsr4_mode, m, m.as_str())
                                            .changed()
                                        {
                                            changed = true;
                                        }
                                    }
                                });
                            if widgets::toggle_switch(
                                ui,
                                &mut game.fsr4_indicator,
                                "FSR 4 Indicator",
                            )
                            .clicked()
                            {
                                changed = true;
                            }
                        }
                        if changed {
                            self.send_cmd(BackendCommand::UpdateGameConfig(game.clone()));
                        }
                    });
                });
        }

        ui.add_space(10.0);
        Frame::new()
            .fill(theme::INSET_BG)
            .corner_radius(theme::RADIUS_INSET)
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("GAMESCOPE, MANGOHUD & LAUNCH")
                            .size(11.0)
                            .strong()
                            .color(theme::TEXT_FAINT),
                    );
                    ui.add_space(6.0);
                    let mut changed = false;
                    if widgets::toggle_switch(ui, &mut game.gamescope_enabled, "Gamescope")
                        .clicked()
                    {
                        changed = true;
                    }
                    if game.gamescope_enabled
                        && ui.text_edit_singleline(&mut game.gamescope_args).changed()
                    {
                        changed = true;
                    }
                    if widgets::toggle_switch(ui, &mut game.mangohud_enabled, "MangoHud").clicked()
                    {
                        changed = true;
                    }
                    if widgets::toggle_switch(ui, &mut game.gamemode_enabled, "GameMode").clicked()
                    {
                        changed = true;
                    }
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("Launch Arguments")
                            .size(11.5)
                            .color(theme::TEXT_MUTED),
                    );
                    if ui
                        .add_sized(
                            vec2(ui.available_width(), 28.0),
                            egui::TextEdit::singleline(&mut game.launch_args)
                                .hint_text("--arg1 --arg2"),
                        )
                        .changed()
                    {
                        changed = true;
                    }
                    if !game.env_vars.is_empty() {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(format!(
                                "Environment Variables: {}",
                                game.env_vars.len()
                            ))
                            .size(11.5)
                            .color(theme::TEXT_MUTED),
                        );
                    }
                    if changed {
                        self.send_cmd(BackendCommand::UpdateGameConfig(game.clone()));
                    }
                });
            });

        #[cfg(target_os = "windows")]
        {
            ui.add_space(10.0);
            let is_excluded = self.defender_exclusions.iter().any(|e| {
                game.install_dir.starts_with(&e.target_path) || e.target_path == game.install_dir
            }) || self
                .defender_cache
                .get(&game.game_id)
                .is_some_and(|d| d.path_excluded);
            Frame::new()
                .fill(theme::INSET_BG)
                .corner_radius(theme::RADIUS_INSET)
                .inner_margin(Margin::same(14))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("WINDOWS DEFENDER")
                                .size(11.0)
                                .strong()
                                .color(theme::TEXT_FAINT),
                        );
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if is_excluded {
                                widgets::status_pill(
                                    ui,
                                    "Excluded",
                                    theme::BADGE_OK_BG,
                                    theme::BADGE_OK_FG,
                                );
                            } else {
                                widgets::status_pill(
                                    ui,
                                    "Not Excluded",
                                    theme::CONTROL_BG,
                                    theme::TEXT_MUTED,
                                );
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if widgets::secondary_button(
                                    ui,
                                    None,
                                    if is_excluded {
                                        "Remove Exclusion"
                                    } else {
                                        "Exclude Folder"
                                    },
                                    None,
                                    26.0,
                                )
                                .clicked()
                                {
                                    self.send_cmd(BackendCommand::SetDefenderExclusion {
                                        game_id: game.game_id.clone(),
                                        path: game.install_dir.clone(),
                                        exclude: !is_excluded,
                                    });
                                }
                            });
                        });

                        if let Some(alert) = self
                            .quarantine_alerts
                            .iter()
                            .find(|a| {
                                a.file_path.starts_with(&game.install_dir)
                                    || game.install_dir.starts_with(&a.file_path)
                            })
                            .cloned()
                        {
                            ui.add_space(8.0);
                            Frame::new()
                                .fill(Color32::from_rgb(0x2a, 0x1b, 0x19))
                                .stroke(Stroke::new(1.0_f32, theme::CORAL_BG))
                                .corner_radius(theme::RADIUS_CONTROL)
                                .inner_margin(Margin::same(10))
                                .show(ui, |ui| {
                                    ui.vertical(|ui| {
                                        ui.label(
                                            RichText::new(format!(
                                                "Quarantined: {}",
                                                alert.file_path.display()
                                            ))
                                            .size(11.5)
                                            .color(theme::TEXT_PRIMARY),
                                        );
                                        ui.add_space(6.0);
                                        if widgets::primary_button(
                                            ui,
                                            None,
                                            "Restore & Exclude",
                                            None,
                                            26.0,
                                        )
                                        .clicked()
                                        {
                                            self.send_cmd(BackendCommand::RestoreQuarantine {
                                                game_id: game.game_id.clone(),
                                                threat_name: alert.threat_name,
                                                file_path: alert.file_path,
                                            });
                                        }
                                    });
                                });
                        }
                    });
                });
        }

        #[cfg(target_os = "linux")]
        if game.platform == GamePlatform::WindowsProton {
            ui.add_space(10.0);
            Frame::new()
                .fill(theme::INSET_BG)
                .corner_radius(theme::RADIUS_INSET)
                .inner_margin(Margin::same(14))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("CPUID / HYPERVISOR BYPASS")
                                    .size(11.0)
                                    .strong()
                                    .color(theme::TEXT_FAINT),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if game.linuwux_config.enabled {
                                    let ready = self
                                        .cpuid_audit
                                        .as_ref()
                                        .is_some_and(|a| a.is_linuwux_ready());
                                    if ready {
                                        widgets::status_pill(
                                            ui,
                                            "LinUwUx Active",
                                            theme::BADGE_OK_BG,
                                            theme::BADGE_OK_FG,
                                        );
                                    } else {
                                        widgets::status_pill(
                                            ui,
                                            "Action Required",
                                            theme::GOLD_TINT_BG,
                                            theme::ACCENT_TELEMETRY,
                                        );
                                    }
                                }
                            });
                        });
                        ui.add_space(6.0);
                        let mut changed = false;
                        if widgets::toggle_switch(
                            ui,
                            &mut game.linuwux_config.enabled,
                            "Enable LinUwUx.so LD_PRELOAD",
                        )
                        .clicked()
                        {
                            changed = true;
                        }
                        if game.linuwux_config.enabled {
                            ui.add_space(4.0);
                            if let Some(ref audit) = self.cpuid_audit {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(if audit.umip_active {
                                            "UMIP: Enabled (Needs clearcpuid=umip)"
                                        } else {
                                            "UMIP: Disabled (Ready)"
                                        })
                                        .size(11.5)
                                        .color(if audit.umip_active {
                                            theme::ACCENT_TELEMETRY
                                        } else {
                                            theme::BADGE_OK_FG
                                        }),
                                    );
                                    if audit.umip_active
                                        && widgets::secondary_button(
                                            ui,
                                            None,
                                            "Disable UMIP...",
                                            None,
                                            24.0,
                                        )
                                        .clicked()
                                    {
                                        self.umip_modal_open = true;
                                    }
                                });
                                ui.label(
                                    RichText::new(if audit.cpuid_fault_native {
                                        "CPUID Faulting: Native Hardware"
                                    } else {
                                        "CPUID Faulting: DKMS Emulation"
                                    })
                                    .size(11.5)
                                    .color(theme::TEXT_MUTED),
                                );
                                if !audit.cpuid_fault_native
                                    && widgets::toggle_switch(
                                        ui,
                                        &mut game.linuwux_config.manage_dkms_module,
                                        "Auto-load DKMS on Launch",
                                    )
                                    .clicked()
                                {
                                    changed = true;
                                }
                            }
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("INI Config: AutoLoad=false")
                                        .size(11.5)
                                        .color(theme::TEXT_MUTED),
                                );
                                if widgets::secondary_button(
                                    ui,
                                    None,
                                    "Re-patch .ini",
                                    None,
                                    24.0,
                                )
                                .clicked()
                                {
                                    self.send_cmd(BackendCommand::RepatchLinuwuxIni {
                                        game_id: game.game_id.clone(),
                                    });
                                }
                            });

                            let prefix_exists = game.prefix_path.join("pfx").exists();
                            ui.add_enabled_ui(!prefix_exists, |ui| {
                                if widgets::toggle_switch(
                                    ui,
                                    &mut game.linuwux_config.proton_avx,
                                    "PROTON_AVX=1",
                                )
                                .clicked()
                                {
                                    changed = true;
                                }
                            });
                            ui.label(
                                RichText::new(
                                    "Assassin's Creed Mirage only — changing after prefix creation invalidates tokens.",
                                )
                                .size(11.0)
                                .color(theme::TEXT_MUTED),
                            );
                            if widgets::toggle_switch(
                                ui,
                                &mut game.linuwux_config.syscall_hack,
                                "LINUWUX_SYSCALL_HACK=1",
                            )
                            .clicked()
                            {
                                changed = true;
                            }
                            if widgets::toggle_switch(
                                ui,
                                &mut game.linuwux_config.win32u_free_guard,
                                "LINUWUX_WIN32U_FREE_GUARD=1",
                            )
                            .clicked()
                            {
                                changed = true;
                            }
                        }
                        if changed {
                            self.send_cmd(BackendCommand::UpdateGameConfig(game.clone()));
                        }
                    });
                });
        }

        if game.platform == GamePlatform::WindowsProton {
            ui.add_space(10.0);
            let deps = self
                .deps_cache
                .get(&game.game_id)
                .cloned()
                .unwrap_or_default();
            Frame::new()
                .fill(theme::INSET_BG)
                .corner_radius(theme::RADIUS_INSET)
                .inner_margin(Margin::same(14))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new("Dependencies")
                                    .size(theme::FONT_SECTION)
                                    .strong()
                                    .color(theme::TEXT_SECTION),
                            );
                            ui.label(
                                RichText::new(format!("{} installed", deps.len()))
                                    .size(theme::FONT_CAPTION)
                                    .color(theme::TEXT_MUTED),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if widgets::secondary_button(ui, None, "Manage", None, 26.0).clicked() {
                                self.deps_modal_game_id = Some(game.game_id.clone());
                            }
                        });
                    });
                });
        }

        ui.add_space(10.0);
        let snaps = self
            .snaps_cache
            .get(&game.game_id)
            .cloned()
            .unwrap_or_default();
        Frame::new()
            .fill(theme::INSET_BG)
            .corner_radius(theme::RADIUS_INSET)
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new("Snapshots")
                                    .size(theme::FONT_SECTION)
                                    .strong()
                                    .color(theme::TEXT_SECTION),
                            );
                            ui.label(
                                RichText::new(format!("{} CoW snapshots", snaps.len()))
                                    .size(theme::FONT_CAPTION)
                                    .color(theme::TEXT_MUTED),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if widgets::secondary_button(ui, None, "Snapshot", None, 26.0).clicked()
                            {
                                self.send_cmd(BackendCommand::CreateSnapshot {
                                    game_id: game.game_id.clone(),
                                });
                            }
                        });
                    });
                    for s in snaps.iter().take(3) {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(&s.version)
                                    .size(theme::FONT_CAPTION)
                                    .color(theme::TEXT_BODY),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.small_button("Rollback").clicked() {
                                    self.send_cmd(BackendCommand::RestoreSnapshot {
                                        game_id: game.game_id.clone(),
                                        snapshot_id: s.id,
                                    });
                                }
                            });
                        });
                    }
                });
            });
    }

    fn render_activity_tab(&mut self, ui: &mut Ui) {
        ui.label(
            RichText::new("Active Repack Queue")
                .size(theme::FONT_SECTION)
                .strong()
                .color(theme::TEXT_SECTION),
        );
        ui.add_space(6.0);
        let active = active_jobs(&self.jobs);
        if active.is_empty() {
            ui.label(
                RichText::new("No active repack jobs.")
                    .size(theme::FONT_BODY)
                    .color(theme::TEXT_MUTED),
            );
        } else {
            for j in active {
                Frame::new()
                    .fill(theme::INSET_BG)
                    .corner_radius(theme::RADIUS_INSET)
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&j.title).strong().size(theme::FONT_BODY));
                            widgets::progress_bar(
                                ui,
                                j.progress,
                                ui.available_width(),
                                4.0,
                                theme::ACCENT_PRIMARY,
                            );
                            ui.label(
                                RichText::new(&j.status_text)
                                    .size(theme::FONT_CAPTION)
                                    .color(theme::TEXT_MUTED),
                            );
                        });
                    });
                ui.add_space(6.0);
            }
        }
    }

    fn render_library_view(&mut self, ctx: &egui::Context, root_ui: &mut Ui) {
        let mut filter_btn_rect = Rect::NOTHING;

        egui::CentralPanel::default()
            .frame(Frame::NONE)
            .show_inside(root_ui, |ui| {
                centered_container(ui, 1040.0, |ui| {
                    // Sub-Header (48px height, aligned with 24px header rails, 1px bottom border)
                    let (sub_rect, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::hover());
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
                                if resp.clicked() {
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
                            pos2(sub_rect.min.x, sub_rect.max.y),
                            pos2(sub_rect.max.x, sub_rect.max.y),
                        ],
                        Stroke::new(1.0_f32, theme::BORDER),
                    );

                    Frame::NONE
                        .inner_margin(Margin::symmetric(0, 20))
                        .show(ui, |ui| {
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

                            let installing: Vec<InstallJob> =
                                if self.category == LibraryCategory::Favorites {
                                    Vec::new()
                                } else {
                                    active_jobs(&self.jobs).into_iter().cloned().collect()
                                };

                            if filtered_games.is_empty() && installing.is_empty() {
                                self.render_onboarding_card(ctx, ui);
                                return;
                            }

                            ScrollArea::vertical().show(ui, |ui| match self.view_mode {
                                ViewMode::Grid => {
                                    let cols = 6usize;
                                    let gutter = 14.0;
                                    let avail = ui.available_width();
                                    let card_w = ((avail - gutter * (cols as f32 - 1.0))
                                        / cols as f32)
                                        .max(110.0);
                                    let cover_h = card_w * 1.5;

                                    let mut items: Vec<(Option<GameEntry>, Option<InstallJob>)> =
                                        installing.into_iter().map(|j| (None, Some(j))).collect();
                                    items.extend(
                                        filtered_games.into_iter().map(|g| (Some(g), None)),
                                    );

                                    for row in items.chunks(cols) {
                                        ui.horizontal_top(|ui| {
                                            ui.spacing_mut().item_spacing.x = gutter;
                                            for (g_opt, j_opt) in row {
                                                if let Some(g) = g_opt {
                                                    self.render_cover_card(
                                                        ctx, ui, g, card_w, cover_h,
                                                    );
                                                } else if let Some(j) = j_opt {
                                                    render_installing_card(ui, j, card_w, cover_h);
                                                }
                                            }
                                        });
                                        ui.add_space(16.0);
                                    }
                                }
                                ViewMode::List => {
                                    for g in &filtered_games {
                                        self.render_list_row(ctx, ui, g);
                                        ui.add_space(8.0);
                                    }
                                }
                            });
                        });
                });
            });

        if self.filter_popover_open {
            egui::Area::new(egui::Id::new("library_filter_popover"))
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

    fn render_cover_card(
        &mut self,
        ctx: &egui::Context,
        ui: &mut Ui,
        game: &GameEntry,
        width: f32,
        cover_h: f32,
    ) {
        let cover_tex = self.load_cover_texture(ctx, game);
        let is_selected = self.inspector_game_id.as_deref() == Some(&game.game_id);
        let is_running = self.running_ids.contains(&game.game_id);

        ui.vertical(|ui| {
            ui.set_width(width);
            let (rect, resp) = ui.allocate_exact_size(vec2(width, cover_h), Sense::click());
            let p = ui.painter();
            p.rect_filled(rect, theme::RADIUS_COVER, theme::CARD_BG);

            if let Some(tex) = cover_tex {
                p.image(
                    tex.id(),
                    rect,
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            } else {
                p.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    &game.title,
                    theme::body_font(),
                    theme::TEXT_BODY,
                );
            }

            let border = if resp.hovered() || is_selected {
                theme::ACCENT_TELEMETRY
            } else {
                theme::BORDER
            };
            p.rect_stroke(
                rect,
                theme::RADIUS_COVER,
                Stroke::new(1.0_f32, border),
                StrokeKind::Inside,
            );

            if resp.hovered() || is_running {
                let bar = Rect::from_min_max(
                    pos2(rect.min.x + 1.0, rect.max.y - 38.0),
                    pos2(rect.max.x - 1.0, rect.max.y - 1.0),
                );
                p.rect_filled(bar, CornerRadius::ZERO, Color32::from_black_alpha(195));

                let play_rect = Rect::from_min_size(
                    pos2(bar.min.x + 8.0, bar.center().y - 11.0),
                    vec2(58.0, 22.0),
                );
                let play_resp = ui.interact(
                    play_rect,
                    ui.id().with(("card_play", &game.game_id)),
                    Sense::click(),
                );
                ui.painter().rect_filled(
                    play_rect,
                    theme::RADIUS_CONTROL,
                    if play_resp.hovered() {
                        theme::ACCENT_PRIMARY_HOVER
                    } else {
                        theme::ACCENT_PRIMARY
                    },
                );
                ui.painter().text(
                    play_rect.center(),
                    Align2::CENTER_CENTER,
                    if is_running { "Running" } else { "Play" },
                    theme::caption_font(),
                    theme::TEXT_PRIMARY,
                );
                if play_resp.clicked() && !is_running {
                    self.send_cmd(BackendCommand::LaunchGame {
                        game_id: game.game_id.clone(),
                    });
                }

                if game.fsr4_mode != Fsr4Mode::Off {
                    let pill = Rect::from_min_size(
                        pos2(bar.max.x - 48.0, bar.center().y - 9.0),
                        vec2(42.0, 18.0),
                    );
                    ui.painter()
                        .rect_filled(pill, theme::RADIUS_PILL, theme::CONTROL_BG);
                    ui.painter().text(
                        pill.center(),
                        Align2::CENTER_CENTER,
                        "FSR 4",
                        FontId::proportional(10.0),
                        theme::ACCENT_TELEMETRY,
                    );
                }
            }

            if resp.clicked() {
                self.inspector_game_id = Some(game.game_id.clone());
                self.right_dock_open = true;
                self.inspector_tab = InspectorTab::Inspector;
                self.send_cmd(BackendCommand::LoadGameDetails {
                    game_id: game.game_id.clone(),
                });
            }

            ui.add_space(6.0);
            ui.label(
                RichText::new(&game.title)
                    .size(theme::FONT_BODY)
                    .strong()
                    .color(theme::TEXT_PRIMARY),
            );
            ui.label(
                RichText::new(if is_running {
                    "Running"
                } else {
                    game.runner_id.as_str()
                })
                .size(theme::FONT_CAPTION)
                .color(if is_running {
                    theme::STATUS_OK
                } else {
                    theme::TEXT_MUTED
                }),
            );
        });
    }

    fn render_list_row(&mut self, ctx: &egui::Context, ui: &mut Ui, game: &GameEntry) {
        let tex = self.load_cover_texture(ctx, game);
        let is_selected = self.inspector_game_id.as_deref() == Some(&game.game_id);
        let is_running = self.running_ids.contains(&game.game_id);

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
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (thumb_rect, _) = ui.allocate_exact_size(vec2(28.0, 42.0), Sense::hover());
                    if let Some(t) = tex {
                        ui.painter().image(
                            t.id(),
                            thumb_rect,
                            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    }
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(&game.title)
                                .size(theme::FONT_BODY)
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        );
                        ui.label(
                            RichText::new(format!(
                                "v{} · {} · {} min",
                                game.file_version.as_deref().unwrap_or("1.0"),
                                game.runner_id,
                                game.playtime_seconds / 60
                            ))
                            .size(theme::FONT_CAPTION)
                            .color(theme::TEXT_MUTED),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::primary_button(
                            ui,
                            Some(icons::PLAY),
                            if is_running { "Running" } else { "Play" },
                            Some(86.0),
                            28.0,
                        )
                        .clicked()
                            && !is_running
                        {
                            self.send_cmd(BackendCommand::LaunchGame {
                                game_id: game.game_id.clone(),
                            });
                        }
                        if widgets::secondary_button(ui, None, "Inspect", Some(78.0), 28.0)
                            .clicked()
                        {
                            self.inspector_game_id = Some(game.game_id.clone());
                            self.right_dock_open = true;
                            self.send_cmd(BackendCommand::LoadGameDetails {
                                game_id: game.game_id.clone(),
                            });
                        }
                    });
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
                                        RichText::new("ACTIVE PIPELINE QUEUE")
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

                                    ui.add_space(14.0);
                                    ui.label(
                                        RichText::new("DUAL-PROTON RUNNER MANAGER")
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
                                                    RichText::new("Prefix Storage Deduplication")
                                                        .size(theme::FONT_SECTION)
                                                        .strong()
                                                        .color(theme::TEXT_SECTION),
                                                );
                                                ui.add_space(4.0);
                                                let delta_sum: u64 =
                                                    self.prefix_stats.per_game_bytes.values().sum();
                                                ui.label(
                                                    RichText::new(format!(
                                                        "_base_template: {} · {} active prefixes ({} total)",
                                                        format_bytes(self.prefix_stats.base_template_bytes),
                                                        self.prefix_stats.per_game_bytes.len(),
                                                        format_bytes(delta_sum)
                                                    ))
                                                    .size(theme::FONT_BODY)
                                                    .color(theme::TEXT_MUTED),
                                                );
                                            });
                                        });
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
                                            vec2(full_w, 52.0),
                                            theme::ACCENT_SECONDARY,
                                            theme::ACCENT_TELEMETRY,
                                            "Download / Write & Unpack",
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
                                            vec2(full_w, 52.0),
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
                                        "Seed After Install (optional, default OFF)",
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
                                        widgets::progress_bar(
                                            ui,
                                            frac,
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
                    ui.add_space(6.0);
                    widgets::progress_bar(ui, job.progress, inner_w, 6.0, theme::ACCENT_PRIMARY);
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(&job.status_text)
                                .size(theme::FONT_CAPTION)
                                .color(theme::TEXT_MUTED),
                        );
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

    fn render_runner_cards(&self, ui: &mut Ui, width: f32) {
        for (kind, desc) in [
            (
                RunnerKind::GeProton,
                "GE-Proton10-26 (Pinned Repack Installer Runner)",
            ),
            (
                RunnerKind::ProtonCachyOs,
                "Proton-CachyOS (-slr-x86_64 Gameplay + FSR 4)",
            ),
        ] {
            let active = self.runners.iter().find(|r| r.kind == kind && r.is_active);
            let has_prev = self.runners.iter().any(|r| r.kind == kind && r.is_previous);

            Frame::new()
                .fill(theme::CARD_BG)
                .stroke(Stroke::new(1.0_f32, theme::BORDER))
                .corner_radius(theme::RADIUS_CARD)
                .inner_margin(Margin::same(20))
                .show(ui, |ui| {
                    ui.set_width((width - 40.0).max(200.0));
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(desc)
                                    .size(theme::FONT_BODY)
                                    .strong()
                                    .color(theme::TEXT_PRIMARY),
                            );
                            ui.label(
                                RichText::new(
                                    active
                                        .map(|r| format!("Installed: {}", r.version))
                                        .unwrap_or_else(|| "Not installed".to_string()),
                                )
                                .size(theme::FONT_CAPTION)
                                .color(theme::TEXT_MUTED),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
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
                        });
                    });
                });
            ui.add_space(12.0);
        }
    }

    /// Longshot v1.3.1 Storage Visual Breakdown (6 category cards, proportional bar, 65/35 detail split).
    fn render_storage_view(&mut self, root_ui: &mut Ui) {
        egui::CentralPanel::default()
            .frame(Frame::NONE.inner_margin(Margin::symmetric(0, 18)))
            .show_inside(root_ui, |ui| {
                ScrollArea::vertical()
                    .id_salt("storage_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        centered_container(ui, 1040.0, |ui| {
                    let total_managed = self.prefix_stats.installed_games_bytes
                    + self.prefix_stats.staging_bytes
                    + self.prefix_stats.runners_bytes
                    + self.prefix_stats.prefixes_bytes
                    + self.prefix_stats.snapshots_bytes
                    + self.prefix_stats.art_bytes;

                let drive_summary = self
                    .drives
                    .first()
                    .map(|d| {
                        format!(
                            "{} free on {}",
                            format_bytes(d.available_bytes),
                            d.mount_point.display()
                        )
                    })
                    .unwrap_or_else(|| "Checking disk space...".to_string());

                // 1. Top Header Row
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::left_to_right(Align::BOTTOM), |ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.label(
                            RichText::new("Storage")
                                .size(22.0)
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        );
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new(format_bytes(total_managed))
                                .size(13.0)
                                .color(theme::TEXT_FAINT),
                        );
                    });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (ref_rect, ref_resp) =
                            ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
                        ui.painter().circle_filled(
                            ref_rect.center(),
                            14.0,
                            if ref_resp.hovered() {
                                theme::CONTROL_HOVER
                            } else {
                                theme::CONTROL_BG
                            },
                        );
                        icons::paint_glyph(
                            ui.painter(),
                            ref_rect.center(),
                            icons::ARROWS_CLOCKWISE,
                            14.0,
                            theme::TEXT_PRIMARY,
                        );
                        if ref_resp.on_hover_text("Refresh Storage Telemetry").clicked() {
                            self.send_cmd(BackendCommand::RefreshPrefixStats);
                        }

                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(drive_summary)
                                .size(12.5)
                                .color(theme::TEXT_MUTED),
                        );
                    });
                });

                ui.add_space(18.0);

                // 2. 6 Interactive Category Cards (10px gap, 74px height, 12px radius, 14px padding)
                let cat_data: [(StorageCategory, u64, Color32); 6] = [
                    (
                        StorageCategory::InstalledGames,
                        self.prefix_stats.installed_games_bytes,
                        theme::CAT_GAMES,
                    ),
                    (
                        StorageCategory::RepackStaging,
                        self.prefix_stats.staging_bytes,
                        theme::CAT_STAGING,
                    ),
                    (
                        StorageCategory::ProtonRunners,
                        self.prefix_stats.runners_bytes,
                        theme::CAT_RUNNERS,
                    ),
                    (
                        StorageCategory::WinePrefixes,
                        self.prefix_stats.prefixes_bytes,
                        theme::CAT_PREFIXES,
                    ),
                    (
                        StorageCategory::BuildSnapshots,
                        self.prefix_stats.snapshots_bytes,
                        theme::CAT_SNAPSHOTS,
                    ),
                    (
                        StorageCategory::ArtMetadata,
                        self.prefix_stats.art_bytes,
                        theme::CAT_ART,
                    ),
                ];

                let avail_w = ui.available_width();
                let tile_w = ((avail_w - 50.0) / 6.0).max(120.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    for (cat, bytes, accent) in cat_data {
                        let selected = self.storage_cat == cat;
                        let (rect, resp) =
                            ui.allocate_exact_size(vec2(tile_w, 74.0), Sense::click());
                        let p = ui.painter();
                        p.rect_filled(
                            rect,
                            theme::RADIUS_CARD,
                            if resp.hovered() && !selected {
                                theme::CONTROL_BG
                            } else {
                                theme::CARD_BG
                            },
                        );
                        p.rect_stroke(
                            rect,
                            theme::RADIUS_CARD,
                            Stroke::new(
                                if selected { 1.5_f32 } else { 1.0_f32 },
                                if selected { accent } else { theme::BORDER },
                            ),
                            StrokeKind::Inside,
                        );
                        p.text(
                            pos2(rect.min.x + 16.0, rect.min.y + 14.0),
                            Align2::LEFT_TOP,
                            cat.label(),
                            FontId::proportional(11.5),
                            theme::TEXT_BODY,
                        );
                        p.text(
                            pos2(rect.min.x + 16.0, rect.min.y + 32.0),
                            Align2::LEFT_TOP,
                            format_bytes(bytes),
                            FontId::proportional(14.0),
                            theme::TEXT_PRIMARY,
                        );
                        // 3px rounded pill aligned to 16px L/R inner_rect, 8px above bottom border
                        let bar = Rect::from_min_max(
                            pos2(rect.min.x + 16.0, rect.max.y - 11.0),
                            pos2(rect.max.x - 16.0, rect.max.y - 8.0),
                        );
                        p.rect_filled(bar, CornerRadius::same(2), accent);

                        if resp.clicked() {
                            self.storage_cat = cat;
                        }
                    }
                });

                ui.add_space(18.0);

                // 3. Proportional Segmented Storage Bar (28px height, 8px radius)
                let (bar_rect, _) =
                    ui.allocate_exact_size(vec2(avail_w, 28.0), Sense::hover());
                let p = ui.painter();
                let non_zero_total: u64 = cat_data.iter().map(|(_, b, _)| *b).sum();

                if non_zero_total == 0 {
                    p.rect_filled(
                        bar_rect,
                        theme::RADIUS_CONTROL,
                        Color32::from_rgb(0x1f, 0x20, 0x24),
                    );
                    p.rect_stroke(
                        bar_rect,
                        theme::RADIUS_CONTROL,
                        Stroke::new(1.0_f32, theme::BORDER),
                        StrokeKind::Inside,
                    );
                    p.text(
                        bar_rect.center(),
                        Align2::CENTER_CENTER,
                        "No managed files on disk yet",
                        FontId::proportional(11.5),
                        Color32::from_rgb(0x7c, 0x7f, 0x88),
                    );
                } else {
                    p.rect_filled(bar_rect, theme::RADIUS_CONTROL, theme::INSET_BG);
                    let denom = (total_managed as f32).max(1.0);
                    let mut cursor_x = bar_rect.min.x;
                    let tail_w = (bar_rect.width() * 0.08).max(24.0);
                    let usable_w = (bar_rect.width() - tail_w).max(0.0);

                    for (cat, bytes, accent) in cat_data {
                        if bytes == 0 {
                            continue;
                        }
                        let seg_w = ((bytes as f32 / denom) * usable_w).max(8.0);
                        let seg_end = (cursor_x + seg_w).min(bar_rect.max.x);
                        let seg_rect = Rect::from_min_max(
                            pos2(cursor_x, bar_rect.min.y),
                            pos2(seg_end, bar_rect.max.y),
                        );
                        p.rect_filled(seg_rect, CornerRadius::same(2), accent);
                        if seg_rect.width() >= 86.0 {
                            p.text(
                                seg_rect.center(),
                                Align2::CENTER_CENTER,
                                format!("{} · {}", cat.label(), format_bytes(bytes)),
                                FontId::proportional(11.0),
                                theme::CANVAS_BG,
                            );
                        }
                        cursor_x = seg_end + 2.0;
                    }
                    if cursor_x < bar_rect.max.x {
                        let tail_rect = Rect::from_min_max(
                            pos2(cursor_x, bar_rect.min.y),
                            pos2(bar_rect.max.x, bar_rect.max.y),
                        );
                        p.rect_filled(tail_rect, CornerRadius::same(4), theme::TAIL_SEGMENT);
                    }
                }

                ui.add_space(18.0);

                // 4. Two-Column Detail Split (65% Left / 35% Right)
                let left_w = (avail_w * 0.65 - 8.0).max(360.0);
                let right_w = (avail_w - left_w - 16.0).max(280.0);

                let (selected_bytes, selected_accent) = cat_data
                    .iter()
                    .find(|(c, _, _)| *c == self.storage_cat)
                    .map(|(_, b, a)| (*b, *a))
                    .unwrap_or((0, theme::ACCENT_TELEMETRY));

                ui.horizontal_top(|ui| {
                    // Left Detail Card (#232428, 12px radius, 20px padding)
                    Frame::new()
                        .fill(theme::CARD_BG)
                        .stroke(Stroke::new(1.0_f32, theme::BORDER))
                        .corner_radius(theme::RADIUS_CARD)
                        .inner_margin(Margin::same(20))
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                let inner_w = (left_w - 40.0).max(260.0);
                                ui.set_width(inner_w);
                                ui.set_min_height(240.0);

                                // Header: 8x8 dot + 10px gap + title (16px SemiBold) + 8px gap + size (13px muted)
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                    let (dot_r, _) =
                                        ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                                    ui.painter().circle_filled(
                                        dot_r.center(),
                                        4.0,
                                        selected_accent,
                                    );
                                    ui.add_space(10.0);
                                    ui.label(
                                        RichText::new(self.storage_cat.label())
                                            .size(16.0)
                                            .strong()
                                            .color(theme::TEXT_PRIMARY),
                                    );
                                    ui.add_space(8.0);
                                    ui.label(
                                        RichText::new(format_bytes(selected_bytes))
                                            .size(13.0)
                                            .color(theme::TEXT_MUTED),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        let rm_label =
                                            format!("Remove all {}", self.storage_cat.label());
                                        if widgets::secondary_button(
                                            ui,
                                            None,
                                            &rm_label,
                                            None,
                                            28.0,
                                        )
                                        .clicked()
                                            && self.storage_cat == StorageCategory::RepackStaging
                                        {
                                            self.send_cmd(BackendCommand::PurgeUnusedCaches);
                                        }
                                    });
                                });

                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new(self.storage_cat.description())
                                        .size(12.5)
                                        .color(theme::TEXT_MUTED),
                                );
                                ui.add_space(12.0);

                                // Category-specific checkbox + helper caption
                                match self.storage_cat {
                                    StorageCategory::WinePrefixes => {
                                        widgets::checkbox(
                                            ui,
                                            &mut self.keep_base_template,
                                            "Keep shared CoW base template prefix",
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "  Shared _base_template ({}) avoids duplicating core Wine DLLs.",
                                                format_bytes(self.prefix_stats.base_template_bytes)
                                            ))
                                            .size(12.0)
                                            .color(theme::TEXT_MUTED),
                                        );
                                    }
                                    StorageCategory::ProtonRunners => {
                                        widgets::checkbox(
                                            ui,
                                            &mut self.keep_previous_runner,
                                            "Keep previous Proton-CachyOS build for rollback",
                                        );
                                        ui.label(
                                            RichText::new("  Allows 1-click rollback if a new Proton-CachyOS release introduces regressions.")
                                                .size(12.0)
                                                .color(theme::TEXT_MUTED),
                                        );
                                    }
                                    _ => {
                                        widgets::checkbox(
                                            ui,
                                            &mut self.settings.seed_after_install,
                                            "Auto-delete staging files after setup",
                                        );
                                        ui.label(
                                            RichText::new("  Temporary .bin archives are removed automatically once MD5 & setup succeed.")
                                                .size(12.0)
                                                .color(theme::TEXT_MUTED),
                                        );
                                    }
                                }

                                ui.add_space(12.0);

                                ScrollArea::vertical()
                                    .id_salt("storage_items_scroll")
                                    .max_height(260.0)
                                    .show(ui, |ui| {
                                        self.render_storage_sub_items(ui, inner_w);
                                    });
                            });
                        });

                    ui.add_space(16.0);

                    // Right Stacked Cards (35%)
                    ui.allocate_ui_with_layout(
                        vec2(right_w, ui.available_height()),
                        Layout::top_down(Align::Min),
                        |ui| {
                            // Card 1: Where it goes
                            Frame::new()
                                .fill(theme::CARD_BG)
                                .stroke(Stroke::new(1.0_f32, theme::BORDER))
                                .corner_radius(theme::RADIUS_CARD)
                                .inner_margin(Margin::same(18))
                                .show(ui, |ui| {
                                    ui.vertical(|ui| {
                                        let inner_w = (right_w - 36.0).max(200.0);
                                        ui.set_width(inner_w);
                                        ui.label(
                                            RichText::new("Where it goes")
                                                .size(15.0)
                                                .strong()
                                                .color(theme::TEXT_PRIMARY),
                                        );
                                        ui.add_space(10.0);

                                        for (label, path) in [
                                            ("Games folder", self.settings.default_install_dir.clone()),
                                            ("Staging cache", self.settings.default_staging_dir.clone()),
                                            (
                                                "Prefixes & runners",
                                                self.prefix_stats.prefixes_and_runners_dir.clone(),
                                            ),
                                        ] {
                                            ui.label(
                                                RichText::new(label)
                                                    .size(12.0)
                                                    .color(theme::TEXT_MUTED),
                                            );
                                            ui.add_space(4.0);
                                            let (row_rect, row_resp) = ui.allocate_exact_size(
                                                vec2(inner_w, 36.0),
                                                Sense::click(),
                                            );
                                            let p = ui.painter();
                                            p.rect_filled(
                                                row_rect,
                                                theme::RADIUS_CONTROL,
                                                if row_resp.hovered() {
                                                    theme::CONTROL_BG
                                                } else {
                                                    theme::INSET_BG
                                                },
                                            );
                                            let text_max_w = (inner_w - 44.0).max(80.0);
                                            let galley = p.layout(
                                                path.to_string_lossy().to_string(),
                                                FontId::proportional(11.5),
                                                theme::TEXT_BODY,
                                                text_max_w,
                                            );
                                            let text_pos = pos2(
                                                row_rect.min.x + 12.0,
                                                row_rect.center().y - galley.size().y * 0.5,
                                            );
                                            p.with_clip_rect(Rect::from_min_max(
                                                pos2(row_rect.min.x + 12.0, row_rect.min.y),
                                                pos2(row_rect.max.x - 32.0, row_rect.max.y),
                                            ))
                                            .galley(text_pos, galley, theme::TEXT_BODY);

                                            let icon_center =
                                                pos2(row_rect.max.x - 19.5, row_rect.center().y);
                                            icons::paint_glyph(
                                                p,
                                                icon_center,
                                                icons::FOLDER_OPEN,
                                                15.0,
                                                if row_resp.hovered() {
                                                    theme::TEXT_PRIMARY
                                                } else {
                                                    theme::TEXT_MUTED
                                                },
                                            );
                                            if row_resp.on_hover_text("Open Folder").clicked() {
                                                let _ = std::process::Command::new(
                                                    if cfg!(target_os = "windows") {
                                                        "explorer"
                                                    } else {
                                                        "xdg-open"
                                                    },
                                                )
                                                .arg(&path)
                                                .spawn();
                                            }
                                            ui.add_space(8.0);
                                        }
                                    });
                                });

                            ui.add_space(14.0);

                            // Card 2: Clean up Telekinesis data
                            Frame::new()
                                .fill(theme::CARD_BG)
                                .stroke(Stroke::new(1.0_f32, theme::BORDER))
                                .corner_radius(theme::RADIUS_CARD)
                                .inner_margin(Margin::same(18))
                                .show(ui, |ui| {
                                    ui.vertical(|ui| {
                                        let inner_w = (right_w - 36.0).max(200.0);
                                        ui.set_width(inner_w);
                                        ui.label(
                                            RichText::new("Clean up Telekinesis data")
                                                .size(15.0)
                                                .strong()
                                                .color(theme::TEXT_PRIMARY),
                                        );
                                        ui.add_space(10.0);
                                        if widgets::coral_destructive_button(
                                            ui,
                                            "Purge unused caches & staging...",
                                            inner_w,
                                            34.0,
                                        )
                                        .clicked()
                                        {
                                            self.send_cmd(BackendCommand::PurgeUnusedCaches);
                                        }
                                        ui.add_space(8.0);
                                        ui.label(
                                            RichText::new(
                                                "Nothing is removed while a game or repack install is active.",
                                            )
                                            .size(12.0)
                                            .color(theme::TEXT_MUTED),
                                        );
                                    });
                                });
                        },
                    );
                });
                        ui.add_space(18.0);
                        });
                    });
            });
    }

    fn render_storage_sub_items(&mut self, ui: &mut Ui, inner_w: f32) {
        struct DisplayRow<'a> {
            title: String,
            subtitle: String,
            bytes: u64,
            badge: &'a str,
            rm_path: Option<PathBuf>,
            game_id: Option<String>,
        }
        let mut rows: Vec<DisplayRow<'_>> = Vec::new();

        match self.storage_cat {
            StorageCategory::ProtonRunners => {
                for r in &self.runners {
                    let badge = if r.kind == RunnerKind::GeProton {
                        "Pinned"
                    } else if r.is_active {
                        "Latest"
                    } else {
                        "Kept"
                    };
                    rows.push(DisplayRow {
                        title: format!("{} ({})", r.kind.as_str(), r.version),
                        subtitle: r.install_dir.display().to_string(),
                        bytes: 0,
                        badge,
                        rm_path: Some(r.install_dir.clone()),
                        game_id: None,
                    });
                }
            }
            StorageCategory::WinePrefixes => {
                for g in &self.games {
                    let sz = self
                        .prefix_stats
                        .per_game_bytes
                        .get(&g.game_id)
                        .copied()
                        .unwrap_or(0);
                    rows.push(DisplayRow {
                        title: g.title.clone(),
                        subtitle: g.prefix_path.display().to_string(),
                        bytes: sz,
                        badge: "CoW Shared",
                        rm_path: Some(g.prefix_path.clone()),
                        game_id: Some(g.game_id.clone()),
                    });
                }
            }
            StorageCategory::InstalledGames => {
                for g in &self.games {
                    rows.push(DisplayRow {
                        title: g.title.clone(),
                        subtitle: g.install_dir.display().to_string(),
                        bytes: 0,
                        badge: "Ready",
                        rm_path: None,
                        game_id: Some(g.game_id.clone()),
                    });
                }
            }
            StorageCategory::RepackStaging => {
                for item in &self.prefix_stats.staging_items {
                    rows.push(DisplayRow {
                        title: item.title.clone(),
                        subtitle: item.subtitle.clone(),
                        bytes: item.size_bytes,
                        badge: "Staging",
                        rm_path: Some(item.path.clone()),
                        game_id: None,
                    });
                }
            }
            StorageCategory::BuildSnapshots => {
                for item in &self.prefix_stats.snapshot_items {
                    rows.push(DisplayRow {
                        title: item.title.clone(),
                        subtitle: item.subtitle.clone(),
                        bytes: item.size_bytes,
                        badge: "Kept",
                        rm_path: Some(item.path.clone()),
                        game_id: None,
                    });
                }
            }
            StorageCategory::ArtMetadata => {
                rows.push(DisplayRow {
                    title: "Steam Cover & Hero Cache".to_string(),
                    subtitle: "Cached 600x900 vertical covers and hero banners".to_string(),
                    bytes: self.prefix_stats.art_bytes,
                    badge: "Kept",
                    rm_path: None,
                    game_id: None,
                });
            }
        }

        if rows.is_empty() {
            ui.label(
                RichText::new("No items stored in this category yet.")
                    .size(theme::FONT_BODY)
                    .color(theme::TEXT_MUTED),
            );
            return;
        }

        for row in rows {
            let DisplayRow {
                title,
                subtitle,
                bytes,
                badge,
                rm_path,
                game_id: game_id_opt,
            } = row;
            Frame::new()
                .fill(theme::INSET_BG)
                .corner_radius(theme::RADIUS_INSET)
                .inner_margin(Margin::same(14))
                .show(ui, |ui| {
                    ui.set_width((inner_w - 28.0).max(200.0));
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(title)
                                    .size(theme::FONT_BODY)
                                    .strong()
                                    .color(theme::TEXT_PRIMARY),
                            );
                            ui.label(
                                RichText::new(subtitle)
                                    .size(theme::FONT_CAPTION)
                                    .color(theme::TEXT_MUTED),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if let Some(p) = rm_path
                                && widgets::secondary_button(ui, None, "Remove", None, 26.0)
                                    .clicked()
                            {
                                self.send_cmd(BackendCommand::RemoveStoragePath { path: p });
                            }
                            if let Some(gid) = game_id_opt
                                && self.storage_cat == StorageCategory::WinePrefixes
                                && widgets::secondary_button(ui, None, "Deps", None, 26.0).clicked()
                            {
                                self.deps_modal_game_id = Some(gid.clone());
                                self.send_cmd(BackendCommand::LoadGameDetails { game_id: gid });
                            }
                            widgets::status_pill(ui, badge, theme::BADGE_OK_BG, theme::BADGE_OK_FG);
                            if bytes > 0 {
                                ui.label(
                                    RichText::new(format_bytes(bytes))
                                        .size(theme::FONT_CAPTION)
                                        .color(theme::TEXT_MUTED),
                                );
                            }
                        });
                    });
                });
            ui.add_space(8.0);
        }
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

        egui::Window::new("Add FitGirl Repack")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .fixed_size(vec2(580.0, 500.0))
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
                        RichText::new("Install FitGirl Repack")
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
                ui.add_space(10.0);

                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut modal.source_input)
                            .hint_text("magnet:?xt=urn:btih:... or path to .torrent")
                            .desired_width(340.0),
                    );
                    if widgets::secondary_button(ui, Some(icons::FOLDER_OPEN), "Browse", None, 28.0)
                        .clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .add_filter("Torrent", &["torrent"])
                            .pick_file()
                    {
                        modal.source_input = path.to_string_lossy().to_string();
                    }
                    if widgets::primary_button(ui, None, "Resolve", Some(84.0), 28.0).clicked()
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
                    ui.add_space(10.0);
                    let has_warning = resolved.verification.has_warning();
                    if has_warning {
                        Frame::new()
                            .fill(Color32::from_rgb(0x2a, 0x1b, 0x19))
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0x96, 0x44, 0x3a)))
                            .corner_radius(theme::RADIUS_CONTROL)
                            .inner_margin(Margin::same(12))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new("Unverified Repack Source")
                                        .size(theme::FONT_SECTION)
                                        .strong()
                                        .color(theme::TEXT_PRIMARY),
                                );
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new("This package does not contain verified fitgirl-repacks.site origin metadata (or has non-standard files). Verify the source and file list before installing.")
                                        .size(12.0)
                                        .color(theme::TEXT_BODY),
                                );
                                for w in &resolved.verification.structure_warnings {
                                    ui.label(
                                        RichText::new(format!("• {w}"))
                                            .size(11.5)
                                            .color(Color32::from_rgb(0xf0, 0xb8, 0xb0)),
                                    );
                                }
                                for s in &resolved.verification.suspicious_files {
                                    ui.label(
                                        RichText::new(format!("• Suspicious file: {s}"))
                                            .size(11.5)
                                            .color(Color32::from_rgb(0xf0, 0xb8, 0xb0)),
                                    );
                                }
                                ui.add_space(6.0);
                                widgets::checkbox(
                                    ui,
                                    &mut modal.unverified_acknowledged,
                                    "I understand and want to install this package anyway",
                                );
                            });
                        ui.add_space(10.0);
                    }
                    let total_selected: u64 = modal
                        .files
                        .iter()
                        .filter(|f| f.selected)
                        .map(|f| f.size_bytes)
                        .sum();
                    let free_space = self
                        .drives
                        .first()
                        .map(|d| format_bytes(d.available_bytes))
                        .unwrap_or_else(|| "Unknown".to_string());

                    ui.label(
                        RichText::new(&resolved.title)
                            .size(theme::FONT_SECTION)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new(format!(
                            "Selected download: {} · Target drive free: {}",
                            format_bytes(total_selected),
                            free_space
                        ))
                        .size(theme::FONT_CAPTION)
                        .color(theme::TEXT_MUTED),
                    );
                    ui.add_space(10.0);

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

                    ui.horizontal(|ui| {
                        ui.label("Staging:");
                        ui.label(
                            RichText::new(modal.staging_dir.to_string_lossy().as_ref())
                                .color(theme::TEXT_MUTED),
                        );
                        if widgets::secondary_button(ui, None, "Change", Some(76.0), 28.0).clicked()
                            && let Some(dir) = rfd::FileDialog::new().pick_folder()
                        {
                            modal.staging_dir = dir;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Install To:");
                        ui.label(
                            RichText::new(modal.install_dir.to_string_lossy().as_ref())
                                .color(theme::TEXT_MUTED),
                        );
                        if widgets::secondary_button(ui, None, "Change", Some(76.0), 28.0).clicked()
                            && let Some(dir) = rfd::FileDialog::new().pick_folder()
                        {
                            modal.install_dir = dir;
                        }
                    });

                    ui.horizontal(|ui| {
                        ui.label("RAM Limit:");
                        egui::ComboBox::from_id_salt("pf_ram_limit")
                            .selected_text(modal.ram_cap_mode.label())
                            .show_ui(ui, |ui| {
                                for m in [
                                    RamCapMode::Auto,
                                    RamCapMode::Limit2Gb,
                                    RamCapMode::Limit4Gb,
                                    RamCapMode::Uncapped,
                                ] {
                                    ui.selectable_value(&mut modal.ram_cap_mode, m, m.label());
                                }
                            });
                    });

                    ui.add_space(8.0);
                    let mut all_opt = modal
                        .files
                        .iter()
                        .filter(|f| !matches!(f.category, FitGirlFileCategory::CoreRequired))
                        .all(|f| f.selected);
                    if widgets::checkbox(ui, &mut all_opt, "Select All Languages & Optional Packs")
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
                            FitGirlFileCategory::Language { label, .. } => Some(label.clone()),
                            _ => None,
                        })
                        .collect();
                    let lang_summary = if langs.is_empty() {
                        "Core only".to_string()
                    } else {
                        format!("{} selected", langs.join(", "))
                    };
                    ui.label(
                        RichText::new(format!("{lang_summary} · {}", format_bytes(total_selected)))
                            .size(theme::FONT_CAPTION)
                            .color(theme::TEXT_MUTED),
                    );

                    widgets::disclosure_row(ui, &mut modal.filter_files_open, "Filter files");
                    if modal.filter_files_open {
                        ScrollArea::vertical().max_height(145.0).show(ui, |ui| {
                            ui.label(
                                RichText::new("Languages")
                                    .size(theme::FONT_SECTION)
                                    .strong(),
                            );
                            for f in &mut modal.files {
                                if let FitGirlFileCategory::Language { label, .. } = &f.category {
                                    widgets::checkbox(
                                        ui,
                                        &mut f.selected,
                                        &format!("{label} ({})", format_bytes(f.size_bytes)),
                                    );
                                }
                            }
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("Optional Content")
                                    .size(theme::FONT_SECTION)
                                    .strong(),
                            );
                            for f in &mut modal.files {
                                if let FitGirlFileCategory::Optional { label, .. } = &f.category {
                                    widgets::checkbox(
                                        ui,
                                        &mut f.selected,
                                        &format!("{label} ({})", format_bytes(f.size_bytes)),
                                    );
                                }
                            }
                        });
                    }

                    ui.add_space(12.0);
                    let can_install =
                        !resolved.verification.has_warning() || modal.unverified_acknowledged;
                    ui.with_layout(Layout::right_to_left(Align::Max), |ui| {
                        ui.add_enabled_ui(can_install, |ui| {
                            if widgets::primary_button(
                                ui,
                                Some(icons::DOWNLOAD_SIMPLE),
                                "Install",
                                Some(124.0),
                                32.0,
                            )
                            .clicked()
                            {
                                trigger_install = true;
                            }
                        });
                        if widgets::secondary_button(ui, None, "Cancel", Some(88.0), 32.0).clicked()
                        {
                            keep_open = false;
                        }
                    });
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

    fn render_deps_modal(&mut self, ctx: &egui::Context) {
        let Some(game_id) = self.deps_modal_game_id.clone() else {
            return;
        };
        let mut keep_open = true;
        egui::Window::new("Native Wine Dependency Manager")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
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

        egui::Window::new("Import from Lutris")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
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

        egui::Window::new("Configure Windows Defender Exclusions?")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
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

        egui::Window::new("Disable UMIP in Bootloader")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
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
        self.render_deps_modal(&ctx);
        #[cfg(target_os = "linux")]
        self.render_lutris_modal(&ctx);
        self.render_defender_consent_modal(&ctx);
        #[cfg(target_os = "linux")]
        self.render_umip_modal(&ctx);
        self.handle_screenshot_hook(&ctx);
    }
}

fn render_installing_card(ui: &mut Ui, job: &InstallJob, width: f32, cover_h: f32) {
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
        p.text(
            pos2(rect.center().x, rect.center().y - 8.0),
            Align2::CENTER_CENTER,
            &job.title,
            theme::body_font(),
            theme::TEXT_PRIMARY,
        );
        p.text(
            pos2(rect.center().x, rect.center().y + 10.0),
            Align2::CENTER_CENTER,
            job.stage.as_str(),
            theme::caption_font(),
            theme::ACCENT_TELEMETRY,
        );

        let bar = Rect::from_min_max(
            pos2(rect.min.x + 1.0, rect.max.y - 5.0),
            pos2(rect.max.x - 1.0, rect.max.y - 1.0),
        );
        p.rect_filled(bar, CornerRadius::ZERO, theme::TRACK_BG);
        let fill_w = bar.width() * job.progress.clamp(0.0, 1.0);
        if fill_w > 0.5 {
            p.rect_filled(
                Rect::from_min_size(bar.min, vec2(fill_w, bar.height())),
                CornerRadius::ZERO,
                theme::ACCENT_PRIMARY,
            );
        }

        ui.add_space(6.0);
        ui.label(
            RichText::new(&job.title)
                .size(theme::FONT_BODY)
                .strong()
                .color(theme::TEXT_PRIMARY),
        );
        ui.label(
            RichText::new(format!("Installing {:.0}%", job.progress * 100.0))
                .size(theme::FONT_CAPTION)
                .color(theme::ACCENT_TELEMETRY),
        );
    });
}

fn load_image_texture(
    ctx: &egui::Context,
    id: &str,
    path: &PathBuf,
) -> Option<egui::TextureHandle> {
    let bytes = std::fs::read(path).ok()?;
    let img = image::load_from_memory(&bytes).ok()?;
    let rgba = img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let color_img = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
    Some(ctx.load_texture(id, color_img, egui::TextureOptions::LINEAR))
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
