//! Custom Adwaita-style vector icons and Dori-adapted installer widgets.
use crate::theme;
use egui::{
    Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Response, Sense, Shape, Stroke,
    StrokeKind, Ui, Vec2, pos2, vec2,
};

#[allow(dead_code)]
pub fn paint_plus_icon(p: &Painter, c: Pos2, size: f32, color: Color32) {
    let r = size * 0.42;
    let s = Stroke::new(1.6_f32, color);
    p.line_segment([pos2(c.x - r, c.y), pos2(c.x + r, c.y)], s);
    p.line_segment([pos2(c.x, c.y - r), pos2(c.x, c.y + r)], s);
}

#[allow(dead_code)]
pub fn paint_search_icon(p: &Painter, c: Pos2, size: f32, color: Color32) {
    let r = size * 0.28;
    let center = pos2(c.x - 1.5, c.y - 1.5);
    p.circle_stroke(center, r, Stroke::new(1.4_f32, color));
    p.line_segment(
        [
            pos2(center.x + r * 0.72, center.y + r * 0.72),
            pos2(c.x + size * 0.4, c.y + size * 0.4),
        ],
        Stroke::new(1.5_f32, color),
    );
}

#[allow(dead_code)]
pub fn paint_play_icon(p: &Painter, c: Pos2, size: f32, color: Color32) {
    let r = size * 0.42;
    let pts = vec![
        pos2(c.x - r * 0.65, c.y - r * 0.85),
        pos2(c.x + r * 0.95, c.y),
        pos2(c.x - r * 0.65, c.y + r * 0.85),
    ];
    p.add(Shape::convex_polygon(pts, color, Stroke::NONE));
}

#[allow(dead_code)]
pub fn paint_pause_icon(p: &Painter, c: Pos2, size: f32, color: Color32) {
    let h = size * 0.42;
    let w = (size * 0.16).max(2.0);
    let gap = size * 0.16;
    p.rect_filled(
        Rect::from_center_size(pos2(c.x - gap, c.y), vec2(w, h * 2.0)),
        CornerRadius::same(1),
        color,
    );
    p.rect_filled(
        Rect::from_center_size(pos2(c.x + gap, c.y), vec2(w, h * 2.0)),
        CornerRadius::same(1),
        color,
    );
}

pub fn paint_chevron(p: &Painter, c: Pos2, size: f32, open: bool, color: Color32) {
    let r = size * 0.32;
    let pts = if open {
        vec![
            pos2(c.x - r, c.y - r * 0.45),
            pos2(c.x, c.y + r * 0.55),
            pos2(c.x + r, c.y - r * 0.45),
        ]
    } else {
        vec![
            pos2(c.x - r * 0.45, c.y - r),
            pos2(c.x + r * 0.55, c.y),
            pos2(c.x - r * 0.45, c.y + r),
        ]
    };
    p.add(Shape::line(pts, Stroke::new(1.5_f32, color)));
}

pub fn paint_check_icon(p: &Painter, c: Pos2, size: f32, color: Color32) {
    let r = size * 0.36;
    let pts = vec![
        pos2(c.x - r, c.y + r * 0.05),
        pos2(c.x - r * 0.2, c.y + r * 0.8),
        pos2(c.x + r, c.y - r * 0.7),
    ];
    p.add(Shape::line(pts, Stroke::new(1.7_f32, color)));
}

#[allow(dead_code)]
pub fn paint_folder_icon(p: &Painter, c: Pos2, size: f32, color: Color32) {
    let w = size * 0.85;
    let h = size * 0.65;
    let rect = Rect::from_center_size(pos2(c.x, c.y + 1.0), vec2(w, h));
    p.rect_stroke(
        rect,
        CornerRadius::same(2),
        Stroke::new(1.3_f32, color),
        StrokeKind::Inside,
    );
    let tab = Rect::from_min_size(pos2(rect.min.x, rect.min.y - 2.5), vec2(w * 0.42, 3.0));
    p.rect_filled(tab, CornerRadius::same(1), color);
}

#[allow(dead_code)]
pub fn paint_trash_icon(p: &Painter, c: Pos2, size: f32, color: Color32) {
    let w = size * 0.65;
    let h = size * 0.68;
    let body = Rect::from_center_size(pos2(c.x, c.y + 1.5), vec2(w, h));
    p.rect_stroke(
        body,
        CornerRadius::same(1),
        Stroke::new(1.3_f32, color),
        StrokeKind::Inside,
    );
    p.line_segment(
        [
            pos2(body.min.x - 1.5, body.min.y - 1.5),
            pos2(body.max.x + 1.5, body.min.y - 1.5),
        ],
        Stroke::new(1.4_f32, color),
    );
}

pub fn dori_checkbox(ui: &mut Ui, checked: &mut bool, label: &str) -> Response {
    let desired = vec2(ui.available_width().min(480.0), 22.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    if resp.clicked() {
        *checked = !*checked;
    }

    let p = ui.painter();
    let box_rect = Rect::from_min_size(pos2(rect.min.x, rect.center().y - 7.5), vec2(15.0, 15.0));
    let bg = if *checked {
        theme::ACCENT_PRIMARY
    } else if resp.hovered() {
        theme::ELEVATED_BG
    } else {
        theme::CANVAS_BG
    };
    let border = if resp.hovered() {
        theme::ACCENT_FOCUS
    } else if *checked {
        theme::ACCENT_PRIMARY
    } else {
        theme::BORDER
    };

    p.rect_filled(box_rect, CornerRadius::same(3), bg);
    p.rect_stroke(
        box_rect,
        CornerRadius::same(3),
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );

    if *checked {
        paint_check_icon(p, box_rect.center(), 12.0, theme::TEXT_PRIMARY);
    }

    p.text(
        pos2(box_rect.max.x + 8.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.5),
        theme::TEXT,
    );

    resp
}

pub fn dori_disclosure(ui: &mut Ui, open: &mut bool, label: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
    if resp.clicked() {
        *open = !*open;
    }
    let p = ui.painter();
    let color = if resp.hovered() {
        theme::TEXT_PRIMARY
    } else {
        theme::TEXT_MUTED
    };
    paint_chevron(
        p,
        pos2(rect.min.x + 8.0, rect.center().y),
        11.0,
        *open,
        color,
    );
    p.text(
        pos2(rect.min.x + 20.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.5),
        color,
    );
    resp
}

pub fn dori_progress_bar(ui: &mut Ui, progress: f32, width: f32, height: f32, accent: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(2), theme::CANVAS_BG);
    p.rect_stroke(
        rect,
        CornerRadius::same(2),
        Stroke::new(1.0_f32, theme::BORDER_SUBTLE),
        StrokeKind::Inside,
    );
    let fill_w = (rect.width() * progress.clamp(0.0, 1.0)).max(0.0);
    if fill_w > 0.5 {
        let fill_rect = Rect::from_min_size(rect.min, vec2(fill_w, rect.height()));
        p.rect_filled(fill_rect, CornerRadius::same(2), accent);
    }
}

pub fn dori_sparkline(
    ui: &mut Ui,
    samples: &[f32],
    size: Vec2,
    line_color: Color32,
    label: &str,
    value_text: &str,
) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, theme::RADIUS_4, theme::CANVAS_BG);
    p.rect_stroke(
        rect,
        theme::RADIUS_4,
        Stroke::new(1.0_f32, theme::BORDER),
        StrokeKind::Inside,
    );

    p.text(
        pos2(rect.min.x + 8.0, rect.min.y + 8.0),
        Align2::LEFT_TOP,
        label,
        FontId::proportional(11.0),
        theme::TEXT_MUTED,
    );
    p.text(
        pos2(rect.max.x - 8.0, rect.min.y + 8.0),
        Align2::RIGHT_TOP,
        value_text,
        FontId::proportional(11.5),
        theme::TEXT_PRIMARY,
    );

    if samples.len() < 2 {
        return;
    }

    let plot = Rect::from_min_max(
        pos2(rect.min.x + 6.0, rect.min.y + 24.0),
        pos2(rect.max.x - 6.0, rect.max.y - 6.0),
    );
    let max_val = samples.iter().copied().fold(1.0_f32, f32::max);

    let count = samples.len();
    let pts: Vec<Pos2> = samples
        .iter()
        .enumerate()
        .map(|(i, &val)| {
            let x = plot.min.x + (i as f32 / (count - 1) as f32) * plot.width();
            let y = plot.max.y - (val / max_val).clamp(0.0, 1.0) * plot.height();
            pos2(x, y)
        })
        .collect();

    p.add(Shape::line(pts, Stroke::new(1.5_f32, line_color)));
}

pub fn dori_primary_button(ui: &mut Ui, label: &str, width: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 28.0), Sense::click());
    let bg = if resp.is_pointer_button_down_on() {
        Color32::from_rgb(0x0e, 0x52, 0xa3)
    } else if resp.hovered() {
        Color32::from_rgb(0x18, 0x77, 0xe6)
    } else {
        theme::ACCENT_PRIMARY
    };
    let p = ui.painter();
    p.rect_filled(rect, theme::RADIUS_4, bg);
    if resp.hovered() {
        p.rect_stroke(
            rect,
            theme::RADIUS_4,
            Stroke::new(1.0_f32, theme::ACCENT_FOCUS),
            StrokeKind::Inside,
        );
    }
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(12.5),
        theme::TEXT_PRIMARY,
    );
    resp
}
