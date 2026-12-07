//! Custom Adwaita/symbolic vector icons painted via `egui::Painter` (`1.5px` stroke).
#![allow(dead_code)]
use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, pos2, vec2};

const SW: f32 = 1.5;

pub fn telekinesis_mark(p: &Painter, c: Pos2, size: f32, accent: Color32, fg: Color32) {
    let r = size * 0.44;
    let outer = vec![
        pos2(c.x, c.y - r),
        pos2(c.x + r * 0.88, c.y - r * 0.45),
        pos2(c.x + r * 0.88, c.y + r * 0.45),
        pos2(c.x, c.y + r),
        pos2(c.x - r * 0.88, c.y + r * 0.45),
        pos2(c.x - r * 0.88, c.y - r * 0.45),
    ];
    p.add(Shape::closed_line(outer, Stroke::new(SW, accent)));
    p.line_segment(
        [
            pos2(c.x - r * 0.45, c.y - r * 0.2),
            pos2(c.x + r * 0.45, c.y - r * 0.2),
        ],
        Stroke::new(SW, fg),
    );
    p.line_segment(
        [pos2(c.x, c.y - r * 0.2), pos2(c.x, c.y + r * 0.5)],
        Stroke::new(SW, fg),
    );
}

pub fn chevron_left(p: &Painter, c: Pos2, size: f32, color: Color32) {
    let r = size * 0.28;
    p.add(Shape::line(
        vec![
            pos2(c.x + r * 0.55, c.y - r),
            pos2(c.x - r * 0.55, c.y),
            pos2(c.x + r * 0.55, c.y + r),
        ],
        Stroke::new(SW, color),
    ));
}

pub fn chevron_right(p: &Painter, c: Pos2, size: f32, color: Color32) {
    let r = size * 0.28;
    p.add(Shape::line(
        vec![
            pos2(c.x - r * 0.55, c.y - r),
            pos2(c.x + r * 0.55, c.y),
            pos2(c.x - r * 0.55, c.y + r),
        ],
        Stroke::new(SW, color),
    ));
}

pub fn chevron_down(p: &Painter, c: Pos2, size: f32, color: Color32) {
    let r = size * 0.28;
    p.add(Shape::line(
        vec![
            pos2(c.x - r, c.y - r * 0.45),
            pos2(c.x, c.y + r * 0.55),
            pos2(c.x + r, c.y - r * 0.45),
        ],
        Stroke::new(SW, color),
    ));
}

pub fn chevron_up(p: &Painter, c: Pos2, size: f32, color: Color32) {
    let r = size * 0.28;
    p.add(Shape::line(
        vec![
            pos2(c.x - r, c.y + r * 0.45),
            pos2(c.x, c.y - r * 0.55),
            pos2(c.x + r, c.y + r * 0.45),
        ],
        Stroke::new(SW, color),
    ));
}

pub fn grid(p: &Painter, c: Pos2, size: f32, color: Color32) {
    let d = size * 0.19;
    let s = size * 0.26;
    for dx in [-d, d] {
        for dy in [-d, d] {
            let r = Rect::from_center_size(pos2(c.x + dx, c.y + dy), vec2(s, s));
            p.rect_stroke(
                r,
                CornerRadius::same(1),
                Stroke::new(SW, color),
                StrokeKind::Inside,
            );
        }
    }
}

pub fn list(p: &Painter, c: Pos2, size: f32, color: Color32) {
    let w = size * 0.36;
    for dy in [-size * 0.24, 0.0, size * 0.24] {
        p.line_segment(
            [pos2(c.x - w, c.y + dy), pos2(c.x + w, c.y + dy)],
            Stroke::new(SW, color),
        );
    }
}

pub fn search(p: &Painter, c: Pos2, size: f32, color: Color32) {
    let r = size * 0.26;
    let center = pos2(c.x - size * 0.08, c.y - size * 0.08);
    p.circle_stroke(center, r, Stroke::new(SW, color));
    p.line_segment(
        [
            pos2(center.x + r * 0.72, center.y + r * 0.72),
            pos2(c.x + size * 0.36, c.y + size * 0.36),
        ],
        Stroke::new(SW, color),
    );
}

pub fn sliders(p: &Painter, c: Pos2, size: f32, color: Color32) {
    let w = size * 0.36;
    for (dy, knob_x) in [(-size * 0.2, -w * 0.3), (size * 0.2, w * 0.3)] {
        p.line_segment(
            [pos2(c.x - w, c.y + dy), pos2(c.x + w, c.y + dy)],
            Stroke::new(SW, color),
        );
        p.circle_filled(pos2(c.x + knob_x, c.y + dy), 2.3, color);
    }
}

pub fn download(p: &Painter, c: Pos2, size: f32, color: Color32) {
    let r = size * 0.34;
    p.line_segment(
        [pos2(c.x, c.y - r), pos2(c.x, c.y + r * 0.45)],
        Stroke::new(SW, color),
    );
    p.add(Shape::line(
        vec![
            pos2(c.x - r * 0.5, c.y),
            pos2(c.x, c.y + r * 0.5),
            pos2(c.x + r * 0.5, c.y),
        ],
        Stroke::new(SW, color),
    ));
    p.line_segment(
        [
            pos2(c.x - r * 0.85, c.y + r * 0.85),
            pos2(c.x + r * 0.85, c.y + r * 0.85),
        ],
        Stroke::new(SW, color),
    );
}

pub fn write_pencil(p: &Painter, c: Pos2, size: f32, color: Color32) {
    let r = size * 0.34;
    p.line_segment(
        [
            pos2(c.x - r * 0.7, c.y + r * 0.7),
            pos2(c.x + r * 0.7, c.y - r * 0.7),
        ],
        Stroke::new(SW, color),
    );
    p.line_segment(
        [
            pos2(c.x - r * 0.7, c.y + r * 0.7),
            pos2(c.x - r * 0.25, c.y + r * 0.7),
        ],
        Stroke::new(SW, color),
    );
}

pub fn gear(p: &Painter, c: Pos2, size: f32, color: Color32) {
    let r = size * 0.24;
    p.circle_stroke(c, r, Stroke::new(SW, color));
    let outer = size * 0.38;
    for i in 0..6 {
        let a = (i as f32) * std::f32::consts::FRAC_PI_3;
        p.line_segment(
            [
                pos2(c.x + a.cos() * r * 1.15, c.y + a.sin() * r * 1.15),
                pos2(c.x + a.cos() * outer, c.y + a.sin() * outer),
            ],
            Stroke::new(SW, color),
        );
    }
}

pub fn shield(p: &Painter, c: Pos2, size: f32, color: Color32) {
    let r = size * 0.36;
    let pts = vec![
        pos2(c.x, c.y - r),
        pos2(c.x + r * 0.85, c.y - r * 0.6),
        pos2(c.x + r * 0.7, c.y + r * 0.35),
        pos2(c.x, c.y + r),
        pos2(c.x - r * 0.7, c.y + r * 0.35),
        pos2(c.x - r * 0.85, c.y - r * 0.6),
    ];
    p.add(Shape::closed_line(pts, Stroke::new(SW, color)));
}

pub fn play(p: &Painter, c: Pos2, size: f32, color: Color32) {
    let r = size * 0.34;
    let pts = vec![
        pos2(c.x - r * 0.55, c.y - r * 0.8),
        pos2(c.x + r * 0.9, c.y),
        pos2(c.x - r * 0.55, c.y + r * 0.8),
    ];
    p.add(Shape::convex_polygon(pts, color, Stroke::NONE));
}

pub fn pause(p: &Painter, c: Pos2, size: f32, color: Color32) {
    let h = size * 0.64;
    let w = 2.2;
    let gap = size * 0.16;
    p.rect_filled(
        Rect::from_center_size(pos2(c.x - gap, c.y), vec2(w, h)),
        CornerRadius::same(1),
        color,
    );
    p.rect_filled(
        Rect::from_center_size(pos2(c.x + gap, c.y), vec2(w, h)),
        CornerRadius::same(1),
        color,
    );
}

pub fn close(p: &Painter, c: Pos2, size: f32, color: Color32) {
    let r = size * 0.28;
    p.line_segment(
        [pos2(c.x - r, c.y - r), pos2(c.x + r, c.y + r)],
        Stroke::new(SW, color),
    );
    p.line_segment(
        [pos2(c.x + r, c.y - r), pos2(c.x - r, c.y + r)],
        Stroke::new(SW, color),
    );
}

pub fn folder(p: &Painter, c: Pos2, size: f32, color: Color32) {
    let w = size * 0.72;
    let h = size * 0.54;
    let body = Rect::from_center_size(pos2(c.x, c.y + 1.0), vec2(w, h));
    p.rect_stroke(
        body,
        CornerRadius::same(2),
        Stroke::new(SW, color),
        StrokeKind::Inside,
    );
    p.rect_filled(
        Rect::from_min_size(pos2(body.min.x, body.min.y - 2.5), vec2(w * 0.44, 2.5)),
        CornerRadius::same(1),
        color,
    );
}

pub fn plus(p: &Painter, c: Pos2, size: f32, color: Color32) {
    let r = size * 0.34;
    p.line_segment(
        [pos2(c.x - r, c.y), pos2(c.x + r, c.y)],
        Stroke::new(SW, color),
    );
    p.line_segment(
        [pos2(c.x, c.y - r), pos2(c.x, c.y + r)],
        Stroke::new(SW, color),
    );
}

pub fn check(p: &Painter, c: Pos2, size: f32, color: Color32) {
    let r = size * 0.32;
    p.add(Shape::line(
        vec![
            pos2(c.x - r, c.y + r * 0.05),
            pos2(c.x - r * 0.2, c.y + r * 0.8),
            pos2(c.x + r, c.y - r * 0.7),
        ],
        Stroke::new(SW, color),
    ));
}

pub fn dock_right(p: &Painter, c: Pos2, size: f32, color: Color32) {
    let w = size * 0.72;
    let h = size * 0.58;
    let rect = Rect::from_center_size(c, vec2(w, h));
    p.rect_stroke(
        rect,
        CornerRadius::same(2),
        Stroke::new(SW, color),
        StrokeKind::Inside,
    );
    let split_x = rect.max.x - w * 0.34;
    p.line_segment(
        [pos2(split_x, rect.min.y), pos2(split_x, rect.max.y)],
        Stroke::new(SW, color),
    );
}
