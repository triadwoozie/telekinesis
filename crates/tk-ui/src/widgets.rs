//! Dori installer & Astryx-translated egui widgets using Phosphor icons.
#![allow(dead_code)]

use crate::{icons, theme};
use egui::{
    Align2, Color32, CornerRadius, FontId, Painter, Rect, Response, Sense, Shape, Stroke,
    StrokeKind, Ui, Vec2, pos2, vec2,
};

/// Dori-style high-contrast white primary button (used in installer/onboarding).
pub fn dori_white_button(ui: &mut Ui, glyph: Option<&str>, label: &str, width: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 34.0), Sense::click());
    let bg = if resp.is_pointer_button_down_on() {
        Color32::from_rgb(0xdc, 0xdf, 0xe4)
    } else if resp.hovered() {
        theme::DORI_BTN_WHITE_HOVER
    } else {
        theme::DORI_BTN_WHITE
    };
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(8), bg);
    if let Some(g) = glyph {
        icons::paint_glyph(
            p,
            pos2(rect.center().x - 28.0, rect.center().y),
            g,
            14.0,
            theme::DORI_BTN_DARK_INK,
        );
        p.text(
            pos2(rect.center().x + 10.0, rect.center().y),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(13.0),
            theme::DORI_BTN_DARK_INK,
        );
    } else {
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(13.0),
            theme::DORI_BTN_DARK_INK,
        );
    }
    resp
}

pub fn primary_button(ui: &mut Ui, label: &str, width: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 30.0), Sense::click());
    let bg = if resp.is_pointer_button_down_on() {
        Color32::from_rgb(0x0e, 0x52, 0xa3)
    } else if resp.hovered() {
        theme::ACCENT_PRIMARY_HOVER
    } else {
        theme::ACCENT_PRIMARY
    };
    let p = ui.painter();
    p.rect_filled(rect, theme::RADIUS_CONTROL, bg);
    if resp.hovered() {
        p.rect_stroke(
            rect,
            theme::RADIUS_CONTROL,
            Stroke::new(1.0_f32, theme::ACCENT_TELEMETRY),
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

pub fn secondary_button(ui: &mut Ui, label: &str, width: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 28.0), Sense::click());
    let bg = if resp.hovered() {
        theme::CONTROL_HOVER
    } else {
        theme::CONTROL_BG
    };
    let border = if resp.hovered() {
        theme::ACCENT_TELEMETRY
    } else {
        theme::BORDER
    };
    let p = ui.painter();
    p.rect_filled(rect, theme::RADIUS_CONTROL, bg);
    p.rect_stroke(
        rect,
        theme::RADIUS_CONTROL,
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(12.5),
        theme::TEXT_PRIMARY,
    );
    resp
}

/// Top navigation pill tab (matching the rounded `Library` pill in the webp reference).
pub fn top_nav_pill(ui: &mut Ui, glyph: &str, label: &str, active: bool) -> Response {
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        FontId::proportional(12.5),
        theme::TEXT_PRIMARY,
    );
    let width = galley.size().x + 38.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 28.0), Sense::click());
    let p = ui.painter();
    if active {
        p.rect_filled(rect, theme::RADIUS_CONTROL, theme::CONTROL_BG);
        p.rect_stroke(
            rect,
            theme::RADIUS_CONTROL,
            Stroke::new(1.0_f32, theme::BORDER),
            StrokeKind::Inside,
        );
    } else if resp.hovered() {
        p.rect_filled(rect, theme::RADIUS_CONTROL, theme::SURFACE_BG);
    }
    let fg = if active || resp.hovered() {
        theme::TEXT_PRIMARY
    } else {
        theme::TEXT_MUTED
    };
    icons::paint_glyph(p, pos2(rect.min.x + 15.0, rect.center().y), glyph, 14.0, fg);
    p.text(
        pos2(rect.min.x + 28.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.5),
        fg,
    );
    resp
}

pub fn icon_button(ui: &mut Ui, size: Vec2, active: bool, tooltip: &str, glyph: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let bg = if active || resp.hovered() {
        theme::CONTROL_HOVER
    } else {
        theme::CONTROL_BG
    };
    let border = if active || resp.hovered() {
        theme::ACCENT_TELEMETRY
    } else {
        theme::BORDER
    };
    let p = ui.painter();
    p.rect_filled(rect, theme::RADIUS_CONTROL, bg);
    p.rect_stroke(
        rect,
        theme::RADIUS_CONTROL,
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );
    let fg = if active || resp.hovered() {
        theme::TEXT_PRIMARY
    } else {
        theme::TEXT_SECONDARY
    };
    icons::paint_glyph(p, rect.center(), glyph, size.y * 0.52, fg);
    resp.on_hover_text(tooltip)
}

/// Dori-style circular window caption button (`Minimize`, `Maximize`, `Close`).
pub fn caption_circle_button(ui: &mut Ui, glyph: &str, is_close: bool, tooltip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
    let bg = if resp.hovered() {
        if is_close {
            Color32::from_rgb(0xc4, 0x2b, 0x1c)
        } else {
            Color32::from_rgb(0x2b, 0x2f, 0x38)
        }
    } else {
        Color32::from_rgb(0x21, 0x24, 0x2b)
    };
    let p = ui.painter();
    p.circle_filled(rect.center(), 12.0, bg);
    icons::paint_glyph(p, rect.center(), glyph, 12.5, theme::TEXT_PRIMARY);
    resp.on_hover_text(tooltip)
}

pub fn sub_tab(ui: &mut Ui, label: &str, active: bool) -> Response {
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        FontId::proportional(13.0),
        theme::TEXT_PRIMARY,
    );
    let width = galley.size().x + 12.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 28.0), Sense::click());
    let color = if active {
        theme::TEXT_PRIMARY
    } else if resp.hovered() {
        theme::TEXT_SECONDARY
    } else {
        theme::TEXT_MUTED
    };
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(13.0),
        color,
    );
    resp
}

pub fn pill_search_bar(ui: &mut Ui, query: &mut String, width: f32, placeholder: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 30.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, theme::RADIUS_PILL, theme::SURFACE_BG);
    p.rect_stroke(
        rect,
        theme::RADIUS_PILL,
        Stroke::new(1.0_f32, theme::BORDER),
        StrokeKind::Inside,
    );
    icons::paint_glyph(
        p,
        pos2(rect.min.x + 16.0, rect.center().y),
        icons::MAGNIFYING_GLASS,
        13.5,
        theme::TEXT_MUTED,
    );

    let edit_rect = Rect::from_min_max(
        pos2(rect.min.x + 30.0, rect.min.y + 4.0),
        pos2(rect.max.x - 26.0, rect.max.y - 4.0),
    );
    ui.put(
        edit_rect,
        egui::TextEdit::singleline(query)
            .frame(egui::Frame::NONE)
            .hint_text(placeholder),
    );

    if !query.is_empty() {
        let clear_rect =
            Rect::from_center_size(pos2(rect.max.x - 14.0, rect.center().y), vec2(18.0, 18.0));
        let clear_resp = ui.interact(clear_rect, ui.id().with("search_clear"), Sense::click());
        icons::paint_glyph(
            ui.painter(),
            clear_rect.center(),
            icons::X,
            11.5,
            if clear_resp.hovered() {
                theme::TEXT_PRIMARY
            } else {
                theme::TEXT_MUTED
            },
        );
        if clear_resp.clicked() {
            query.clear();
        }
    }
}

pub fn checkbox(ui: &mut Ui, checked: &mut bool, label: &str) -> Response {
    let (rect, resp) =
        ui.allocate_exact_size(vec2(ui.available_width().min(500.0), 22.0), Sense::click());
    if resp.clicked() {
        *checked = !*checked;
    }
    let p = ui.painter();
    let box_rect = Rect::from_min_size(pos2(rect.min.x, rect.center().y - 7.5), vec2(15.0, 15.0));
    let bg = if *checked {
        theme::ACCENT_PRIMARY
    } else if resp.hovered() {
        theme::CONTROL_HOVER
    } else {
        theme::CANVAS_BG
    };
    let border = if resp.hovered() {
        theme::ACCENT_TELEMETRY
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
        icons::paint_glyph(
            p,
            box_rect.center(),
            icons::CHECK,
            11.0,
            theme::TEXT_PRIMARY,
        );
    }
    p.text(
        pos2(box_rect.max.x + 8.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.5),
        theme::TEXT_PRIMARY,
    );
    resp
}

pub fn toggle_switch(ui: &mut Ui, value: &mut bool, label: &str) -> Response {
    let (rect, resp) =
        ui.allocate_exact_size(vec2(ui.available_width().min(320.0), 24.0), Sense::click());
    if resp.clicked() {
        *value = !*value;
    }
    let p = ui.painter();
    p.text(
        pos2(rect.min.x, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.5),
        theme::TEXT_SECONDARY,
    );

    let pill = Rect::from_center_size(pos2(rect.max.x - 18.0, rect.center().y), vec2(32.0, 18.0));
    let bg = if *value {
        theme::ACCENT_PRIMARY
    } else {
        theme::CONTROL_BG
    };
    p.rect_filled(pill, theme::RADIUS_PILL, bg);
    p.rect_stroke(
        pill,
        theme::RADIUS_PILL,
        Stroke::new(
            1.0_f32,
            if resp.hovered() {
                theme::ACCENT_TELEMETRY
            } else {
                theme::BORDER
            },
        ),
        StrokeKind::Inside,
    );
    let knob_x = if *value {
        pill.max.x - 9.0
    } else {
        pill.min.x + 9.0
    };
    p.circle_filled(pos2(knob_x, pill.center().y), 6.0, theme::TEXT_PRIMARY);
    resp
}

pub fn disclosure_row(ui: &mut Ui, open: &mut bool, label: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
    if resp.clicked() {
        *open = !*open;
    }
    let p = ui.painter();
    let color = if resp.hovered() {
        theme::TEXT_PRIMARY
    } else {
        theme::TEXT_SECONDARY
    };
    icons::paint_glyph(
        p,
        pos2(rect.min.x + 8.0, rect.center().y),
        if *open {
            icons::CARET_DOWN
        } else {
            icons::CARET_RIGHT
        },
        11.5,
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

pub fn progress_bar(ui: &mut Ui, progress: f32, width: f32, height: f32, fill: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(2), theme::TRACK_BG);
    let w = (rect.width() * progress.clamp(0.0, 1.0)).max(0.0);
    if w > 0.5 {
        p.rect_filled(
            Rect::from_min_size(rect.min, vec2(w, rect.height())),
            CornerRadius::same(2),
            fill,
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub fn dual_area_sparkline(
    ui: &mut Ui,
    primary: &[f32],
    secondary: &[f32],
    size: Vec2,
    primary_color: Color32,
    secondary_color: Color32,
    title: &str,
    readout: &str,
) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, theme::RADIUS_CONTROL, theme::CANVAS_BG);
    p.rect_stroke(
        rect,
        theme::RADIUS_CONTROL,
        Stroke::new(1.0_f32, theme::BORDER),
        StrokeKind::Inside,
    );
    p.text(
        pos2(rect.min.x + 10.0, rect.min.y + 8.0),
        Align2::LEFT_TOP,
        title,
        FontId::proportional(11.5),
        theme::TEXT_MUTED,
    );
    p.text(
        pos2(rect.max.x - 10.0, rect.min.y + 8.0),
        Align2::RIGHT_TOP,
        readout,
        FontId::proportional(11.5),
        theme::TEXT_PRIMARY,
    );

    let plot = Rect::from_min_max(
        pos2(rect.min.x + 6.0, rect.min.y + 26.0),
        pos2(rect.max.x - 6.0, rect.max.y - 6.0),
    );
    let max_val = primary
        .iter()
        .chain(secondary.iter())
        .copied()
        .fold(1.0_f32, f32::max);

    draw_series(p, plot, secondary, max_val, secondary_color);
    draw_series(p, plot, primary, max_val, primary_color);
}

fn draw_series(p: &Painter, plot: Rect, samples: &[f32], max_val: f32, color: Color32) {
    if samples.len() < 2 {
        return;
    }
    let count = samples.len();
    let pts: Vec<egui::Pos2> = samples
        .iter()
        .enumerate()
        .map(|(i, &val)| {
            let x = plot.min.x + (i as f32 / (count - 1) as f32) * plot.width();
            let y = plot.max.y - (val / max_val).clamp(0.0, 1.0) * plot.height();
            pos2(x, y)
        })
        .collect();

    let mut poly = Vec::with_capacity(pts.len() + 2);
    poly.push(pos2(plot.min.x, plot.max.y));
    poly.extend(pts.iter().copied());
    poly.push(pos2(plot.max.x, plot.max.y));
    let fill = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 34);
    p.add(Shape::convex_polygon(poly, fill, Stroke::NONE));
    p.add(Shape::line(pts, Stroke::new(1.5_f32, color)));
}

pub fn badge_pill(ui: &mut Ui, text: &str, bg: Color32, fg: Color32) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), FontId::proportional(11.0), fg);
    let (rect, _) = ui.allocate_exact_size(vec2(galley.size().x + 14.0, 20.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, theme::RADIUS_PILL, bg);
    p.rect_stroke(
        rect,
        theme::RADIUS_PILL,
        Stroke::new(1.0_f32, theme::BORDER),
        StrokeKind::Inside,
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(11.0),
        fg,
    );
}
