use crate::widgets::install_verbs::{format_eta, format_install_verb_animated, sanitize_mbps};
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
    if job.stage == InstallStage::Failed {
        return job
            .error_message
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Setup failed — click Retry to resume")
            .to_string();
    }
    let step = step_info_for_stage(job.stage);
    match step.step_index {
        1 => {
            let dl = sanitize_mbps(job.download_mbps);
            let eta_part = job
                .eta_seconds
                .map(|s| format!(" · {}", format_eta(s)))
                .unwrap_or_default();
            if job.total_bytes > 0 {
                format!(
                    "Downloaded {} / {} · {:.1} MB/s{eta_part}",
                    format_bytes(job.downloaded_bytes),
                    format_bytes(job.total_bytes),
                    dl
                )
            } else {
                format!("Downloaded {:.1} MB/s{eta_part}", dl)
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
    Retry(String),
    Dismiss(String),
}

pub fn render_bottom_dock(
    ctx: &egui::Context,
    active_jobs: &[&InstallJob],
    inspector_width: f32,
) -> BottomDockAction {
    let has_active = !active_jobs.is_empty();
    let dock_t = ctx.animate_bool_with_time(egui::Id::new("bottom_install_dock"), has_active, 0.16);
    if dock_t <= 0.01 || active_jobs.is_empty() {
        return BottomDockAction::None;
    }

    let job = active_jobs[0];
    if job.stage != InstallStage::Paused && !job.stage.is_terminal() {
        ctx.request_repaint_after(std::time::Duration::from_millis(450));
    }
    let queued_extra = active_jobs.len().saturating_sub(1);
    let step = step_info_for_stage(job.stage);
    let elapsed = ctx.input(|i| i.time);
    let mut action = BottomDockAction::None;

    let win_rect = ctx.content_rect();
    let central_w = (win_rect.width() - inspector_width).max(360.0);
    let card_w = (central_w - 32.0)
        .clamp(460.0, 820.0)
        .min((central_w - 16.0).max(320.0));
    let slide_offset = 16.0 * (1.0 - dock_t);
    let anchor_pos = pos2(
        win_rect.min.x + central_w * 0.5,
        win_rect.max.y - 16.0 + slide_offset,
    );

    egui::Area::new(egui::Id::new("bottom_dock_area"))
        .order(egui::Order::Foreground)
        .pivot(Align2::CENTER_BOTTOM)
        .fixed_pos(anchor_pos)
        .show(ctx, |ui| {
            let card_h = 138.0;
            let (card_rect, card_resp) =
                ui.allocate_exact_size(vec2(card_w, card_h), Sense::click());
            let radius = CornerRadius::same(14);
            let alpha = (255.0 * dock_t).round() as u8;
            let p = ui.painter();

            // Solid opaque surface #1c1d20 + subtle top rim clipped inside CornerRadius::same(14)
            p.rect_filled(
                card_rect,
                radius,
                Color32::from_rgba_unmultiplied(0x1c, 0x1d, 0x20, alpha),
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

            let inner = card_rect.shrink2(vec2(16.0, 14.0));
            let mut interacted_button = false;

            ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
                ui.set_width(inner.width());
                ui.spacing_mut().item_spacing.y = 0.0;

                // Upper block: 52x52 spoon on top-left + 14px gap + right-hand content column
                let upper_h = 24.0 + 8.0 + 8.0 + 6.0 + 20.0;
                let (upper_rect, _) =
                    ui.allocate_exact_size(vec2(inner.width(), upper_h), Sense::hover());

                let spoon_rect = Rect::from_center_size(
                    pos2(upper_rect.min.x + 26.0, upper_rect.center().y),
                    vec2(52.0, 52.0),
                );
                ui.scope_builder(egui::UiBuilder::new().max_rect(spoon_rect), |ui| {
                    render_spoon_widget(ui, 52.0, job.stage != InstallStage::Paused);
                });

                let right_col = Rect::from_min_max(
                    pos2(upper_rect.min.x + 52.0 + 14.0, upper_rect.min.y),
                    upper_rect.max,
                );
                ui.scope_builder(egui::UiBuilder::new().max_rect(right_col), |ui| {
                    ui.set_width(right_col.width());
                    ui.spacing_mut().item_spacing.y = 0.0;

                    // Top Row (26px): Title + optional +N queued left-aligned right of spoon; Step X/4 + Pause + Cancel on right
                    let (row1_rect, _) =
                        ui.allocate_exact_size(vec2(right_col.width(), 26.0), Sense::hover());
                    let step_label = format!("Step {}/4 · {}", step.step_index, step.label);
                    let step_galley = ui.painter().layout_no_wrap(
                        step_label.clone(),
                        FontId::proportional(11.0),
                        theme::ACCENT_TELEMETRY,
                    );
                    let pill_w = step_galley.size().x + 18.0;
                    let is_failed = job.stage == InstallStage::Failed;
                    let action_btn_w = if is_failed { 56.0 } else { 24.0 };
                    let controls_w = pill_w + 8.0 + action_btn_w + 8.0 + 24.0;
                    let title_max_w = (row1_rect.width() - controls_w - 10.0).max(80.0);

                    let title_area = Rect::from_min_max(
                        row1_rect.min,
                        pos2(row1_rect.min.x + title_max_w, row1_rect.max.y),
                    );
                    ui.scope_builder(egui::UiBuilder::new().max_rect(title_area), |ui| {
                        ui.allocate_ui_with_layout(
                            vec2(title_max_w, 26.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                let max_t = if queued_extra > 0 {
                                    (title_max_w - 72.0).max(60.0)
                                } else {
                                    title_max_w
                                };
                                ui.set_max_width(title_max_w);
                                ui.allocate_ui_with_layout(
                                    vec2(max_t, 26.0),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.add(
                                            Label::new(
                                                RichText::new(&job.title)
                                                    .size(15.5)
                                                    .strong()
                                                    .color(theme::TEXT_PRIMARY),
                                            )
                                            .truncate(),
                                        );
                                    },
                                );
                                if queued_extra > 0 {
                                    let q_text = format!("+{queued_extra} queued");
                                    ui.label(
                                        RichText::new(q_text).size(11.0).color(theme::TEXT_MUTED),
                                    );
                                }
                            },
                        );
                    });

                    let cancel_rect = Rect::from_center_size(
                        pos2(row1_rect.max.x - 12.0, row1_rect.center().y),
                        vec2(24.0, 24.0),
                    );
                    let pause_rect = Rect::from_min_max(
                        pos2(
                            cancel_rect.min.x - 8.0 - action_btn_w,
                            row1_rect.center().y - 12.0,
                        ),
                        pos2(cancel_rect.min.x - 8.0, row1_rect.center().y + 12.0),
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
                    if is_failed {
                        let retry_bg = if pause_resp.hovered() {
                            Color32::from_rgb(0xd9, 0xaa, 0x32)
                        } else {
                            Color32::from_rgb(0xc9, 0x9a, 0x26)
                        };
                        ui.painter()
                            .rect_filled(pause_rect, CornerRadius::same(6), retry_bg);
                        ui.painter().text(
                            pause_rect.center(),
                            Align2::CENTER_CENTER,
                            "Retry",
                            FontId::proportional(11.5),
                            Color32::from_rgb(0x14, 0x14, 0x16),
                        );
                        if pause_resp.clicked() {
                            interacted_button = true;
                            action = BottomDockAction::Retry(job.job_id.clone());
                        }
                    } else {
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
                        action = if is_failed {
                            BottomDockAction::Dismiss(job.job_id.clone())
                        } else {
                            BottomDockAction::Cancel(job.job_id.clone())
                        };
                    }

                    // Middle Row (8px gap): 8px capsule progress bar
                    ui.add_space(8.0);
                    let (bar_rect, _) =
                        ui.allocate_exact_size(vec2(right_col.width(), 8.0), Sense::hover());
                    let anim_prog = ctx.animate_value_with_time(
                        egui::Id::new(("dock_prog", &job.job_id)),
                        job.progress.clamp(0.0, 1.0),
                        0.15,
                    );
                    let bar_radius = CornerRadius::same(4);
                    let bp = ui.painter();
                    bp.rect_filled(bar_rect, bar_radius, Color32::from_rgb(0x16, 0x17, 0x1a));
                    bp.rect_stroke(
                        bar_rect,
                        bar_radius,
                        Stroke::new(1.0_f32, Color32::from_rgb(0x2e, 0x30, 0x36)),
                        StrokeKind::Inside,
                    );
                    if anim_prog > 0.005 {
                        let fill_w = (bar_rect.width() * anim_prog).max(8.0);
                        let fill_rect =
                            Rect::from_min_size(bar_rect.min, vec2(fill_w, bar_rect.height()));
                        let mut mesh = egui::Mesh::default();
                        let c_left = Color32::from_rgb(0x8a, 0x63, 0x19);
                        let c_mid = Color32::from_rgb(0xc9, 0x9a, 0x26);
                        let c_right = Color32::from_rgb(0xde, 0xb0, 0x32);
                        let mid_x = fill_rect.center().x;
                        let i0 = mesh.vertices.len() as u32;
                        mesh.colored_vertex(fill_rect.left_top(), c_left);
                        mesh.colored_vertex(pos2(mid_x, fill_rect.min.y), c_mid);
                        mesh.colored_vertex(fill_rect.right_top(), c_right);
                        mesh.colored_vertex(fill_rect.left_bottom(), c_left);
                        mesh.colored_vertex(pos2(mid_x, fill_rect.max.y), c_mid);
                        mesh.colored_vertex(fill_rect.right_bottom(), c_right);
                        mesh.add_triangle(i0, i0 + 1, i0 + 3);
                        mesh.add_triangle(i0 + 1, i0 + 4, i0 + 3);
                        mesh.add_triangle(i0 + 1, i0 + 2, i0 + 4);
                        mesh.add_triangle(i0 + 2, i0 + 5, i0 + 4);
                        bp.with_clip_rect(fill_rect).add(mesh);
                    }

                    // Status Row (6px gap): Rotating Alakazam Verb with ping-pong dots + percentage + ETA
                    ui.add_space(6.0);
                    let verb = format_install_verb_animated(
                        job.stage,
                        elapsed,
                        job.stage != InstallStage::Paused,
                    );
                    let pct_text = format!("{:.0}%", anim_prog * 100.0);
                    let status_str = if let Some(eta) = estimate_eta(job) {
                        format!("{verb} · {pct_text} · {eta}")
                    } else {
                        format!("{verb} · {pct_text}")
                    };
                    ui.label(
                        RichText::new(status_str)
                            .size(12.5)
                            .color(Color32::from_rgb(0xf0, 0xed, 0xe6)),
                    );
                });

                // Divider (10px top/bottom margin)
                ui.add_space(10.0);
                let (div_rect, _) =
                    ui.allocate_exact_size(vec2(inner.width(), 1.0), Sense::hover());
                ui.painter()
                    .rect_filled(div_rect, CornerRadius::ZERO, theme::BORDER);
                ui.add_space(10.0);

                // Row 4: Downloaded metric on left (no spoon) + 4 aligned step pills on right
                ui.allocate_ui_with_layout(
                    vec2(inner.width(), 24.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        icons::paint_glyph(
                            ui.painter(),
                            pos2(ui.cursor().min.x + 7.0, ui.cursor().min.y + 12.0),
                            icons::DOWNLOAD_SIMPLE,
                            13.0,
                            Color32::from_rgb(0x7e, 0x80, 0x8a),
                        );
                        ui.add_space(16.0);
                        ui.add(
                            Label::new(
                                RichText::new(format_dock_footer_metric(job))
                                    .size(12.0)
                                    .color(Color32::from_rgb(0xb4, 0xb4, 0xbc)),
                            )
                            .truncate(),
                        );

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let step_names = ["1 Download", "2 Verify", "3 Unpack", "4 Setup"];
                            let mut pill_specs = Vec::with_capacity(4);
                            let mut total_pills_w = 0.0_f32;
                            for (i, label) in step_names.iter().enumerate() {
                                let idx = i + 1;
                                let fg = if idx < step.step_index {
                                    Color32::from_rgb(0x4e, 0xa6, 0x7a)
                                } else if idx == step.step_index {
                                    Color32::from_rgb(0xf0, 0xed, 0xe6)
                                } else {
                                    Color32::from_rgb(0x7e, 0x80, 0x8a)
                                };
                                let font = FontId::proportional(11.5);
                                let galley =
                                    ui.painter().layout_no_wrap((*label).to_string(), font, fg);
                                let icon_w = if idx <= step.step_index { 12.0 } else { 0.0 };
                                let w = galley.size().x + icon_w + 14.0;
                                total_pills_w += w;
                                pill_specs.push((idx, galley, fg, w));
                            }
                            total_pills_w += 6.0 * 3.0;
                            let (strip_rect, _) =
                                ui.allocate_exact_size(vec2(total_pills_w, 24.0), Sense::hover());
                            ui.scope_builder(
                                egui::UiBuilder::new()
                                    .max_rect(strip_rect)
                                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    for (idx, galley, fg, w) in pill_specs {
                                        let (p_rect, _) =
                                            ui.allocate_exact_size(vec2(w, 24.0), Sense::hover());
                                        let (bg, border) = if idx < step.step_index {
                                            (
                                                Color32::from_rgb(0x1c, 0x2d, 0x24),
                                                Color32::from_rgb(0x2e, 0x54, 0x40),
                                            )
                                        } else if idx == step.step_index {
                                            (
                                                Color32::from_rgb(0x25, 0x22, 0x16),
                                                Color32::from_rgb(0x59, 0x43, 0x1b),
                                            )
                                        } else {
                                            (
                                                Color32::from_rgb(0x16, 0x17, 0x1a),
                                                Color32::from_rgb(0x2e, 0x30, 0x36),
                                            )
                                        };
                                        ui.painter().rect(
                                            p_rect,
                                            CornerRadius::same(6),
                                            bg,
                                            Stroke::new(1.0_f32, border),
                                            StrokeKind::Inside,
                                        );
                                        let mut text_x = p_rect.min.x + 7.0;
                                        if idx < step.step_index {
                                            let cy = p_rect.center().y;
                                            let cx = p_rect.min.x + 12.0;
                                            let chk = Stroke::new(
                                                1.5_f32,
                                                Color32::from_rgb(0x4e, 0xa6, 0x7a),
                                            );
                                            ui.painter().line_segment(
                                                [pos2(cx - 3.5, cy), pos2(cx - 0.5, cy + 3.0)],
                                                chk,
                                            );
                                            ui.painter().line_segment(
                                                [
                                                    pos2(cx - 0.5, cy + 3.0),
                                                    pos2(cx + 4.0, cy - 3.0),
                                                ],
                                                chk,
                                            );
                                            text_x += 12.0;
                                        } else if idx == step.step_index {
                                            ui.painter().circle_filled(
                                                pos2(p_rect.min.x + 12.0, p_rect.center().y),
                                                3.0,
                                                Color32::from_rgb(0xde, 0xb0, 0x32),
                                            );
                                            text_x += 12.0;
                                        }
                                        ui.painter().galley(
                                            pos2(text_x, p_rect.center().y - galley.size().y * 0.5),
                                            galley,
                                            fg,
                                        );
                                    }
                                },
                            );
                        });
                    },
                );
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
            upload_mbps: 0.0,
            eta_seconds: None,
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
