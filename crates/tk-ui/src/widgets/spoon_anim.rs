use crate::theme;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, StrokeKind, Ui, pos2, vec2};
use std::f32::consts::TAU;
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

static SPRITE_STRIP_CACHE: OnceLock<Option<egui::TextureHandle>> = OnceLock::new();

/// Computes the UV slice rect and frame index for a horizontal PNG sprite strip at 24 FPS.
pub fn sprite_strip_uv(tex_width: f32, tex_height: f32, elapsed_secs: f64) -> (Rect, usize) {
    let h = tex_height.max(1.0);
    let frame_count = ((tex_width / h).floor() as usize).max(1);
    let frame_idx = ((elapsed_secs.max(0.0) * 24.0).floor() as usize) % frame_count;
    let u0 = frame_idx as f32 / frame_count as f32;
    let u1 = (frame_idx + 1) as f32 / frame_count as f32;
    (Rect::from_min_max(pos2(u0, 0.0), pos2(u1, 1.0)), frame_idx)
}

fn load_sprite_strip_once(ctx: &egui::Context) -> Option<&'static egui::TextureHandle> {
    SPRITE_STRIP_CACHE
        .get_or_init(|| {
            let path = Path::new("assets/spoon_bend_strip.png");
            let bytes = std::fs::read(path).ok()?;
            let img = image::load_from_memory(&bytes).ok()?;
            let rgba = img.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let color_img = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
            Some(ctx.load_texture("spoon_bend_strip", color_img, egui::TextureOptions::LINEAR))
        })
        .as_ref()
}

/// Renders the stubbed spoon-bending progress widget (`44x44px` standard or `28x28px` / `16x16px`
/// compact variants). Automatically requests ~24 FPS repaints only while rendered.
pub fn render_spoon_widget(ui: &mut Ui, size_px: f32, active: bool) {
    let ctx = ui.ctx().clone();
    let elapsed = ctx.input(|i| i.time);
    if active {
        ctx.request_repaint_after(Duration::from_millis(41));
    }

    let (rect, _) = ui.allocate_exact_size(vec2(size_px, size_px), egui::Sense::hover());
    let radius = CornerRadius::same(if size_px >= 36.0 { 10 } else { 6 });
    let p = ui.painter();

    p.rect_filled(rect, radius, Color32::from_rgb(0x16, 0x17, 0x1a));
    p.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, theme::BORDER),
        StrokeKind::Inside,
    );

    if let Some(tex) = load_sprite_strip_once(&ctx) {
        let sz = tex.size_vec2();
        let (uv, _) = sprite_strip_uv(sz.x, sz.y, elapsed);
        p.image(tex.id(), rect.shrink(2.0), uv, Color32::WHITE);
        return;
    }

    // Minimal pulsing #deb032 kinetic arc stub
    let pulse = if active {
        0.55 + 0.45 * ((elapsed as f32 * 3.2).sin() * 0.5 + 0.5)
    } else {
        0.4
    };
    let arc_col = Color32::from_rgba_unmultiplied(
        theme::ACCENT_TELEMETRY.r(),
        theme::ACCENT_TELEMETRY.g(),
        theme::ACCENT_TELEMETRY.b(),
        (255.0 * pulse).round() as u8,
    );
    let r = (size_px * 0.28).max(4.0);
    let center = rect.center();
    let start_angle = if active {
        (elapsed as f32 * 2.8) % TAU
    } else {
        0.0
    };
    let span = TAU * 0.62;
    let steps = 14usize;
    let pts: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let a = start_angle + (i as f32 / steps as f32) * span;
            pos2(center.x + a.cos() * r, center.y + a.sin() * r)
        })
        .collect();
    p.add(egui::Shape::line(
        pts,
        Stroke::new(if size_px >= 36.0 { 2.0_f32 } else { 1.5_f32 }, arc_col),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sprite_strip_uv_calculates_frames_at_24_fps() {
        let (uv0, idx0) = sprite_strip_uv(264.0, 44.0, 0.0);
        assert_eq!(idx0, 0);
        assert!((uv0.min.x - 0.0).abs() < 1e-4);
        assert!((uv0.max.x - 1.0 / 6.0).abs() < 1e-4);

        let (uv1, idx1) = sprite_strip_uv(264.0, 44.0, 1.0 / 24.0 + 0.001);
        assert_eq!(idx1, 1);
        assert!((uv1.min.x - 1.0 / 6.0).abs() < 1e-4);
    }
}
