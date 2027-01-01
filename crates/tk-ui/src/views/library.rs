use crate::app::TelekinesisApp;
use crate::backend::BackendCommand;
use crate::view_model::InspectorTab;
use crate::{icons, theme};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Ui,
    pos2, vec2,
};
#[cfg(not(target_os = "linux"))]
use tk_core::GameEntry;
#[cfg(target_os = "linux")]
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

/// Computes exact 2:3 vertical poster card dimensions fitted edge-to-edge inside `avail_width`
/// around `target_tile_w` (`130.0..=260.0`, default `165.0`).
pub fn compute_poster_grid_metrics(avail_width: f32, target_tile_w: f32) -> PosterGridMetrics {
    let target = target_tile_w.clamp(130.0, 260.0);
    let gutter = 12.0;
    let cols = ((avail_width + gutter) / (target + gutter))
        .round()
        .max(1.0) as usize;
    let cover_w = ((avail_width - gutter * (cols.saturating_sub(1)) as f32) / cols as f32)
        .floor()
        .max(80.0);
    let cover_h = (cover_w * 1.5).round();
    let footer_h = 0.0;
    PosterGridMetrics {
        cols,
        gutter,
        cover_w,
        cover_h,
        footer_h,
        total_card_h: cover_h,
    }
}

/// Computes center-crop UV coordinates so any aspect-ratio texture fills a 2:3 rect without stretching,
/// with optional hover zoom applied inside the cropped region.
pub fn center_crop_uv(tex_size: [f32; 2], target_size: [f32; 2], zoom: f32) -> Rect {
    let tex_w = tex_size[0].max(1.0);
    let tex_h = tex_size[1].max(1.0);
    let tgt_w = target_size[0].max(1.0);
    let tgt_h = target_size[1].max(1.0);

    let tex_aspect = tex_w / tex_h;
    let tgt_aspect = tgt_w / tgt_h;

    let (u_span, v_span) = if tex_aspect > tgt_aspect {
        ((tgt_aspect / tex_aspect).clamp(0.01, 1.0), 1.0)
    } else {
        (1.0, (tex_aspect / tgt_aspect).clamp(0.01, 1.0))
    };

    let z = zoom.max(1.0);
    let u_half = (u_span / z) * 0.5;
    let v_half = (v_span / z) * 0.5;
    Rect::from_min_max(
        pos2(0.5 - u_half, 0.5 - v_half),
        pos2(0.5 + u_half, 0.5 + v_half),
    )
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

    let card_hovered = ui.rect_contains_pointer(card_rect);
    let hover_t = ctx.animate_bool_with_time(card_id.with("hover"), card_hovered, 0.14);
    let lift_y = -3.0 * hover_t;

    let cover_rect = Rect::from_min_size(
        pos2(card_rect.min.x, card_rect.min.y + lift_y),
        vec2(metrics.cover_w, metrics.cover_h),
    );

    let radius = CornerRadius::same(8);
    {
        let p = ui.painter();
        p.rect_filled(cover_rect, radius, Color32::from_rgb(0x1e, 0x1f, 0x22));
    }

    if let Some(tex) = cover_tex {
        let tex_sz = tex.size_vec2();
        let zoom = 1.0 + 0.03 * hover_t;
        let uv = center_crop_uv(
            [tex_sz.x, tex_sz.y],
            [cover_rect.width(), cover_rect.height()],
            zoom,
        );
        let mut img = egui::Image::new((tex.id(), cover_rect.size()))
            .uv(uv)
            .corner_radius(radius);
        if game.is_uninstalled {
            img = img.tint(Color32::from_rgba_unmultiplied(150, 150, 158, 120));
        }
        img.paint_at(ui, cover_rect);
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

        #[cfg(target_os = "windows")]
        let plat_label = if game.steam_app_id.is_some() {
            "Installed"
        } else {
            "Local"
        };
        #[cfg(not(target_os = "windows"))]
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
    let is_gamepad_focus = app.gamepad_mode && is_selected;
    ui.painter().rect_stroke(
        cover_rect,
        radius,
        Stroke::new(
            if is_gamepad_focus { 2.5_f32 } else { 1.5_f32 },
            if is_gamepad_focus {
                Color32::from_rgb(0xde, 0xb0, 0x32)
            } else {
                border_col
            },
        ),
        StrokeKind::Inside,
    );

    if game.is_uninstalled {
        let pill_rect = Rect::from_min_size(
            pos2(cover_rect.min.x + 8.0, cover_rect.min.y + 8.0),
            vec2(76.0, 20.0),
        );
        ui.painter().rect(
            pill_rect,
            theme::RADIUS_PILL,
            Color32::from_rgb(0x16, 0x16, 0x18),
            Stroke::new(1.0_f32, Color32::from_rgb(0x2e, 0x30, 0x36)),
            StrokeKind::Inside,
        );
        ui.painter().text(
            pill_rect.center(),
            Align2::CENTER_CENTER,
            app.tr(crate::i18n::TextKey::Uninstalled),
            FontId::proportional(11.0),
            Color32::from_rgb(0x7e, 0x80, 0x8a),
        );
    }

    let scrim_t = if is_running { 1.0 } else { hover_t };
    let is_fav = app.favorites.contains(&game.game_id);
    if is_fav || hover_t > 0.01 {
        let star_rect = Rect::from_min_size(
            pos2(cover_rect.max.x - 26.0, cover_rect.min.y + 6.0),
            vec2(20.0, 20.0),
        );
        let star_resp = ui.interact(
            star_rect,
            ui.id().with(("card_star", &game.game_id)),
            Sense::click(),
        );
        let alpha = if is_fav {
            255
        } else {
            (255.0 * hover_t).round().clamp(0.0, 255.0) as u8
        };
        let badge_bg = Color32::from_rgba_unmultiplied(
            0x16,
            0x16,
            0x18,
            ((if star_resp.hovered() { 220.0 } else { 170.0 }) * if is_fav { 1.0 } else { hover_t })
                .round() as u8,
        );
        ui.painter()
            .circle_filled(star_rect.center(), 10.0, badge_bg);
        let star_col = if is_fav {
            Color32::from_rgba_unmultiplied(0xde, 0xb0, 0x32, alpha)
        } else {
            Color32::from_rgba_unmultiplied(0xf0, 0xed, 0xe6, alpha)
        };
        icons::paint_star_icon(ui.painter(), star_rect.center(), 6.5, is_fav, star_col);
        if star_resp.clicked() {
            if is_fav {
                app.favorites.remove(&game.game_id);
            } else {
                app.favorites.insert(game.game_id.clone());
            }
        }
    }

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
        let alpha = (255.0 * scrim_t).round() as u8;
        if is_running {
            let stop_bg = if play_resp.hovered() {
                Color32::from_rgb(0x96, 0x44, 0x3a)
            } else {
                Color32::from_rgb(0x2a, 0x1b, 0x19)
            };
            ui.painter().rect(
                play_rect,
                theme::RADIUS_CONTROL,
                Color32::from_rgba_unmultiplied(stop_bg.r(), stop_bg.g(), stop_bg.b(), alpha),
                Stroke::new(
                    1.0_f32,
                    Color32::from_rgba_unmultiplied(0x96, 0x44, 0x3a, alpha),
                ),
                StrokeKind::Inside,
            );
            let sq = Rect::from_center_size(
                pos2(play_rect.min.x + 13.0, play_rect.center().y),
                vec2(7.0, 7.0),
            );
            ui.painter().rect_filled(
                sq,
                CornerRadius::same(1),
                Color32::from_rgba_unmultiplied(0xf0, 0xed, 0xe6, alpha),
            );
            ui.painter().text(
                pos2(play_rect.min.x + 22.0, play_rect.center().y),
                Align2::LEFT_CENTER,
                "Stop",
                FontId::proportional(11.5),
                Color32::from_rgba_unmultiplied(0xf0, 0xed, 0xe6, alpha),
            );
            if play_resp.clicked() {
                app.send_cmd(BackendCommand::StopGame {
                    game_id: game.game_id.clone(),
                });
            }
        } else {
            let play_bg = if play_resp.hovered() {
                Color32::from_rgb(0xd9, 0xaa, 0x32)
            } else {
                theme::ACCENT_PRIMARY
            };
            ui.painter().rect_filled(
                play_rect,
                theme::RADIUS_CONTROL,
                Color32::from_rgba_unmultiplied(play_bg.r(), play_bg.g(), play_bg.b(), alpha),
            );
            let action_label = if game.is_uninstalled {
                "Install"
            } else {
                "Play"
            };
            ui.painter().text(
                play_rect.center(),
                Align2::CENTER_CENTER,
                action_label,
                FontId::proportional(11.5),
                Color32::from_rgba_unmultiplied(0x14, 0x14, 0x16, alpha),
            );
            if play_resp.clicked() {
                if game.is_uninstalled {
                    app.send_cmd(BackendCommand::ReinstallGame {
                        game_id: game.game_id.clone(),
                    });
                } else {
                    app.send_cmd(BackendCommand::LaunchGame {
                        game_id: game.game_id.clone(),
                    });
                }
            }
        }

        let playtime_str = tk_core::format_playtime(game.playtime_seconds);
        ui.painter().text(
            pos2(bar.max.x - 8.0, bar.center().y),
            Align2::RIGHT_CENTER,
            &playtime_str,
            FontId::proportional(12.0),
            Color32::from_rgba_unmultiplied(0xf0, 0xed, 0xe6, (255.0 * scrim_t).round() as u8),
        );

        #[cfg(target_os = "linux")]
        if game.fsr4_mode != Fsr4Mode::Off && bar.width() >= 165.0 {
            let pill = Rect::from_min_size(
                pos2(play_rect.max.x + 6.0, bar.center().y - 9.0),
                vec2(40.0, 18.0),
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
    resp.context_menu(|ui| {
        if is_running {
            if ui.button("Stop").clicked() {
                app.send_cmd(BackendCommand::StopGame {
                    game_id: game.game_id.clone(),
                });
                ui.close();
            }
        } else if game.is_uninstalled {
            if ui.button("Install").clicked() {
                app.send_cmd(BackendCommand::ReinstallGame {
                    game_id: game.game_id.clone(),
                });
                ui.close();
            }
        } else if ui.button("Play").clicked() {
            app.send_cmd(BackendCommand::LaunchGame {
                game_id: game.game_id.clone(),
            });
            ui.close();
        }
        if ui.button("Inspect").clicked() {
            app.inspector_game_id = Some(game.game_id.clone());
            app.right_dock_open = true;
            app.inspector_tab = InspectorTab::Inspector;
            app.send_cmd(BackendCommand::LoadGameDetails {
                game_id: game.game_id.clone(),
            });
            ui.close();
        }
        if ui.button("Set Custom Cover Art...").clicked() {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("Images", &["png", "jpg", "jpeg", "webp"])
                .pick_file()
            {
                let mut updated = game.clone();
                updated.cover_path = Some(path.clone());
                if let Some(g_mut) = app.games.iter_mut().find(|g| g.game_id == game.game_id) {
                    g_mut.cover_path = Some(path);
                }
                app.send_cmd(BackendCommand::UpdateGameConfig(updated));
            }
            ui.close();
        }
        if game.cover_path.is_some() && ui.button("Reset Cover Art").clicked() {
            let mut updated = game.clone();
            updated.cover_path = None;
            if let Some(g_mut) = app.games.iter_mut().find(|g| g.game_id == game.game_id) {
                g_mut.cover_path = None;
            }
            app.send_cmd(BackendCommand::UpdateGameConfig(updated));
            ui.close();
        }
        if ui
            .button(RichText::new("Remove...").color(Color32::from_rgb(0x96, 0x44, 0x3a)))
            .clicked()
        {
            app.inspector_game_id = Some(game.game_id.clone());
            app.right_dock_open = true;
            app.inspector_tab = InspectorTab::Inspector;
            app.quick_delete_confirm = Some((game.game_id.clone(), false));
            ui.close();
        }
    });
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
        let narrow = compute_poster_grid_metrics(900.0, 165.0);
        assert_eq!(narrow.cols, 5);
        assert_eq!(narrow.gutter, 12.0);
        assert_eq!(narrow.cover_h, (narrow.cover_w * 1.5).round());
        assert_eq!(narrow.total_card_h, narrow.cover_h);

        let wide = compute_poster_grid_metrics(1200.0, 165.0);
        assert_eq!(wide.cols, 7);
        assert_eq!(wide.cover_h, (wide.cover_w * 1.5).round());
        assert_eq!(wide.total_card_h, wide.cover_h);

        let large_tiles = compute_poster_grid_metrics(1200.0, 260.0);
        assert_eq!(large_tiles.cols, 4);
        assert_eq!(large_tiles.footer_h, 0.0);
        assert_eq!(large_tiles.total_card_h, large_tiles.cover_h);
    }

    #[test]
    fn center_crop_uv_preserves_2_3_without_stretching() {
        // Wide 16:9 image cropped into 2:3
        let uv = center_crop_uv([1920.0, 1080.0], [200.0, 300.0], 1.0);
        assert!((uv.min.y - 0.0).abs() < 1e-4);
        assert!((uv.max.y - 1.0).abs() < 1e-4);
        assert!(uv.width() < 0.5);
    }
}
