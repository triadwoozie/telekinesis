use crate::app::{TelekinesisApp, modal_backdrop_and_offset};
use crate::backend::BackendCommand;
use crate::view_model::AddModalTab;
use crate::{icons, theme, widgets};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, Rect, RichText, ScrollArea,
    Sense, Stroke, StrokeKind, pos2, vec2,
};
use std::path::PathBuf;
#[cfg(target_os = "windows")]
use tk_core::DefenderPromptMode;
use tk_core::RamCapMode;
use tk_core::classifier::{FitGirlFileCategory, evaluate_system_ram_cap, format_bytes};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrowseTarget {
    Source,
    LocalGame,
    LocalExe,
    SteamExe,
    Staging,
    InstallDir,
    InspectorExe(String),
    InspectorWorkDir(String),
}

pub fn spawn_async_browse(
    rt: &tokio::runtime::Handle,
    ctx: egui::Context,
    tx: tokio::sync::mpsc::UnboundedSender<(BrowseTarget, PathBuf)>,
    target: BrowseTarget,
) {
    rt.spawn(async move {
        let picked = match &target {
            BrowseTarget::Source => rfd::AsyncFileDialog::new()
                .add_filter("Repack / Torrent", &["torrent"])
                .pick_file()
                .await
                .map(|f| f.path().to_path_buf()),
            BrowseTarget::LocalExe | BrowseTarget::SteamExe | BrowseTarget::InspectorExe(_) => {
                rfd::AsyncFileDialog::new()
                    .add_filter("Executable", &["exe", "AppImage", "sh"])
                    .pick_file()
                    .await
                    .map(|f| f.path().to_path_buf())
            }
            BrowseTarget::LocalGame
            | BrowseTarget::Staging
            | BrowseTarget::InstallDir
            | BrowseTarget::InspectorWorkDir(_) => rfd::AsyncFileDialog::new()
                .pick_folder()
                .await
                .map(|f| f.path().to_path_buf()),
        };
        if let Some(path) = picked {
            let _ = tx.send((target, path));
            ctx.request_repaint();
        }
    });
}

/// Returns true for mandatory FitGirl core files that should be included automatically
/// and hidden from the selectable language/optional pack list.
pub fn is_mandatory_core_file(relative_path: &str) -> bool {
    let norm = relative_path.replace('\\', "/");
    let lower = norm.to_ascii_lowercase();
    let file_name = lower.rsplit('/').next().unwrap_or(lower.as_str());

    if file_name == "setup.exe"
        || file_name == "quicksfv.exe"
        || file_name == "quicksfv.ini"
        || file_name == "verify bin files before installation.bat"
        || lower.ends_with("md5/fitgirl-bins.md5")
        || lower.ends_with("md5/fitgirl.md5")
        || file_name == "fitgirl-bins.md5"
        || file_name == "fitgirl.md5"
        || lower.starts_with("_redist/")
        || lower.contains("/_redist/")
        || file_name.ends_with(".txt")
        || file_name.ends_with(".nfo")
        || file_name.ends_with(".md5")
    {
        return true;
    }

    if let Some(rest) = file_name
        .strip_prefix("fg-")
        .and_then(|s| s.strip_suffix(".bin"))
    {
        return rest.len() == 2 && rest.bytes().all(|b| b.is_ascii_digit());
    }
    false
}

pub fn render_install_modal(app: &mut TelekinesisApp, ctx: &egui::Context) {
    let Some(mut modal) = app.preflight.take() else {
        return;
    };
    let mut keep_open = true;
    let mut trigger_resolve: Option<String> = None;
    let mut trigger_install = false;

    let screen = ctx.content_rect();
    let is_resolved = modal.resolved.is_some();
    let modal_w = if is_resolved {
        (screen.width() - 48.0).clamp(480.0, 920.0)
    } else {
        (screen.width() - 48.0).clamp(460.0, 680.0)
    };
    let modal_h = if is_resolved {
        (screen.height() - 48.0).clamp(360.0, 580.0)
    } else if modal.active_tab == AddModalTab::Repack {
        (screen.height() - 48.0).clamp(300.0, 320.0)
    } else {
        (screen.height() - 48.0).clamp(400.0, 440.0)
    };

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
            ui.set_max_size(vec2(modal_w - 48.0, modal_h - 48.0));

            if !is_resolved {
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), 32.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.label(
                            RichText::new("Add a Game")
                                .size(16.0)
                                .strong()
                                .color(Color32::from_rgb(0xf0, 0xed, 0xe6)),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if widgets::icon_button(ui, vec2(28.0, 28.0), false, "Close", icons::X)
                                .clicked()
                            {
                                keep_open = false;
                            }
                        });
                    },
                );
                ui.add_space(10.0);

                // Mode tabs: Repack | Steam Game | Local Game (34.0 px height)
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), 34.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for (tab, label) in [
                            (AddModalTab::Repack, "Repack"),
                            (AddModalTab::SteamGame, "Steam Game"),
                            (AddModalTab::LocalGame, "Local Game"),
                        ] {
                            let active = modal.active_tab == tab;
                            let pill_w = 112.0;
                            let (rect, resp) =
                                ui.allocate_exact_size(vec2(pill_w, 34.0), Sense::click());
                            let bg = if active {
                                Color32::from_rgb(0x28, 0x29, 0x2e)
                            } else if resp.hovered() {
                                Color32::from_rgb(0x22, 0x23, 0x28)
                            } else {
                                Color32::from_rgb(0x16, 0x17, 0x1a)
                            };
                            let fg = if active {
                                Color32::from_rgb(0xde, 0xb0, 0x32)
                            } else {
                                Color32::from_rgb(0xb4, 0xb4, 0xbc)
                            };
                            ui.painter().rect(
                                rect,
                                CornerRadius::same(8),
                                bg,
                                Stroke::new(1.0_f32, Color32::from_rgb(0x2e, 0x30, 0x36)),
                                StrokeKind::Inside,
                            );
                            ui.painter().text(
                                rect.center(),
                                Align2::CENTER_CENTER,
                                label,
                                egui::FontId::proportional(12.5),
                                fg,
                            );
                            if resp.clicked() {
                                modal.active_tab = tab;
                            }
                        }
                    },
                );
                ui.add_space(14.0);

                match modal.active_tab {
                    AddModalTab::Repack => {
                        ui.label(
                            RichText::new("Paste a magnet URI or select a .torrent file.")
                                .size(12.0)
                                .color(Color32::from_rgb(0x7e, 0x80, 0x8a)),
                        );
                        ui.add_space(8.0);
                        ui.allocate_ui_with_layout(
                            vec2(ui.available_width(), 36.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                let input_w =
                                    (ui.available_width() - 112.0 * 2.0 - 16.0).max(160.0);
                                styled_input_box(ui, input_w, 36.0, |ui| {
                                    ui.add_sized(
                                        vec2(input_w - 16.0, 34.0),
                                        egui::TextEdit::singleline(&mut modal.source_input)
                                            .frame(Frame::NONE)
                                            .hint_text("magnet:?xt=urn:btih:... or path to .torrent")
                                            .vertical_align(Align::Center),
                                    );
                                });
                                if widgets::secondary_button(
                                    ui,
                                    Some(icons::FOLDER_OPEN),
                                    "Browse",
                                    Some(112.0),
                                    36.0,
                                )
                                .clicked()
                                {
                                    spawn_async_browse(
                                        &app.backend.rt_handle,
                                        ctx.clone(),
                                        app.browse_tx.clone(),
                                        BrowseTarget::Source,
                                    );
                                }
                                if widgets::primary_button(ui, None, "Load", Some(112.0), 36.0)
                                    .clicked()
                                    && !modal.source_input.trim().is_empty()
                                {
                                    modal.resolving = true;
                                    modal.error = None;
                                    trigger_resolve = Some(modal.source_input.trim().to_string());
                                }
                            },
                        );

                        if modal.resolving {
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                widgets::spoon_anim::render_spoon_widget(ui, 20.0, true);
                                ui.label(
                                    RichText::new("Resolving torrent metadata...")
                                        .size(12.0)
                                        .color(theme::ACCENT_TELEMETRY),
                                );
                            });
                        }
                        if let Some(err) = &modal.error {
                            ui.add_space(6.0);
                            ui.label(RichText::new(err).size(12.0).color(theme::STATUS_ERR));
                        }
                    }
                    AddModalTab::SteamGame => {
                        // Installed Steam Games Quick-Picker
                        ui.label(
                            RichText::new("Installed Steam Games")
                                .size(12.0)
                                .color(Color32::from_rgb(0xb4, 0xb4, 0xbc)),
                        );
                        ui.add_space(4.0);
                        let picker_w = ui.available_width();
                        let selected_label = if modal.steam_games_loading {
                            "Scanning Steam libraries...".to_string()
                        } else if !modal.steam_title.is_empty()
                            && !modal.steam_appid_input.is_empty()
                        {
                            format!("{} · AppID {}", modal.steam_title, modal.steam_appid_input)
                        } else {
                            let count = modal.steam_games.as_ref().map(|v| v.len()).unwrap_or(0);
                            if count == 0 {
                                "No Steam games detected (enter AppID below)".to_string()
                            } else {
                                format!("Select an installed Steam game ({count} found)...")
                            }
                        };
                        egui::ComboBox::from_id_salt("steam_game_picker")
                            .width(picker_w)
                            .selected_text(selected_label)
                            .show_ui(ui, |ui| {
                                if let Some(games) = modal.steam_games.as_ref().cloned() {
                                    for sg in games {
                                        let label = format!("{} · AppID {}", sg.title, sg.app_id);
                                        if ui.selectable_label(false, label).clicked() {
                                            modal.steam_appid_input = sg.app_id.to_string();
                                            modal.steam_title = sg.title;
                                            modal.steam_install_dir = sg.install_dir;
                                            modal.steam_exe_input = sg
                                                .executable_path
                                                .map(|p| p.to_string_lossy().to_string())
                                                .unwrap_or_default();
                                            modal.steam_resolving = true;
                                            app.send_cmd(BackendCommand::ResolveSteamAppMetadata {
                                                app_id: sg.app_id,
                                            });
                                        }
                                    }
                                }
                            });
                        ui.add_space(10.0);

                        // Steam AppID row (36px)
                        ui.allocate_ui_with_layout(
                            vec2(ui.available_width(), 36.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                ui.allocate_ui_with_layout(
                                    vec2(118.0, 36.0),
                                    Layout::left_to_right(Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new("Steam AppID")
                                                .size(12.0)
                                                .color(Color32::from_rgb(0xb4, 0xb4, 0xbc)),
                                        );
                                    },
                                );
                                let appid_w = (ui.available_width() - 120.0).max(160.0);
                                let mut appid_changed = false;
                                styled_input_box(ui, appid_w, 36.0, |ui| {
                                    let resp = ui.add_sized(
                                        vec2(appid_w - 16.0, 34.0),
                                        egui::TextEdit::singleline(&mut modal.steam_appid_input)
                                            .frame(Frame::NONE)
                                            .hint_text("1091500 or https://store.steampowered.com/app/...")
                                            .vertical_align(Align::Center),
                                    );
                                    appid_changed = resp.changed();
                                });
                                if (widgets::secondary_button(
                                    ui,
                                    None,
                                    if modal.steam_resolving {
                                        "Looking up..."
                                    } else {
                                        "Lookup"
                                    },
                                    Some(112.0),
                                    36.0,
                                )
                                .clicked()
                                    || (appid_changed && modal.steam_appid_input.trim().len() >= 4))
                                    && let Some(aid) = tk_core::steam_import::parse_steam_appid(
                                        &modal.steam_appid_input,
                                    )
                                {
                                    modal.steam_resolving = true;
                                    app.send_cmd(BackendCommand::ResolveSteamAppMetadata {
                                        app_id: aid,
                                    });
                                }
                            },
                        );
                        ui.add_space(8.0);

                        // Executable Path row (36px)
                        ui.allocate_ui_with_layout(
                            vec2(ui.available_width(), 36.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                ui.allocate_ui_with_layout(
                                    vec2(118.0, 36.0),
                                    Layout::left_to_right(Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new("Executable Path")
                                                .size(12.0)
                                                .color(Color32::from_rgb(0xb4, 0xb4, 0xbc)),
                                        );
                                    },
                                );
                                let exe_w = (ui.available_width() - 120.0).max(160.0);
                                styled_input_box(ui, exe_w, 36.0, |ui| {
                                    ui.add_sized(
                                        vec2(exe_w - 16.0, 34.0),
                                        egui::TextEdit::singleline(&mut modal.steam_exe_input)
                                            .frame(Frame::NONE)
                                            .hint_text("Auto-resolved or leave blank for Steam URI launch")
                                            .vertical_align(Align::Center),
                                    );
                                });
                                if widgets::secondary_button(
                                    ui,
                                    Some(icons::FOLDER_OPEN),
                                    "Browse",
                                    Some(112.0),
                                    36.0,
                                )
                                .clicked()
                                {
                                    spawn_async_browse(
                                        &app.backend.rt_handle,
                                        ctx.clone(),
                                        app.browse_tx.clone(),
                                        BrowseTarget::SteamExe,
                                    );
                                }
                            },
                        );
                        ui.add_space(8.0);

                        // Launch Arguments row (36px)
                        ui.allocate_ui_with_layout(
                            vec2(ui.available_width(), 36.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                ui.allocate_ui_with_layout(
                                    vec2(118.0, 36.0),
                                    Layout::left_to_right(Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new("Launch Arguments")
                                                .size(12.0)
                                                .color(Color32::from_rgb(0xb4, 0xb4, 0xbc)),
                                        );
                                    },
                                );
                                let args_w = ui.available_width().max(160.0);
                                styled_input_box(ui, args_w, 36.0, |ui| {
                                    ui.add_sized(
                                        vec2(args_w - 16.0, 34.0),
                                        egui::TextEdit::singleline(&mut modal.steam_launch_args)
                                            .frame(Frame::NONE)
                                            .hint_text("-dx11 --launcher-skip")
                                            .vertical_align(Align::Center),
                                    );
                                });
                            },
                        );
                        ui.add_space(12.0);

                        // Action Row: flush-right 112x36 Add Game
                        let parsed_appid =
                            tk_core::steam_import::parse_steam_appid(&modal.steam_appid_input);
                        ui.horizontal(|ui| {
                            if let Some(ref art) = modal.steam_art_preview {
                                ui.label(
                                    RichText::new(format!(
                                        "Resolved: {} (AppID {})",
                                        art.name, art.app_id
                                    ))
                                    .size(11.5)
                                    .color(Color32::from_rgb(0x4e, 0xa6, 0x7a)),
                                );
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if widgets::primary_button(
                                    ui,
                                    None,
                                    "Add Game",
                                    Some(112.0),
                                    36.0,
                                )
                                .clicked()
                                    && let Some(app_id) = parsed_appid
                                {
                                    let exe_opt = (!modal.steam_exe_input.trim().is_empty())
                                        .then(|| PathBuf::from(modal.steam_exe_input.trim()));
                                    let title = if modal.steam_title.trim().is_empty() {
                                        modal
                                            .steam_art_preview
                                            .as_ref()
                                            .map(|a| a.name.clone())
                                            .unwrap_or_default()
                                    } else {
                                        modal.steam_title.clone()
                                    };
                                    app.send_cmd(BackendCommand::AddSteamGame {
                                        app_id,
                                        title,
                                        install_dir: modal.steam_install_dir.clone(),
                                        exe_path: exe_opt,
                                        launch_args: modal.steam_launch_args.trim().to_string(),
                                    });
                                    keep_open = false;
                                }
                            });
                        });
                    }
                    AddModalTab::LocalGame => {
                        ui.label(
                            RichText::new("Import an already-installed game folder or executable on this drive.")
                                .size(12.0)
                                .color(Color32::from_rgb(0x7e, 0x80, 0x8a)),
                        );
                        ui.add_space(8.0);

                        // Game Folder row (36px)
                        ui.allocate_ui_with_layout(
                            vec2(ui.available_width(), 36.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                ui.allocate_ui_with_layout(
                                    vec2(118.0, 36.0),
                                    Layout::left_to_right(Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new("Game Folder")
                                                .size(12.0)
                                                .color(Color32::from_rgb(0xb4, 0xb4, 0xbc)),
                                        );
                                    },
                                );
                                let folder_w = (ui.available_width() - 120.0).max(160.0);
                                styled_input_box(ui, folder_w, 36.0, |ui| {
                                    ui.add_sized(
                                        vec2(folder_w - 16.0, 34.0),
                                        egui::TextEdit::singleline(&mut modal.local_game_input)
                                            .frame(Frame::NONE)
                                            .hint_text("/path/to/game/folder")
                                            .vertical_align(Align::Center),
                                    );
                                });
                                if widgets::secondary_button(
                                    ui,
                                    Some(icons::FOLDER_OPEN),
                                    "Browse",
                                    Some(112.0),
                                    36.0,
                                )
                                .clicked()
                                {
                                    spawn_async_browse(
                                        &app.backend.rt_handle,
                                        ctx.clone(),
                                        app.browse_tx.clone(),
                                        BrowseTarget::LocalGame,
                                    );
                                }
                            },
                        );
                        ui.add_space(8.0);

                        // Executable Path row (36px)
                        ui.allocate_ui_with_layout(
                            vec2(ui.available_width(), 36.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                ui.allocate_ui_with_layout(
                                    vec2(118.0, 36.0),
                                    Layout::left_to_right(Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new("Executable Path")
                                                .size(12.0)
                                                .color(Color32::from_rgb(0xb4, 0xb4, 0xbc)),
                                        );
                                    },
                                );
                                let exe_w = (ui.available_width() - 120.0).max(160.0);
                                styled_input_box(ui, exe_w, 36.0, |ui| {
                                    ui.add_sized(
                                        vec2(exe_w - 16.0, 34.0),
                                        egui::TextEdit::singleline(&mut modal.local_exe_input)
                                            .frame(Frame::NONE)
                                            .hint_text("Detected .exe / ELF / .AppImage")
                                            .vertical_align(Align::Center),
                                    );
                                });
                                if widgets::secondary_button(
                                    ui,
                                    Some(icons::FOLDER_OPEN),
                                    "Browse",
                                    Some(112.0),
                                    36.0,
                                )
                                .clicked()
                                {
                                    spawn_async_browse(
                                        &app.backend.rt_handle,
                                        ctx.clone(),
                                        app.browse_tx.clone(),
                                        BrowseTarget::LocalExe,
                                    );
                                }
                            },
                        );
                        ui.add_space(8.0);

                        // Side-by-side AppID (140x36) & Launch Arguments (remaining width x 36)
                        ui.allocate_ui_with_layout(
                            vec2(ui.available_width(), 36.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                ui.allocate_ui_with_layout(
                                    vec2(118.0, 36.0),
                                    Layout::left_to_right(Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new("AppID & Args")
                                                .size(12.0)
                                                .color(Color32::from_rgb(0xb4, 0xb4, 0xbc)),
                                        );
                                    },
                                );
                                styled_input_box(ui, 140.0, 36.0, |ui| {
                                    ui.add_sized(
                                        vec2(124.0, 34.0),
                                        egui::TextEdit::singleline(&mut modal.local_appid_input)
                                            .frame(Frame::NONE)
                                            .hint_text("Optional AppID")
                                            .vertical_align(Align::Center),
                                    );
                                });
                                let args_w = ui.available_width().max(120.0);
                                styled_input_box(ui, args_w, 36.0, |ui| {
                                    ui.add_sized(
                                        vec2(args_w - 16.0, 34.0),
                                        egui::TextEdit::singleline(&mut modal.local_launch_args)
                                            .frame(Frame::NONE)
                                            .hint_text("Launch arguments (e.g. -dx11)")
                                            .vertical_align(Align::Center),
                                    );
                                });
                            },
                        );
                        ui.add_space(12.0);

                        // Flush-right 112x36 Add Game
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let can_add = !modal.local_game_input.trim().is_empty()
                                || !modal.local_exe_input.trim().is_empty();
                            if widgets::primary_button(ui, None, "Add Game", Some(112.0), 36.0)
                                .clicked()
                                && can_add
                            {
                                let folder = PathBuf::from(modal.local_game_input.trim());
                                let exe_path = PathBuf::from(modal.local_exe_input.trim());
                                let steam_app_id = tk_core::steam_import::parse_steam_appid(
                                    &modal.local_appid_input,
                                );
                                app.send_cmd(BackendCommand::AddLocalGame {
                                    folder,
                                    exe_path,
                                    title: (!modal.local_title_input.trim().is_empty())
                                        .then(|| modal.local_title_input.clone()),
                                    steam_app_id,
                                    launch_args: modal.local_launch_args.trim().to_string(),
                                });
                                keep_open = false;
                            }
                        });
                    }
                }
            } else {
                // Header (height = 36.0)
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), 36.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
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
                    },
                );
                ui.add_space(6.0);

                // Source Row (height = 32.0): TextEdit + async Browse (88x30) + Resolve (88x30)
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), 32.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let input_w = (ui.available_width() - 192.0).max(160.0);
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
                        {
                            spawn_async_browse(
                                &app.backend.rt_handle,
                                ctx.clone(),
                                app.browse_tx.clone(),
                                BrowseTarget::Source,
                            );
                        }
                        if widgets::primary_button(ui, None, "Resolve", Some(88.0), 30.0).clicked()
                            && !modal.source_input.trim().is_empty()
                        {
                            modal.resolving = true;
                            modal.error = None;
                            trigger_resolve = Some(modal.source_input.trim().to_string());
                        }
                    },
                );
            }

            if let Some(resolved) = &modal.resolved {
                ui.add_space(10.0);
                let has_warning = resolved.verification.has_warning();
                let total_selected: u64 = modal
                    .files
                    .iter()
                    .filter(|f| f.selected)
                    .map(|f| f.size_bytes)
                    .sum();
                let total_all: u64 = modal.files.iter().map(|f| f.size_bytes).sum();
                let free_bytes = app
                    .drives
                    .first()
                    .map(|d| d.available_bytes)
                    .unwrap_or(0);
                let free_space = if free_bytes > 0 {
                    format_bytes(free_bytes)
                } else {
                    "Unknown".to_string()
                };

                let (core_count, core_bytes): (usize, u64) = modal
                    .files
                    .iter()
                    .filter(|f| {
                        matches!(f.category, FitGirlFileCategory::CoreRequired)
                            || is_mandatory_core_file(&f.relative_path)
                    })
                    .fold((0usize, 0u64), |(c, b), f| (c + 1, b + f.size_bytes));

                let footer_h = 44.0;
                let body_h = (ui.available_height() - footer_h - 8.0).max(160.0);

                ui.allocate_ui(vec2(ui.available_width(), body_h), |ui| {
                    egui_extras::StripBuilder::new(ui)
                        .size(egui_extras::Size::relative(0.52))
                        .size(egui_extras::Size::exact(12.0))
                        .size(egui_extras::Size::remainder())
                        .horizontal(|mut strip| {
                            // Left Pane: Configuration, Verification, Footprint Bar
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
                                                    for w in &resolved
                                                        .verification
                                                        .structure_warnings
                                                    {
                                                        ui.label(
                                                            RichText::new(format!("• {w}"))
                                                                .size(11.5)
                                                                .color(Color32::from_rgb(
                                                                    0xf0, 0xb8, 0xb0,
                                                                )),
                                                        );
                                                    }
                                                    for s in
                                                        &resolved.verification.suspicious_files
                                                    {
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

                                        let path_col_w = (left_w - 74.0 - 76.0 - 16.0).max(60.0);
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
                                                .add_sized([76.0, 28.0], egui::Button::new("Change"))
                                                .clicked()
                                            {
                                                spawn_async_browse(
                                                    &app.backend.rt_handle,
                                                    ctx.clone(),
                                                    app.browse_tx.clone(),
                                                    BrowseTarget::Staging,
                                                );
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
                                                .add_sized([76.0, 28.0], egui::Button::new("Change"))
                                                .clicked()
                                            {
                                                spawn_async_browse(
                                                    &app.backend.rt_handle,
                                                    ctx.clone(),
                                                    app.browse_tx.clone(),
                                                    BrowseTarget::InstallDir,
                                                );
                                            }
                                        });
                                        ui.add_space(8.0);

                                        // RAM Limit row vertically centered in 32px
                                        ui.allocate_ui_with_layout(
                                            vec2(left_w, 32.0),
                                            Layout::left_to_right(Align::Center),
                                            |ui| {
                                                ui.spacing_mut().item_spacing.x = 8.0;
                                                ui.label(
                                                    RichText::new("RAM Limit:")
                                                        .size(13.0)
                                                        .color(Color32::from_rgb(0xb4, 0xb4, 0xbc)),
                                                );
                                                egui::ComboBox::from_id_salt("pf_ram_limit")
                                                    .height(30.0)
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
                                            },
                                        );

                                        // Unified Two-Segment Peak vs. Final Disk Space Footprint Bar
                                        ui.add_space(12.0);
                                        let estimated_unpacked =
                                            ((total_selected as f64) * 1.45).round() as u64;
                                        let temp_overhead = total_selected;
                                        let peak_bytes = (estimated_unpacked + temp_overhead).max(1);
                                        let final_ratio =
                                            (estimated_unpacked as f32 / peak_bytes as f32)
                                                .clamp(0.05, 0.95);
                                        let exceeds_free = free_bytes > 0 && peak_bytes > free_bytes;

                                        let (bar_rect, _) = ui.allocate_exact_size(
                                            vec2((left_w - 4.0).max(120.0), 10.0),
                                            Sense::hover(),
                                        );
                                        let cap_radius = CornerRadius::same(5);
                                        let bp = ui.painter();
                                        let clipped = bp.with_clip_rect(bar_rect);
                                        let split_x =
                                            bar_rect.min.x + bar_rect.width() * final_ratio;
                                        clipped.rect_filled(
                                            bar_rect,
                                            cap_radius,
                                            Color32::from_rgb(0xde, 0xb0, 0x32),
                                        );
                                        clipped.rect_filled(
                                            Rect::from_min_max(
                                                bar_rect.min,
                                                pos2(split_x, bar_rect.max.y),
                                            ),
                                            cap_radius,
                                            Color32::from_rgb(0x4e, 0xa6, 0x7a),
                                        );
                                        // Crisp 1.5px #161618 vertical seam
                                        clipped.line_segment(
                                            [
                                                pos2(split_x, bar_rect.min.y),
                                                pos2(split_x, bar_rect.max.y),
                                            ],
                                            Stroke::new(1.5_f32, Color32::from_rgb(0x16, 0x16, 0x18)),
                                        );
                                        if exceeds_free {
                                            bp.rect_stroke(
                                                bar_rect,
                                                cap_radius,
                                                Stroke::new(
                                                    1.5_f32,
                                                    Color32::from_rgb(0x96, 0x44, 0x3a),
                                                ),
                                                egui::StrokeKind::Outside,
                                            );
                                        }

                                        ui.add_space(6.0);
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing.x = 6.0;
                                            ui.label(
                                                RichText::new(format!(
                                                    "Final after cleanup: {} · Temporary staging: {} · ",
                                                    format_bytes(estimated_unpacked),
                                                    format_bytes(temp_overhead),
                                                ))
                                                .size(11.0)
                                                .color(theme::TEXT_MUTED),
                                            );
                                            ui.label(
                                                RichText::new(format!("Free: {free_space}"))
                                                    .size(11.0)
                                                    .color(if exceeds_free {
                                                        Color32::from_rgb(0x96, 0x44, 0x3a)
                                                    } else {
                                                        theme::TEXT_MUTED
                                                    }),
                                            );
                                        });
                                    });
                            });

                            strip.empty();

                            // Right Pane: Selectable Language & Optional Packs Only
                            strip.cell(|ui| {
                                let right_w = ui.available_width();
                                Frame::new()
                                    .fill(theme::INSET_BG)
                                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                                    .corner_radius(theme::RADIUS_CONTROL)
                                    .inner_margin(Margin::same(12))
                                    .show(ui, |ui| {
                                        let inner_w = (right_w - 24.0).max(160.0);
                                        let inner_h = (body_h - 24.0).max(120.0);
                                        ui.set_width(inner_w);
                                        ui.set_height(inner_h);

                                        ui.label(
                                            RichText::new(format!(
                                                "Core installer & archive volumes ({core_count} files · {}) included automatically",
                                                format_bytes(core_bytes)
                                            ))
                                            .size(11.5)
                                            .color(theme::TEXT_MUTED),
                                        );
                                        ui.add_space(6.0);

                                        let has_optional = modal.files.iter().any(|f| {
                                            !matches!(f.category, FitGirlFileCategory::CoreRequired)
                                                && !is_mandatory_core_file(&f.relative_path)
                                        });

                                        if has_optional {
                                            let mut all_opt = modal
                                                .files
                                                .iter()
                                                .filter(|f| {
                                                    !matches!(
                                                        f.category,
                                                        FitGirlFileCategory::CoreRequired
                                                    ) && !is_mandatory_core_file(&f.relative_path)
                                                })
                                                .all(|f| f.selected);
                                            ui.horizontal(|ui| {
                                                let cb_w = (inner_w - 110.0).max(100.0);
                                                ui.allocate_ui(vec2(cb_w, 22.0), |ui| {
                                                    if widgets::checkbox(
                                                        ui,
                                                        &mut all_opt,
                                                        "Select All Languages & Optional Packs",
                                                    )
                                                    .clicked()
                                                    {
                                                        for f in &mut modal.files {
                                                            if !matches!(
                                                                f.category,
                                                                FitGirlFileCategory::CoreRequired
                                                            ) && !is_mandatory_core_file(
                                                                &f.relative_path,
                                                            ) {
                                                                f.selected = all_opt;
                                                            }
                                                        }
                                                    }
                                                });
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        ui.label(
                                                            RichText::new(format!(
                                                                "{} / {}",
                                                                format_bytes(total_selected),
                                                                format_bytes(total_all)
                                                            ))
                                                            .size(theme::FONT_CAPTION)
                                                            .color(theme::TEXT_MUTED),
                                                        );
                                                    },
                                                );
                                            });
                                        }

                                        ui.add_space(4.0);
                                        ui.separator();
                                        ui.add_space(4.0);

                                        let list_h = ui.available_height().max(80.0);
                                        ScrollArea::vertical()
                                            .id_salt("repack_files_scroll")
                                            .max_height(list_h)
                                            .auto_shrink([false, false])
                                            .show(ui, |ui| {
                                                ui.set_width(inner_w);
                                                if !has_optional {
                                                    ui.label(
                                                        RichText::new(
                                                            "No optional or language packs available",
                                                        )
                                                        .size(theme::FONT_BODY)
                                                        .color(theme::TEXT_MUTED),
                                                    );
                                                    return;
                                                }
                                                ui.vertical(|ui| {
                                                    ui.spacing_mut().item_spacing.y = 4.0;
                                                    for f in &mut modal.files {
                                                        if matches!(
                                                            f.category,
                                                            FitGirlFileCategory::CoreRequired
                                                        ) || is_mandatory_core_file(
                                                            &f.relative_path,
                                                        ) {
                                                            continue;
                                                        }
                                                        let display_name = match &f.category {
                                                            FitGirlFileCategory::Language {
                                                                label,
                                                                ..
                                                            } => format!("Language: {label}"),
                                                            FitGirlFileCategory::Optional {
                                                                label,
                                                                ..
                                                            } => format!("Optional: {label}"),
                                                            FitGirlFileCategory::CoreRequired => {
                                                                continue;
                                                            }
                                                        };
                                                        ui.horizontal(|ui| {
                                                            let size_str =
                                                                format_bytes(f.size_bytes);
                                                            let name_w =
                                                                (inner_w - 76.0).max(90.0);
                                                            ui.allocate_ui(
                                                                vec2(name_w, 22.0),
                                                                |ui| {
                                                                    widgets::checkbox(
                                                                        ui,
                                                                        &mut f.selected,
                                                                        &display_name,
                                                                    );
                                                                },
                                                            );
                                                            ui.with_layout(
                                                                Layout::right_to_left(
                                                                    Align::Center,
                                                                ),
                                                                |ui| {
                                                                    ui.label(
                                                                        RichText::new(size_str)
                                                                            .size(
                                                                                theme::FONT_CAPTION,
                                                                            )
                                                                            .color(
                                                                                theme::TEXT_MUTED,
                                                                            ),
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

                // Centered Footer Buttons (Cancel 104x34 + 12px gap + Install 120x34)
                ui.add_space(4.0);
                ui.separator();
                ui.add_space(2.0);
                let can_install =
                    !resolved.verification.has_warning() || modal.unverified_acknowledged;
                let total_btns_w = 104.0 + 12.0 + 120.0;
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), 36.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        let pad = ((ui.available_width() - total_btns_w) * 0.5).max(0.0);
                        ui.add_space(pad);
                        ui.spacing_mut().item_spacing.x = 12.0;
                        if widgets::secondary_button(ui, None, "Cancel", Some(104.0), 34.0)
                            .clicked()
                        {
                            keep_open = false;
                        }
                        ui.add_enabled_ui(can_install, |ui| {
                            if widgets::primary_button(
                                ui,
                                Some(icons::DOWNLOAD_SIMPLE),
                                "Install",
                                Some(120.0),
                                34.0,
                            )
                            .clicked()
                            {
                                trigger_install = true;
                            }
                        });
                    },
                );
            }
        });

    if let Some(uri) = trigger_resolve {
        app.send_cmd(BackendCommand::ResolveRepack { source_uri: uri });
    }
    if trigger_install && let Some(resolved) = &modal.resolved {
        let ram_decision = evaluate_system_ram_cap(modal.ram_cap_mode);
        let selected_files: Vec<usize> = modal
            .files
            .iter()
            .filter(|f| f.selected)
            .map(|f| f.index)
            .collect();
        #[cfg(target_os = "windows")]
        let ask_defender =
            app.settings.defender_prompt_mode == DefenderPromptMode::AskBeforeRepackInstalls;
        #[cfg(not(target_os = "windows"))]
        let ask_defender = false;

        if ask_defender {
            #[cfg(target_os = "windows")]
            {
                app.defender_consent = Some(crate::app::DefenderConsentState {
                    title: resolved.title.clone(),
                    source_uri: modal.source_input.trim().to_string(),
                    staging_dir: modal.staging_dir.clone(),
                    install_dir: modal.install_dir.clone(),
                    auto_cleanup: modal.use_temp_staging,
                    ram_cap_mb: ram_decision.effective_mb,
                    selected_files,
                });
            }
        } else {
            app.send_cmd(BackendCommand::StartInstall {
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
    }
    if keep_open {
        app.preflight = Some(modal);
    }
}

fn styled_input_box(
    ui: &mut egui::Ui,
    width: f32,
    height: f32,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    ui.painter().rect(
        rect,
        CornerRadius::same(8),
        Color32::from_rgb(0x16, 0x17, 0x1a),
        Stroke::new(1.0_f32, Color32::from_rgb(0x2e, 0x30, 0x36)),
        StrokeKind::Inside,
    );
    let inner = rect.shrink2(vec2(8.0, 1.0));
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::left_to_right(Align::Center)),
        add_contents,
    );
}
