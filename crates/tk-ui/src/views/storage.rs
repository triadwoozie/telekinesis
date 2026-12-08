use crate::app::TelekinesisApp;
use crate::backend::BackendCommand;
use crate::view_model::StorageCategory;
use crate::{icons, theme, widgets};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Rect, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};
use std::path::PathBuf;
use tk_core::RunnerKind;
use tk_core::classifier::format_bytes;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SegmentLabelMode {
    Full,
    SizeOnly,
    TooltipOnly,
}

/// Chooses the segment label mode based on measured galley widths so text never overflows
/// into adjacent segments of the proportional storage bar.
pub fn choose_segment_label_mode(
    seg_width: f32,
    full_label_width: f32,
    size_label_width: f32,
) -> SegmentLabelMode {
    if full_label_width + 16.0 <= seg_width {
        SegmentLabelMode::Full
    } else if size_label_width + 12.0 <= seg_width {
        SegmentLabelMode::SizeOnly
    } else {
        SegmentLabelMode::TooltipOnly
    }
}

/// Longshot v1.3.1 Storage Visual Breakdown (6 category cards, proportional bar, 65/35 detail split).
pub fn render_storage_view(app: &mut TelekinesisApp, root_ui: &mut Ui) {
    egui::CentralPanel::default()
        .frame(Frame::NONE)
        .show_inside(root_ui, |ui| {
            ScrollArea::vertical()
                .id_salt("storage_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    Frame::NONE
                        .inner_margin(Margin::symmetric(0, 20))
                        .show(ui, |ui| {
                            render_storage_contents(app, ui);
                            let clearance = app.active_dock_clearance();
                            if clearance > 0.0 {
                                ui.add_space(clearance);
                            }
                        });
                });
        });
}

fn render_storage_contents(app: &mut TelekinesisApp, ui: &mut Ui) {
    let avail = ui.available_width();
    let content_w = (avail - 48.0).clamp(320.0, 1040.0);
    let side_pad = ((avail - content_w) * 0.5).max(24.0);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(side_pad);
        ui.vertical(|ui| {
            ui.set_width(content_w);

            let total_managed = app.prefix_stats.installed_games_bytes
                + app.prefix_stats.staging_bytes
                + app.prefix_stats.runners_bytes
                + app.prefix_stats.prefixes_bytes
                + app.prefix_stats.snapshots_bytes
                + app.prefix_stats.art_bytes;

            let drive_summary = app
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
                        app.send_cmd(BackendCommand::RefreshPrefixStats);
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
            #[cfg(target_os = "windows")]
            let cat_data: Vec<(StorageCategory, u64, Color32)> = vec![
                (
                    StorageCategory::InstalledGames,
                    app.prefix_stats.installed_games_bytes,
                    theme::CAT_GAMES,
                ),
                (
                    StorageCategory::RepackStaging,
                    app.prefix_stats.staging_bytes,
                    theme::CAT_STAGING,
                ),
                (
                    StorageCategory::BuildSnapshots,
                    app.prefix_stats.snapshots_bytes,
                    theme::CAT_SNAPSHOTS,
                ),
                (
                    StorageCategory::ArtMetadata,
                    app.prefix_stats.art_bytes,
                    theme::CAT_ART,
                ),
            ];
            #[cfg(not(target_os = "windows"))]
            let cat_data: Vec<(StorageCategory, u64, Color32)> = vec![
                (
                    StorageCategory::InstalledGames,
                    app.prefix_stats.installed_games_bytes,
                    theme::CAT_GAMES,
                ),
                (
                    StorageCategory::RepackStaging,
                    app.prefix_stats.staging_bytes,
                    theme::CAT_STAGING,
                ),
                (
                    StorageCategory::ProtonRunners,
                    app.prefix_stats.runners_bytes,
                    theme::CAT_RUNNERS,
                ),
                (
                    StorageCategory::WinePrefixes,
                    app.prefix_stats.prefixes_bytes,
                    theme::CAT_PREFIXES,
                ),
                (
                    StorageCategory::BuildSnapshots,
                    app.prefix_stats.snapshots_bytes,
                    theme::CAT_SNAPSHOTS,
                ),
                (
                    StorageCategory::ArtMetadata,
                    app.prefix_stats.art_bytes,
                    theme::CAT_ART,
                ),
            ];

            let avail_w = ui.available_width();
            let tile_count = cat_data.len() as f32;
            let tile_w = ((avail_w - 10.0 * (tile_count - 1.0)) / tile_count).max(120.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                for &(cat, bytes, accent) in &cat_data {
                    let selected = app.storage_cat == cat;
                    let (rect, resp) = ui.allocate_exact_size(vec2(tile_w, 74.0), Sense::click());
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
                    let bar = Rect::from_min_max(
                        pos2(rect.min.x + 16.0, rect.max.y - 11.0),
                        pos2(rect.max.x - 16.0, rect.max.y - 8.0),
                    );
                    p.rect_filled(bar, CornerRadius::same(2), accent);

                    if resp.clicked() {
                        app.storage_cat = cat;
                    }
                }
            });

            ui.add_space(18.0);

            // 3. Proportional Segmented Storage Bar (28px height, 8px radius)
            let (bar_rect, _) = ui.allocate_exact_size(vec2(avail_w, 28.0), Sense::hover());
            let non_zero_total: u64 = cat_data.iter().map(|(_, b, _)| *b).sum();

            if non_zero_total == 0 {
                let p = ui.painter();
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
                ui.painter()
                    .rect_filled(bar_rect, theme::RADIUS_CONTROL, theme::INSET_BG);
                let non_zero: Vec<(StorageCategory, u64, Color32)> = cat_data
                    .iter()
                    .copied()
                    .filter(|(_, bytes, _)| *bytes > 0)
                    .collect();
                let denom = (non_zero_total as f32).max(1.0);
                let gap = 2.0_f32;
                let total_gaps = gap * (non_zero.len().saturating_sub(1)) as f32;
                let usable_w = (bar_rect.width() - total_gaps).max(0.0);
                let raw_widths: Vec<f32> = non_zero
                    .iter()
                    .map(|(_, bytes, _)| ((*bytes as f32 / denom) * usable_w).max(8.0))
                    .collect();
                let raw_sum: f32 = raw_widths.iter().sum();
                let scale = if raw_sum > 0.0 {
                    usable_w / raw_sum
                } else {
                    1.0
                };

                let mut cursor_x = bar_rect.min.x;
                let font = FontId::proportional(11.0);

                for (idx, &(cat, bytes, accent)) in non_zero.iter().enumerate() {
                    let is_last = idx + 1 == non_zero.len();
                    let seg_end = if is_last {
                        bar_rect.max.x
                    } else {
                        (cursor_x + raw_widths[idx] * scale).min(bar_rect.max.x)
                    };
                    let seg_rect = Rect::from_min_max(
                        pos2(cursor_x, bar_rect.min.y),
                        pos2(seg_end, bar_rect.max.y),
                    );
                    ui.painter()
                        .rect_filled(seg_rect, CornerRadius::same(2), accent);

                    let size_label = format_bytes(bytes);
                    let pct = (bytes as f64 / non_zero_total as f64) * 100.0;
                    let full_label = format!("{} · {}", cat.label(), size_label);
                    let tooltip = format!("{} · {} ({:.1}%)", cat.label(), size_label, pct);
                    let full_w = ui
                        .painter()
                        .layout_no_wrap(full_label.clone(), font.clone(), theme::CANVAS_BG)
                        .size()
                        .x;
                    let size_w = ui
                        .painter()
                        .layout_no_wrap(size_label.clone(), font.clone(), theme::CANVAS_BG)
                        .size()
                        .x;

                    match choose_segment_label_mode(seg_rect.width(), full_w, size_w) {
                        SegmentLabelMode::Full => {
                            ui.painter().text(
                                seg_rect.center(),
                                Align2::CENTER_CENTER,
                                full_label,
                                font.clone(),
                                theme::CANVAS_BG,
                            );
                        }
                        SegmentLabelMode::SizeOnly => {
                            ui.painter().text(
                                seg_rect.center(),
                                Align2::CENTER_CENTER,
                                size_label,
                                font.clone(),
                                theme::CANVAS_BG,
                            );
                        }
                        SegmentLabelMode::TooltipOnly => {}
                    }

                    ui.interact(
                        seg_rect,
                        ui.id().with(("storage_seg", cat.label())),
                        Sense::hover(),
                    )
                    .on_hover_text(tooltip);

                    cursor_x = seg_end + gap;
                }
            }

            ui.add_space(6.0);
            ui.label(
                RichText::new("Managed disk breakdown across Telekinesis directories")
                    .size(11.5)
                    .color(theme::TEXT_MUTED),
            );

            ui.add_space(14.0);

            // 4. Two-Column Detail Split (65% Left / 35% Right)
            let left_w = (avail_w * 0.65 - 8.0).max(360.0);
            let right_w = (avail_w - left_w - 16.0).max(280.0);

            let (selected_bytes, selected_accent) = cat_data
                .iter()
                .find(|(c, _, _)| *c == app.storage_cat)
                .map(|(_, b, a)| (*b, *a))
                .unwrap_or((0, theme::ACCENT_TELEMETRY));

            ui.horizontal_top(|ui| {
                // Left Detail Card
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

                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 0.0;
                                let (dot_r, _) =
                                    ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                                ui.painter()
                                    .circle_filled(dot_r.center(), 4.0, selected_accent);
                                ui.add_space(10.0);
                                ui.label(
                                    RichText::new(app.storage_cat.label())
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
                                    let rm_label = format!("Remove all {}", app.storage_cat.label());
                                    if widgets::secondary_button(
                                        ui,
                                        None,
                                        &rm_label,
                                        None,
                                        28.0,
                                    )
                                    .clicked()
                                        && app.storage_cat == StorageCategory::RepackStaging
                                    {
                                        app.send_cmd(BackendCommand::PurgeUnusedCaches);
                                    }
                                });
                            });

                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(app.storage_cat.description())
                                    .size(12.5)
                                    .color(theme::TEXT_MUTED),
                            );
                            ui.add_space(12.0);

                            match app.storage_cat {
                                StorageCategory::WinePrefixes => {
                                    widgets::checkbox(
                                        ui,
                                        &mut app.keep_base_template,
                                        "Keep shared CoW base template prefix",
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "  Shared _base_template ({}) avoids duplicating core Wine DLLs.",
                                            format_bytes(app.prefix_stats.base_template_bytes)
                                        ))
                                        .size(12.0)
                                        .color(theme::TEXT_MUTED),
                                    );
                                }
                                StorageCategory::ProtonRunners => {
                                    widgets::checkbox(
                                        ui,
                                        &mut app.keep_previous_runner,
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
                                        &mut app.settings.seed_after_install,
                                        "Auto-delete staging files after setup",
                                    );
                                    ui.label(
                                        RichText::new("  Temporary .bin archives are removed automatically once MD5 & setup succeed.")
                                            .size(12.0)
                                            .color(theme::TEXT_MUTED),
                                    );
                                    if app.storage_cat == StorageCategory::RepackStaging {
                                        ui.add_space(8.0);
                                        let clear_label = format!(
                                            "Clear Temporary Downloads ({})",
                                            format_bytes(app.prefix_stats.staging_bytes)
                                        );
                                        if widgets::secondary_button(
                                            ui,
                                            Some(icons::TRASH),
                                            &clear_label,
                                            None,
                                            28.0,
                                        )
                                        .clicked()
                                        {
                                            app.send_cmd(BackendCommand::ClearTemporaryDownloads);
                                        }
                                    }
                                }
                            }

                            ui.add_space(12.0);

                            ScrollArea::vertical()
                                .id_salt("storage_items_scroll")
                                .max_height(260.0)
                                .show(ui, |ui| {
                                    render_storage_sub_items(app, ui, inner_w);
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
                                        ("Games folder", app.settings.default_install_dir.clone()),
                                        ("Staging cache", app.settings.default_staging_dir.clone()),
                                        (
                                            "Prefixes & runners",
                                            app.prefix_stats.prefixes_and_runners_dir.clone(),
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
                                        app.send_cmd(BackendCommand::PurgeUnusedCaches);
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
        });
    });
}

fn render_storage_sub_items(app: &mut TelekinesisApp, ui: &mut Ui, inner_w: f32) {
    struct DisplayRow<'a> {
        title: String,
        subtitle: String,
        bytes: u64,
        badge: &'a str,
        rm_path: Option<PathBuf>,
        game_id: Option<String>,
    }
    let mut rows: Vec<DisplayRow<'_>> = Vec::new();

    match app.storage_cat {
        StorageCategory::ProtonRunners => {
            for r in &app.runners {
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
            for g in &app.games {
                let sz = app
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
            for g in &app.games {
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
            for item in &app.prefix_stats.staging_items {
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
            for item in &app.prefix_stats.snapshot_items {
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
                bytes: app.prefix_stats.art_bytes,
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
                            && widgets::secondary_button(ui, None, "Remove", None, 26.0).clicked()
                        {
                            app.send_cmd(BackendCommand::RemoveStoragePath { path: p });
                        }
                        if let Some(gid) = game_id_opt
                            && app.storage_cat == StorageCategory::WinePrefixes
                            && widgets::secondary_button(ui, None, "Deps", None, 26.0).clicked()
                        {
                            app.deps_modal_game_id = Some(gid.clone());
                            app.send_cmd(BackendCommand::LoadGameDetails { game_id: gid });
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segment_label_mode_prevents_overflow() {
        assert_eq!(
            choose_segment_label_mode(160.0, 120.0, 48.0),
            SegmentLabelMode::Full
        );
        assert_eq!(
            choose_segment_label_mode(70.0, 120.0, 48.0),
            SegmentLabelMode::SizeOnly
        );
        assert_eq!(
            choose_segment_label_mode(30.0, 120.0, 48.0),
            SegmentLabelMode::TooltipOnly
        );
    }
}
