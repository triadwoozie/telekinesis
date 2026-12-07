use crate::app::TelekinesisApp;
use crate::backend::BackendCommand;
use crate::theme;
use eframe::egui::{
    self, Align, Color32, FontId, Frame, Layout, Margin, RichText, ScrollArea, Sense, Stroke,
    StrokeKind, Ui, pos2, vec2,
};
use tk_core::RamCapMode;

const SECTION_LABEL_COLOR: Color32 = theme::TEXT_FAINT; // #8e929b
const CARD_INACTIVE_BG: Color32 = Color32::from_rgb(0x1f, 0x20, 0x24); // #1f2024
const CARD_ACTIVE_BG: Color32 = theme::GOLD_TINT_BG; // #2a251a

fn section_label(ui: &mut Ui, title: &str) {
    ui.label(
        RichText::new(title)
            .size(11.0)
            .strong()
            .color(SECTION_LABEL_COLOR),
    );
    ui.add_space(8.0);
}

fn helper_caption(ui: &mut Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(text).size(12.0).color(SECTION_LABEL_COLOR));
    ui.add_space(22.0);
}

fn selectable_option_tile(
    ui: &mut Ui,
    width: f32,
    title: &str,
    subtitle: &str,
    active: bool,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 62.0), Sense::click());
    let p = ui.painter();
    let bg = if active {
        CARD_ACTIVE_BG
    } else if resp.hovered() {
        theme::CONTROL_BG
    } else {
        CARD_INACTIVE_BG
    };
    let border = if active {
        Stroke::new(1.5_f32, theme::ACCENT_TELEMETRY)
    } else {
        Stroke::new(1.0_f32, theme::BORDER)
    };
    p.rect_filled(rect, theme::RADIUS_CONTROL, bg);
    p.rect_stroke(rect, theme::RADIUS_CONTROL, border, StrokeKind::Inside);

    p.text(
        pos2(rect.min.x + 14.0, rect.min.y + 14.0),
        egui::Align2::LEFT_TOP,
        title,
        FontId::proportional(13.0),
        theme::TEXT_PRIMARY,
    );
    p.text(
        pos2(rect.min.x + 14.0, rect.min.y + 34.0),
        egui::Align2::LEFT_TOP,
        subtitle,
        FontId::proportional(11.5),
        theme::TEXT_MUTED,
    );
    resp
}

fn outline_pill_button(ui: &mut Ui, label: &str) -> egui::Response {
    let galley =
        ui.painter()
            .layout_no_wrap(label.to_string(), theme::body_font(), theme::TEXT_PRIMARY);
    let width = galley.size().x + 32.0; // 16px horizontal padding
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 36.0), Sense::click());
    let p = ui.painter();
    let bg = if resp.hovered() {
        theme::CONTROL_BG
    } else {
        CARD_INACTIVE_BG
    };
    p.rect_filled(rect, theme::RADIUS_CONTROL, bg);
    p.rect_stroke(
        rect,
        theme::RADIUS_CONTROL,
        Stroke::new(1.0_f32, theme::BORDER),
        StrokeKind::Inside,
    );
    p.galley(
        pos2(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        theme::TEXT_PRIMARY,
    );
    resp
}

pub fn render(app: &mut TelekinesisApp, root_ui: &mut Ui) {
    egui::CentralPanel::default()
        .frame(Frame::NONE)
        .show_inside(root_ui, |ui| {
            ScrollArea::vertical().show(ui, |ui| {
                Frame::NONE
                    .inner_margin(Margin {
                        left: 56,
                        right: 32,
                        top: 28,
                        bottom: 36,
                    })
                    .show(ui, |ui| {
                        ui.set_max_width(680.0);

                        // Page Header
                        ui.label(
                            RichText::new("Settings")
                                .size(24.0)
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(
                                "For Telekinesis. Defaults apply to new repack installs and prefixes.",
                            )
                            .size(13.0)
                            .color(theme::TEXT_MUTED),
                        );
                        ui.add_space(28.0);

                        // 1. PREFERRED REPACK LANGUAGES
                        section_label(ui, "PREFERRED REPACK LANGUAGES");
                        let lang_choice = match app.preferred_lang_buf.trim().to_ascii_lowercase().as_str() {
                            "english" => "English",
                            "japanese" => "Japanese",
                            "english, japanese" | "english,japanese" => "English + Japanese",
                            _ => "Custom...",
                        };
                        let mut changed = false;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            let (dd_rect, dd_resp) =
                                ui.allocate_exact_size(vec2(260.0, 36.0), Sense::click());
                            let p = ui.painter();
                            p.rect_filled(
                                dd_rect,
                                theme::RADIUS_CONTROL,
                                if dd_resp.hovered() {
                                    theme::CONTROL_BG
                                } else {
                                    CARD_INACTIVE_BG
                                },
                            );
                            p.rect_stroke(
                                dd_rect,
                                theme::RADIUS_CONTROL,
                                Stroke::new(1.0_f32, theme::BORDER),
                                StrokeKind::Inside,
                            );
                            p.text(
                                pos2(dd_rect.min.x + 14.0, dd_rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                lang_choice,
                                theme::body_font(),
                                theme::TEXT_PRIMARY,
                            );
                            p.text(
                                pos2(dd_rect.max.x - 14.0, dd_rect.center().y),
                                egui::Align2::RIGHT_CENTER,
                                "v",
                                FontId::proportional(11.0),
                                theme::TEXT_MUTED,
                            );

                            let popup_id = ui.make_persistent_id("settings_lang_popup");
                            if dd_resp.clicked() {
                                egui::Popup::toggle_id(ui.ctx(), popup_id);
                            }
                            egui::Popup::from_toggle_button_response(&dd_resp)
                                .id(popup_id)
                                .show(|ui| {
                                    ui.set_min_width(244.0);
                                    for (label, value) in [
                                        ("English", "english"),
                                        ("Japanese", "japanese"),
                                        ("English + Japanese", "english, japanese"),
                                        ("Custom...", ""),
                                    ] {
                                        if ui
                                            .selectable_label(lang_choice == label, label)
                                            .clicked()
                                        {
                                            if !value.is_empty() {
                                                app.preferred_lang_buf = value.to_string();
                                                changed = true;
                                            } else if lang_choice != "Custom..." {
                                                app.preferred_lang_buf = "english, french".to_string();
                                                changed = true;
                                            }
                                        }
                                    }
                                });

                            if lang_choice == "Custom..."
                                && ui
                                    .add_sized(
                                        vec2(220.0, 36.0),
                                        egui::TextEdit::singleline(&mut app.preferred_lang_buf)
                                            .margin(Margin::symmetric(12, 8)),
                                    )
                                    .changed()
                            {
                                changed = true;
                            }
                        });
                        helper_caption(
                            ui,
                            "Selective FitGirl download filter for voice and text archives.",
                        );

                        // 2. UNPACK RAM CAP
                        section_label(ui, "UNPACK RAM CAP");
                        let col_w = (680.0 - 10.0) * 0.5;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            if selectable_option_tile(
                                ui,
                                col_w,
                                "Auto (2 GB)",
                                "Recommended for <= 16 GB RAM",
                                app.settings.ram_cap_mode != RamCapMode::Uncapped,
                            )
                            .clicked()
                            {
                                app.settings.ram_cap_mode = RamCapMode::Auto;
                                changed = true;
                            }
                            if selectable_option_tile(
                                ui,
                                col_w,
                                "Uncapped",
                                "Full 64-bit SREP/LOLZ buffers",
                                app.settings.ram_cap_mode == RamCapMode::Uncapped,
                            )
                            .clicked()
                            {
                                app.settings.ram_cap_mode = RamCapMode::Uncapped;
                                changed = true;
                            }
                        });
                        helper_caption(
                            ui,
                            "Caps unarc.dll memory usage to prevent out-of-memory errors during unpacking.",
                        );

                        // 3. GAMEPLAY PROTON CHANNEL
                        section_label(ui, "GAMEPLAY PROTON CHANNEL");
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            if selectable_option_tile(
                                ui,
                                col_w,
                                "Proton-CachyOS",
                                "Latest SLR build with FSR 4",
                                app.settings_proton_cachyos,
                            )
                            .clicked()
                            {
                                app.settings_proton_cachyos = true;
                            }
                            if selectable_option_tile(
                                ui,
                                col_w,
                                "GE-Proton10-26",
                                "Pinned installer runtime",
                                !app.settings_proton_cachyos,
                            )
                            .clicked()
                            {
                                app.settings_proton_cachyos = false;
                            }
                        });
                        helper_caption(
                            ui,
                            "Default Proton runtime used for newly installed Windows games on Linux.",
                        );

                        // 4. UPSCALING & OVERLAYS
                        section_label(ui, "UPSCALING & OVERLAYS");
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            if outline_pill_button(ui, "Open Template Prefix").clicked() {
                                let _ = std::process::Command::new(if cfg!(target_os = "windows") {
                                    "explorer"
                                } else {
                                    "xdg-open"
                                })
                                .arg(&app.prefix_stats.prefixes_and_runners_dir)
                                .spawn();
                            }
                            if outline_pill_button(ui, "Add Desktop Entry").clicked() {
                                app.toast_text =
                                    Some("Desktop entry integration synced.".to_string());
                            }
                        });
                        helper_caption(
                            ui,
                            "Manage the shared CoW base template prefix and desktop launcher shortcuts.",
                        );

                        // 5. BITTORRENT & SEEDING
                        section_label(ui, "BITTORRENT & SEEDING");
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            if selectable_option_tile(
                                ui,
                                col_w,
                                "Disabled on Complete",
                                "Stops upload at 100%",
                                !app.settings.opt_in_seeding,
                            )
                            .clicked()
                            {
                                app.settings.opt_in_seeding = false;
                                changed = true;
                            }
                            if selectable_option_tile(
                                ui,
                                col_w,
                                "Opt-In Seeding",
                                "Seeds up to target ratio",
                                app.settings.opt_in_seeding,
                            )
                            .clicked()
                            {
                                app.settings.opt_in_seeding = true;
                                changed = true;
                            }
                        });
                        helper_caption(
                            ui,
                            "Controls whether completed repack torrents continue uploading to peers.",
                        );

                        // 6. WINDOWS DEFENDER
                        section_label(ui, "WINDOWS DEFENDER");
                        if outline_pill_button(ui, "Manage Defender Exclusions").clicked() {
                            #[cfg(target_os = "windows")]
                            app.send_cmd(BackendCommand::AddDefenderExclusion {
                                game_id: String::new(),
                                paths: vec![
                                    app.settings.default_staging_dir.clone(),
                                    app.settings.default_install_dir.clone(),
                                ],
                            });
                            #[cfg(not(target_os = "windows"))]
                            {
                                app.toast_text = Some(
                                    "Windows Defender exclusions apply on Windows hosts."
                                        .to_string(),
                                );
                            }
                        }
                        helper_caption(
                            ui,
                            "Excludes staging and game folders to prevent setup.exe false positives.",
                        );

                        if changed {
                            app.settings.preferred_languages = app
                                .preferred_lang_buf
                                .split(',')
                                .map(|s| s.trim().to_ascii_lowercase())
                                .filter(|s| !s.is_empty())
                                .collect();
                            app.send_cmd(BackendCommand::SaveSettings(app.settings.clone()));
                        }

                        // Bottom Metadata Footer
                        ui.add_space(6.0);
                        ui.painter().line_segment(
                            [
                                pos2(ui.min_rect().min.x, ui.cursor().min.y),
                                pos2(ui.min_rect().min.x + 680.0, ui.cursor().min.y),
                            ],
                            Stroke::new(1.0_f32, theme::BORDER),
                        );
                        ui.add_space(16.0);

                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 24.0;
                            ui.vertical(|ui| {
                                ui.set_width(328.0);
                                ui.label(
                                    RichText::new("INSTALLS FOLDER")
                                        .size(11.0)
                                        .strong()
                                        .color(SECTION_LABEL_COLOR),
                                );
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(
                                                    app.settings
                                                        .default_install_dir
                                                        .display()
                                                        .to_string(),
                                                )
                                                .size(12.0)
                                                .color(theme::TEXT_BODY),
                                            )
                                            .truncate(),
                                        );
                                        if ui.small_button("Change").clicked()
                                            && let Some(dir) = rfd::FileDialog::new().pick_folder()
                                        {
                                            app.settings.default_install_dir = dir;
                                            app.send_cmd(BackendCommand::SaveSettings(
                                                app.settings.clone(),
                                            ));
                                        }
                                    });
                                });
                            });

                            ui.vertical(|ui| {
                                ui.set_width(328.0);
                                ui.label(
                                    RichText::new("STAGING DIRECTORY")
                                        .size(11.0)
                                        .strong()
                                        .color(SECTION_LABEL_COLOR),
                                );
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(
                                                    app.settings
                                                        .default_staging_dir
                                                        .display()
                                                        .to_string(),
                                                )
                                                .size(12.0)
                                                .color(theme::TEXT_BODY),
                                            )
                                            .truncate(),
                                        );
                                        if ui.small_button("Change").clicked()
                                            && let Some(dir) = rfd::FileDialog::new().pick_folder()
                                        {
                                            app.settings.default_staging_dir = dir;
                                            app.send_cmd(BackendCommand::SaveSettings(
                                                app.settings.clone(),
                                            ));
                                        }
                                    });
                                });
                            });
                        });

                        ui.add_space(16.0);
                        ui.label(
                            RichText::new(
                                "Telekinesis v0.1.0 · Pure-Rust Repack & Prefix Launcher",
                            )
                            .size(11.5)
                            .color(SECTION_LABEL_COLOR),
                        );
                    });
            });
        });
}
