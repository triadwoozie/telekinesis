use crate::widgets::install_verbs::install_status_verb;
use crate::widgets::spoon_anim::render_spoon_widget;
use crate::{icons, theme};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Label, Rect, RichText, Sense, Stroke, StrokeKind,
    pos2, vec2,
};
use tk_core::classifier::format_bytes;
use tk_core::{InstallJob, InstallStage};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PipelineStepInfo {
    pub step_index: usize, // 1..=4
    pub label: &'static str,
}

/// Maps an `InstallStage` to its 4-step pipeline index (`1..=4`) and short label.
pub fn step_info_for_stage(stage: InstallStage) -> PipelineStepInfo {
    match stage {
        InstallStage::Pending | InstallStage::Downloading | InstallStage::Paused => {
            PipelineStepInfo {
                step_index: 1,
                label: "Download",
            }
        }
        InstallStage::VerifyingBins => PipelineStepInfo {
            step_index: 2,
            label: "Verify",
        },
        InstallStage::PreparingPrefix | InstallStage::UnpackingRepack => PipelineStepInfo {
            step_index: 3,
            label: "Unpack",
        },
        InstallStage::InstallingDependencies
        | InstallStage::FinalizingLibrary
        | InstallStage::Completed
        | InstallStage::Cancelled
        | InstallStage::Failed => PipelineStepInfo {
            step_index: 4,
            label: "Setup",
        },
    }
}

/// Formats the step-specific footer metric readout for the bottom dock.
pub fn format_dock_footer_metric(job: &InstallJob) -> String {
    let step = step_info_for_stage(job.stage);
    match step.step_index {
        1 => {
            if job.total_bytes > 0 {
                format!(
                    "Downloaded  {} / {}  ·  {:.1} MB/s",
                    format_bytes(job.downloaded_bytes),
                    format_bytes(job.total_bytes),
                    job.download_mbps
                )
            } else {
                format!("Downloaded  {:.1} MB/s", job.download_mbps)
            }
        }
        2 => {
            if job.total_archives > 0 {
                format!(
                    "Verified  {} / {} archives",
                    job.verified_archives, job.total_archives
                )
            } else {
                "Verified  MD5 manifest check".to_string()
            }
        }
        3 => {
            if job.total_bytes > 0 {
                let unpacked = (job.total_bytes as f64 * f64::from(job.progress)) as u64;
                format!(
                    "Unpacked  {} / {}",
                    format_bytes(unpacked),
                    format_bytes(job.total_bytes)
                )
            } else {
                "Unpacked  Extracting archives".to_string()
            }
        }
        _ => "Finalizing  Redistributables & library entry".to_string(),
    }
}

/// Computes per-segment fill fractions (`0.0..=1.0`) for the 4-segment split progress bar
/// (`1 Download`, `2 Verify`, `3 Unpack`, `4 Setup`).
pub fn compute_split_bar_segments(stage: InstallStage, overall_progress: f32) -> [f32; 4] {
    let step = step_info_for_stage(stage).step_index;
    let p = overall_progress.clamp(0.0, 1.0);
    let stage_frac = match step {
        1 => (p / 0.55).clamp(0.0, 1.0),
        2 => ((p - 0.55) / 0.10).clamp(0.0, 1.0),
        3 => ((p - 0.65) / 0.27).clamp(0.0, 1.0),
        _ => ((p - 0.92) / 0.08).clamp(0.0, 1.0),
    };
    let mut out = [0.0_f32; 4];
    for (idx, slot) in out.iter_mut().enumerate() {
        let seg_num = idx + 1;
        *slot = if seg_num < step {
            1.0
        } else if seg_num == step {
            stage_frac
        } else {
            0.0
        };
    }
    out
}

pub enum BottomDockAction {
    None,
    OpenDownloads,
    Pause(String),
    Resume(String),
    Cancel(String),
}

pub fn render_bottom_dock(ctx: &egui::Context, active_jobs: &[&InstallJob]) -> BottomDockAction {
    let has_active = !active_jobs.is_empty();
    let dock_t = ctx.animate_bool_with_time(egui::Id::new("bottom_install_dock"), has_active, 0.16);
    if dock_t <= 0.01 || active_jobs.is_empty() {
        return BottomDockAction::None;
    }

    let job = active_jobs[0];
    let queued_extra = active_jobs.len().saturating_sub(1);
    let step = step_info_for_stage(job.stage);
    let elapsed = ctx.input(|i| i.time);
    let mut action = BottomDockAction::None;

    let win_rect = ctx.content_rect();
    let card_w = (win_rect.width() - 48.0).clamp(340.0, 640.0);
    let slide_offset = 16.0 * (1.0 - dock_t);
    let anchor_pos = pos2(win_rect.center().x, win_rect.max.y - 16.0 + slide_offset);

    egui::Area::new(egui::Id::new("bottom_dock_area"))
        .order(egui::Order::Foreground)
        .pivot(Align2::CENTER_BOTTOM)
        .fixed_pos(anchor_pos)
        .show(ctx, |ui| {
            let card_h = 138.0;
            let (card_rect, card_resp) =
                ui.allocate_exact_size(vec2(card_w, card_h), Sense::click());
            let radius = CornerRadius::same(14);
            let alpha = (0.96 * 255.0 * dock_t).round() as u8;
            let p = ui.painter();

            // Surface #1e1f22 (0.96 alpha) + top ambient wash clipped strictly inside CornerRadius::same(14)
            p.rect_filled(
                card_rect,
                radius,
                Color32::from_rgba_unmultiplied(0x1e, 0x1f, 0x22, alpha),
            );
            let wash_rect = Rect::from_min_max(
                card_rect.min,
                pos2(
                    card_rect.max.x,
                    (card_rect.min.y + 42.0).min(card_rect.max.y),
                ),
            );
            p.rect_filled(
                wash_rect,
                CornerRadius {
                    nw: 14,
                    ne: 14,
                    sw: 0,
                    se: 0,
                },
                Color32::from_rgba_unmultiplied(0x2a, 0x24, 0x14, (90.0 * dock_t).round() as u8),
            );

            p.rect_stroke(
                card_rect,
                radius,
                Stroke::new(1.0_f32, theme::BORDER),
                StrokeKind::Inside,
            );
            let top_rim = Rect::from_min_max(
                pos2(card_rect.min.x + 14.0, card_rect.min.y),
                pos2(card_rect.max.x - 14.0, card_rect.min.y + 1.5),
            );
            p.rect_filled(
                top_rim,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(0xde, 0xb0, 0x32, (166.0 * dock_t).round() as u8),
            );

            let inner = card_rect.shrink2(vec2(18.0, 16.0));
            let mut interacted_button = false;

            ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
                ui.set_width(inner.width());
                ui.spacing_mut().item_spacing.y = 0.0;

                // Row 1: Title + optional +N queued on left; Step X/4 pill + Pause/Resume + Cancel on right
                let (row1_rect, _) =
                    ui.allocate_exact_size(vec2(inner.width(), 24.0), Sense::hover());
                let step_label = format!("Step {}/4 · {}", step.step_index, step.label);
                let step_galley = ui.painter().layout_no_wrap(
                    step_label.clone(),
                    FontId::proportional(11.0),
                    theme::ACCENT_TELEMETRY,
                );
                let pill_w = step_galley.size().x + 18.0;
                let controls_w = pill_w + 8.0 + 24.0 + 8.0 + 24.0;
                let title_max_w = (row1_rect.width() - controls_w - 10.0).max(80.0);

                let title_area = Rect::from_min_max(
                    row1_rect.min,
                    pos2(row1_rect.min.x + title_max_w, row1_rect.max.y),
                );
                ui.scope_builder(egui::UiBuilder::new().max_rect(title_area), |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let max_t = if queued_extra > 0 {
                            (title_max_w - 72.0).max(60.0)
                        } else {
                            title_max_w
                        };
                        ui.set_max_width(title_max_w);
                        ui.add_sized(
                            vec2(max_t, 22.0),
                            Label::new(
                                RichText::new(&job.title)
                                    .size(16.0)
                                    .strong()
                                    .color(theme::TEXT_PRIMARY),
                            )
                            .truncate(),
                        );
                        if queued_extra > 0 {
                            let q_text = format!("+{queued_extra} queued");
                            ui.label(RichText::new(q_text).size(11.0).color(theme::TEXT_MUTED));
                        }
                    });
                });

                // Step badge + circular Pause/Resume + Cancel buttons on right
                let cancel_rect = Rect::from_center_size(
                    pos2(row1_rect.max.x - 12.0, row1_rect.center().y),
                    vec2(24.0, 24.0),
                );
                let pause_rect = Rect::from_center_size(
                    pos2(cancel_rect.min.x - 8.0 - 12.0, row1_rect.center().y),
                    vec2(24.0, 24.0),
                );
                let pill_rect = Rect::from_min_max(
                    pos2(pause_rect.min.x - 8.0 - pill_w, row1_rect.center().y - 10.0),
                    pos2(pause_rect.min.x - 8.0, row1_rect.center().y + 10.0),
                );

                let rp = ui.painter();
                rp.rect_filled(
                    pill_rect,
                    CornerRadius::same(255),
                    Color32::from_rgb(0x25, 0x22, 0x16),
                );
                rp.rect_stroke(
                    pill_rect,
                    CornerRadius::same(255),
                    Stroke::new(1.0_f32, Color32::from_rgb(0x59, 0x43, 0x1b)),
                    StrokeKind::Inside,
                );
                rp.galley(
                    pos2(
                        pill_rect.center().x - step_galley.size().x * 0.5,
                        pill_rect.center().y - step_galley.size().y * 0.5,
                    ),
                    step_galley,
                    theme::ACCENT_TELEMETRY,
                );

                let pause_resp = ui.interact(
                    pause_rect,
                    ui.id().with(("dock_pause", &job.job_id)),
                    Sense::click(),
                );
                let pause_bg = if pause_resp.hovered() {
                    theme::CONTROL_HOVER
                } else {
                    Color32::from_rgb(0x28, 0x29, 0x2e)
                };
                ui.painter()
                    .circle_filled(pause_rect.center(), 12.0, pause_bg);
                icons::paint_glyph(
                    ui.painter(),
                    pause_rect.center(),
                    if job.stage == InstallStage::Paused {
                        icons::PLAY
                    } else {
                        icons::PAUSE
                    },
                    12.0,
                    theme::TEXT_PRIMARY,
                );
                if pause_resp.clicked() {
                    interacted_button = true;
                    action = if job.stage == InstallStage::Paused {
                        BottomDockAction::Resume(job.job_id.clone())
                    } else {
                        BottomDockAction::Pause(job.job_id.clone())
                    };
                }

                let cancel_resp = ui.interact(
                    cancel_rect,
                    ui.id().with(("dock_cancel", &job.job_id)),
                    Sense::click(),
                );
                let cancel_bg = if cancel_resp.hovered() {
                    theme::STATUS_ERR
                } else {
                    Color32::from_rgb(0x28, 0x29, 0x2e)
                };
                ui.painter()
                    .circle_filled(cancel_rect.center(), 12.0, cancel_bg);
                icons::paint_glyph(
                    ui.painter(),
                    cancel_rect.center(),
                    icons::X,
                    12.0,
                    theme::TEXT_PRIMARY,
                );
                if cancel_resp.clicked() {
                    interacted_button = true;
                    action = BottomDockAction::Cancel(job.job_id.clone());
                }

                // Row 2: 4-Segment Split Capsule Progress Bar (height = 8px, 6px gap, zero halo)
                ui.add_space(10.0);
                let (bar_rect, _) =
                    ui.allocate_exact_size(vec2(inner.width(), 8.0), Sense::hover());
                let anim_prog = ctx.animate_value_with_time(
                    egui::Id::new(("dock_prog", &job.job_id)),
                    job.progress.clamp(0.0, 1.0),
                    0.15,
                );
                let seg_fills = compute_split_bar_segments(job.stage, anim_prog);
                let gap = 6.0_f32;
                let seg_w = ((bar_rect.width() - gap * 3.0) / 4.0).max(16.0);
                let seg_radius = CornerRadius::same(4);
                let bp = ui.painter();

                for (idx, &fill_frac) in seg_fills.iter().enumerate() {
                    let x0 = bar_rect.min.x + (idx as f32) * (seg_w + gap);
                    let seg_rect = Rect::from_min_size(
                        pos2(x0, bar_rect.min.y),
                        vec2(seg_w, bar_rect.height()),
                    );
                    bp.rect_filled(seg_rect, seg_radius, Color32::from_rgb(0x16, 0x17, 0x1a));
                    bp.rect_stroke(
                        seg_rect,
                        seg_radius,
                        Stroke::new(1.0_f32, theme::BORDER),
                        StrokeKind::Inside,
                    );
                    let seg_num = idx + 1;
                    if fill_frac > 0.005 {
                        let fill_color = if seg_num < step.step_index {
                            theme::STATUS_OK
                        } else {
                            theme::ACCENT_TELEMETRY
                        };
                        let fw = (seg_rect.width() * fill_frac.clamp(0.0, 1.0)).max(6.0);
                        let fill_rect =
                            Rect::from_min_size(seg_rect.min, vec2(fw, seg_rect.height()));
                        bp.with_clip_rect(seg_rect)
                            .rect_filled(fill_rect, seg_radius, fill_color);
                    }
                }

                // Row 3: Rotating Alakazam Verb, Percentage & ETA (8px top gap)
                ui.add_space(8.0);
                let verb = install_status_verb(job.stage, elapsed);
                let pct_text = format!("{:.0}%", anim_prog * 100.0);
                let eta_text = estimate_eta(job);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    ui.label(
                        RichText::new(verb)
                            .size(13.5)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new(pct_text)
                            .size(13.5)
                            .color(Color32::from_rgb(0xb4, 0xb4, 0xbc)),
                    );
                    if let Some(eta) = eta_text {
                        ui.label(RichText::new(eta).size(13.5).color(theme::TEXT_MUTED));
                    }
                });

                // Divider (10px top/bottom margin)
                ui.add_space(10.0);
                let (div_rect, _) =
                    ui.allocate_exact_size(vec2(inner.width(), 1.0), Sense::hover());
                ui.painter()
                    .rect_filled(div_rect, CornerRadius::ZERO, theme::BORDER);
                ui.add_space(10.0);

                // Row 4: Stepped Pipeline Breakdown & Live Metric Footer
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if step.step_index == 3 {
                        render_spoon_widget(ui, 16.0, job.stage != InstallStage::Paused);
                    } else {
                        let (icon_r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                        let glyph = match step.step_index {
                            1 => icons::DOWNLOAD_SIMPLE,
                            2 => icons::SHIELD_CHECK,
                            _ => icons::GEAR,
                        };
                        icons::paint_glyph(
                            ui.painter(),
                            icon_r.center(),
                            glyph,
                            13.0,
                            Color32::from_rgb(0xb4, 0xb4, 0xbc),
                        );
                    }

                    ui.add(
                        Label::new(
                            RichText::new(format_dock_footer_metric(job))
                                .size(12.5)
                                .color(Color32::from_rgb(0xb4, 0xb4, 0xbc)),
                        )
                        .truncate(),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        for (idx, name) in
                            [(4, "Setup"), (3, "Unpack"), (2, "Verify"), (1, "Download")]
                        {
                            let (col, prefix) = if idx < step.step_index {
                                (theme::STATUS_OK, "✓")
                            } else if idx == step.step_index {
                                (theme::ACCENT_TELEMETRY, "●")
                            } else {
                                (theme::TEXT_MUTED, &idx.to_string() as &str)
                            };
                            let text_col = if idx == step.step_index {
                                theme::TEXT_PRIMARY
                            } else if idx < step.step_index {
                                Color32::from_rgb(0xb4, 0xb4, 0xbc)
                            } else {
                                theme::TEXT_MUTED
                            };
                            ui.label(RichText::new(name).size(11.0).color(text_col));
                            ui.label(RichText::new(prefix).size(10.5).color(col));
                        }
                    });
                });
            });

            if !interacted_button && card_resp.clicked() {
                action = BottomDockAction::OpenDownloads;
            }
        });

    action
}

fn estimate_eta(job: &InstallJob) -> Option<String> {
    if job.stage == InstallStage::Paused {
        return Some("Paused".to_string());
    }
    if job.stage == InstallStage::Downloading
        && job.total_bytes > job.downloaded_bytes
        && job.download_mbps > 0.05
    {
        let rem_bytes = (job.total_bytes - job.downloaded_bytes) as f64;
        let bytes_per_sec = f64::from(job.download_mbps) * 1024.0 * 1024.0;
        let secs = (rem_bytes / bytes_per_sec).round() as u64;
        let mins = secs / 60;
        let s = secs % 60;
        return Some(if mins > 0 {
            format!("{mins}m {s:02}s")
        } else {
            format!("{s}s")
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn step_info_maps_stages_to_steps_1_through_4() {
        assert_eq!(step_info_for_stage(InstallStage::Downloading).step_index, 1);
        assert_eq!(
            step_info_for_stage(InstallStage::VerifyingBins).step_index,
            2
        );
        assert_eq!(
            step_info_for_stage(InstallStage::UnpackingRepack).step_index,
            3
        );
        assert_eq!(
            step_info_for_stage(InstallStage::InstallingDependencies).step_index,
            4
        );
    }

    #[test]
    fn footer_metric_formats_download_and_verify_readouts() {
        let mut job = InstallJob {
            job_id: "j1".to_string(),
            title: "Test".to_string(),
            source_uri: "magnet:?xt=urn:btih:1".to_string(),
            staging_dir: PathBuf::from("/tmp/stage"),
            install_dir: PathBuf::from("/tmp/game"),
            auto_cleanup: true,
            ram_cap_mb: None,
            stage: InstallStage::Downloading,
            progress: 0.5,
            status_text: String::new(),
            selected_files: vec![],
            seed_override: None,
            error_message: None,
            created_at: 0,
            updated_at: 0,
            created_prefix_path: None,
            created_install_dir: true,
            downloaded_bytes: 1024 * 1024 * 1024,
            total_bytes: 2 * 1024 * 1024 * 1024,
            download_mbps: 12.5,
            verified_archives: 3,
            total_archives: 5,
        };
        assert!(format_dock_footer_metric(&job).contains("12.5 MB/s"));
        job.stage = InstallStage::VerifyingBins;
        assert_eq!(format_dock_footer_metric(&job), "Verified  3 / 5 archives");
    }

    #[test]
    fn split_bar_segments_reflect_completed_active_and_upcoming_steps() {
        let dl = compute_split_bar_segments(InstallStage::Downloading, 0.275);
        assert!((dl[0] - 0.5).abs() < 1e-3);
        assert_eq!(dl[1], 0.0);
        assert_eq!(dl[2], 0.0);
        assert_eq!(dl[3], 0.0);

        let unpack = compute_split_bar_segments(InstallStage::UnpackingRepack, 0.785);
        assert_eq!(unpack[0], 1.0);
        assert_eq!(unpack[1], 1.0);
        assert!((unpack[2] - 0.5).abs() < 1e-3);
        assert_eq!(unpack[3], 0.0);
    }
}
