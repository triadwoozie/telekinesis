use crate::backend::{BackendCommand, BackendHandle, PrefixStats, UiEvent, spawn_backend};
use crate::view_model::{
    LibraryCategory, LibraryFilter, NavHistory, NavRoute, PreFlightState, SortBy, ViewMode,
    active_jobs, filter_and_sort_games, recent_games,
};
use crate::{icons, theme, widgets};
use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Rect, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use tk_core::classifier::{FitGirlFileCategory, evaluate_system_ram_cap, format_bytes};
use tk_core::{
    AppPaths, DriveSpaceInfo, Fsr4Mode, GameEntry, GameSnapshot, InstallJob, InstallStage,
    PrefixDependency, RamCapMode, RunnerEntry, RunnerKind, Settings,
};
use tk_platform::defender::DefenderStatus;
use tk_platform::deps::curated_runtimes;

pub struct TelekinesisApp {
    backend: BackendHandle,
    nav: NavHistory,

    category: LibraryCategory,
    view_mode: ViewMode,
    sort_by: SortBy,
    filter: LibraryFilter,
    search_query: String,
    favorites: HashSet<String>,

    settings: Settings,
    games: Vec<GameEntry>,
    jobs: Vec<InstallJob>,
    runners: Vec<RunnerEntry>,
    drives: Vec<DriveSpaceInfo>,
    running_ids: HashSet<String>,
    prefix_stats: PrefixStats,

    /// Slide-over inspector drawer (hidden by default so 7-col grid spans full width).
    inspector_game_id: Option<String>,
    deps_cache: HashMap<String, Vec<PrefixDependency>>,
    snaps_cache: HashMap<String, Vec<GameSnapshot>>,
    defender_cache: HashMap<String, DefenderStatus>,

    preflight: Option<PreFlightState>,
    deps_modal_game_id: Option<String>,
    recent_popover_open: bool,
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
    toast_text: Option<String>,
    preferred_lang_buf: String,
    default_install_buf: String,
    max_dl_mbps_buf: f32,
    max_ul_mbps_buf: f32,
}

impl TelekinesisApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        icons::install_phosphor_fonts(&cc.egui_ctx);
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

        Self {
            backend,
            nav: NavHistory::default(),
            category: LibraryCategory::AllGames,
            view_mode: ViewMode::Grid,
            sort_by: SortBy::RecentlyPlayed,
            filter: LibraryFilter::default(),
            search_query: String::new(),
            favorites: HashSet::new(),
            settings: default_settings,
            games: Vec::new(),
            jobs: Vec::new(),
            runners: Vec::new(),
            drives: Vec::new(),
            running_ids: HashSet::new(),
            prefix_stats: PrefixStats {
                base_template_bytes: 0,
                per_game_bytes: HashMap::new(),
            },
            inspector_game_id: None,
            deps_cache: HashMap::new(),
            snaps_cache: HashMap::new(),
            defender_cache: HashMap::new(),
            preflight: None,
            deps_modal_game_id: None,
            recent_popover_open: false,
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
        }
    }

    fn send_cmd(&self, cmd: BackendCommand) {
        let _ = self.backend.cmd_tx.try_send(cmd);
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
                UiEvent::JobsUpdated(jobs) => {
                    self.jobs = jobs;
                }
                UiEvent::GamesUpdated(games) => {
                    self.games = games;
                }
                UiEvent::RunnersUpdated(runners) => {
                    self.runners = runners;
                }
                UiEvent::DependenciesLoaded { game_id, deps } => {
                    self.deps_cache.insert(game_id, deps);
                }
                UiEvent::SnapshotsLoaded { game_id, snaps } => {
                    self.snaps_cache.insert(game_id, snaps);
                }
                UiEvent::DefenderLoaded { game_id, status } => {
                    self.defender_cache.insert(game_id, status);
                }
                UiEvent::PrefixStatsLoaded(stats) => {
                    self.prefix_stats = stats;
                }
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
                UiEvent::Toast(msg) => {
                    self.toast_text = Some(msg);
                }
            }
        }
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

    fn render_top_chrome(&mut self, ctx: &egui::Context, root_ui: &mut Ui) {
        let active_count = active_jobs(&self.jobs).len();

        egui::Panel::top("tk_top_chrome")
            .exact_size(44.0)
            .frame(
                Frame::new()
                    .fill(theme::CHROME_BG)
                    .inner_margin(Margin::symmetric(14, 6))
                    .stroke(Stroke::new(1.0_f32, theme::BORDER)),
            )
            .show_inside(root_ui, |ui| {
                let titlebar_rect = ui.max_rect();
                let drag_resp = ui.interact(
                    titlebar_rect,
                    ui.id().with("tk_titlebar_drag"),
                    Sense::drag(),
                );
                if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }

                ui.horizontal_centered(|ui| {
                    // Back / Forward navigation (matching webp left arrows)
                    if widgets::icon_button(ui, vec2(26.0, 26.0), false, "Back", icons::CARET_LEFT)
                        .clicked()
                        && self.nav.can_back()
                    {
                        self.nav.back();
                    }
                    if widgets::icon_button(
                        ui,
                        vec2(26.0, 26.0),
                        false,
                        "Forward",
                        icons::CARET_RIGHT,
                    )
                    .clicked()
                        && self.nav.can_forward()
                    {
                        self.nav.forward();
                    }

                    ui.add_space(10.0);

                    let dl_label = if active_count > 0 {
                        format!("Downloads ({active_count})")
                    } else {
                        "Downloads".to_string()
                    };
                    for (route, glyph, label) in [
                        (
                            NavRoute::Library,
                            icons::SQUARES_FOUR,
                            "Library".to_string(),
                        ),
                        (NavRoute::Downloads, icons::DOWNLOAD_SIMPLE, dl_label),
                        (
                            NavRoute::RunnersAndPrefixes,
                            icons::CPU,
                            "Runners & Prefixes".to_string(),
                        ),
                        (NavRoute::Settings, icons::GEAR, "Settings".to_string()),
                    ] {
                        let active = self.nav.current() == route;
                        if widgets::top_nav_pill(ui, glyph, &label, active).clicked() {
                            self.nav.push(route);
                            if route == NavRoute::RunnersAndPrefixes {
                                self.send_cmd(BackendCommand::RefreshPrefixStats);
                            }
                        }
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        // Dori-style window caption circles
                        if widgets::caption_circle_button(ui, icons::X, true, "Close").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        if widgets::caption_circle_button(ui, icons::SQUARE, false, "Maximize")
                            .clicked()
                        {
                            let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_max));
                        }
                        if widgets::caption_circle_button(ui, icons::MINUS, false, "Minimize")
                            .clicked()
                        {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }

                        ui.add_space(10.0);
                        let hw_label = if cfg!(target_os = "windows") {
                            "Defender: Active"
                        } else {
                            "RDNA 3 · FSR 4"
                        };
                        widgets::badge_pill(
                            ui,
                            hw_label,
                            theme::CONTROL_BG,
                            theme::ACCENT_TELEMETRY,
                        );
                    });
                });
            });
    }

    fn render_bottom_bar(&mut self, ctx: &egui::Context, root_ui: &mut Ui) {
        let active = active_jobs(&self.jobs);
        let has_active = !active.is_empty();
        let dl_now = self.dl_history.back().copied().unwrap_or(0.0);
        let center_text = if let Some(first) = active.first() {
            format!(
                "Downloads · {:.1} MB/s · {} {:.0}%",
                dl_now,
                first.stage.as_str(),
                first.progress * 100.0
            )
        } else {
            "Downloads".to_string()
        };

        let mut recent_btn_rect = Rect::NOTHING;

        egui::Panel::bottom("tk_bottom_bar")
            .exact_size(34.0)
            .frame(
                Frame::new()
                    .fill(theme::CHROME_BG)
                    .inner_margin(Margin::symmetric(14, 4))
                    .stroke(Stroke::new(1.0_f32, theme::BORDER)),
            )
            .show_inside(root_ui, |ui| {
                ui.horizontal_centered(|ui| {
                    // Left: Recent v
                    let (r, resp) = ui.allocate_exact_size(vec2(92.0, 24.0), Sense::click());
                    recent_btn_rect = r;
                    let p = ui.painter();
                    if resp.hovered() || self.recent_popover_open {
                        p.rect_filled(r, theme::RADIUS_CARD, theme::CONTROL_HOVER);
                    }
                    icons::paint_glyph(
                        p,
                        pos2(r.min.x + 12.0, r.center().y),
                        icons::CLOCK_COUNTER_CLOCKWISE,
                        13.0,
                        theme::TEXT_SECONDARY,
                    );
                    p.text(
                        pos2(r.min.x + 24.0, r.center().y),
                        Align2::LEFT_CENTER,
                        "Recent",
                        FontId::proportional(12.0),
                        theme::TEXT_SECONDARY,
                    );
                    icons::paint_glyph(
                        p,
                        pos2(r.max.x - 10.0, r.center().y),
                        icons::CARET_UP,
                        10.5,
                        theme::TEXT_MUTED,
                    );
                    if resp.clicked() {
                        self.recent_popover_open = !self.recent_popover_open;
                    }

                    // Center: Downloads status
                    let avail = ui.available_width();
                    let center_x_pad = ((avail - 160.0) * 0.5 - 100.0).max(16.0);
                    ui.add_space(center_x_pad);
                    let (dl_r, dl_resp) = ui.allocate_exact_size(vec2(180.0, 24.0), Sense::click());
                    let dl_color = if has_active {
                        theme::ACCENT_TELEMETRY
                    } else {
                        theme::TEXT_SECONDARY
                    };
                    icons::paint_glyph(
                        ui.painter(),
                        pos2(dl_r.center().x - 42.0, dl_r.center().y),
                        icons::DOWNLOAD_SIMPLE,
                        13.0,
                        dl_color,
                    );
                    ui.painter().text(
                        pos2(dl_r.center().x + 8.0, dl_r.center().y),
                        Align2::CENTER_CENTER,
                        center_text,
                        FontId::proportional(12.0),
                        dl_color,
                    );
                    if dl_resp.clicked() {
                        self.nav.push(NavRoute::Downloads);
                    }

                    // Right: version + Add Repack pill (matching webp bottom-right layout)
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::primary_button(ui, "+ Add Repack", 112.0).clicked() {
                            self.open_preflight_with(None);
                        }
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new("Telekinesis 0.1.0")
                                .size(11.5)
                                .color(theme::TEXT_MUTED),
                        );
                        if let Some(toast) = &self.toast_text {
                            ui.add_space(10.0);
                            ui.label(
                                RichText::new(toast)
                                    .size(11.5)
                                    .color(theme::ACCENT_SECONDARY),
                            );
                        }
                    });
                });
            });

        if self.recent_popover_open {
            let anchor = pos2(recent_btn_rect.min.x, recent_btn_rect.min.y - 6.0);
            egui::Area::new(egui::Id::new("recent_games_popover"))
                .order(egui::Order::Foreground)
                .pivot(Align2::LEFT_BOTTOM)
                .fixed_pos(anchor)
                .show(ctx, |ui| {
                    Frame::new()
                        .fill(theme::ELEVATED_BG)
                        .stroke(Stroke::new(1.0_f32, theme::BORDER))
                        .corner_radius(theme::RADIUS_CONTROL)
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_width(250.0);
                            ui.label(
                                RichText::new("Recent Games")
                                    .size(12.5)
                                    .strong()
                                    .color(theme::TEXT_PRIMARY),
                            );
                            ui.add_space(4.0);
                            let recents: Vec<GameEntry> =
                                recent_games(&self.games, 5).into_iter().cloned().collect();
                            if recents.is_empty() {
                                ui.label(
                                    RichText::new("No games launched yet.")
                                        .size(12.0)
                                        .color(theme::TEXT_MUTED),
                                );
                            } else {
                                for g in recents {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(&g.title)
                                                .size(12.0)
                                                .color(theme::TEXT_PRIMARY),
                                        );
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                if ui.small_button("Play").clicked() {
                                                    self.send_cmd(BackendCommand::LaunchGame {
                                                        game_id: g.game_id.clone(),
                                                    });
                                                    self.recent_popover_open = false;
                                                }
                                            },
                                        );
                                    });
                                }
                            }
                        });
                });
        }
    }

    fn render_inspector_drawer(&mut self, ctx: &egui::Context, root_ui: &mut Ui) {
        let Some(selected_id) = self.inspector_game_id.clone() else {
            return;
        };
        let Some(mut game) = self
            .games
            .iter()
            .find(|g| g.game_id == selected_id)
            .cloned()
        else {
            self.inspector_game_id = None;
            return;
        };

        egui::Panel::right("tk_inspector_drawer")
            .exact_size(320.0)
            .frame(
                Frame::new()
                    .fill(theme::ELEVATED_BG)
                    .inner_margin(Margin::same(14))
                    .stroke(Stroke::new(1.0_f32, theme::BORDER)),
            )
            .show_inside(root_ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Game Inspector")
                            .size(13.0)
                            .strong()
                            .color(theme::TEXT_SECONDARY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::icon_button(
                            ui,
                            vec2(24.0, 24.0),
                            false,
                            "Close Inspector",
                            icons::X,
                        )
                        .clicked()
                        {
                            self.inspector_game_id = None;
                        }
                    });
                });
                ui.separator();

                ScrollArea::vertical().show(ui, |ui| {
                    if let Some(hero) = self.load_hero_texture(ctx, &game) {
                        let (rect, _) = ui
                            .allocate_exact_size(vec2(ui.available_width(), 96.0), Sense::hover());
                        ui.painter().image(
                            hero.id(),
                            rect,
                            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                        ui.painter().rect_stroke(
                            rect,
                            theme::RADIUS_CARD,
                            Stroke::new(1.0_f32, theme::BORDER),
                            StrokeKind::Inside,
                        );
                        ui.add_space(8.0);
                    }

                    ui.label(
                        RichText::new(&game.title)
                            .size(16.0)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new(format!(
                            "v{} · AppID {}",
                            game.file_version.as_deref().unwrap_or("1.0"),
                            game.steam_app_id
                                .map(|id| id.to_string())
                                .unwrap_or_else(|| "Local".to_string())
                        ))
                        .size(11.5)
                        .color(theme::TEXT_MUTED),
                    );
                    ui.add_space(10.0);

                    let is_running = self.running_ids.contains(&game.game_id);
                    ui.horizontal(|ui| {
                        let play_w = (ui.available_width() - 38.0).max(120.0);
                        if widgets::dori_white_button(
                            ui,
                            Some(icons::PLAY),
                            if is_running { "Running" } else { "Play" },
                            play_w,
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
                            vec2(32.0, 34.0),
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

                    ui.add_space(10.0);
                    ui.label(
                        RichText::new("Runner & Upscaling")
                            .size(12.0)
                            .strong()
                            .color(theme::TEXT_SECONDARY),
                    );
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
                        if widgets::toggle_switch(ui, &mut game.fsr4_indicator, "FSR 4 Indicator")
                            .clicked()
                        {
                            changed = true;
                        }
                    }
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
                    if changed {
                        self.send_cmd(BackendCommand::UpdateGameConfig(game.clone()));
                    }

                    #[cfg(target_os = "windows")]
                    {
                        ui.add_space(10.0);
                        let def = self.defender_cache.get(&game.game_id);
                        let excluded = def.is_some_and(|d| d.path_excluded);
                        Frame::new()
                            .fill(theme::SURFACE_BG)
                            .stroke(Stroke::new(1.0_f32, theme::BORDER))
                            .corner_radius(theme::RADIUS_CONTROL)
                            .inner_margin(Margin::same(8))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Windows Defender").strong().size(12.0));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui
                                            .small_button(if excluded {
                                                "Remove Exclusion"
                                            } else {
                                                "Add Exclusion"
                                            })
                                            .clicked()
                                        {
                                            self.send_cmd(BackendCommand::SetDefenderExclusion {
                                                game_id: game.game_id.clone(),
                                                path: game.install_dir.clone(),
                                                exclude: !excluded,
                                            });
                                        }
                                    });
                                });
                            });
                    }

                    ui.add_space(10.0);
                    let deps = self
                        .deps_cache
                        .get(&game.game_id)
                        .cloned()
                        .unwrap_or_default();
                    Frame::new()
                        .fill(theme::SURFACE_BG)
                        .stroke(Stroke::new(1.0_f32, theme::BORDER))
                        .corner_radius(theme::RADIUS_CONTROL)
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new("Wine Dependencies").strong().size(12.0),
                                    );
                                    ui.label(
                                        RichText::new(format!("{} installed", deps.len()))
                                            .size(11.0)
                                            .color(theme::TEXT_MUTED),
                                    );
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.button("+ Manage").clicked() {
                                        self.deps_modal_game_id = Some(game.game_id.clone());
                                    }
                                });
                            });
                        });

                    ui.add_space(8.0);
                    let snaps = self
                        .snaps_cache
                        .get(&game.game_id)
                        .cloned()
                        .unwrap_or_default();
                    Frame::new()
                        .fill(theme::SURFACE_BG)
                        .stroke(Stroke::new(1.0_f32, theme::BORDER))
                        .corner_radius(theme::RADIUS_CONTROL)
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(RichText::new("Build Snapshots").strong().size(12.0));
                                    ui.label(
                                        RichText::new(format!("{} CoW snapshots", snaps.len()))
                                            .size(11.0)
                                            .color(theme::TEXT_MUTED),
                                    );
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.button("Snapshot").clicked() {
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
                                            .size(11.5)
                                            .color(theme::TEXT_SECONDARY),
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
            });
    }

    fn render_library_view(&mut self, ctx: &egui::Context, root_ui: &mut Ui) {
        let mut filter_btn_rect = Rect::NOTHING;

        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(theme::CANVAS_BG)
                    .inner_margin(Margin::ZERO),
            )
            .show_inside(root_ui, |ui| {
                // Sub-Header Toolbar (48px, matching webp strictly)
                Frame::new()
                    .fill(theme::CANVAS_BG)
                    .inner_margin(Margin::symmetric(18, 8))
                    .show(ui, |ui| {
                        ui.set_height(32.0);
                        ui.horizontal_centered(|ui| {
                            for (cat, label) in [
                                (LibraryCategory::AllGames, "All Games"),
                                (LibraryCategory::Installed, "Installed"),
                                (LibraryCategory::Installing, "Installing"),
                                (LibraryCategory::Favorites, "Favorites"),
                                (LibraryCategory::Collections, "Collections"),
                            ] {
                                if widgets::sub_tab(ui, label, self.category == cat).clicked() {
                                    self.category = cat;
                                }
                            }

                            ui.add_space(24.0);
                            let search_w = (ui.available_width() - 320.0).clamp(220.0, 320.0);
                            widgets::pill_search_bar(
                                ui,
                                &mut self.search_query,
                                search_w,
                                "Search library",
                            );

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let active_filters = usize::from(self.filter.fsr4_only)
                                    + usize::from(self.filter.has_prefix_overrides)
                                    + usize::from(self.filter.installing_only);
                                let (r, resp) =
                                    ui.allocate_exact_size(vec2(130.0, 30.0), Sense::click());
                                filter_btn_rect = r;
                                let p = ui.painter();
                                p.rect_filled(r, theme::RADIUS_PILL, theme::CONTROL_BG);
                                p.rect_stroke(
                                    r,
                                    theme::RADIUS_PILL,
                                    Stroke::new(
                                        1.0_f32,
                                        if resp.hovered() {
                                            theme::ACCENT_TELEMETRY
                                        } else {
                                            theme::BORDER
                                        },
                                    ),
                                    StrokeKind::Inside,
                                );
                                icons::paint_glyph(
                                    p,
                                    pos2(r.min.x + 16.0, r.center().y),
                                    icons::SLIDERS_HORIZONTAL,
                                    13.5,
                                    theme::TEXT_SECONDARY,
                                );
                                p.text(
                                    pos2(r.center().x + 6.0, r.center().y),
                                    Align2::CENTER_CENTER,
                                    "Filter and sort",
                                    FontId::proportional(12.0),
                                    theme::TEXT_PRIMARY,
                                );
                                if active_filters > 0 {
                                    let badge_c = pos2(r.max.x - 4.0, r.min.y + 4.0);
                                    p.circle_filled(badge_c, 7.5, theme::ACCENT_PRIMARY);
                                    p.text(
                                        badge_c,
                                        Align2::CENTER_CENTER,
                                        active_filters.to_string(),
                                        FontId::proportional(9.5),
                                        theme::TEXT_PRIMARY,
                                    );
                                }
                                if resp.clicked() {
                                    self.filter_popover_open = !self.filter_popover_open;
                                }

                                ui.add_space(6.0);
                                if widgets::icon_button(
                                    ui,
                                    vec2(30.0, 30.0),
                                    self.view_mode == ViewMode::List,
                                    "List View",
                                    icons::LIST_BULLETS,
                                )
                                .clicked()
                                {
                                    self.view_mode = ViewMode::List;
                                }
                                if widgets::icon_button(
                                    ui,
                                    vec2(30.0, 30.0),
                                    self.view_mode == ViewMode::Grid,
                                    "Grid View",
                                    icons::SQUARES_FOUR,
                                )
                                .clicked()
                                {
                                    self.view_mode = ViewMode::Grid;
                                }
                                if widgets::icon_button(
                                    ui,
                                    vec2(30.0, 30.0),
                                    false,
                                    "Scan Existing Game Folder",
                                    icons::FOLDER_OPEN,
                                )
                                .clicked()
                                    && let Some(folder) = rfd::FileDialog::new().pick_folder()
                                {
                                    self.send_cmd(BackendCommand::ScanExistingGameFolder {
                                        folder,
                                    });
                                }
                            });
                        });
                    });

                // Main 7-Column Grid / List Area
                Frame::new()
                    .fill(theme::CANVAS_BG)
                    .inner_margin(Margin::symmetric(18, 8))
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
                            self.render_dori_onboarding(ctx, ui);
                            return;
                        }

                        ScrollArea::vertical().show(ui, |ui| match self.view_mode {
                            ViewMode::Grid => {
                                let cols = 7usize;
                                let gutter = 12.0;
                                let avail = ui.available_width();
                                let card_w = ((avail - gutter * (cols as f32 - 1.0)) / cols as f32)
                                    .max(100.0);
                                let cover_h = card_w * 1.38;

                                let mut items: Vec<(Option<GameEntry>, Option<InstallJob>)> =
                                    installing.into_iter().map(|j| (None, Some(j))).collect();
                                items.extend(filtered_games.into_iter().map(|g| (Some(g), None)));

                                for row in items.chunks(cols) {
                                    ui.horizontal_top(|ui| {
                                        ui.spacing_mut().item_spacing.x = gutter;
                                        for (g_opt, j_opt) in row {
                                            if let Some(g) = g_opt {
                                                self.render_cover_card(ctx, ui, g, card_w, cover_h);
                                            } else if let Some(j) = j_opt {
                                                render_installing_card(ui, j, card_w, cover_h);
                                            }
                                        }
                                    });
                                    ui.add_space(gutter);
                                }
                            }
                            ViewMode::List => {
                                for g in &filtered_games {
                                    self.render_list_row(ctx, ui, g);
                                    ui.add_space(4.0);
                                }
                            }
                        });
                    });
            });

        if self.filter_popover_open {
            egui::Area::new(egui::Id::new("library_filter_popover"))
                .order(egui::Order::Foreground)
                .pivot(Align2::RIGHT_TOP)
                .fixed_pos(pos2(filter_btn_rect.max.x, filter_btn_rect.max.y + 4.0))
                .show(ctx, |ui| {
                    Frame::new()
                        .fill(theme::ELEVATED_BG)
                        .stroke(Stroke::new(1.0_f32, theme::BORDER))
                        .corner_radius(theme::RADIUS_CONTROL)
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_width(220.0);
                            ui.label(RichText::new("Sort By").strong().size(12.0));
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
                            ui.label(RichText::new("Filters").strong().size(12.0));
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
                        });
                });
        }
    }

    fn render_dori_onboarding(&mut self, ctx: &egui::Context, ui: &mut Ui) {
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

        ui.vertical_centered(|ui| {
            ui.add_space(80.0);
            ui.label(
                RichText::new("Install a FitGirl Repack")
                    .size(21.0)
                    .strong()
                    .color(theme::TEXT_PRIMARY),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new(
                    "Drop a .torrent file anywhere here, paste a magnet URI, or scan an existing Windows game folder.",
                )
                .size(13.0)
                .color(theme::TEXT_MUTED),
            );
            ui.add_space(20.0);

            if widgets::dori_white_button(
                ui,
                Some(icons::DOWNLOAD_SIMPLE),
                "Add Repack",
                164.0,
            )
            .clicked()
            {
                self.open_preflight_with(None);
            }

            ui.add_space(18.0);
            ui.allocate_ui_with_layout(
                vec2(520.0, 34.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.quick_magnet_input)
                            .hint_text("magnet:?xt=urn:btih:... or /path/to/repack.torrent")
                            .desired_width(420.0),
                    );
                    if widgets::secondary_button(ui, "Resolve", 88.0).clicked()
                        && !self.quick_magnet_input.trim().is_empty()
                    {
                        let uri = self.quick_magnet_input.trim().to_string();
                        self.quick_magnet_input.clear();
                        self.open_preflight_with(Some(uri));
                    }
                },
            );

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - 340.0).max(0.0) * 0.5);
                if widgets::secondary_button(ui, "Browse .torrent", 150.0).clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter("Torrent", &["torrent"])
                        .pick_file()
                {
                    self.open_preflight_with(Some(path.to_string_lossy().to_string()));
                }
                if widgets::secondary_button(ui, "Scan Game Folder", 170.0).clicked()
                    && let Some(folder) = rfd::FileDialog::new().pick_folder()
                {
                    self.send_cmd(BackendCommand::ScanExistingGameFolder { folder });
                }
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

        let (rect, resp) = ui.allocate_exact_size(vec2(width, cover_h), Sense::click());
        let p = ui.painter();
        p.rect_filled(rect, theme::RADIUS_CARD, theme::SURFACE_BG);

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
                FontId::proportional(13.0),
                theme::TEXT_SECONDARY,
            );
        }

        let border = if resp.hovered() || is_selected {
            theme::ACCENT_TELEMETRY
        } else {
            theme::BORDER
        };
        p.rect_stroke(
            rect,
            theme::RADIUS_CARD,
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );

        if resp.hovered() || is_running {
            let bar = Rect::from_min_max(
                pos2(rect.min.x + 1.0, rect.max.y - 40.0),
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
                theme::RADIUS_CARD,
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
                FontId::proportional(11.0),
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
            self.send_cmd(BackendCommand::LoadGameDetails {
                game_id: game.game_id.clone(),
            });
        }
    }

    fn render_list_row(&mut self, ctx: &egui::Context, ui: &mut Ui, game: &GameEntry) {
        let tex = self.load_cover_texture(ctx, game);
        let is_selected = self.inspector_game_id.as_deref() == Some(&game.game_id);
        let is_running = self.running_ids.contains(&game.game_id);

        Frame::new()
            .fill(if is_selected {
                theme::ELEVATED_BG
            } else {
                theme::SURFACE_BG
            })
            .stroke(Stroke::new(
                1.0_f32,
                if is_selected {
                    theme::ACCENT_TELEMETRY
                } else {
                    theme::BORDER
                },
            ))
            .corner_radius(theme::RADIUS_CARD)
            .inner_margin(Margin::symmetric(10, 6))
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
                            .size(11.5)
                            .color(theme::TEXT_MUTED),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::primary_button(
                            ui,
                            if is_running { "Running" } else { "Play" },
                            74.0,
                        )
                        .clicked()
                            && !is_running
                        {
                            self.send_cmd(BackendCommand::LaunchGame {
                                game_id: game.game_id.clone(),
                            });
                        }
                        if ui.button("Inspect").clicked() {
                            self.inspector_game_id = Some(game.game_id.clone());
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
            .frame(Frame::new().fill(theme::CANVAS_BG).inner_margin(Margin::same(18)))
            .show_inside(root_ui, |ui| {
                let total_w = ui.available_width();
                let left_w = (total_w * 0.65 - 8.0).max(360.0);
                let right_w = (total_w - left_w - 14.0).max(280.0);

                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        vec2(left_w, ui.available_height()),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ScrollArea::vertical().id_salt("dl_left_col").show(ui, |ui| {
                                ui.label(
                                    RichText::new("Active Pipeline Queue")
                                        .size(15.0)
                                        .strong()
                                        .color(theme::TEXT_PRIMARY),
                                );
                                ui.add_space(6.0);
                                if self.jobs.is_empty() {
                                    Frame::new()
                                        .fill(theme::SURFACE_BG)
                                        .stroke(Stroke::new(1.0_f32, theme::BORDER))
                                        .corner_radius(theme::RADIUS_CONTROL)
                                        .inner_margin(Margin::same(14))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new("No active or recent repack jobs.")
                                                    .color(theme::TEXT_MUTED),
                                            );
                                        });
                                } else {
                                    for job in self.jobs.clone() {
                                        self.render_job_card(ui, &job, left_w - 6.0);
                                        ui.add_space(8.0);
                                    }
                                }

                                ui.add_space(12.0);
                                ui.label(
                                    RichText::new("Dual-Proton Runner Manager")
                                        .size(15.0)
                                        .strong()
                                        .color(theme::TEXT_PRIMARY),
                                );
                                ui.add_space(6.0);
                                self.render_runner_cards(ui);

                                ui.add_space(10.0);
                                Frame::new()
                                    .fill(theme::SURFACE_BG)
                                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                                    .corner_radius(theme::RADIUS_CONTROL)
                                    .inner_margin(Margin::same(12))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new("Prefix Storage Deduplication")
                                                .strong()
                                                .color(theme::TEXT_PRIMARY),
                                        );
                                        let delta_sum: u64 =
                                            self.prefix_stats.per_game_bytes.values().sum();
                                        ui.label(
                                            RichText::new(format!(
                                                "_base_template: {} · {} active prefixes ({} total)",
                                                format_bytes(self.prefix_stats.base_template_bytes),
                                                self.prefix_stats.per_game_bytes.len(),
                                                format_bytes(delta_sum)
                                            ))
                                            .size(12.0)
                                            .color(theme::TEXT_SECONDARY),
                                        );
                                    });
                            });
                        },
                    );

                    ui.add_space(12.0);

                    Frame::new()
                        .fill(theme::ELEVATED_BG)
                        .stroke(Stroke::new(1.0_f32, theme::BORDER))
                        .corner_radius(theme::RADIUS_CONTROL)
                        .inner_margin(Margin::same(14))
                        .show(ui, |ui| {
                            ui.set_width(right_w);
                            ScrollArea::vertical().id_salt("dl_right_col").show(ui, |ui| {
                                ui.label(
                                    RichText::new("Download speed")
                                        .size(14.0)
                                        .strong()
                                        .color(theme::TEXT_PRIMARY),
                                );
                                ui.add_space(6.0);

                                let dl_vec: Vec<f32> = self.dl_history.iter().copied().collect();
                                let wr_vec: Vec<f32> = self.write_history.iter().copied().collect();
                                let ul_vec: Vec<f32> = self.ul_history.iter().copied().collect();
                                let spark_w = (right_w - 28.0).max(200.0);

                                widgets::dual_area_sparkline(
                                    ui,
                                    &dl_vec,
                                    &wr_vec,
                                    vec2(spark_w, 84.0),
                                    theme::ACCENT_SECONDARY,
                                    theme::ACCENT_TELEMETRY,
                                    "Download / Write & Unpack",
                                    &format!(
                                        "{:.1} / {:.1} MB/s",
                                        dl_vec.last().copied().unwrap_or(0.0),
                                        wr_vec.last().copied().unwrap_or(0.0)
                                    ),
                                );
                                ui.add_space(6.0);
                                widgets::dual_area_sparkline(
                                    ui,
                                    &ul_vec,
                                    &[],
                                    vec2(spark_w, 56.0),
                                    theme::STATUS_OK,
                                    theme::STATUS_OK,
                                    "Upload (Opt-In Seeding)",
                                    &format!("{:.1} MB/s", ul_vec.last().copied().unwrap_or(0.0)),
                                );

                                ui.add_space(8.0);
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
                                        .size(11.5)
                                        .color(theme::TEXT_SECONDARY),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "unarc.dll Cap: {}",
                                            ram_dec
                                                .effective_mb
                                                .map(|m| format!("{m} MB"))
                                                .unwrap_or_else(|| "Uncapped".to_string())
                                        ))
                                        .size(11.5)
                                        .color(theme::TEXT_MUTED),
                                    );
                                }

                                ui.add_space(8.0);
                                let mut changed = false;
                                ui.horizontal(|ui| {
                                    ui.label("Max Download (MB/s):");
                                    if ui
                                        .add(
                                            egui::DragValue::new(&mut self.max_dl_mbps_buf)
                                                .speed(0.5)
                                                .range(0.0..=1000.0),
                                        )
                                        .changed()
                                    {
                                        self.settings.max_download_kbps =
                                            (self.max_dl_mbps_buf * 1024.0) as u64;
                                        changed = true;
                                    }
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Max Upload (MB/s):");
                                    if ui
                                        .add(
                                            egui::DragValue::new(&mut self.max_ul_mbps_buf)
                                                .speed(0.5)
                                                .range(0.0..=1000.0),
                                        )
                                        .changed()
                                    {
                                        self.settings.max_upload_kbps =
                                            (self.max_ul_mbps_buf * 1024.0) as u64;
                                        changed = true;
                                    }
                                });
                                if widgets::toggle_switch(
                                    ui,
                                    &mut self.settings.opt_in_seeding,
                                    "Opt-In Seeding (default OFF)",
                                )
                                .clicked()
                                {
                                    changed = true;
                                }
                                ui.horizontal(|ui| {
                                    ui.label("Stop-at-Ratio Cap:");
                                    changed |= ui
                                        .add(
                                            egui::DragValue::new(
                                                &mut self.settings.seed_ratio_cap,
                                            )
                                            .speed(0.1)
                                            .range(0.0..=10.0),
                                        )
                                        .changed();
                                });
                                if changed {
                                    self.send_cmd(BackendCommand::SaveSettings(
                                        self.settings.clone(),
                                    ));
                                }

                                ui.add_space(10.0);
                                ui.label(
                                    RichText::new("Storage")
                                        .size(14.0)
                                        .strong()
                                        .color(theme::TEXT_PRIMARY),
                                );
                                ui.add_space(4.0);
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
                                        .size(11.5)
                                        .color(theme::TEXT_SECONDARY),
                                    );
                                    widgets::progress_bar(
                                        ui,
                                        frac,
                                        spark_w,
                                        6.0,
                                        theme::ACCENT_TELEMETRY,
                                    );
                                    ui.add_space(6.0);
                                }

                                ui.label(
                                    RichText::new("Default install location")
                                        .size(11.5)
                                        .color(theme::TEXT_MUTED),
                                );
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.default_install_buf)
                                            .desired_width((spark_w - 78.0).max(110.0)),
                                    );
                                    if ui.button("Change").clicked()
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
    }

    fn render_job_card(&self, ui: &mut Ui, job: &InstallJob, width: f32) {
        Frame::new()
            .fill(theme::SURFACE_BG)
            .stroke(Stroke::new(1.0_f32, theme::BORDER))
            .corner_radius(theme::RADIUS_CONTROL)
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.set_width(width);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(&job.title)
                            .size(13.5)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(job.stage.as_str())
                                .size(11.5)
                                .color(theme::ACCENT_TELEMETRY),
                        );
                    });
                });
                ui.add_space(4.0);
                widgets::progress_bar(
                    ui,
                    job.progress,
                    (width - 24.0).max(120.0),
                    6.0,
                    theme::ACCENT_PRIMARY,
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(&job.status_text)
                            .size(11.5)
                            .color(theme::TEXT_MUTED),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if !job.stage.is_terminal() {
                            if ui.button("Cancel").clicked() {
                                self.send_cmd(BackendCommand::CancelJob {
                                    job_id: job.job_id.clone(),
                                });
                            }
                            if job.stage == InstallStage::Paused {
                                if ui.button("Resume").clicked() {
                                    self.send_cmd(BackendCommand::ResumeJob {
                                        job_id: job.job_id.clone(),
                                    });
                                }
                            } else if ui.button("Pause").clicked() {
                                self.send_cmd(BackendCommand::PauseJob {
                                    job_id: job.job_id.clone(),
                                });
                            }
                        }
                        let mut seed = job.seed_override.unwrap_or(self.settings.opt_in_seeding);
                        if widgets::checkbox(ui, &mut seed, "Seed").clicked() {
                            self.send_cmd(BackendCommand::ToggleJobSeed {
                                job_id: job.job_id.clone(),
                                seed,
                            });
                        }
                    });
                });
            });
    }

    fn render_runner_cards(&self, ui: &mut Ui) {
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
                .fill(theme::SURFACE_BG)
                .stroke(Stroke::new(1.0_f32, theme::BORDER))
                .corner_radius(theme::RADIUS_CONTROL)
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(desc).strong().color(theme::TEXT_PRIMARY));
                            ui.label(
                                RichText::new(
                                    active
                                        .map(|r| format!("Installed: {}", r.version))
                                        .unwrap_or_else(|| "Not installed".to_string()),
                                )
                                .size(11.5)
                                .color(theme::TEXT_MUTED),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("Check Updates").clicked() {
                                self.send_cmd(BackendCommand::UpdateRunner { kind });
                            }
                            if has_prev && ui.button("Rollback").clicked() {
                                self.send_cmd(BackendCommand::RollbackRunner { kind });
                            }
                        });
                    });
                });
            ui.add_space(6.0);
        }
    }

    fn render_runners_and_prefixes_view(&mut self, root_ui: &mut Ui) {
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(theme::CANVAS_BG)
                    .inner_margin(Margin::same(18)),
            )
            .show_inside(root_ui, |ui| {
                ScrollArea::vertical().show(ui, |ui| {
                    ui.label(
                        RichText::new("Runners & Prefixes")
                            .size(18.0)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.add_space(10.0);
                    self.render_runner_cards(ui);

                    ui.add_space(12.0);
                    Frame::new()
                        .fill(theme::SURFACE_BG)
                        .stroke(Stroke::new(1.0_f32, theme::BORDER))
                        .corner_radius(theme::RADIUS_CONTROL)
                        .inner_margin(Margin::same(12))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "Golden _base_template Prefix: {}",
                                    format_bytes(self.prefix_stats.base_template_bytes)
                                ))
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                            );
                            ui.add_space(6.0);
                            if self.games.is_empty() {
                                ui.label(
                                    RichText::new("No per-game prefixes created yet.")
                                        .color(theme::TEXT_MUTED),
                                );
                            } else {
                                for g in self.games.clone() {
                                    let sz = self
                                        .prefix_stats
                                        .per_game_bytes
                                        .get(&g.game_id)
                                        .copied()
                                        .unwrap_or(0);
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(&g.title)
                                                .strong()
                                                .color(theme::TEXT_PRIMARY),
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "{} · {}",
                                                format_bytes(sz),
                                                g.prefix_path.display()
                                            ))
                                            .size(11.5)
                                            .color(theme::TEXT_MUTED),
                                        );
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                if ui.button("Manage Dependencies").clicked() {
                                                    self.deps_modal_game_id =
                                                        Some(g.game_id.clone());
                                                    self.send_cmd(
                                                        BackendCommand::LoadGameDetails {
                                                            game_id: g.game_id.clone(),
                                                        },
                                                    );
                                                }
                                            },
                                        );
                                    });
                                    ui.add_space(4.0);
                                }
                            }
                        });
                });
            });
    }

    fn render_settings_view(&mut self, root_ui: &mut Ui) {
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(theme::CANVAS_BG)
                    .inner_margin(Margin::same(18)),
            )
            .show_inside(root_ui, |ui| {
                Frame::new()
                    .fill(theme::ELEVATED_BG)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                    .corner_radius(theme::RADIUS_CONTROL)
                    .inner_margin(Margin::same(18))
                    .show(ui, |ui| {
                        ui.set_max_width(640.0);
                        ui.label(
                            RichText::new("Telekinesis Settings")
                                .size(18.0)
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        );
                        ui.add_space(12.0);

                        ui.label("Preferred FitGirl Languages (comma-separated)");
                        ui.text_edit_singleline(&mut self.preferred_lang_buf);
                        ui.add_space(8.0);

                        ui.label("Default Unpack RAM Limit");
                        egui::ComboBox::from_id_salt("settings_ram_cap")
                            .selected_text(self.settings.ram_cap_mode.label())
                            .show_ui(ui, |ui| {
                                for m in [
                                    RamCapMode::Auto,
                                    RamCapMode::Limit2Gb,
                                    RamCapMode::Limit4Gb,
                                    RamCapMode::Uncapped,
                                ] {
                                    ui.selectable_value(
                                        &mut self.settings.ram_cap_mode,
                                        m,
                                        m.label(),
                                    );
                                }
                            });

                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.label(format!(
                                "Default Install Dir: {}",
                                self.settings.default_install_dir.display()
                            ));
                            if ui.button("Change").clicked()
                                && let Some(dir) = rfd::FileDialog::new().pick_folder()
                            {
                                self.settings.default_install_dir = dir;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label(format!(
                                "Default Staging Dir: {}",
                                self.settings.default_staging_dir.display()
                            ));
                            if ui.button("Change").clicked()
                                && let Some(dir) = rfd::FileDialog::new().pick_folder()
                            {
                                self.settings.default_staging_dir = dir;
                            }
                        });

                        ui.add_space(8.0);
                        widgets::toggle_switch(
                            ui,
                            &mut self.settings.opt_in_seeding,
                            "Enable Opt-In Seeding by Default (OFF recommended)",
                        );

                        ui.add_space(14.0);
                        if widgets::dori_white_button(ui, Some(icons::CHECK), "Save", 130.0)
                            .clicked()
                        {
                            self.settings.preferred_languages = self
                                .preferred_lang_buf
                                .split(',')
                                .map(|s| s.trim().to_ascii_lowercase())
                                .filter(|s| !s.is_empty())
                                .collect();
                            self.send_cmd(BackendCommand::SaveSettings(self.settings.clone()));
                        }
                    });
            });
    }

    fn render_preflight_modal(&mut self, ctx: &egui::Context) {
        let Some(mut modal) = self.preflight.take() else {
            return;
        };
        let mut keep_open = true;
        let mut trigger_resolve: Option<String> = None;
        let mut trigger_install = false;

        egui::Window::new("Add FitGirl Repack")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .fixed_size(vec2(580.0, 500.0))
            .frame(
                Frame::new()
                    .fill(theme::ELEVATED_BG)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                    .corner_radius(theme::RADIUS_MODAL)
                    .inner_margin(Margin::same(18)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Install FitGirl Repack")
                            .size(17.0)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::caption_circle_button(ui, icons::X, true, "Close").clicked() {
                            keep_open = false;
                        }
                    });
                });
                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut modal.source_input)
                            .hint_text("magnet:?xt=urn:btih:... or path to .torrent")
                            .desired_width(355.0),
                    );
                    if ui.button("Browse").clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .add_filter("Torrent", &["torrent"])
                            .pick_file()
                    {
                        modal.source_input = path.to_string_lossy().to_string();
                    }
                    if widgets::primary_button(ui, "Resolve", 84.0).clicked()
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
                            .size(14.5)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new(format!(
                            "Selected download: {} · Target drive free: {}",
                            format_bytes(total_selected),
                            free_space
                        ))
                        .size(12.0)
                        .color(theme::TEXT_SECONDARY),
                    );
                    ui.add_space(8.0);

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
                        if ui.button("Change").clicked()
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
                        if ui.button("Change").clicked()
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

                    ui.add_space(6.0);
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
                            .size(11.5)
                            .color(theme::TEXT_MUTED),
                    );

                    widgets::disclosure_row(ui, &mut modal.filter_files_open, "Filter files");
                    if modal.filter_files_open {
                        ScrollArea::vertical().max_height(145.0).show(ui, |ui| {
                            ui.label(RichText::new("Languages").strong().size(12.0));
                            for f in &mut modal.files {
                                if let FitGirlFileCategory::Language { label, .. } = &f.category {
                                    widgets::checkbox(
                                        ui,
                                        &mut f.selected,
                                        &format!("{label} ({})", format_bytes(f.size_bytes)),
                                    );
                                }
                            }
                            ui.add_space(4.0);
                            ui.label(RichText::new("Optional Content").strong().size(12.0));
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

                    ui.add_space(10.0);
                    ui.with_layout(Layout::right_to_left(Align::Max), |ui| {
                        if widgets::dori_white_button(
                            ui,
                            Some(icons::DOWNLOAD_SIMPLE),
                            "Install",
                            132.0,
                        )
                        .clicked()
                        {
                            trigger_install = true;
                        }
                        if widgets::secondary_button(ui, "Cancel", 84.0).clicked() {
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
            }
            keep_open = false;
            self.nav.push(NavRoute::Downloads);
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
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .fixed_size(vec2(480.0, 380.0))
            .frame(
                Frame::new()
                    .fill(theme::ELEVATED_BG)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                    .corner_radius(theme::RADIUS_MODAL)
                    .inner_margin(Margin::same(16)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Wine Prefix Dependencies")
                            .size(15.0)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::caption_circle_button(ui, icons::X, true, "Close").clicked() {
                            keep_open = false;
                        }
                    });
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    for rt in curated_runtimes() {
                        if ui.button(format!("+ {}", rt.id)).clicked() {
                            self.send_cmd(BackendCommand::AddCuratedDependency {
                                game_id: game_id.clone(),
                                runtime_id: rt.id.to_string(),
                            });
                        }
                    }
                });
                if ui.button("+ Add Custom .exe / .msi / .dll").clicked()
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
                                .color(theme::TEXT_MUTED),
                        );
                    } else {
                        for dep in deps {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&dep.name).strong());
                                ui.label(
                                    RichText::new(dep.kind.as_str())
                                        .size(11.0)
                                        .color(theme::TEXT_MUTED),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.button("Remove").clicked() {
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
}

impl eframe::App for TelekinesisApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.drain_events();

        // Outer Dori-style rounded frame for frameless window
        let win_rect = ui.max_rect();
        ui.painter()
            .rect_filled(win_rect, CornerRadius::same(10), theme::CANVAS_BG);
        ui.painter().rect_stroke(
            win_rect,
            CornerRadius::same(10),
            Stroke::new(1.0_f32, theme::BORDER),
            StrokeKind::Inside,
        );

        self.render_top_chrome(&ctx, ui);
        self.render_bottom_bar(&ctx, ui);
        self.render_inspector_drawer(&ctx, ui);

        match self.nav.current() {
            NavRoute::Library => self.render_library_view(&ctx, ui),
            NavRoute::Downloads => self.render_downloads_view(ui),
            NavRoute::RunnersAndPrefixes => self.render_runners_and_prefixes_view(ui),
            NavRoute::Settings => self.render_settings_view(ui),
        }

        self.render_preflight_modal(&ctx);
        self.render_deps_modal(&ctx);
    }
}

fn render_installing_card(ui: &mut Ui, job: &InstallJob, width: f32, cover_h: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, cover_h), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, theme::RADIUS_CARD, theme::SURFACE_BG);
    p.rect_stroke(
        rect,
        theme::RADIUS_CARD,
        Stroke::new(1.0_f32, theme::BORDER),
        StrokeKind::Inside,
    );
    p.text(
        pos2(rect.center().x, rect.center().y - 8.0),
        Align2::CENTER_CENTER,
        &job.title,
        FontId::proportional(13.0),
        theme::TEXT_PRIMARY,
    );
    p.text(
        pos2(rect.center().x, rect.center().y + 10.0),
        Align2::CENTER_CENTER,
        job.stage.as_str(),
        FontId::proportional(11.0),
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
