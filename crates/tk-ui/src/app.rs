use crate::backend::{BackendCommand, BackendHandle, UiEvent, spawn_backend};
use crate::theme;
use crate::widgets;
use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Pos2, Rect, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use tk_core::classifier::{
    ClassifiedTorrentFile, FitGirlFileCategory, evaluate_system_ram_cap, format_bytes,
};
use tk_core::{
    AppPaths, DriveSpaceInfo, Fsr4Mode, GameEntry, GameSnapshot, InstallJob, InstallStage,
    PrefixDependency, RamCapMode, RunnerEntry, RunnerKind, Settings,
};
use tk_platform::deps::curated_runtimes;
use tk_torrent::ResolvedTorrent;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavTab {
    Library,
    Downloads,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DrawerTab {
    Overview,
    Dependencies,
    Snapshots,
}

struct PreFlightModal {
    source_input: String,
    resolving: bool,
    error: Option<String>,
    resolved: Option<ResolvedTorrent>,
    files: Vec<ClassifiedTorrentFile>,
    use_temp_staging: bool,
    staging_dir: PathBuf,
    install_dir: PathBuf,
    ram_cap_mode: RamCapMode,
    filter_files_open: bool,
}

impl PreFlightModal {
    fn new(settings: &Settings) -> Self {
        let decision = evaluate_system_ram_cap(settings.ram_cap_mode);
        Self {
            source_input: String::new(),
            resolving: false,
            error: None,
            resolved: None,
            files: Vec::new(),
            use_temp_staging: true,
            staging_dir: settings.default_staging_dir.clone(),
            install_dir: settings.default_install_dir.clone(),
            ram_cap_mode: decision.mode,
            filter_files_open: false,
        }
    }
}

pub struct TelekinesisApp {
    backend: BackendHandle,
    active_tab: NavTab,
    search_query: String,
    settings: Settings,
    games: Vec<GameEntry>,
    jobs: Vec<InstallJob>,
    runners: Vec<RunnerEntry>,
    drives: Vec<DriveSpaceInfo>,
    running_ids: HashSet<String>,

    selected_game_id: Option<String>,
    drawer_tab: DrawerTab,
    deps_cache: HashMap<String, Vec<PrefixDependency>>,
    snaps_cache: HashMap<String, Vec<GameSnapshot>>,

    preflight: Option<PreFlightModal>,

    dl_history: VecDeque<f32>,
    write_history: VecDeque<f32>,
    ul_history: VecDeque<f32>,
    perf_details_open: bool,

    cover_textures: HashMap<String, egui::TextureHandle>,
    toast_text: Option<String>,
    preferred_lang_buf: String,
}

impl TelekinesisApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        egui_extras::install_image_loaders(&cc.egui_ctx);

        let paths = AppPaths::discover();
        let default_settings =
            Settings::with_defaults(paths.default_games_dir.clone(), paths.staging_dir.clone());
        let preferred_lang_buf = default_settings.preferred_languages.join(", ");
        let backend = spawn_backend(cc.egui_ctx.clone());

        Self {
            backend,
            active_tab: NavTab::Library,
            search_query: String::new(),
            settings: default_settings,
            games: Vec::new(),
            jobs: Vec::new(),
            runners: Vec::new(),
            drives: Vec::new(),
            running_ids: HashSet::new(),
            selected_game_id: None,
            drawer_tab: DrawerTab::Overview,
            deps_cache: HashMap::new(),
            snaps_cache: HashMap::new(),
            preflight: None,
            dl_history: VecDeque::from(vec![0.0; 48]),
            write_history: VecDeque::from(vec![0.0; 48]),
            ul_history: VecDeque::from(vec![0.0; 48]),
            perf_details_open: false,
            cover_textures: HashMap::new(),
            toast_text: None,
            preferred_lang_buf,
        }
    }

    fn send_cmd(&self, cmd: BackendCommand) {
        let _ = self.backend.cmd_tx.try_send(cmd);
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
                } => {
                    self.preferred_lang_buf = settings.preferred_languages.join(", ");
                    self.settings = settings;
                    self.games = games;
                    self.jobs = jobs;
                    self.runners = runners;
                    self.drives = drives;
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
                UiEvent::TelemetryTick {
                    download_mbps,
                    write_mbps,
                    upload_mbps,
                    drives,
                    running_game_ids,
                } => {
                    push_sample(&mut self.dl_history, download_mbps);
                    push_sample(&mut self.write_history, write_mbps);
                    push_sample(&mut self.ul_history, upload_mbps);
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
        let bytes = std::fs::read(path).ok()?;
        let img = image::load_from_memory(&bytes).ok()?;
        let rgba = img.to_rgba8();
        let size = [rgba.width() as usize, rgba.height() as usize];
        let color_img = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
        let tex = ctx.load_texture(
            format!("cover-{}", game.game_id),
            color_img,
            egui::TextureOptions::LINEAR,
        );
        self.cover_textures
            .insert(game.game_id.clone(), tex.clone());
        Some(tex)
    }

    fn render_top_bar(&mut self, root_ui: &mut Ui) {
        egui::Panel::top("telekinesis_top_bar")
            .exact_size(44.0)
            .frame(
                Frame::new()
                    .fill(theme::CHROME_BG)
                    .inner_margin(Margin::symmetric(14, 6))
                    .stroke(Stroke::new(1.0_f32, theme::BORDER)),
            )
            .show_inside(root_ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(
                        RichText::new("TELEKINESIS")
                            .size(13.5)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.add_space(16.0);

                    for (tab, label) in [
                        (NavTab::Library, "Library"),
                        (NavTab::Downloads, "Downloads"),
                        (NavTab::Settings, "Settings"),
                    ] {
                        let active = self.active_tab == tab;
                        let btn =
                            egui::Button::new(RichText::new(label).size(12.5).color(if active {
                                theme::TEXT_PRIMARY
                            } else {
                                theme::TEXT_MUTED
                            }))
                            .fill(if active {
                                theme::ELEVATED_BG
                            } else {
                                Color32::TRANSPARENT
                            })
                            .stroke(if active {
                                Stroke::new(1.0_f32, theme::BORDER)
                            } else {
                                Stroke::NONE
                            })
                            .corner_radius(theme::RADIUS_4);
                        if ui.add(btn).clicked() {
                            self.active_tab = tab;
                        }
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::dori_primary_button(ui, "+ Add Repack", 118.0).clicked() {
                            self.preflight = Some(PreFlightModal::new(&self.settings));
                        }

                        ui.add_space(8.0);
                        let search = egui::TextEdit::singleline(&mut self.search_query)
                            .hint_text("Filter library...")
                            .desired_width(210.0);
                        ui.add(search);
                    });
                });
            });
    }

    fn render_library_view(&mut self, ctx: &egui::Context, root_ui: &mut Ui) {
        if let Some(selected_id) = self.selected_game_id.clone() {
            self.render_game_drawer(root_ui, &selected_id);
        }

        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(theme::CANVAS_BG)
                    .inner_margin(Margin::same(16)),
            )
            .show_inside(root_ui, |ui| {
                let query = self.search_query.trim().to_ascii_lowercase();
                let games: Vec<GameEntry> = self
                    .games
                    .iter()
                    .filter(|g| query.is_empty() || g.title.to_ascii_lowercase().contains(&query))
                    .cloned()
                    .collect();

                let active_jobs: Vec<InstallJob> = self
                    .jobs
                    .iter()
                    .filter(|j| !j.stage.is_terminal())
                    .cloned()
                    .collect();

                if games.is_empty() && active_jobs.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(120.0);
                        ui.label(
                            RichText::new("No games in your Telekinesis library")
                                .size(16.0)
                                .color(theme::TEXT_PRIMARY)
                                .strong(),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(
                                "Click + Add Repack to resolve a FitGirl .torrent or magnet link.",
                            )
                            .size(12.5)
                            .color(theme::TEXT_MUTED),
                        );
                        ui.add_space(16.0);
                        if widgets::dori_primary_button(ui, "+ Add Repack", 132.0).clicked() {
                            self.preflight = Some(PreFlightModal::new(&self.settings));
                        }
                    });
                    return;
                }

                ScrollArea::vertical().show(ui, |ui| {
                    let cols = 7usize;
                    let spacing = 10.0;
                    let avail = ui.available_width();
                    let card_w = ((avail - spacing * (cols as f32 - 1.0)) / cols as f32).max(96.0);
                    let card_h = card_w * 1.5; // 600x900 (2:3)

                    let mut items: Vec<(Option<GameEntry>, Option<InstallJob>)> =
                        active_jobs.into_iter().map(|j| (None, Some(j))).collect();
                    items.extend(games.into_iter().map(|g| (Some(g), None)));

                    for row in items.chunks(cols) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = spacing;
                            for (game_opt, job_opt) in row {
                                if let Some(game) = game_opt {
                                    self.render_game_card(ctx, ui, game, card_w, card_h);
                                } else if let Some(job) = job_opt {
                                    render_job_cover_card(ui, job, card_w, card_h);
                                }
                            }
                        });
                        ui.add_space(spacing);
                    }
                });
            });
    }

    fn render_game_card(
        &mut self,
        ctx: &egui::Context,
        ui: &mut Ui,
        game: &GameEntry,
        width: f32,
        height: f32,
    ) {
        let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click());
        let cover_tex = self.load_cover_texture(ctx, game);
        let is_running = self.running_ids.contains(&game.game_id);

        let p = ui.painter();
        p.rect_filled(rect, theme::RADIUS_4, theme::PANEL_BG);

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
                FontId::proportional(12.5),
                theme::TEXT,
            );
        }

        let border_color =
            if resp.hovered() || self.selected_game_id.as_deref() == Some(&game.game_id) {
                theme::ACCENT_FOCUS
            } else {
                theme::BORDER
            };
        p.rect_stroke(
            rect,
            theme::RADIUS_4,
            Stroke::new(1.0_f32, border_color),
            StrokeKind::Inside,
        );

        if resp.hovered() || is_running {
            let mut badge_y = rect.min.y + 8.0;
            if is_running {
                paint_badge(
                    p,
                    pos2(rect.min.x + 8.0, badge_y),
                    "RUNNING",
                    theme::STATUS_EMERALD,
                );
                badge_y += 22.0;
            }
            if game.fsr4_mode != Fsr4Mode::Off {
                paint_badge(
                    p,
                    pos2(rect.min.x + 8.0, badge_y),
                    "FSR 4",
                    theme::ACCENT_PRIMARY,
                );
            }
        }

        if resp.clicked() {
            self.selected_game_id = Some(game.game_id.clone());
            self.drawer_tab = DrawerTab::Overview;
            self.send_cmd(BackendCommand::LoadGameDetails {
                game_id: game.game_id.clone(),
            });
        }
    }

    fn render_game_drawer(&mut self, root_ui: &mut Ui, game_id: &str) {
        let Some(mut game) = self.games.iter().find(|g| g.game_id == game_id).cloned() else {
            self.selected_game_id = None;
            return;
        };

        egui::Panel::right("game_detail_drawer")
            .exact_size(360.0)
            .frame(
                Frame::new()
                    .fill(theme::PANEL_BG)
                    .inner_margin(Margin::same(14))
                    .stroke(Stroke::new(1.0_f32, theme::BORDER)),
            )
            .show_inside(root_ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(&game.title)
                            .size(15.0)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            self.selected_game_id = None;
                        }
                    });
                });

                ui.add_space(6.0);
                let is_running = self.running_ids.contains(&game.game_id);
                ui.horizontal(|ui| {
                    let play_label = if is_running { "Running" } else { "Play" };
                    if widgets::dori_primary_button(ui, play_label, 108.0).clicked() && !is_running
                    {
                        self.send_cmd(BackendCommand::LaunchGame {
                            game_id: game.game_id.clone(),
                        });
                    }
                    ui.label(
                        RichText::new(format!("Playtime: {} min", game.playtime_seconds / 60))
                            .size(12.0)
                            .color(theme::TEXT_MUTED),
                    );
                });

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    for (tab, label) in [
                        (DrawerTab::Overview, "Runner & Flags"),
                        (DrawerTab::Dependencies, "Dependencies"),
                        (DrawerTab::Snapshots, "Snapshots"),
                    ] {
                        if ui.selectable_label(self.drawer_tab == tab, label).clicked() {
                            self.drawer_tab = tab;
                        }
                    }
                });
                ui.separator();

                ScrollArea::vertical().show(ui, |ui| match self.drawer_tab {
                    DrawerTab::Overview => {
                        let mut changed = false;
                        ui.label(RichText::new("Proton Runner").color(theme::TEXT_MUTED));
                        egui::ComboBox::from_id_salt("drawer_runner_combo")
                            .selected_text(&game.runner_id)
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

                        ui.add_space(8.0);
                        ui.label(RichText::new("FSR 4 Upgrade").color(theme::TEXT_MUTED));
                        egui::ComboBox::from_id_salt("drawer_fsr4_combo")
                            .selected_text(game.fsr4_mode.as_str())
                            .show_ui(ui, |ui| {
                                for mode in [Fsr4Mode::Off, Fsr4Mode::Rdna4, Fsr4Mode::Rdna3] {
                                    if ui
                                        .selectable_value(&mut game.fsr4_mode, mode, mode.as_str())
                                        .changed()
                                    {
                                        changed = true;
                                    }
                                }
                            });

                        if widgets::dori_checkbox(
                            ui,
                            &mut game.fsr4_indicator,
                            "PROTON_FSR4_INDICATOR=1",
                        )
                        .clicked()
                        {
                            changed = true;
                        }
                        if widgets::dori_checkbox(
                            ui,
                            &mut game.mlfg_upgrade,
                            "PROTON_MLFG_UPGRADE=1",
                        )
                        .clicked()
                        {
                            changed = true;
                        }

                        ui.add_space(8.0);
                        if widgets::dori_checkbox(
                            ui,
                            &mut game.gamescope_enabled,
                            "Enable Gamescope Wrapper",
                        )
                        .clicked()
                        {
                            changed = true;
                        }
                        if game.gamescope_enabled
                            && ui.text_edit_singleline(&mut game.gamescope_args).changed()
                        {
                            changed = true;
                        }

                        if widgets::dori_checkbox(
                            ui,
                            &mut game.mangohud_enabled,
                            "Enable MangoHud Overlay",
                        )
                        .clicked()
                        {
                            changed = true;
                        }
                        if game.mangohud_enabled
                            && ui.text_edit_singleline(&mut game.mangohud_config).changed()
                        {
                            changed = true;
                        }

                        if changed {
                            self.send_cmd(BackendCommand::UpdateGameConfig(game));
                        }
                    }
                    DrawerTab::Dependencies => {
                        ui.label(
                            RichText::new("Add Curated Runtime")
                                .size(12.0)
                                .color(theme::TEXT_MUTED),
                        );
                        ui.horizontal_wrapped(|ui| {
                            for rt in curated_runtimes() {
                                if ui.button(format!("+ {}", rt.id)).clicked() {
                                    self.send_cmd(BackendCommand::AddCuratedDependency {
                                        game_id: game.game_id.clone(),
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
                                game_id: game.game_id.clone(),
                                path,
                            });
                        }

                        ui.add_space(10.0);
                        ui.label(
                            RichText::new("Installed Prefix Dependencies")
                                .size(12.0)
                                .color(theme::TEXT_MUTED),
                        );
                        let deps = self
                            .deps_cache
                            .get(&game.game_id)
                            .cloned()
                            .unwrap_or_default();
                        if deps.is_empty() {
                            ui.label(
                                RichText::new("No tracked dependencies installed.")
                                    .color(theme::TEXT_MUTED),
                            );
                        } else {
                            for dep in deps {
                                Frame::new()
                                    .fill(theme::CANVAS_BG)
                                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                                    .corner_radius(theme::RADIUS_4)
                                    .inner_margin(Margin::same(8))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.vertical(|ui| {
                                                ui.label(
                                                    RichText::new(&dep.name)
                                                        .color(theme::TEXT_PRIMARY)
                                                        .strong(),
                                                );
                                                ui.label(
                                                    RichText::new(dep.kind.as_str())
                                                        .size(11.0)
                                                        .color(theme::TEXT_MUTED),
                                                );
                                            });
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    if ui.button("Remove").clicked() {
                                                        self.send_cmd(
                                                            BackendCommand::RemoveDependency {
                                                                game_id: game.game_id.clone(),
                                                                dep_id: dep.id,
                                                            },
                                                        );
                                                    }
                                                },
                                            );
                                        });
                                    });
                                ui.add_space(4.0);
                            }
                        }
                    }
                    DrawerTab::Snapshots => {
                        if widgets::dori_primary_button(ui, "Create CoW Snapshot", 160.0).clicked()
                        {
                            self.send_cmd(BackendCommand::CreateSnapshot {
                                game_id: game.game_id.clone(),
                            });
                        }
                        ui.add_space(10.0);
                        let snaps = self
                            .snaps_cache
                            .get(&game.game_id)
                            .cloned()
                            .unwrap_or_default();
                        for snap in snaps {
                            Frame::new()
                                .fill(theme::CANVAS_BG)
                                .stroke(Stroke::new(1.0_f32, theme::BORDER))
                                .corner_radius(theme::RADIUS_4)
                                .inner_margin(Margin::same(8))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(&snap.version)
                                                .color(theme::TEXT_PRIMARY)
                                                .strong(),
                                        );
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                if ui.button("Rollback").clicked() {
                                                    self.send_cmd(
                                                        BackendCommand::RestoreSnapshot {
                                                            game_id: game.game_id.clone(),
                                                            snapshot_id: snap.id,
                                                        },
                                                    );
                                                }
                                            },
                                        );
                                    });
                                });
                            ui.add_space(4.0);
                        }
                    }
                });
            });
    }

    fn render_downloads_view(&mut self, root_ui: &mut Ui) {
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(theme::CANVAS_BG)
                    .inner_margin(Margin::same(16)),
            )
            .show_inside(root_ui, |ui| {
                let total_w = ui.available_width();
                let left_w = (total_w * 0.65 - 8.0).max(320.0);
                let right_w = (total_w - left_w - 16.0).max(260.0);

                ui.horizontal_top(|ui| {
                    // Left Column (65%)
                    ui.allocate_ui_with_layout(
                        vec2(left_w, ui.available_height()),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ScrollArea::vertical().id_salt("dl_left").show(ui, |ui| {
                                ui.label(
                                    RichText::new("Install Queue")
                                        .size(14.0)
                                        .strong()
                                        .color(theme::TEXT_PRIMARY),
                                );
                                ui.add_space(6.0);

                                if self.jobs.is_empty() {
                                    Frame::new()
                                        .fill(theme::PANEL_BG)
                                        .stroke(Stroke::new(1.0_f32, theme::BORDER))
                                        .corner_radius(theme::RADIUS_4)
                                        .inner_margin(Margin::same(12))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new("No active or recent repack jobs.")
                                                    .color(theme::TEXT_MUTED),
                                            );
                                        });
                                } else {
                                    for job in self.jobs.clone() {
                                        self.render_install_job_card(ui, &job, left_w - 8.0);
                                        ui.add_space(8.0);
                                    }
                                }

                                ui.add_space(12.0);
                                ui.label(
                                    RichText::new("Proton Runner Manager")
                                        .size(14.0)
                                        .strong()
                                        .color(theme::TEXT_PRIMARY),
                                );
                                ui.add_space(6.0);
                                self.render_runner_manager(ui);

                                ui.add_space(12.0);
                                Frame::new()
                                    .fill(theme::PANEL_BG)
                                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                                    .corner_radius(theme::RADIUS_4)
                                    .inner_margin(Margin::same(12))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new("Prefix Storage Deduplication")
                                                .strong()
                                                .color(theme::TEXT_PRIMARY),
                                        );
                                        ui.label(
                                            RichText::new(
                                                "Using reflink_copy (Btrfs/XFS) with fuse-overlayfs fallback on ext4.",
                                            )
                                            .size(12.0)
                                            .color(theme::TEXT_MUTED),
                                        );
                                    });
                            });
                        },
                    );

                    ui.add_space(12.0);

                    // Right Sidebar Card (35%)
                    Frame::new()
                        .fill(theme::PANEL_BG)
                        .stroke(Stroke::new(1.0_f32, theme::BORDER))
                        .corner_radius(theme::RADIUS_4)
                        .inner_margin(Margin::same(12))
                        .show(ui, |ui| {
                            ui.set_width(right_w);
                            ScrollArea::vertical().id_salt("dl_right").show(ui, |ui| {
                                ui.label(
                                    RichText::new("Telemetry & Infrastructure")
                                        .size(14.0)
                                        .strong()
                                        .color(theme::TEXT_PRIMARY),
                                );
                                ui.add_space(8.0);

                                let dl_vec: Vec<f32> = self.dl_history.iter().copied().collect();
                                let wr_vec: Vec<f32> = self.write_history.iter().copied().collect();
                                let ul_vec: Vec<f32> = self.ul_history.iter().copied().collect();

                                let spark_w = (right_w - 28.0).max(180.0);
                                widgets::dori_sparkline(
                                    ui,
                                    &dl_vec,
                                    vec2(spark_w, 64.0),
                                    theme::ACCENT_FOCUS,
                                    "Download (MB/s)",
                                    &format!("{:.1} MB/s", dl_vec.last().copied().unwrap_or(0.0)),
                                );
                                ui.add_space(6.0);
                                widgets::dori_sparkline(
                                    ui,
                                    &wr_vec,
                                    vec2(spark_w, 64.0),
                                    theme::STATUS_EMERALD,
                                    "Write / Unpack (MB/s)",
                                    &format!("{:.1} MB/s", wr_vec.last().copied().unwrap_or(0.0)),
                                );
                                ui.add_space(6.0);
                                widgets::dori_sparkline(
                                    ui,
                                    &ul_vec,
                                    vec2(spark_w, 64.0),
                                    theme::ACCENT_SECONDARY,
                                    "Upload (MB/s)",
                                    &format!("{:.1} MB/s", ul_vec.last().copied().unwrap_or(0.0)),
                                );

                                ui.add_space(8.0);
                                widgets::dori_disclosure(
                                    ui,
                                    &mut self.perf_details_open,
                                    "Performance details",
                                );
                                if self.perf_details_open {
                                    let mut changed = false;
                                    ui.horizontal(|ui| {
                                        ui.label("Max Download (KB/s):");
                                        changed |= ui
                                            .add(egui::DragValue::new(
                                                &mut self.settings.max_download_kbps,
                                            ))
                                            .changed();
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label("Max Upload (KB/s):");
                                        changed |= ui
                                            .add(egui::DragValue::new(
                                                &mut self.settings.max_upload_kbps,
                                            ))
                                            .changed();
                                    });
                                    if widgets::dori_checkbox(
                                        ui,
                                        &mut self.settings.opt_in_seeding,
                                        "Opt-In Seeding (default OFF)",
                                    )
                                    .clicked()
                                    {
                                        changed = true;
                                    }
                                    ui.horizontal(|ui| {
                                        ui.label("Seed Ratio Cap:");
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
                                }

                                ui.add_space(10.0);
                                ui.label(
                                    RichText::new("Storage Capacity")
                                        .size(12.5)
                                        .strong()
                                        .color(theme::TEXT_PRIMARY),
                                );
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
                                        .color(theme::TEXT_MUTED),
                                    );
                                    widgets::dori_progress_bar(
                                        ui,
                                        frac,
                                        spark_w,
                                        6.0,
                                        theme::ACCENT_PRIMARY,
                                    );
                                    ui.add_space(4.0);
                                }
                            });
                        });
                });
            });
    }

    fn render_install_job_card(&self, ui: &mut Ui, job: &InstallJob, width: f32) {
        Frame::new()
            .fill(theme::PANEL_BG)
            .stroke(Stroke::new(1.0_f32, theme::BORDER))
            .corner_radius(theme::RADIUS_4)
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
                                .color(theme::ACCENT_FOCUS),
                        );
                    });
                });
                ui.add_space(4.0);
                widgets::dori_progress_bar(
                    ui,
                    job.progress,
                    (width - 24.0).max(100.0),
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
                        if ui.checkbox(&mut seed, "Seed").clicked() {
                            self.send_cmd(BackendCommand::ToggleJobSeed {
                                job_id: job.job_id.clone(),
                                seed,
                            });
                        }
                    });
                });
            });
    }

    fn render_runner_manager(&self, ui: &mut Ui) {
        for (kind, desc) in [
            (RunnerKind::GeProton, "GE-Proton10-26 (Repack Installer)"),
            (
                RunnerKind::ProtonCachyOs,
                "Proton-CachyOS (-slr-x86_64 Gameplay + FSR 4)",
            ),
        ] {
            let active = self.runners.iter().find(|r| r.kind == kind && r.is_active);
            let has_prev = self.runners.iter().any(|r| r.kind == kind && r.is_previous);

            Frame::new()
                .fill(theme::PANEL_BG)
                .stroke(Stroke::new(1.0_f32, theme::BORDER))
                .corner_radius(theme::RADIUS_4)
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(desc).color(theme::TEXT_PRIMARY).strong());
                            let ver_text = active
                                .map(|r| format!("Installed: {}", r.version))
                                .unwrap_or_else(|| "Not installed".to_string());
                            ui.label(RichText::new(ver_text).size(11.5).color(theme::TEXT_MUTED));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("Install / Update").clicked() {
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

    fn render_settings_view(&mut self, root_ui: &mut Ui) {
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(theme::CANVAS_BG)
                    .inner_margin(Margin::same(20)),
            )
            .show_inside(root_ui, |ui| {
                Frame::new()
                    .fill(theme::PANEL_BG)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                    .corner_radius(theme::RADIUS_4)
                    .inner_margin(Margin::same(16))
                    .show(ui, |ui| {
                        ui.set_max_width(640.0);
                        ui.label(
                            RichText::new("Telekinesis Settings")
                                .size(16.0)
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        );
                        ui.add_space(10.0);

                        ui.label("Preferred Repack Languages (comma-separated)");
                        ui.text_edit_singleline(&mut self.preferred_lang_buf);

                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.label(format!(
                                "Default Install Dir: {}",
                                self.settings.default_install_dir.display()
                            ));
                            if ui.button("Browse").clicked()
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
                            if ui.button("Browse").clicked()
                                && let Some(dir) = rfd::FileDialog::new().pick_folder()
                            {
                                self.settings.default_staging_dir = dir;
                            }
                        });

                        ui.add_space(8.0);
                        widgets::dori_checkbox(
                            ui,
                            &mut self.settings.opt_in_seeding,
                            "Enable Opt-In BitTorrent Seeding by Default (OFF recommended)",
                        );

                        ui.add_space(12.0);
                        if widgets::dori_primary_button(ui, "Save Settings", 120.0).clicked() {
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
            .fixed_size(vec2(560.0, 480.0))
            .frame(
                Frame::new()
                    .fill(theme::PANEL_BG)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                    .corner_radius(theme::RADIUS_4)
                    .inner_margin(Margin::same(16)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Install FitGirl Repack")
                            .size(16.0)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            keep_open = false;
                        }
                    });
                });
                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    let edit = egui::TextEdit::singleline(&mut modal.source_input)
                        .hint_text("magnet:?xt=urn:btih:... or path to .torrent")
                        .desired_width(350.0);
                    ui.add(edit);
                    if ui.button("Browse").clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .add_filter("Torrent", &["torrent"])
                            .pick_file()
                    {
                        modal.source_input = path.to_string_lossy().to_string();
                    }
                    if widgets::dori_primary_button(ui, "Resolve", 78.0).clicked()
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
                        RichText::new("Resolving torrent metadata...").color(theme::ACCENT_FOCUS),
                    );
                }
                if let Some(err) = &modal.error {
                    ui.add_space(8.0);
                    ui.label(RichText::new(err).color(theme::STATUS_CRIMSON));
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
                        .color(theme::TEXT_MUTED),
                    );
                    ui.add_space(8.0);

                    widgets::dori_checkbox(
                        ui,
                        &mut modal.use_temp_staging,
                        "Use Temporary Staging Directory (Auto-delete installer files after setup)",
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
                        ui.label("Unpack RAM Limit:");
                        egui::ComboBox::from_id_salt("preflight_ram_cap")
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
                    let mut all_opt_selected = modal
                        .files
                        .iter()
                        .filter(|f| !matches!(f.category, FitGirlFileCategory::CoreRequired))
                        .all(|f| f.selected);
                    if widgets::dori_checkbox(
                        ui,
                        &mut all_opt_selected,
                        "Select All Languages & Optional Packs",
                    )
                    .clicked()
                    {
                        for f in &mut modal.files {
                            if !matches!(f.category, FitGirlFileCategory::CoreRequired) {
                                f.selected = all_opt_selected;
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

                    widgets::dori_disclosure(ui, &mut modal.filter_files_open, "Filter files");
                    if modal.filter_files_open {
                        ScrollArea::vertical().max_height(150.0).show(ui, |ui| {
                            ui.label(RichText::new("Languages").strong().size(12.0));
                            for f in &mut modal.files {
                                if let FitGirlFileCategory::Language { label, .. } = &f.category {
                                    widgets::dori_checkbox(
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
                                    widgets::dori_checkbox(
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
                        if widgets::dori_primary_button(ui, "Install", 110.0).clicked() {
                            trigger_install = true;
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
                });
            }
            keep_open = false;
            self.active_tab = NavTab::Downloads;
        }

        if keep_open {
            self.preflight = Some(modal);
        }
    }
}

impl eframe::App for TelekinesisApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.drain_events();
        self.render_top_bar(ui);

        if let Some(toast) = self.toast_text.clone() {
            egui::Panel::bottom("telekinesis_toast")
                .exact_size(26.0)
                .frame(
                    Frame::new()
                        .fill(theme::CHROME_BG)
                        .inner_margin(Margin::symmetric(12, 4))
                        .stroke(Stroke::new(1.0_f32, theme::BORDER)),
                )
                .show_inside(ui, |ui| {
                    ui.label(RichText::new(toast).size(11.5).color(theme::TEXT_MUTED));
                });
        }

        match self.active_tab {
            NavTab::Library => self.render_library_view(&ctx, ui),
            NavTab::Downloads => self.render_downloads_view(ui),
            NavTab::Settings => self.render_settings_view(ui),
        }

        self.render_preflight_modal(&ctx);
    }
}

fn render_job_cover_card(ui: &mut Ui, job: &InstallJob, width: f32, height: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, theme::RADIUS_4, theme::PANEL_BG);
    p.rect_stroke(
        rect,
        theme::RADIUS_4,
        Stroke::new(1.0_f32, theme::BORDER),
        StrokeKind::Inside,
    );
    p.text(
        pos2(rect.center().x, rect.center().y - 10.0),
        Align2::CENTER_CENTER,
        &job.title,
        FontId::proportional(12.5),
        theme::TEXT_PRIMARY,
    );
    p.text(
        pos2(rect.center().x, rect.center().y + 10.0),
        Align2::CENTER_CENTER,
        job.stage.as_str(),
        FontId::proportional(11.0),
        theme::ACCENT_FOCUS,
    );

    let bar_bg = Rect::from_min_max(
        pos2(rect.min.x + 6.0, rect.max.y - 10.0),
        pos2(rect.max.x - 6.0, rect.max.y - 6.0),
    );
    p.rect_filled(bar_bg, CornerRadius::same(2), theme::CANVAS_BG);
    let fill_w = bar_bg.width() * job.progress.clamp(0.0, 1.0);
    if fill_w > 0.5 {
        p.rect_filled(
            Rect::from_min_size(bar_bg.min, vec2(fill_w, bar_bg.height())),
            CornerRadius::same(2),
            theme::ACCENT_PRIMARY,
        );
    }
}

fn paint_badge(p: &egui::Painter, top_left: Pos2, text: &str, bg: Color32) {
    let rect = Rect::from_min_size(top_left, vec2(62.0, 18.0));
    p.rect_filled(rect, CornerRadius::same(3), bg);
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(10.0),
        theme::TEXT_PRIMARY,
    );
}

fn push_sample(buf: &mut VecDeque<f32>, val: f32) {
    if buf.len() >= 48 {
        buf.pop_front();
    }
    buf.push_back(val);
}
