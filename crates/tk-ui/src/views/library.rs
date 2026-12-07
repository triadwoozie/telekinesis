use crate::app::TelekinesisApp;
use crate::backend::BackendCommand;
use crate::theme;
use crate::view_model::InspectorTab;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2,
    vec2,
};
use tk_core::{Fsr4Mode, GameEntry, GamePlatform};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PosterGridMetrics {
    pub cols: usize,
    pub gutter: f32,
    pub cover_w: f32,
    pub cover_h: f32,
    pub footer_h: f32,
    pub total_card_h: f32,
}

/// Computes exact 2:3 vertical poster card dimensions from the available grid width.
pub fn compute_poster_grid_metrics(avail_width: f32) -> PosterGridMetrics {
    let cols = if avail_width < 1150.0 { 5 } else { 6 };
    let gutter = 14.0;
    let cover_w = ((avail_width - gutter * (cols as f32 - 1.0)) / cols as f32).max(110.0);
    let cover_h = (cover_w * 1.5).round();
    let footer_h = 44.0;
    PosterGridMetrics {
        cols,
        gutter,
        cover_w,
        cover_h,
        footer_h,
        total_card_h: cover_h + footer_h,
    }
}

pub fn render_cover_card(
    app: &mut TelekinesisApp,
    ctx: &egui::Context,
    ui: &mut Ui,
    game: &GameEntry,
    metrics: PosterGridMetrics,
) {
    let cover_tex = app.load_cover_texture(ctx, game);
    let is_selected = app.inspector_game_id.as_deref() == Some(&game.game_id);
    let is_running = app.running_ids.contains(&game.game_id);

    let card_id = ui.id().with(("library_card", &game.game_id));
    let (card_rect, resp) =
        ui.allocate_exact_size(vec2(metrics.cover_w, metrics.total_card_h), Sense::click());

    let hover_t = ctx.animate_bool_with_time(card_id.with("hover"), resp.hovered(), 0.14);
    let lift_y = -3.0 * hover_t;

    let cover_rect = Rect::from_min_size(
        pos2(card_rect.min.x, card_rect.min.y + lift_y),
        vec2(metrics.cover_w, metrics.cover_h),
    );
    let footer_rect = Rect::from_min_max(
        pos2(card_rect.min.x, card_rect.min.y + metrics.cover_h),
        card_rect.max,
    );

    let radius = CornerRadius::same(8);
    {
        let p = ui.painter();
        p.rect_filled(cover_rect, radius, Color32::from_rgb(0x1e, 0x1f, 0x22));
    }

    if let Some(tex) = cover_tex {
        let zoom = 1.0 + 0.03 * hover_t;
        let uv_margin = (1.0 - 1.0 / zoom) * 0.5;
        let uv = Rect::from_min_max(
            pos2(uv_margin, uv_margin),
            pos2(1.0 - uv_margin, 1.0 - uv_margin),
        );
        egui::Image::new((tex.id(), cover_rect.size()))
            .fit_to_exact_size(cover_rect.size())
            .maintain_aspect_ratio(true)
            .uv(uv)
            .corner_radius(radius)
            .paint_at(ui, cover_rect);
    } else {
        let p = ui.painter();
        let wrap_w = (metrics.cover_w - 20.0).max(40.0);
        let title_galley = p.layout(
            game.title.clone(),
            FontId::proportional(13.0),
            theme::TEXT_PRIMARY,
            wrap_w,
        );
        let title_pos = pos2(
            cover_rect.center().x - title_galley.size().x * 0.5,
            cover_rect.center().y - title_galley.size().y * 0.5 - 12.0,
        );
        p.galley(title_pos, title_galley, theme::TEXT_PRIMARY);

        let plat_label = match game.platform {
            GamePlatform::WindowsProton => "Proton-CachyOS",
            GamePlatform::LinuxNative => "Native Linux",
        };
        let pill_rect = Rect::from_center_size(
            pos2(cover_rect.center().x, cover_rect.center().y + 22.0),
            vec2((metrics.cover_w - 28.0).min(112.0), 20.0),
        );
        p.rect_filled(pill_rect, theme::RADIUS_PILL, theme::CONTROL_BG);
        p.text(
            pill_rect.center(),
            Align2::CENTER_CENTER,
            plat_label,
            FontId::proportional(10.5),
            theme::TEXT_MUTED,
        );
    }

    let border_t = if is_selected { 1.0 } else { hover_t };
    let border_col = lerp_color(theme::BORDER, theme::ACCENT_TELEMETRY, border_t);
    ui.painter().rect_stroke(
        cover_rect,
        radius,
        Stroke::new(1.5_f32, border_col),
        StrokeKind::Inside,
    );

    let scrim_t = if is_running { 1.0 } else { hover_t };
    if scrim_t > 0.01 {
        let bar = Rect::from_min_max(
            pos2(cover_rect.min.x + 1.5, cover_rect.max.y - 40.0),
            pos2(cover_rect.max.x - 1.5, cover_rect.max.y - 1.5),
        );
        let scrim_alpha = (195.0 * scrim_t).round() as u8;
        ui.painter().rect_filled(
            bar,
            CornerRadius {
                nw: 0,
                ne: 0,
                sw: 7,
                se: 7,
            },
            Color32::from_black_alpha(scrim_alpha),
        );

        let play_rect = Rect::from_min_size(
            pos2(bar.min.x + 8.0, bar.center().y - 11.0),
            vec2(58.0, 22.0),
        );
        let play_resp = ui.interact(
            play_rect,
            ui.id().with(("card_play", &game.game_id)),
            Sense::click(),
        );
        let play_bg = if play_resp.hovered() {
            theme::ACCENT_PRIMARY_HOVER
        } else {
            theme::ACCENT_PRIMARY
        };
        ui.painter().rect_filled(
            play_rect,
            theme::RADIUS_CONTROL,
            Color32::from_rgba_unmultiplied(
                play_bg.r(),
                play_bg.g(),
                play_bg.b(),
                (255.0 * scrim_t).round() as u8,
            ),
        );
        ui.painter().text(
            play_rect.center(),
            Align2::CENTER_CENTER,
            if is_running { "Running" } else { "Play" },
            theme::caption_font(),
            Color32::from_rgba_unmultiplied(
                theme::ON_GOLD_INK.r(),
                theme::ON_GOLD_INK.g(),
                theme::ON_GOLD_INK.b(),
                (255.0 * scrim_t).round() as u8,
            ),
        );
        if play_resp.clicked() && !is_running {
            app.send_cmd(BackendCommand::LaunchGame {
                game_id: game.game_id.clone(),
            });
        }

        if game.fsr4_mode != Fsr4Mode::Off {
            let pill = Rect::from_min_size(
                pos2(bar.max.x - 48.0, bar.center().y - 9.0),
                vec2(42.0, 18.0),
            );
            ui.painter().rect_filled(
                pill,
                theme::RADIUS_PILL,
                Color32::from_rgba_unmultiplied(
                    theme::CONTROL_BG.r(),
                    theme::CONTROL_BG.g(),
                    theme::CONTROL_BG.b(),
                    (230.0 * scrim_t).round() as u8,
                ),
            );
            ui.painter().text(
                pill.center(),
                Align2::CENTER_CENTER,
                "FSR 4",
                FontId::proportional(10.0),
                Color32::from_rgba_unmultiplied(
                    theme::ACCENT_TELEMETRY.r(),
                    theme::ACCENT_TELEMETRY.g(),
                    theme::ACCENT_TELEMETRY.b(),
                    (255.0 * scrim_t).round() as u8,
                ),
            );
        }
    }

    if resp.clicked() {
        app.inspector_game_id = Some(game.game_id.clone());
        app.right_dock_open = true;
        app.inspector_tab = InspectorTab::Inspector;
        app.send_cmd(BackendCommand::LoadGameDetails {
            game_id: game.game_id.clone(),
        });
    }

    // Footer metadata block (44px total height, 8px top padding):
    // 1-line truncated game title (13px SemiBold #f0ede6) + 1-line platform/runner (11px #7e808a)
    let footer_inner = Rect::from_min_max(
        pos2(footer_rect.min.x, footer_rect.min.y + 8.0),
        footer_rect.max,
    );
    let p = ui.painter();
    let title_galley = p.layout_no_wrap(
        truncate_with_ellipsis(&game.title, metrics.cover_w, 13.0, p),
        FontId::proportional(13.0),
        theme::TEXT_PRIMARY,
    );
    p.galley(
        Pos2::new(footer_inner.min.x, footer_inner.min.y),
        title_galley,
        theme::TEXT_PRIMARY,
    );

    let sub_text = if is_running {
        "Running"
    } else if !game.runner_id.trim().is_empty() {
        game.runner_id.as_str()
    } else {
        match game.platform {
            GamePlatform::WindowsProton => "Proton-CachyOS",
            GamePlatform::LinuxNative => "Native Linux",
        }
    };
    let sub_color = if is_running {
        theme::STATUS_OK
    } else {
        Color32::from_rgb(0x7e, 0x80, 0x8a)
    };
    let sub_galley = p.layout_no_wrap(
        truncate_with_ellipsis(sub_text, metrics.cover_w, 11.0, p),
        FontId::proportional(11.0),
        sub_color,
    );
    p.galley(
        Pos2::new(footer_inner.min.x, footer_inner.min.y + 18.0),
        sub_galley,
        sub_color,
    );
}

fn truncate_with_ellipsis(text: &str, max_width: f32, font_size: f32, p: &egui::Painter) -> String {
    let font = FontId::proportional(font_size);
    if p.layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE)
        .size()
        .x
        <= max_width
    {
        return text.to_string();
    }
    let mut out = String::new();
    for ch in text.chars() {
        let mut candidate = out.clone();
        candidate.push(ch);
        candidate.push_str("...");
        if p.layout_no_wrap(candidate, font.clone(), Color32::WHITE)
            .size()
            .x
            > max_width
        {
            break;
        }
        out.push(ch);
    }
    out.push_str("...");
    out
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| -> u8 {
        (f32::from(x) + (f32::from(y) - f32::from(x)) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color32::from_rgba_unmultiplied(
        lerp(a.r(), b.r()),
        lerp(a.g(), b.g()),
        lerp(a.b(), b.b()),
        lerp(a.a(), b.a()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poster_grid_metrics_respects_breakpoints_and_2_3_aspect_ratio() {
        let narrow = compute_poster_grid_metrics(900.0);
        assert_eq!(narrow.cols, 5);
        assert_eq!(narrow.gutter, 14.0);
        assert_eq!(narrow.cover_h, (narrow.cover_w * 1.5).round());
        assert_eq!(narrow.total_card_h, narrow.cover_h + 44.0);

        let wide = compute_poster_grid_metrics(1200.0);
        assert_eq!(wide.cols, 6);
        assert_eq!(wide.cover_h, (wide.cover_w * 1.5).round());
        assert_eq!(wide.total_card_h, wide.cover_h + 44.0);
    }
}
