//! Dori-inspired visual tokens adapted for Telekinesis.
use egui::{Color32, CornerRadius, Stroke};

pub const CHROME_BG: Color32 = Color32::from_rgb(0x18, 0x18, 0x1a); // #18181a
pub const PANEL_BG: Color32 = Color32::from_rgb(0x1f, 0x1f, 0x23); // #1f1f23
pub const ELEVATED_BG: Color32 = Color32::from_rgb(0x30, 0x30, 0x30); // #303030
pub const CANVAS_BG: Color32 = Color32::from_rgb(0x14, 0x15, 0x18); // #141518

pub const BORDER: Color32 = Color32::from_rgb(0x38, 0x38, 0x3c); // #38383c
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(0x34, 0x34, 0x39); // #343439

pub const ACCENT_PRIMARY: Color32 = Color32::from_rgb(0x12, 0x69, 0xcc); // #1269cc
pub const ACCENT_SECONDARY: Color32 = Color32::from_rgb(0x6d, 0x9a, 0xc7); // #6d9ac7
pub const ACCENT_FOCUS: Color32 = Color32::from_rgb(0x51, 0xee, 0xfc); // #51eefc

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xff, 0xff, 0xff); // #ffffff
pub const TEXT: Color32 = Color32::from_rgb(0xe6, 0xe6, 0xeb);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x8e, 0x8e, 0x93);

pub const STATUS_EMERALD: Color32 = Color32::from_rgb(0x30, 0xd1, 0x58);
#[allow(dead_code)]
pub const STATUS_AMBER: Color32 = Color32::from_rgb(0xff, 0xd6, 0x0a);
pub const STATUS_CRIMSON: Color32 = Color32::from_rgb(0xff, 0x45, 0x3a);

pub const RADIUS_4: CornerRadius = CornerRadius::same(4);

pub fn apply(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = CANVAS_BG;
    v.window_fill = PANEL_BG;
    v.window_stroke = Stroke::new(1.0_f32, BORDER);
    v.window_corner_radius = RADIUS_4;
    v.extreme_bg_color = CANVAS_BG;
    v.faint_bg_color = PANEL_BG;
    v.override_text_color = Some(TEXT);

    v.widgets.noninteractive.bg_fill = PANEL_BG;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    v.widgets.noninteractive.corner_radius = RADIUS_4;

    v.widgets.inactive.bg_fill = PANEL_BG;
    v.widgets.inactive.weak_bg_fill = PANEL_BG;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    v.widgets.inactive.corner_radius = RADIUS_4;

    v.widgets.hovered.bg_fill = ELEVATED_BG;
    v.widgets.hovered.weak_bg_fill = ELEVATED_BG;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT_FOCUS);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    v.widgets.hovered.corner_radius = RADIUS_4;

    v.widgets.active.bg_fill = ACCENT_PRIMARY;
    v.widgets.active.weak_bg_fill = ACCENT_PRIMARY;
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT_FOCUS);
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    v.widgets.active.corner_radius = RADIUS_4;

    v.selection.bg_fill = ACCENT_PRIMARY;
    v.selection.stroke = Stroke::new(1.0_f32, ACCENT_FOCUS);

    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(10.0, 5.0);
        s.spacing.menu_margin = egui::Margin::same(6);
        s.spacing.window_margin = egui::Margin::same(10);
        s.text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(12.5));
        s.text_styles
            .insert(egui::TextStyle::Button, egui::FontId::proportional(12.5));
    });
}
