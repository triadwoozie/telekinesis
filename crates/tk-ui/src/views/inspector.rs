use crate::app::TelekinesisApp;
use crate::backend::BackendCommand;
use crate::views::install_modal::{BrowseTarget, spawn_async_browse};
use crate::{icons, theme, widgets};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Frame, Label, Layout, Margin, Rect, RichText,
    Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};
#[cfg(target_os = "linux")]
use tk_core::Fsr4Mode;
use tk_core::{GamePlatform, InstallOrigin};

pub fn render_inspector_tab(app: &mut TelekinesisApp, ctx: &egui::Context, ui: &mut Ui) {
    ui.set_max_width(ui.available_width());

    let Some(selected_id) = app.inspector_game_id.clone() else {
        ui.add_space(20.0);
        ui.add(
            Label::new(
                RichText::new("Select a game card to inspect its Proton runner, FSR 4 flags, Wine dependencies, and CoW snapshots.")
                    .size(theme::FONT_BODY)
                    .color(theme::TEXT_MUTED),
            )
            .wrap(),
        );
        return;
    };

    let Some(mut game) = app.games.iter().find(|g| g.game_id == selected_id).cloned() else {
        return;
    };

    if let Some(hero) = app.load_hero_texture(ctx, &game) {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 92.0), Sense::hover());
        egui::Image::new((hero.id(), rect.size()))
            .corner_radius(theme::RADIUS_INSET)
            .paint_at(ui, rect);
        ui.painter().rect_stroke(
            rect,
            theme::RADIUS_INSET,
            Stroke::new(1.0_f32, theme::BORDER),
            StrokeKind::Inside,
        );
        ui.add_space(8.0);
    }

    // Wrap title strictly within available_width (18px SemiBold #f0ede6, clamped visually to 2 lines)
    // with a vector star favorite toggle on the right.
    let star_btn_w = 24.0;
    let title_w = (ui.available_width() - star_btn_w - 8.0).max(80.0);
    let title_text = clamp_to_two_lines(ui, &game.title, 18.0, title_w);
    let mut fav = app.favorites.contains(&game.game_id);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.allocate_ui(vec2(title_w, 0.0), |ui| {
            ui.add(
                Label::new(
                    RichText::new(title_text)
                        .size(18.0)
                        .strong()
                        .color(theme::TEXT_PRIMARY),
                )
                .wrap(),
            );
        });
        let (star_rect, star_resp) =
            ui.allocate_exact_size(vec2(star_btn_w, star_btn_w), Sense::click());
        let star_col = if fav {
            Color32::from_rgb(0xde, 0xb0, 0x32)
        } else if star_resp.hovered() {
            Color32::from_rgb(0xf0, 0xed, 0xe6)
        } else {
            Color32::from_rgb(0xb4, 0xb4, 0xbc)
        };
        icons::paint_star_icon(ui.painter(), star_rect.center(), 7.5, fav, star_col);
        if star_resp
            .on_hover_text(if fav {
                "Remove from Favorites"
            } else {
                "Add to Favorites"
            })
            .clicked()
        {
            fav = !fav;
            if fav {
                app.favorites.insert(game.game_id.clone());
            } else {
                app.favorites.remove(&game.game_id);
            }
        }
    });

    let row_w = ui.available_width();
    ui.allocate_ui_with_layout(
        vec2(row_w, 22.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let meta_text = format!(
                "v{} · AppID {} · {}",
                game.file_version.as_deref().unwrap_or("1.0"),
                game.steam_app_id
                    .map(|id| id.to_string())
                    .unwrap_or_else(|| "Local".to_string()),
                tk_core::format_playtime(game.playtime_seconds)
            );
            let badge_label = if game.platform == GamePlatform::LinuxNative {
                "Native"
            } else if !game.runner_id.trim().is_empty() {
                game.runner_id.as_str()
            } else {
                "Proton-CachyOS"
            };
            let badge_font = egui::FontId::proportional(11.5);
            let badge_galley = ui.painter().layout_no_wrap(
                badge_label.to_string(),
                badge_font,
                theme::BADGE_OK_FG,
            );
            let pill_w = badge_galley.size().x + 16.0;
            let max_meta_w = (row_w - pill_w - 10.0).max(60.0);

            ui.allocate_ui_with_layout(
                vec2(max_meta_w, 22.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.add(
                        Label::new(
                            RichText::new(meta_text)
                                .size(theme::FONT_CAPTION)
                                .color(theme::TEXT_MUTED),
                        )
                        .truncate(),
                    );
                },
            );

            let (pill_rect, _) = ui.allocate_exact_size(vec2(pill_w, 20.0), Sense::hover());
            let (bg, fg) = if game.platform == GamePlatform::LinuxNative {
                (theme::BADGE_OK_BG, theme::BADGE_OK_FG)
            } else if game.install_origin == InstallOrigin::Steam {
                (
                    Color32::from_rgb(0x25, 0x22, 0x16),
                    Color32::from_rgb(0xde, 0xb0, 0x32),
                )
            } else {
                (theme::CONTROL_BG, theme::TEXT_BODY)
            };
            ui.painter()
                .rect_filled(pill_rect, egui::CornerRadius::same(10), bg);
            ui.painter().text(
                pill_rect.center(),
                egui::Align2::CENTER_CENTER,
                badge_label,
                egui::FontId::proportional(11.5),
                fg,
            );
        },
    );
    ui.add_space(10.0);

    let is_running = app.running_ids.contains(&game.game_id);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let secondary_w = 30.0;
        let play_w = (ui.available_width() - secondary_w - 8.0).max(80.0);
        if is_running {
            if stop_game_button(ui, play_w, 32.0).clicked() {
                app.send_cmd(BackendCommand::StopGame {
                    game_id: game.game_id.clone(),
                });
            }
        } else if widgets::primary_button(ui, Some(icons::PLAY), "Play", Some(play_w), 32.0)
            .clicked()
        {
            app.send_cmd(BackendCommand::LaunchGame {
                game_id: game.game_id.clone(),
            });
        }
        if widgets::icon_button(
            ui,
            vec2(secondary_w, 32.0),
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
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let has_cover = game.cover_path.is_some();
        let edit_w = if has_cover {
            (ui.available_width() - 68.0 - 6.0).max(100.0)
        } else {
            ui.available_width()
        };
        if widgets::secondary_button(
            ui,
            Some(icons::PACKAGE),
            "Set Custom Cover Art...",
            Some(edit_w),
            26.0,
        )
        .clicked()
            && let Some(path) = rfd::FileDialog::new()
                .add_filter("Images", &["png", "jpg", "jpeg", "webp"])
                .pick_file()
        {
            game.cover_path = Some(path.clone());
            if let Some(g_mut) = app.games.iter_mut().find(|g| g.game_id == game.game_id) {
                g_mut.cover_path = Some(path);
            }
            app.send_cmd(BackendCommand::UpdateGameConfig(game.clone()));
        }
        if has_cover && widgets::secondary_button(ui, None, "Reset", Some(68.0), 26.0).clicked() {
            game.cover_path = None;
            if let Some(g_mut) = app.games.iter_mut().find(|g| g.game_id == game.game_id) {
                g_mut.cover_path = None;
            }
            app.send_cmd(BackendCommand::UpdateGameConfig(game.clone()));
        }
    });

    ui.add_space(10.0);
    section_card(ui, |ui| {
        ui.label(
            RichText::new("CONFIG")
                .size(11.0)
                .strong()
                .color(theme::TEXT_FAINT),
        );
        ui.add_space(6.0);

        // Executable Row (34px) + 76x34 Browse
        ui.label(
            RichText::new("Executable")
                .size(11.5)
                .color(theme::TEXT_MUTED),
        );
        ui.add_space(3.0);
        let exe_display = if game.exe_path.as_os_str().is_empty() {
            if game.install_origin == InstallOrigin::Steam {
                "Steam URI Launch (steam://rungameid/...)".to_string()
            } else {
                "Unset".to_string()
            }
        } else {
            game.exe_path.to_string_lossy().to_string()
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let box_w = (ui.available_width() - 82.0).max(100.0);
            let (rect, resp) = ui.allocate_exact_size(vec2(box_w, 34.0), Sense::hover());
            ui.painter().rect(
                rect,
                CornerRadius::same(8),
                Color32::from_rgb(0x16, 0x17, 0x1a),
                Stroke::new(1.0_f32, Color32::from_rgb(0x2e, 0x30, 0x36)),
                StrokeKind::Inside,
            );
            let inner = rect.shrink2(vec2(10.0, 2.0));
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(inner)
                    .layout(Layout::left_to_right(Align::Center)),
                |ui| {
                    ui.add(
                        Label::new(
                            RichText::new(&exe_display)
                                .size(11.5)
                                .color(theme::TEXT_BODY),
                        )
                        .truncate(),
                    );
                },
            );
            resp.on_hover_text(&exe_display);
            if widgets::secondary_button(ui, None, "Browse", Some(76.0), 34.0).clicked() {
                spawn_async_browse(
                    &app.backend.rt_handle,
                    ctx.clone(),
                    app.browse_tx.clone(),
                    BrowseTarget::InspectorExe(game.game_id.clone()),
                );
            }
        });

        ui.add_space(8.0);
        // Working Directory Row (34px) + 76x34 Browse
        ui.label(
            RichText::new("Working Directory")
                .size(11.5)
                .color(theme::TEXT_MUTED),
        );
        ui.add_space(3.0);
        let wd_display = game
            .working_dir
            .as_deref()
            .filter(|p| !p.as_os_str().is_empty())
            .or_else(|| game.exe_path.parent().filter(|p| !p.as_os_str().is_empty()))
            .unwrap_or(&game.install_dir)
            .to_string_lossy()
            .to_string();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let box_w = (ui.available_width() - 82.0).max(100.0);
            let (rect, resp) = ui.allocate_exact_size(vec2(box_w, 34.0), Sense::hover());
            ui.painter().rect(
                rect,
                CornerRadius::same(8),
                Color32::from_rgb(0x16, 0x17, 0x1a),
                Stroke::new(1.0_f32, Color32::from_rgb(0x2e, 0x30, 0x36)),
                StrokeKind::Inside,
            );
            let inner = rect.shrink2(vec2(10.0, 2.0));
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(inner)
                    .layout(Layout::left_to_right(Align::Center)),
                |ui| {
                    ui.add(
                        Label::new(
                            RichText::new(&wd_display)
                                .size(11.5)
                                .color(theme::TEXT_BODY),
                        )
                        .truncate(),
                    );
                },
            );
            resp.on_hover_text(&wd_display);
            if widgets::secondary_button(ui, None, "Browse", Some(76.0), 34.0).clicked() {
                spawn_async_browse(
                    &app.backend.rt_handle,
                    ctx.clone(),
                    app.browse_tx.clone(),
                    BrowseTarget::InspectorWorkDir(game.game_id.clone()),
                );
            }
        });

        ui.add_space(8.0);
        // Steam AppID Row (34px)
        ui.label(
            RichText::new("Steam AppID")
                .size(11.5)
                .color(theme::TEXT_MUTED),
        );
        ui.add_space(3.0);
        let cur_appid = game
            .steam_app_id
            .map(|id| id.to_string())
            .unwrap_or_default();
        if let Some(new_appid_str) = config_text_input(
            ui,
            &format!("insp_appid_{}", game.game_id),
            &cur_appid,
            "Unset (Local)",
            ui.available_width(),
        ) {
            let parsed = tk_core::steam_import::parse_steam_appid(&new_appid_str);
            game.steam_app_id = parsed;
            if let Some(g_mut) = app.games.iter_mut().find(|g| g.game_id == game.game_id) {
                g_mut.steam_app_id = parsed;
            }
            app.send_cmd(BackendCommand::UpdateGameConfig(game.clone()));
            if let Some(aid) = parsed {
                app.send_cmd(BackendCommand::RefreshGameSteamArt {
                    game_id: game.game_id.clone(),
                    app_id: aid,
                });
            }
        }

        ui.add_space(8.0);
        // Launch Arguments Row (34px)
        ui.label(
            RichText::new("Launch Arguments")
                .size(11.5)
                .color(theme::TEXT_MUTED),
        );
        ui.add_space(3.0);
        if let Some(new_args) = config_text_input(
            ui,
            &format!("insp_args_{}", game.game_id),
            &game.launch_args,
            "-dx11 --launcher-skip",
            ui.available_width(),
        ) {
            game.launch_args = new_args.clone();
            if let Some(g_mut) = app.games.iter_mut().find(|g| g.game_id == game.game_id) {
                g_mut.launch_args = new_args;
            }
            app.send_cmd(BackendCommand::UpdateGameConfig(game.clone()));
        }
    });

    #[cfg(target_os = "linux")]
    if game.platform == GamePlatform::WindowsProton {
        ui.add_space(10.0);
        section_card(ui, |ui| {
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
                    for r in &app.runners {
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
                if widgets::toggle_switch(ui, &mut game.fsr4_indicator, "FSR 4 Indicator").clicked()
                {
                    changed = true;
                }
            }
            if changed {
                app.send_cmd(BackendCommand::UpdateGameConfig(game.clone()));
            }
        });
    }

    #[cfg(target_os = "linux")]
    {
        ui.add_space(10.0);
        section_card(ui, |ui| {
            ui.label(
                RichText::new("GAMESCOPE & MANGOHUD")
                    .size(11.0)
                    .strong()
                    .color(theme::TEXT_FAINT),
            );
            ui.add_space(6.0);
            let mut changed = false;
            if widgets::toggle_switch(ui, &mut game.gamescope_enabled, "Gamescope").clicked() {
                changed = true;
            }
            if game.gamescope_enabled
                && ui
                    .add_sized(
                        vec2(ui.available_width(), 28.0),
                        egui::TextEdit::singleline(&mut game.gamescope_args),
                    )
                    .changed()
            {
                changed = true;
            }
            if widgets::toggle_switch(ui, &mut game.mangohud_enabled, "MangoHud").clicked() {
                changed = true;
            }
            if widgets::toggle_switch(ui, &mut game.gamemode_enabled, "GameMode").clicked() {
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
                    egui::TextEdit::singleline(&mut game.launch_args).hint_text("--arg1 --arg2"),
                )
                .changed()
            {
                changed = true;
            }
            if !game.env_vars.is_empty() {
                ui.add_space(4.0);
                ui.add(
                    Label::new(
                        RichText::new(format!("Environment Variables: {}", game.env_vars.len()))
                            .size(11.5)
                            .color(theme::TEXT_MUTED),
                    )
                    .truncate(),
                );
            }
            if changed {
                app.send_cmd(BackendCommand::UpdateGameConfig(game.clone()));
            }
        });
    }

    #[cfg(target_os = "windows")]
    {
        ui.add_space(10.0);
        section_card(ui, |ui| {
            ui.label(
                RichText::new("LAUNCH ARGUMENTS & WORKING DIRECTORY")
                    .size(11.0)
                    .strong()
                    .color(theme::TEXT_FAINT),
            );
            ui.add_space(6.0);
            let mut changed = false;
            if ui
                .add_sized(
                    vec2(ui.available_width(), 28.0),
                    egui::TextEdit::singleline(&mut game.launch_args).hint_text("--arg1 --arg2"),
                )
                .changed()
            {
                changed = true;
            }
            ui.add_space(4.0);
            ui.add(
                Label::new(
                    RichText::new(format!("Working Dir: {}", game.install_dir.display()))
                        .size(11.5)
                        .color(theme::TEXT_MUTED),
                )
                .truncate(),
            );
            if changed {
                app.send_cmd(BackendCommand::UpdateGameConfig(game.clone()));
            }
        });
    }

    #[cfg(target_os = "windows")]
    {
        ui.add_space(10.0);
        let is_excluded = app.defender_exclusions.iter().any(|e| {
            game.install_dir.starts_with(&e.target_path) || e.target_path == game.install_dir
        }) || app
            .defender_cache
            .get(&game.game_id)
            .is_some_and(|d| d.path_excluded);
        section_card(ui, |ui| {
            ui.label(
                RichText::new("WINDOWS DEFENDER")
                    .size(11.0)
                    .strong()
                    .color(theme::TEXT_FAINT),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if is_excluded {
                    widgets::status_pill(ui, "Excluded", theme::BADGE_OK_BG, theme::BADGE_OK_FG);
                } else {
                    widgets::status_pill(ui, "Not Excluded", theme::CONTROL_BG, theme::TEXT_MUTED);
                }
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
                    app.send_cmd(BackendCommand::SetDefenderExclusion {
                        game_id: game.game_id.clone(),
                        path: game.install_dir.clone(),
                        exclude: !is_excluded,
                    });
                }
            });

            if let Some(alert) = app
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
                        ui.set_max_width(ui.available_width());
                        ui.vertical(|ui| {
                            ui.add(
                                Label::new(
                                    RichText::new(format!(
                                        "Quarantined: {}",
                                        alert.file_path.display()
                                    ))
                                    .size(11.5)
                                    .color(theme::TEXT_PRIMARY),
                                )
                                .truncate(),
                            );
                            ui.add_space(6.0);
                            if widgets::primary_button(ui, None, "Restore & Exclude", None, 26.0)
                                .clicked()
                            {
                                app.send_cmd(BackendCommand::RestoreQuarantine {
                                    game_id: game.game_id.clone(),
                                    threat_name: alert.threat_name,
                                    file_path: alert.file_path,
                                });
                            }
                        });
                    });
            }
        });
    }

    #[cfg(target_os = "linux")]
    if game.platform == GamePlatform::WindowsProton {
        ui.add_space(10.0);
        section_card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("CPUID / HYPERVISOR BYPASS")
                        .size(11.0)
                        .strong()
                        .color(theme::TEXT_FAINT),
                );
                if game.linuwux_config.enabled {
                    let ready = app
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
                if let Some(ref audit) = app.cpuid_audit {
                    ui.horizontal_wrapped(|ui| {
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
                            && widgets::secondary_button(ui, None, "Disable UMIP...", None, 24.0)
                                .clicked()
                        {
                            app.umip_modal_open = true;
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
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("INI Config: AutoLoad=false")
                            .size(11.5)
                            .color(theme::TEXT_MUTED),
                    );
                    if widgets::secondary_button(ui, None, "Re-patch .ini", None, 24.0).clicked() {
                        app.send_cmd(BackendCommand::RepatchLinuwuxIni {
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
                ui.add(
                    Label::new(
                        RichText::new(
                            "Assassin's Creed Mirage only — changing after prefix creation invalidates tokens.",
                        )
                        .size(11.0)
                        .color(theme::TEXT_MUTED),
                    )
                    .wrap(),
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
                app.send_cmd(BackendCommand::UpdateGameConfig(game.clone()));
            }
        });
    }

    #[cfg(target_os = "linux")]
    if game.platform == GamePlatform::WindowsProton {
        ui.add_space(10.0);
        let deps = app
            .deps_cache
            .get(&game.game_id)
            .cloned()
            .unwrap_or_default();
        section_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("DEPENDENCIES")
                            .size(11.0)
                            .strong()
                            .color(theme::TEXT_FAINT),
                    );
                    ui.label(
                        RichText::new(format!("{} installed", deps.len()))
                            .size(theme::FONT_CAPTION)
                            .color(theme::TEXT_MUTED),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::secondary_button(ui, None, "Manage", None, 26.0).clicked() {
                        app.deps_modal_game_id = Some(game.game_id.clone());
                    }
                });
            });
        });
    }

    #[cfg(target_os = "windows")]
    {
        ui.add_space(10.0);
        section_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("REDISTRIBUTABLES")
                            .size(11.0)
                            .strong()
                            .color(theme::TEXT_FAINT),
                    );
                    ui.label(
                        RichText::new("VC++ / DirectX / MSI")
                            .size(theme::FONT_CAPTION)
                            .color(theme::TEXT_MUTED),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::secondary_button(ui, None, "Run _Redist", None, 26.0).clicked() {
                        app.send_cmd(BackendCommand::RunRedistributables {
                            game_id: game.game_id.clone(),
                        });
                    }
                });
            });
        });
    }

    ui.add_space(10.0);
    let snaps = app
        .snaps_cache
        .get(&game.game_id)
        .cloned()
        .unwrap_or_default();
    section_card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("BUILD SNAPSHOTS")
                        .size(11.0)
                        .strong()
                        .color(theme::TEXT_FAINT),
                );
                ui.label(
                    RichText::new(format!("{} CoW snapshots", snaps.len()))
                        .size(theme::FONT_CAPTION)
                        .color(theme::TEXT_MUTED),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::secondary_button(ui, None, "Snapshot", None, 26.0).clicked() {
                    app.send_cmd(BackendCommand::CreateSnapshot {
                        game_id: game.game_id.clone(),
                    });
                }
            });
        });
        for s in snaps.iter().take(3) {
            ui.horizontal(|ui| {
                ui.add(
                    Label::new(
                        RichText::new(&s.version)
                            .size(theme::FONT_CAPTION)
                            .color(theme::TEXT_BODY),
                    )
                    .truncate(),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button("Rollback").clicked() {
                        app.send_cmd(BackendCommand::RestoreSnapshot {
                            game_id: game.game_id.clone(),
                            snapshot_id: s.id,
                        });
                    }
                });
            });
        }
    });

    ui.add_space(12.0);
    let confirm_open = app
        .quick_delete_confirm
        .as_ref()
        .is_some_and(|(id, _)| id == &game.game_id);
    if !confirm_open {
        let btn_w = ui.available_width();
        let (del_rect, del_resp) = ui.allocate_exact_size(vec2(btn_w, 34.0), Sense::click());
        let bg = if del_resp.hovered() {
            Color32::from_rgb(0x96, 0x44, 0x3a)
        } else {
            Color32::from_rgb(0x2a, 0x1b, 0x19)
        };
        ui.painter()
            .rect_filled(del_rect, theme::RADIUS_CONTROL, bg);
        ui.painter().rect_stroke(
            del_rect,
            theme::RADIUS_CONTROL,
            Stroke::new(1.0_f32, Color32::from_rgb(0x96, 0x44, 0x3a)),
            StrokeKind::Inside,
        );
        ui.painter().text(
            del_rect.center(),
            Align2::CENTER_CENTER,
            "Remove",
            theme::body_font(),
            theme::TEXT_PRIMARY,
        );
        if del_resp.clicked() {
            app.quick_delete_confirm = Some((game.game_id.clone(), false));
        }
    } else {
        Frame::new()
            .fill(Color32::from_rgb(0x2a, 0x1b, 0x19))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0x96, 0x44, 0x3a)))
            .corner_radius(theme::RADIUS_CONTROL)
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width());
                ui.label(
                    RichText::new("Remove from library or also delete files on disk?")
                        .size(11.5)
                        .color(theme::TEXT_PRIMARY),
                );
                ui.add_space(8.0);
                let full_w = ui.available_width();
                // 1. Remove Entry Only (#28292e, 1px #2e3036, 34px height)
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
                    app.send_cmd(BackendCommand::RemoveGameEntryOnly {
                        game_id: game.game_id.clone(),
                    });
                    app.quick_delete_confirm = None;
                    app.right_dock_open = false;
                    app.inspector_game_id = None;
                }

                ui.add_space(6.0);
                // 2. Delete Entry & Files (#96443a destructive, 34px height)
                if widgets::coral_destructive_button(ui, "Delete Entry & Files", full_w, 34.0)
                    .clicked()
                {
                    app.send_cmd(BackendCommand::QuickDeleteGame {
                        game_id: game.game_id.clone(),
                        delete_disk_files: true,
                    });
                    app.quick_delete_confirm = None;
                    app.right_dock_open = false;
                    app.inspector_game_id = None;
                }

                ui.add_space(6.0);
                if widgets::secondary_button(ui, None, "Cancel", Some(full_w), 28.0).clicked() {
                    app.quick_delete_confirm = None;
                }
            });
    }
}

pub(crate) fn stop_game_button(ui: &mut Ui, width: f32, height: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let bg = if resp.hovered() {
        Color32::from_rgb(0x96, 0x44, 0x3a)
    } else {
        Color32::from_rgb(0x2a, 0x1b, 0x19)
    };
    ui.painter().rect(
        rect,
        theme::RADIUS_CONTROL,
        bg,
        Stroke::new(1.0_f32, Color32::from_rgb(0x96, 0x44, 0x3a)),
        StrokeKind::Inside,
    );
    let icon_sz = 9.0;
    let total_w = icon_sz + 6.0 + 28.0;
    let start_x = rect.center().x - total_w * 0.5;
    let stop_sq = Rect::from_center_size(
        pos2(start_x + icon_sz * 0.5, rect.center().y),
        vec2(icon_sz, icon_sz),
    );
    ui.painter().rect_filled(
        stop_sq,
        CornerRadius::same(2),
        Color32::from_rgb(0xf0, 0xed, 0xe6),
    );
    ui.painter().text(
        pos2(start_x + icon_sz + 6.0, rect.center().y),
        Align2::LEFT_CENTER,
        "Stop",
        egui::FontId::proportional(12.5),
        Color32::from_rgb(0xf0, 0xed, 0xe6),
    );
    resp
}

fn config_text_input(
    ui: &mut Ui,
    field_key: &str,
    current: &str,
    hint: &str,
    width: f32,
) -> Option<String> {
    let id = ui.make_persistent_id(field_key);
    let mut draft = ui
        .data_mut(|data| data.get_temp::<String>(id))
        .unwrap_or_else(|| current.to_owned());

    let (rect, _) = ui.allocate_exact_size(vec2(width, 34.0), Sense::hover());
    ui.painter().rect(
        rect,
        CornerRadius::same(8),
        Color32::from_rgb(0x16, 0x17, 0x1a),
        Stroke::new(1.0_f32, Color32::from_rgb(0x2e, 0x30, 0x36)),
        StrokeKind::Inside,
    );
    let inner = rect.shrink2(vec2(8.0, 1.0));
    let response = ui
        .scope_builder(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                ui.add_sized(
                    vec2(inner.width(), 32.0),
                    egui::TextEdit::singleline(&mut draft)
                        .id(id)
                        .frame(Frame::NONE)
                        .hint_text(hint)
                        .vertical_align(Align::Center),
                )
            },
        )
        .inner
        .on_hover_text("Press Enter or click away to save");

    // Compute focus & enter BEFORE calling `ui.data_mut` so we never nest `Context` locks!
    let has_focus = response.has_focus();
    let lost_focus = response.lost_focus();
    let enter_pressed = has_focus && ui.input(|input| input.key_pressed(egui::Key::Enter));
    let commit = lost_focus || enter_pressed;

    ui.data_mut(|data| {
        if has_focus && !commit {
            data.insert_temp(id, draft.clone());
        } else {
            data.remove::<String>(id);
        }
    });
    if commit {
        response.surrender_focus();
    }
    (commit && draft != current).then_some(draft)
}

fn section_card(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    let avail = ui.available_width();
    Frame::new()
        .fill(theme::INSET_BG)
        .corner_radius(theme::RADIUS_INSET)
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_max_width((avail - 28.0).max(80.0));
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                add_contents(ui);
            });
        });
}

fn clamp_to_two_lines(ui: &Ui, text: &str, font_size: f32, max_width: f32) -> String {
    let font = egui::FontId::proportional(font_size);
    let galley = ui.painter().layout(
        text.to_string(),
        font.clone(),
        Color32::WHITE,
        max_width.max(40.0),
    );
    if galley.rows.len() <= 2 {
        return text.to_string();
    }
    let mut out = String::new();
    for ch in text.chars() {
        let mut candidate = out.clone();
        candidate.push(ch);
        candidate.push_str("...");
        let g = ui
            .painter()
            .layout(candidate, font.clone(), Color32::WHITE, max_width.max(40.0));
        if g.rows.len() > 2 {
            break;
        }
        out.push(ch);
    }
    out.push_str("...");
    out
}
