use crate::app::TelekinesisApp;
use crate::backend::BackendCommand;
use crate::{icons, theme, widgets};
use eframe::egui::{
    self, Align, Color32, FontId, Frame, Layout, RichText, ScrollArea, Sense, Stroke, StrokeKind,
    Ui, pos2, vec2,
};
#[cfg(target_os = "windows")]
use tk_core::DefenderPromptMode;
use tk_core::RamCapMode;

const SECTION_LABEL_COLOR: Color32 = theme::TEXT_FAINT; // #7d7465
const CARD_INACTIVE_BG: Color32 = theme::CARD_BG; // #1d1915
const CARD_ACTIVE_BG: Color32 = theme::GOLD_TINT_BG; // #251e14

fn section_label(ui: &mut Ui, title: &str) {
    ui.label(
        RichText::new(title)
            .size(11.0)
            .strong()
            .color(SECTION_LABEL_COLOR),
    );
    ui.add_space(6.0);
}

fn helper_caption(ui: &mut Ui, text: &str) {
    ui.add_space(5.0);
    ui.label(RichText::new(text).size(12.0).color(SECTION_LABEL_COLOR));
    ui.add_space(14.0);
}

fn selectable_option_tile(
    ui: &mut Ui,
    width: f32,
    title: &str,
    subtitle: &str,
    active: bool,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 52.0), Sense::click());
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
        pos2(rect.min.x + 12.0, rect.min.y + 10.0),
        egui::Align2::LEFT_TOP,
        title,
        FontId::proportional(13.0),
        theme::TEXT_PRIMARY,
    );
    p.text(
        pos2(rect.min.x + 12.0, rect.min.y + 28.0),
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
    let width = galley.size().x + 28.0; // 14px horizontal padding
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 32.0), Sense::click());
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
            ScrollArea::vertical()
                .id_salt("settings_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let avail_w = ui.available_width();
                    let content_w = (avail_w - 48.0).clamp(320.0, 680.0);
                    let side_pad = ((avail_w - content_w) * 0.5).max(24.0);

                    ui.add_space(20.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.add_space(side_pad);
                        ui.vertical(|ui| {
                            ui.set_width(content_w);

                            // Page Header
                            ui.label(
                                RichText::new("Settings")
                                    .size(22.0)
                                    .strong()
                                    .color(theme::TEXT_PRIMARY),
                            );
                            ui.add_space(3.0);
                            ui.label(
                                RichText::new(
                                    "For Telekinesis. Defaults apply to new repack installs and prefixes.",
                                )
                                .size(12.5)
                                .color(theme::TEXT_MUTED),
                            );
                            ui.add_space(18.0);

                            // 1. PREFERRED REPACK LANGUAGES
                            section_label(ui, "PREFERRED REPACK LANGUAGES");
                            const LANG_OPTIONS: &[(&str, &str)] = &[
                                ("English", "english"),
                                ("Japanese", "japanese"),
                                ("Russian", "russian"),
                                ("French", "french"),
                                ("German", "german"),
                                ("Spanish (Spain)", "spanish"),
                                ("Spanish (Latin America)", "spanish-latin"),
                                ("Italian", "italian"),
                                ("Portuguese (Brazil)", "portuguese-brazil"),
                                ("Korean", "korean"),
                                ("Chinese (Simplified)", "chinese-simplified"),
                                ("Chinese (Traditional)", "chinese-traditional"),
                                ("Polish", "polish"),
                                ("Arabic", "arabic"),
                                ("Turkish", "turkish"),
                                ("Ukrainian", "ukrainian"),
                            ];
                            let mut selected_codes: Vec<String> = app
                                .preferred_lang_buf
                                .split(',')
                                .map(|s| s.trim().to_ascii_lowercase())
                                .filter(|s| !s.is_empty())
                                .collect();
                            let selected_labels: Vec<&str> = LANG_OPTIONS
                                .iter()
                                .filter(|(_, code)| selected_codes.iter().any(|c| c == code))
                                .map(|(label, _)| *label)
                                .collect();
                            let lang_summary = if selected_labels.is_empty() {
                                if selected_codes.iter().any(|c| c == "all") {
                                    "All Languages".to_string()
                                } else {
                                    "Select languages...".to_string()
                                }
                            } else if selected_labels.len() <= 2 {
                                selected_labels.join(", ")
                            } else {
                                format!(
                                    "{}, {} +{} more",
                                    selected_labels[0],
                                    selected_labels[1],
                                    selected_labels.len() - 2
                                )
                            };
                            let mut changed = false;
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                let (dd_rect, dd_resp) =
                                    ui.allocate_exact_size(vec2(320.0, 32.0), Sense::click());
                                let popup_id = ui.make_persistent_id("settings_lang_popup");
                                let popup_open = egui::Popup::is_id_open(ui.ctx(), popup_id);
                                let p = ui.painter();
                                p.rect_filled(
                                    dd_rect,
                                    theme::RADIUS_CONTROL,
                                    if dd_resp.hovered() || popup_open {
                                        theme::CONTROL_BG
                                    } else {
                                        CARD_INACTIVE_BG
                                    },
                                );
                                p.rect_stroke(
                                    dd_rect,
                                    theme::RADIUS_CONTROL,
                                    Stroke::new(
                                        1.0_f32,
                                        if popup_open {
                                            Color32::from_rgb(0xde, 0xb0, 0x32)
                                        } else {
                                            theme::BORDER
                                        },
                                    ),
                                    StrokeKind::Inside,
                                );
                                p.text(
                                    pos2(dd_rect.min.x + 12.0, dd_rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    &lang_summary,
                                    theme::body_font(),
                                    theme::TEXT_PRIMARY,
                                );
                                icons::paint_chevron(
                                    p,
                                    pos2(dd_rect.max.x - 14.0, dd_rect.center().y),
                                    popup_open,
                                    if popup_open {
                                        Color32::from_rgb(0xde, 0xb0, 0x32)
                                    } else {
                                        Color32::from_rgb(0xb4, 0xb4, 0xbc)
                                    },
                                );

                                if dd_resp.clicked() {
                                    egui::Popup::toggle_id(ui.ctx(), popup_id);
                                }
                                egui::Popup::from_toggle_button_response(&dd_resp)
                                    .id(popup_id)
                                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                                    .show(|ui| {
                                        ui.set_min_width(304.0);
                                        ScrollArea::vertical()
                                            .id_salt("settings_lang_scroll")
                                            .max_height(260.0)
                                            .show(ui, |ui| {
                                                for &(label, value) in LANG_OPTIONS {
                                                    let mut active =
                                                        selected_codes.iter().any(|c| c == value);
                                                    if ui.checkbox(&mut active, label).changed() {
                                                        if active {
                                                            if !selected_codes
                                                                .iter()
                                                                .any(|c| c == value)
                                                            {
                                                                selected_codes
                                                                    .push(value.to_string());
                                                            }
                                                        } else {
                                                            selected_codes.retain(|c| c != value);
                                                        }
                                                        app.preferred_lang_buf =
                                                            selected_codes.join(", ");
                                                        changed = true;
                                                    }
                                                }
                                            });
                                    });
                            });
                            helper_caption(
                                ui,
                                "Selective repack download filter for voice and text archives (multi-select).",
                            );

                            // 2. UNPACK RAM CAP
                            section_label(ui, "UNPACK RAM CAP");
                            let col_w = (content_w - 10.0) * 0.5;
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

                            #[cfg(target_os = "linux")]
                            {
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

                                // 4. DEFAULT UPSCALING & OVERLAYS
                                section_label(ui, "DEFAULT UPSCALING & OVERLAYS");
                                for (label, value) in [
                                    ("FSR 4 Upgrade", &mut app.settings_default_fsr4),
                                    ("MangoHud", &mut app.settings_default_mangohud),
                                    ("Gamescope", &mut app.settings_default_gamescope),
                                ] {
                                    ui.allocate_ui_with_layout(
                                        vec2(content_w, 32.0),
                                        Layout::left_to_right(Align::Center),
                                        |ui| {
                                            widgets::toggle_switch(ui, value, label);
                                        },
                                    );
                                }
                                helper_caption(
                                    ui,
                                    "Default GPU upscaling and performance overlay flags for new prefixes.",
                                );

                                // 5. PREFIX & DESKTOP INTEGRATION
                                section_label(ui, "PREFIX & DESKTOP INTEGRATION");
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 10.0;
                                    if outline_pill_button(ui, "Open Template Prefix").clicked() {
                                        let _ = std::process::Command::new("xdg-open")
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
                            }

                            // 5b. LIBRARY & IMPORTS (Linux Lutris Importer)
                            #[cfg(target_os = "linux")]
                            {
                                section_label(ui, "LIBRARY & IMPORTS");
                                if outline_pill_button(ui, "Import from Lutris").clicked() {
                                    app.open_lutris_import_modal();
                                }
                                helper_caption(
                                    ui,
                                    "Import installed Wine and native Linux games, env vars, and DLL overrides from Lutris.",
                                );
                            }
                            #[cfg(target_os = "windows")]
                            {
                                section_label(ui, "LIBRARY & IMPORTS");
                                if outline_pill_button(ui, "Import from C:\\Games & Start Menu")
                                    .clicked()
                                {
                                    app.send_cmd(BackendCommand::DiscoverWindowsGames);
                                }
                                helper_caption(
                                    ui,
                                    "Scan C:\\Games and Start Menu shortcuts for installed games.",
                                );
                            }

                            // 6. BITTORRENT & SEEDING
                            section_label(ui, "BITTORRENT & SEEDING");
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                if selectable_option_tile(
                                    ui,
                                    col_w,
                                    "Disabled on Complete",
                                    "Stops upload at 100%",
                                    !app.settings.seed_after_install,
                                )
                                .clicked()
                                {
                                    app.settings.seed_after_install = false;
                                    changed = true;
                                }
                                if selectable_option_tile(
                                    ui,
                                    col_w,
                                    "Seed After Install",
                                    "Seeds up to target ratio",
                                    app.settings.seed_after_install,
                                )
                                .clicked()
                                {
                                    app.settings.seed_after_install = true;
                                    changed = true;
                                }
                            });
                            helper_caption(
                                ui,
                                "Uploads normally while downloading; stops automatically once 100% complete unless enabled.",
                            );

                            section_label(ui, "POWER & SLEEP");
                            if widgets::toggle_switch(
                                ui,
                                &mut app.settings.keep_screen_awake,
                                "Keep Screen Awake During Downloads & Installs",
                            )
                            .clicked()
                            {
                                changed = true;
                            }
                            helper_caption(
                                ui,
                                "Prevents system sleep and display idle while repacks are downloading, verifying, or unpacking.",
                            );

                            // 7. WINDOWS DEFENDER (Windows only)
                            #[cfg(target_os = "windows")]
                            {
                                section_label(ui, "WINDOWS DEFENDER");
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 10.0;
                                    if selectable_option_tile(
                                        ui,
                                        col_w,
                                        "Ask Before Repack Installs",
                                        "Explains folders before UAC",
                                        app.settings.defender_prompt_mode
                                            == DefenderPromptMode::AskBeforeRepackInstalls,
                                    )
                                    .clicked()
                                    {
                                        app.settings.defender_prompt_mode =
                                            DefenderPromptMode::AskBeforeRepackInstalls;
                                        changed = true;
                                    }
                                    if selectable_option_tile(
                                        ui,
                                        col_w,
                                        "Never Ask (Manual Only)",
                                        "Manage exclusions per game",
                                        app.settings.defender_prompt_mode
                                            == DefenderPromptMode::NeverAskManualOnly,
                                    )
                                    .clicked()
                                    {
                                        app.settings.defender_prompt_mode =
                                            DefenderPromptMode::NeverAskManualOnly;
                                        changed = true;
                                    }
                                });
                                ui.add_space(8.0);
                                ui.label(
                                    RichText::new(format!(
                                        "Real-Time Protection: {} · Tamper Protection: {} · Signatures: {}",
                                        if app.defender_status.real_time_protection_enabled {
                                            "Active"
                                        } else {
                                            "Off"
                                        },
                                        if app.defender_status.is_tamper_protected {
                                            "On"
                                        } else {
                                            "Off"
                                        },
                                        app.defender_status.signature_version
                                    ))
                                    .size(12.0)
                                    .color(theme::TEXT_BODY),
                                );
                                if !app.defender_exclusions.is_empty() {
                                    ui.add_space(6.0);
                                    for excl in app.defender_exclusions.clone() {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(format!(
                                                    "[{}] {}",
                                                    excl.scope,
                                                    excl.target_path.display()
                                                ))
                                                .size(11.5)
                                                .color(theme::TEXT_MUTED),
                                            );
                                            if ui.small_button("Remove").clicked() {
                                                app.send_cmd(
                                                    BackendCommand::RemoveDefenderExclusion {
                                                        path: excl.target_path,
                                                    },
                                                );
                                            }
                                        });
                                    }
                                }
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 10.0;
                                    if outline_pill_button(ui, "Check Quarantine").clicked() {
                                        app.send_cmd(BackendCommand::CheckQuarantine {
                                            paths: vec![
                                                app.settings.default_staging_dir.clone(),
                                                app.settings.default_install_dir.clone(),
                                            ],
                                        });
                                    }
                                    if !app.defender_exclusions.is_empty()
                                        && outline_pill_button(
                                            ui,
                                            "Remove All Tracked Exclusions",
                                        )
                                        .clicked()
                                    {
                                        app.send_cmd(BackendCommand::RemoveAllDefenderExclusions);
                                    }
                                });
                                helper_caption(
                                    ui,
                                    "Telekinesis only prompts for UAC elevation when you explicitly allow or remove exclusions.",
                                );
                            }

                            // 8. LINUX CPUID & BYPASS RUNTIME (Linux only)
                            #[cfg(target_os = "linux")]
                            {
                                section_label(ui, "LINUX CPUID & BYPASS RUNTIME");
                                if let Some(ref audit) = app.cpuid_audit {
                                    ui.label(
                                        RichText::new(format!(
                                            "{} · Kernel {} · UMIP: {} · cpuid_fault: {}",
                                            audit.model_name,
                                            audit.kernel_version,
                                            if audit.umip_active { "Active" } else { "Disabled" },
                                            if audit.cpuid_fault_native {
                                                "Native"
                                            } else {
                                                audit.dkms_state.as_str()
                                            }
                                        ))
                                        .size(12.0)
                                        .color(theme::TEXT_BODY),
                                    );
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new(format!(
                                            "Readiness: {} · LinUwUx.so: {}",
                                            audit.tier.label(),
                                            app.linuwux_version
                                                .as_deref()
                                                .unwrap_or("Not installed")
                                        ))
                                        .size(11.5)
                                        .color(theme::TEXT_MUTED),
                                    );
                                }
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 10.0;
                                    if outline_pill_button(ui, "Update LinUwUx Runtime").clicked() {
                                        app.send_cmd(BackendCommand::UpdateLinuwuxRuntime);
                                    }
                                    if app
                                        .cpuid_audit
                                        .as_ref()
                                        .is_some_and(|a| a.umip_active)
                                        && outline_pill_button(
                                            ui,
                                            "Disable UMIP in Bootloader...",
                                        )
                                        .clicked()
                                    {
                                        app.umip_modal_open = true;
                                    }
                                });
                                helper_caption(
                                    ui,
                                    "Userspace LD_PRELOAD runtime (brcly/linuwux-runtime) for hypervisor-protected repacks on standard Proton.",
                                );
                            }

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
                            ui.add_space(4.0);
                            ui.painter().line_segment(
                                [
                                    pos2(ui.min_rect().min.x, ui.cursor().min.y),
                                    pos2(ui.min_rect().min.x + content_w, ui.cursor().min.y),
                                ],
                                Stroke::new(1.0_f32, theme::BORDER),
                            );
                            ui.add_space(12.0);

                            let half_w = (content_w - 24.0) * 0.5;
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 24.0;
                                ui.vertical(|ui| {
                                    ui.set_width(half_w);
                                    ui.label(
                                        RichText::new("INSTALLS FOLDER")
                                            .size(11.0)
                                            .strong()
                                            .color(SECTION_LABEL_COLOR),
                                    );
                                    ui.add_space(3.0);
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
                                                && let Some(dir) =
                                                    rfd::FileDialog::new().pick_folder()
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
                                    ui.set_width(half_w);
                                    ui.label(
                                        RichText::new("STAGING DIRECTORY")
                                            .size(11.0)
                                            .strong()
                                            .color(SECTION_LABEL_COLOR),
                                    );
                                    ui.add_space(3.0);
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
                                                && let Some(dir) =
                                                    rfd::FileDialog::new().pick_folder()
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

                            ui.add_space(12.0);
                            section_label(ui, "STORAGE & CACHE");
                            let staging_bytes = app.prefix_stats.staging_bytes;
                            let clear_label = format!(
                                "Clear Temporary Downloads ({})",
                                tk_core::classifier::format_bytes(staging_bytes)
                            );
                            if outline_pill_button(ui, &clear_label).clicked() {
                                app.send_cmd(BackendCommand::ClearTemporaryDownloads);
                            }
                            helper_caption(
                                ui,
                                "Deletes inactive partial downloads and cached staging folders in ~/.cache/telekinesis/staging/.",
                            );

                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(
                                    "Telekinesis v0.1.0 · Pure-Rust Repack & Prefix Launcher",
                                )
                                .size(11.5)
                                .color(SECTION_LABEL_COLOR),
                            );
                            ui.add_space(28.0 + app.active_dock_clearance());
                        });
                    });
                });
        });
}
