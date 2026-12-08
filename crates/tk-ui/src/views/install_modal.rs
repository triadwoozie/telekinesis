use crate::app::{TelekinesisApp, modal_backdrop_and_offset};
use crate::backend::BackendCommand;
use crate::{icons, theme, widgets};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, Rect, RichText, ScrollArea,
    Sense, Stroke, pos2, vec2,
};
use std::path::PathBuf;
#[cfg(target_os = "windows")]
use tk_core::DefenderPromptMode;
use tk_core::RamCapMode;
use tk_core::classifier::{FitGirlFileCategory, evaluate_system_ram_cap, format_bytes};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowseTarget {
    Source,
    Staging,
    InstallDir,
}

pub fn spawn_async_browse(
    rt: &tokio::runtime::Handle,
    ctx: egui::Context,
    tx: tokio::sync::mpsc::UnboundedSender<(BrowseTarget, PathBuf)>,
    target: BrowseTarget,
) {
    rt.spawn(async move {
        let picked = match target {
            BrowseTarget::Source => rfd::AsyncFileDialog::new()
                .add_filter("Repack / Torrent", &["torrent"])
                .pick_file()
                .await
                .map(|f| f.path().to_path_buf()),
            BrowseTarget::Staging | BrowseTarget::InstallDir => rfd::AsyncFileDialog::new()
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
    let modal_w = (screen.width() - 48.0).clamp(480.0, 920.0);
    let modal_h = (screen.height() - 48.0).clamp(360.0, 580.0);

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
                                                ui.allocate_ui_with_layout(
                                                    vec2(74.0, 32.0),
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
                                            },
                                        );

                                        // Peak vs. Final Disk Space Footprint Bar
                                        ui.add_space(12.0);
                                        let estimated_unpacked =
                                            ((total_selected as f64) * 1.45).round() as u64;
                                        let temp_overhead = total_selected;
                                        let peak_bytes = estimated_unpacked + temp_overhead;
                                        let denom =
                                            free_bytes.max(peak_bytes).max(1) as f32;

                                        let (bar_rect, _) = ui.allocate_exact_size(
                                            vec2((left_w - 4.0).max(120.0), 10.0),
                                            Sense::hover(),
                                        );
                                        let bp = ui.painter();
                                        bp.rect_filled(
                                            bar_rect,
                                            CornerRadius::same(5),
                                            Color32::from_rgb(0x16, 0x17, 0x1a),
                                        );
                                        let final_w = ((estimated_unpacked as f32 / denom)
                                            * bar_rect.width())
                                        .clamp(0.0, bar_rect.width());
                                        let peak_w = ((temp_overhead as f32 / denom)
                                            * bar_rect.width())
                                        .clamp(0.0, (bar_rect.width() - final_w).max(0.0));
                                        if final_w > 1.0 {
                                            bp.rect_filled(
                                                Rect::from_min_size(
                                                    bar_rect.min,
                                                    vec2(final_w, bar_rect.height()),
                                                ),
                                                CornerRadius::same(5),
                                                Color32::from_rgb(0x4e, 0xa6, 0x7a),
                                            );
                                        }
                                        if peak_w > 1.0 {
                                            bp.rect_filled(
                                                Rect::from_min_size(
                                                    pos2(bar_rect.min.x + final_w, bar_rect.min.y),
                                                    vec2(peak_w, bar_rect.height()),
                                                ),
                                                CornerRadius::same(5),
                                                Color32::from_rgb(0xde, 0xb0, 0x32),
                                            );
                                        }

                                        ui.add_space(6.0);
                                        ui.label(
                                            RichText::new(format!(
                                                "Peak during install: {} · Final after cleanup: {} · Free: {}",
                                                format_bytes(peak_bytes),
                                                format_bytes(estimated_unpacked),
                                                free_space
                                            ))
                                            .size(11.0)
                                            .color(theme::TEXT_MUTED),
                                        );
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
