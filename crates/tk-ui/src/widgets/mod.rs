//! Longshot v1.3.1 & Alakazam-gold Telekinesis widgets with Phosphor icons.
#![allow(dead_code)]

pub mod bottom_dock;
pub mod install_verbs;
pub mod spoon_anim;

use crate::{icons, theme};
use egui::{
    Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Response, Sense, Shape, Stroke,
    StrokeKind, Ui, Vec2, pos2, vec2,
};

const ICON_TEXT_GAP: f32 = 6.0;
const PAD_X: f32 = 14.0;

/// Geometric bent-spoon + psychic-arc mark in Alakazam gold (#e2ad2e / #f5c84b).
pub fn telekinesis_mark(p: &Painter, c: Pos2, size: f32) {
    let r = size * 0.44;
    p.add(Shape::line(
        vec![
            pos2(c.x - r * 0.85, c.y - r * 0.35),
            pos2(c.x, c.y - r * 0.92),
            pos2(c.x + r * 0.85, c.y - r * 0.35),
        ],
        Stroke::new(1.6_f32, theme::ACCENT_TELEMETRY),
    ));
    p.add(Shape::line(
        vec![
            pos2(c.x - r * 0.55, c.y + r * 0.72),
            pos2(c.x + r * 0.05, c.y + r * 0.05),
            pos2(c.x + r * 0.45, c.y + r * 0.35),
        ],
        Stroke::new(1.8_f32, theme::ACCENT_PRIMARY),
    ));
    p.circle_stroke(
        pos2(c.x + r * 0.62, c.y + r * 0.52),
        r * 0.24,
        Stroke::new(1.6_f32, theme::ACCENT_TELEMETRY),
    );
}

pub fn primary_button(
    ui: &mut Ui,
    glyph: Option<&str>,
    label: &str,
    width: Option<f32>,
    height: f32,
) -> Response {
    let text_galley =
        ui.painter()
            .layout_no_wrap(label.to_string(), theme::body_font(), theme::ON_GOLD_INK);
    let icon_w = if glyph.is_some() {
        14.0 + ICON_TEXT_GAP
    } else {
        0.0
    };
    let natural_w = PAD_X * 2.0 + icon_w + text_galley.size().x;
    let final_w = width.unwrap_or(natural_w);

    let (rect, resp) = ui.allocate_exact_size(vec2(final_w, height), Sense::click());
    let bg = if resp.is_pointer_button_down_on() {
        theme::ACCENT_PRIMARY_PRESSED
    } else if resp.hovered() {
        theme::ACCENT_PRIMARY_HOVER
    } else {
        theme::ACCENT_PRIMARY
    };
    let p = ui.painter();
    p.rect_filled(rect, theme::RADIUS_CONTROL, bg);

    let content_w = icon_w + text_galley.size().x;
    let start_x = rect.center().x - content_w * 0.5;
    if let Some(g) = glyph {
        icons::paint_glyph(
            p,
            pos2(start_x + 7.0, rect.center().y),
            g,
            13.5,
            theme::ON_GOLD_INK,
        );
    }
    p.galley(
        pos2(
            start_x + icon_w,
            rect.center().y - text_galley.size().y * 0.5,
        ),
        text_galley,
        theme::ON_GOLD_INK,
    );
    resp
}

pub fn secondary_button(
    ui: &mut Ui,
    glyph: Option<&str>,
    label: &str,
    width: Option<f32>,
    height: f32,
) -> Response {
    let text_galley =
        ui.painter()
            .layout_no_wrap(label.to_string(), theme::body_font(), theme::TEXT_BODY);
    let icon_w = if glyph.is_some() {
        14.0 + ICON_TEXT_GAP
    } else {
        0.0
    };
    let natural_w = PAD_X * 2.0 + icon_w + text_galley.size().x;
    let final_w = width.unwrap_or(natural_w);

    let (rect, resp) = ui.allocate_exact_size(vec2(final_w, height), Sense::click());
    let bg = if resp.hovered() {
        theme::CONTROL_HOVER
    } else {
        theme::CONTROL_BG
    };
    let p = ui.painter();
    p.rect_filled(rect, theme::RADIUS_CONTROL, bg);

    let fg = if resp.hovered() {
        theme::TEXT_PRIMARY
    } else {
        theme::TEXT_BODY
    };
    let content_w = icon_w + text_galley.size().x;
    let start_x = rect.center().x - content_w * 0.5;
    if let Some(g) = glyph {
        icons::paint_glyph(p, pos2(start_x + 7.0, rect.center().y), g, 13.5, fg);
    }
    p.galley(
        pos2(
            start_x + icon_w,
            rect.center().y - text_galley.size().y * 0.5,
        ),
        text_galley,
        fg,
    );
    resp
}

pub fn coral_destructive_button(ui: &mut Ui, label: &str, width: f32, height: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let bg = if resp.hovered() {
        theme::CORAL_HOVER
    } else {
        theme::CORAL_BG
    };
    let p = ui.painter();
    p.rect_filled(rect, theme::RADIUS_CONTROL, bg);
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        theme::body_font(),
        theme::CANVAS_BG,
    );
    resp
}

pub fn stacked_nav_tab(ui: &mut Ui, glyph: &str, label: &str, active: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(84.0, 48.0), Sense::click());
    let p = ui.painter();

    if !active && resp.hovered() {
        p.rect_filled(rect, CornerRadius::same(10), theme::INSET_BG);
    }

    let fg = if active || resp.hovered() {
        theme::TEXT_PRIMARY
    } else {
        theme::TEXT_MUTED
    };
    icons::paint_glyph(
        p,
        pos2(rect.center().x, rect.center().y - 9.0),
        glyph,
        15.0,
        if active { theme::ACCENT_TELEMETRY } else { fg },
    );
    p.text(
        pos2(rect.center().x, rect.center().y + 11.0),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(11.0),
        fg,
    );
    resp
}

pub fn sub_tab(ui: &mut Ui, label: &str, active: bool) -> Response {
    let galley =
        ui.painter()
            .layout_no_wrap(label.to_string(), theme::body_font(), theme::TEXT_PRIMARY);
    let width = galley.size().x + 8.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 32.0), Sense::click());
    let color = if active {
        theme::TEXT_PRIMARY
    } else if resp.hovered() {
        theme::TEXT_BODY
    } else {
        theme::TEXT_MUTED
    };
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        theme::body_font(),
        color,
    );
    if active {
        ui.painter().line_segment(
            [
                pos2(rect.min.x + 2.0, rect.max.y - 1.0),
                pos2(rect.max.x - 2.0, rect.max.y - 1.0),
            ],
            Stroke::new(2.0_f32, theme::ACCENT_TELEMETRY),
        );
    }
    resp
}

pub fn icon_button(ui: &mut Ui, size: Vec2, active: bool, tooltip: &str, glyph: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let bg = if active || resp.hovered() {
        theme::CONTROL_HOVER
    } else {
        theme::CONTROL_BG
    };
    let p = ui.painter();
    p.rect_filled(rect, theme::RADIUS_CONTROL, bg);
    let fg = if active {
        theme::ACCENT_TELEMETRY
    } else if resp.hovered() {
        theme::TEXT_PRIMARY
    } else {
        theme::TEXT_BODY
    };
    icons::paint_glyph(p, rect.center(), glyph, 14.0, fg);
    resp.on_hover_text(tooltip)
}

/// Single-container 68x32px List/Grid segmented toggle with asymmetric active rounding.
pub fn segmented_view_toggle(ui: &mut Ui, is_grid: bool) -> (Response, Response) {
    let (raw_rect, _) = ui.allocate_exact_size(vec2(68.0, 32.0), Sense::hover());
    let rect = Rect::from_min_size(
        pos2(raw_rect.min.x.round(), raw_rect.min.y.round()),
        vec2(68.0, 32.0),
    );
    let p = ui.painter();
    p.rect_filled(rect, theme::RADIUS_CONTROL, theme::CARD_BG);

    let div_x = rect.center().x;
    let left_rect = Rect::from_min_max(rect.min, pos2(div_x, rect.max.y));
    let right_rect = Rect::from_min_max(pos2(div_x, rect.min.y), rect.max);

    let left_resp = ui.interact(left_rect, ui.id().with("seg_list"), Sense::click());
    let right_resp = ui.interact(right_rect, ui.id().with("seg_grid"), Sense::click());

    if !is_grid || left_resp.hovered() {
        p.rect_filled(
            left_rect.shrink(1.0),
            CornerRadius {
                nw: 7,
                sw: 7,
                ne: 0,
                se: 0,
            },
            if !is_grid {
                theme::CONTROL_BG
            } else {
                theme::CONTROL_HOVER
            },
        );
    }
    if is_grid || right_resp.hovered() {
        p.rect_filled(
            right_rect.shrink(1.0),
            CornerRadius {
                nw: 0,
                sw: 0,
                ne: 7,
                se: 7,
            },
            if is_grid {
                theme::CONTROL_BG
            } else {
                theme::CONTROL_HOVER
            },
        );
    }

    p.line_segment(
        [pos2(div_x, rect.min.y + 1.0), pos2(div_x, rect.max.y - 1.0)],
        Stroke::new(1.0_f32, theme::BORDER),
    );
    p.rect_stroke(
        rect,
        theme::RADIUS_CONTROL,
        Stroke::new(1.0_f32, theme::BORDER),
        StrokeKind::Inside,
    );

    let list_col = if !is_grid {
        theme::ACCENT_TELEMETRY
    } else {
        theme::TEXT_BODY
    };
    let lc = left_rect.center();
    for dy in [-4.0_f32, 0.0, 4.0] {
        p.line_segment(
            [pos2(lc.x - 5.5, lc.y + dy), pos2(lc.x + 5.5, lc.y + dy)],
            Stroke::new(1.5_f32, list_col),
        );
    }

    let grid_col = if is_grid {
        theme::ACCENT_TELEMETRY
    } else {
        theme::TEXT_BODY
    };
    let rc = right_rect.center();
    for dx in [-3.5_f32, 3.5] {
        for dy in [-3.5_f32, 3.5] {
            let sq = Rect::from_center_size(pos2(rc.x + dx, rc.y + dy), vec2(5.0, 5.0));
            p.rect_stroke(
                sq,
                CornerRadius::same(1),
                Stroke::new(1.4_f32, grid_col),
                StrokeKind::Inside,
            );
        }
    }

    (
        left_resp.on_hover_text("List View"),
        right_resp.on_hover_text("Box View"),
    )
}

pub fn form_row(ui: &mut Ui, label: &str, add_control: impl FnOnce(&mut Ui)) {
    let w = ui.available_width();
    ui.allocate_ui_with_layout(
        vec2(w, 34.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.label(
                egui::RichText::new(label)
                    .size(theme::FONT_BODY)
                    .color(theme::TEXT_BODY),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                add_control(ui);
            });
        },
    );
}

pub fn circle_caption_button(ui: &mut Ui, glyph: &str, is_close: bool, tooltip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
    let bg = if resp.hovered() {
        if is_close {
            Color32::from_rgb(0xc4, 0x2b, 0x1c)
        } else {
            theme::CONTROL_HOVER
        }
    } else {
        theme::CONTROL_BG
    };
    let p = ui.painter();
    p.circle_filled(rect.center(), 14.0, bg);
    icons::paint_glyph(p, rect.center(), glyph, 12.5, theme::TEXT_PRIMARY);
    resp.on_hover_text(tooltip)
}

pub fn status_pill(ui: &mut Ui, text: &str, bg: Color32, fg: Color32) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), FontId::proportional(11.0), fg);
    let (rect, _) = ui.allocate_exact_size(vec2(galley.size().x + 16.0, 22.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, theme::RADIUS_PILL, bg);
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(11.0),
        fg,
    );
}

pub fn pill_search_bar(ui: &mut Ui, query: &mut String, width: f32, placeholder: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 32.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, theme::RADIUS_PILL, theme::CONTROL_BG);
    p.rect_stroke(
        rect,
        theme::RADIUS_PILL,
        Stroke::new(1.0_f32, theme::BORDER),
        StrokeKind::Inside,
    );
    icons::paint_glyph(
        p,
        pos2(rect.min.x + 14.0, rect.center().y),
        icons::MAGNIFYING_GLASS,
        13.0,
        theme::TEXT_MUTED,
    );

    let edit_rect = Rect::from_min_max(
        pos2(rect.min.x + 28.0, rect.min.y + 6.0),
        pos2(rect.max.x - 24.0, rect.max.y - 6.0),
    );
    ui.put(
        edit_rect,
        egui::TextEdit::singleline(query)
            .frame(egui::Frame::NONE)
            .hint_text(placeholder),
    );

    if !query.is_empty() {
        let clear_rect =
            Rect::from_center_size(pos2(rect.max.x - 13.0, rect.center().y), vec2(18.0, 18.0));
        let clear_resp = ui.interact(clear_rect, ui.id().with("search_clear"), Sense::click());
        icons::paint_glyph(
            ui.painter(),
            clear_rect.center(),
            icons::X,
            11.0,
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
        ui.allocate_exact_size(vec2(ui.available_width().min(520.0), 22.0), Sense::click());
    if resp.clicked() {
        *checked = !*checked;
    }
    let p = ui.painter();
    let box_rect = Rect::from_min_size(pos2(rect.min.x, rect.center().y - 7.5), vec2(15.0, 15.0));
    let bg = if *checked {
        theme::ACCENT_TELEMETRY
    } else if resp.hovered() {
        theme::CONTROL_HOVER
    } else {
        theme::INSET_BG
    };
    let border = if *checked {
        theme::ACCENT_TELEMETRY
    } else {
        theme::BORDER_CONTROL
    };
    p.rect_filled(box_rect, CornerRadius::same(4), bg);
    p.rect_stroke(
        box_rect,
        CornerRadius::same(4),
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );
    if *checked {
        icons::paint_glyph(p, box_rect.center(), icons::CHECK, 11.0, theme::ON_GOLD_INK);
    }
    p.text(
        pos2(box_rect.max.x + 8.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        theme::body_font(),
        theme::TEXT_BODY,
    );
    resp
}

pub fn frameless_drag_value<Num: egui::emath::Numeric>(
    ui: &mut Ui,
    value: &mut Num,
    speed: f64,
    range: std::ops::RangeInclusive<Num>,
    size: Vec2,
) -> Response {
    ui.scope(|ui| {
        let w = &mut ui.visuals_mut().widgets;
        w.inactive.weak_bg_fill = Color32::TRANSPARENT;
        w.inactive.bg_fill = Color32::TRANSPARENT;
        w.inactive.bg_stroke = Stroke::NONE;
        w.hovered.weak_bg_fill = Color32::TRANSPARENT;
        w.hovered.bg_fill = Color32::TRANSPARENT;
        w.hovered.bg_stroke = Stroke::NONE;
        w.active.weak_bg_fill = Color32::TRANSPARENT;
        w.active.bg_fill = Color32::TRANSPARENT;
        w.active.bg_stroke = Stroke::NONE;
        ui.add_sized(size, egui::DragValue::new(value).speed(speed).range(range))
    })
    .inner
}

pub fn toggle_switch(ui: &mut Ui, value: &mut bool, label: &str) -> Response {
    let (rect, resp) =
        ui.allocate_exact_size(vec2(ui.available_width().min(460.0), 24.0), Sense::click());
    if resp.clicked() {
        *value = !*value;
    }
    let p = ui.painter();
    p.text(
        pos2(rect.min.x, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        theme::body_font(),
        theme::TEXT_BODY,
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
        Stroke::new(1.0_f32, theme::BORDER_CONTROL),
        StrokeKind::Inside,
    );
    let knob_x = if *value {
        pill.max.x - 9.0
    } else {
        pill.min.x + 9.0
    };
    let knob_col = if *value {
        theme::ON_GOLD_INK
    } else {
        theme::TEXT_PRIMARY
    };
    p.circle_filled(pos2(knob_x, pill.center().y), 6.0, knob_col);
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
        theme::TEXT_BODY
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
        theme::body_font(),
        color,
    );
    resp
}

pub fn progress_bar(ui: &mut Ui, progress: f32, width: f32, height: f32, fill: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(3), theme::TRACK_BG);
    let w = (rect.width() * progress.clamp(0.0, 1.0)).max(0.0);
    if w > 0.5 {
        p.rect_filled(
            Rect::from_min_size(rect.min, vec2(w, rect.height())),
            CornerRadius::same(3),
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
    p.rect_filled(rect, theme::RADIUS_INSET, theme::INSET_BG);
    p.rect_stroke(
        rect,
        theme::RADIUS_INSET,
        Stroke::new(1.0_f32, theme::BORDER),
        StrokeKind::Inside,
    );
    p.text(
        pos2(rect.min.x + 10.0, rect.min.y + 8.0),
        Align2::LEFT_TOP,
        title,
        theme::caption_font(),
        theme::TEXT_MUTED,
    );
    p.text(
        pos2(rect.max.x - 10.0, rect.min.y + 8.0),
        Align2::RIGHT_TOP,
        readout,
        FontId::monospace(theme::FONT_CAPTION),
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
