use eframe::egui::{self, Color32, Rect, Sense, Ui, pos2, vec2};
use std::sync::OnceLock;
use std::time::Duration;

const SPOON_FRAME_1: &[u8] = include_bytes!("../../../../icons/1.svg");
const SPOON_FRAME_2: &[u8] = include_bytes!("../../../../icons/2.svg");
const SPOON_FRAME_3: &[u8] = include_bytes!("../../../../icons/3.svg");
const HEADER_LOGO_SVG: &[u8] = include_bytes!("../../../../icons/iconinsidetheapp.svg");

#[derive(Clone)]
struct CachedSvg {
    tex: egui::TextureHandle,
    intrinsic_w: f32,
    intrinsic_h: f32,
}

static SPOON_FRAMES_CACHE: OnceLock<Option<[CachedSvg; 3]>> = OnceLock::new();
static HEADER_LOGO_CACHE: OnceLock<Option<CachedSvg>> = OnceLock::new();

/// Computes `(width, height)` scaled to `target_h` while preserving intrinsic SVG aspect ratio
/// and clamping width to `max_w`.
pub fn fit_svg_aspect(intrinsic_w: f32, intrinsic_h: f32, target_h: f32, max_w: f32) -> (f32, f32) {
    let aspect = (intrinsic_w.max(1.0) / intrinsic_h.max(1.0)).max(0.01);
    let w = (target_h * aspect).round().min(max_w.max(1.0));
    let h = (w / aspect).round().min(target_h);
    (w, h)
}

/// Fits an intrinsic SVG `(intrinsic_w, intrinsic_h)` proportionally inside a `box_size x box_size`
/// square without stretching or clipping.
pub fn fit_svg_in_square(intrinsic_w: f32, intrinsic_h: f32, box_size: f32) -> (f32, f32) {
    let w = intrinsic_w.max(1.0);
    let h = intrinsic_h.max(1.0);
    let scale = (box_size / w).min(box_size / h);
    ((w * scale).max(1.0), (h * scale).max(1.0))
}

/// Ping-pong sequence `[0, 1, 2, 1]` at `240 ms` per frame (~4.15 FPS).
pub fn ping_pong_frame_index(elapsed_secs: f64) -> usize {
    const SEQ: [usize; 4] = [0, 1, 2, 1];
    let step = ((elapsed_secs.max(0.0) / 0.24).floor() as usize) % SEQ.len();
    SEQ[step]
}

fn rasterize_svg_2x(
    ctx: &egui::Context,
    name: &str,
    svg_bytes: &[u8],
    target_h_2x: u32,
) -> Option<CachedSvg> {
    let tree = resvg::usvg::Tree::from_data(svg_bytes, &resvg::usvg::Options::default()).ok()?;
    let sz = tree.size();
    let intrinsic_w = sz.width().max(1.0);
    let intrinsic_h = sz.height().max(1.0);

    let px_h = target_h_2x.max(2);
    let px_w = ((px_h as f32 * (intrinsic_w / intrinsic_h)).round() as u32).max(2);

    let mut pixmap = resvg::tiny_skia::Pixmap::new(px_w, px_h)?;
    let sx = px_w as f32 / intrinsic_w;
    let sy = px_h as f32 / intrinsic_h;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(sx, sy),
        &mut pixmap.as_mut(),
    );

    let color_img =
        egui::ColorImage::from_rgba_premultiplied([px_w as usize, px_h as usize], pixmap.data());
    let tex = ctx.load_texture(name, color_img, egui::TextureOptions::LINEAR);
    Some(CachedSvg {
        tex,
        intrinsic_w,
        intrinsic_h,
    })
}

fn load_spoon_frames_once(ctx: &egui::Context) -> Option<&'static [CachedSvg; 3]> {
    SPOON_FRAMES_CACHE
        .get_or_init(|| {
            let f1 = rasterize_svg_2x(ctx, "spoon_svg_1", SPOON_FRAME_1, 136)?;
            let f2 = rasterize_svg_2x(ctx, "spoon_svg_2", SPOON_FRAME_2, 136)?;
            let f3 = rasterize_svg_2x(ctx, "spoon_svg_3", SPOON_FRAME_3, 136)?;
            Some([f1, f2, f3])
        })
        .as_ref()
}

fn load_header_logo_once(ctx: &egui::Context) -> Option<&'static CachedSvg> {
    HEADER_LOGO_CACHE
        .get_or_init(|| rasterize_svg_2x(ctx, "tk_header_logo_svg", HEADER_LOGO_SVG, 56))
        .as_ref()
}

/// Renders `icons/iconinsidetheapp.svg` proportionally in the top-left header (`target_h = 28.0` px,
/// `max_width = 180.0` px).
pub fn render_header_logo(ui: &mut Ui, max_width: f32) -> egui::Response {
    let ctx = ui.ctx().clone();
    let (w, h) = if let Some(logo) = load_header_logo_once(&ctx) {
        fit_svg_aspect(
            logo.intrinsic_w,
            logo.intrinsic_h,
            28.0,
            max_width.min(180.0),
        )
    } else {
        (50.0_f32.min(max_width), 28.0)
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    if let Some(logo) = load_header_logo_once(&ctx) {
        ui.painter().image(
            logo.tex.id(),
            rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }
    resp
}

/// Renders the 3-frame ping-pong spoon-bending SVG animation (`1.svg -> 2.svg -> 3.svg -> 2.svg` at
/// 240 ms/frame). Requests repaints only while `active` is true.
pub fn render_spoon_widget(ui: &mut Ui, size_px: f32, active: bool) {
    let ctx = ui.ctx().clone();
    let elapsed = ctx.input(|i| i.time);
    if active {
        ctx.request_repaint_after(Duration::from_millis(120));
    }

    let (rect, _) = ui.allocate_exact_size(vec2(size_px, size_px), Sense::hover());
    if let Some(frames) = load_spoon_frames_once(&ctx) {
        let idx = if active {
            ping_pong_frame_index(elapsed)
        } else {
            0
        };
        let frame = &frames[idx];
        let (draw_w, draw_h) = fit_svg_in_square(frame.intrinsic_w, frame.intrinsic_h, size_px);
        let draw_rect = Rect::from_center_size(rect.center(), vec2(draw_w, draw_h));
        ui.painter().image(
            frame.tex.id(),
            draw_rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_intrinsic_aspect_ratio_scales_without_stretching() {
        let (w, h) = fit_svg_aspect(1920.0, 1080.0, 28.0, 180.0);
        assert_eq!(w, 50.0);
        assert_eq!(h, 28.0);

        let (sq_w, sq_h) = fit_svg_in_square(1920.0, 1080.0, 44.0);
        assert!((sq_w - 44.0).abs() < 1e-4);
        assert!((sq_h - 24.75).abs() < 1e-4);
    }

    #[test]
    fn ping_pong_frame_index_follows_0_1_2_1_sequence() {
        assert_eq!(ping_pong_frame_index(0.00), 0);
        assert_eq!(ping_pong_frame_index(0.25), 1);
        assert_eq!(ping_pong_frame_index(0.49), 2);
        assert_eq!(ping_pong_frame_index(0.73), 1);
        assert_eq!(ping_pong_frame_index(0.97), 0);
    }
}
