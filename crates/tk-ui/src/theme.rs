//! Visual tokens adapted from Dori's installer & Astryx surface discipline.
#![allow(dead_code)]

use egui::{Color32, CornerRadius, Stroke};

pub const CANVAS_BG: Color32 = Color32::from_rgb(0x10, 0x11, 0x14); // #101114 deep canvas
pub const CHROME_BG: Color32 = Color32::from_rgb(0x14, 0x15, 0x19); // #141519 top/bottom chrome
pub const SURFACE_BG: Color32 = Color32::from_rgb(0x18, 0x19, 0x1e); // #18191e cards & panels
pub const ELEVATED_BG: Color32 = Color32::from_rgb(0x1f, 0x20, 0x26); // #1f2026 modals & inspector
pub const CONTROL_BG: Color32 = Color32::from_rgb(0x25, 0x27, 0x2e); // #25272e pills & inputs
pub const CONTROL_HOVER: Color32 = Color32::from_rgb(0x2f, 0x32, 0x3b); // #2f323b hover state

pub const BORDER: Color32 = Color32::from_rgb(0x2c, 0x2f, 0x38); // #2c2f38 1px hairline
pub const TRACK_BG: Color32 = Color32::from_rgb(0x28, 0x2b, 0x33);

pub const ACCENT_PRIMARY: Color32 = Color32::from_rgb(0x12, 0x69, 0xcc); // #1269cc
pub const ACCENT_PRIMARY_HOVER: Color32 = Color32::from_rgb(0x1a, 0x78, 0xe6);
pub const ACCENT_SECONDARY: Color32 = Color32::from_rgb(0x6d, 0x9a, 0xc7);
pub const ACCENT_TELEMETRY: Color32 = Color32::from_rgb(0x51, 0xee, 0xfc); // #51eefc

// Dori installer high-contrast white primary button
pub const DORI_BTN_WHITE: Color32 = Color32::from_rgb(0xff, 0xff, 0xff);
pub const DORI_BTN_WHITE_HOVER: Color32 = Color32::from_rgb(0xea, 0xec, 0xef);
pub const DORI_BTN_DARK_INK: Color32 = Color32::from_rgb(0x11, 0x13, 0x18);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xf9, 0xfa, 0xfb);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(0xb4, 0xb8, 0xc2);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x7c, 0x82, 0x8f);

pub const STATUS_OK: Color32 = Color32::from_rgb(0x10, 0xb9, 0x81);
pub const STATUS_WARN: Color32 = Color32::from_rgb(0xe2, 0xb8, 0x6b);
pub const STATUS_ERR: Color32 = Color32::from_rgb(0xef, 0x44, 0x44);

pub const RADIUS_CARD: CornerRadius = CornerRadius::same(6);
pub const RADIUS_CONTROL: CornerRadius = CornerRadius::same(6);
pub const RADIUS_MODAL: CornerRadius = CornerRadius::same(8);
pub const RADIUS_PILL: CornerRadius = CornerRadius::same(255);

pub fn apply(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = ELEVATED_BG;
    v.window_stroke = Stroke::new(1.0_f32, BORDER);
    v.window_corner_radius = RADIUS_MODAL;
    v.extreme_bg_color = CANVAS_BG;
    v.faint_bg_color = SURFACE_BG;
    v.override_text_color = Some(TEXT_PRIMARY);

    v.widgets.noninteractive.bg_fill = SURFACE_BG;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_SECONDARY);
    v.widgets.noninteractive.corner_radius = RADIUS_CONTROL;

    v.widgets.inactive.bg_fill = CONTROL_BG;
    v.widgets.inactive.weak_bg_fill = CONTROL_BG;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    v.widgets.inactive.corner_radius = RADIUS_CONTROL;

    v.widgets.hovered.bg_fill = CONTROL_HOVER;
    v.widgets.hovered.weak_bg_fill = CONTROL_HOVER;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT_TELEMETRY);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    v.widgets.hovered.corner_radius = RADIUS_CONTROL;

    v.widgets.active.bg_fill = ACCENT_PRIMARY;
    v.widgets.active.weak_bg_fill = ACCENT_PRIMARY;
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT_TELEMETRY);
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    v.widgets.active.corner_radius = RADIUS_CONTROL;

    v.selection.bg_fill = ACCENT_PRIMARY;
    v.selection.stroke = Stroke::new(1.0_f32, ACCENT_TELEMETRY);

    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(10.0, 5.0);
        s.spacing.menu_margin = egui::Margin::same(8);
        s.spacing.window_margin = egui::Margin::same(12);
        s.text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(13.0));
        s.text_styles
            .insert(egui::TextStyle::Button, egui::FontId::proportional(12.5));
    });
}
