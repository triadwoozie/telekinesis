//! Visual system for Telekinesis, combining LongshotLauncher (9b3d202b), Astryx, and Epic Games Launcher tokens.
use egui::{Color32, CornerRadius, Stroke};

pub const CANVAS_BG: Color32 = Color32::from_rgb(0x12, 0x12, 0x14); // #121214 deep canvas
pub const SURFACE_BG: Color32 = Color32::from_rgb(0x18, 0x18, 0x1a); // #18181a primary content surface
pub const ELEVATED_BG: Color32 = Color32::from_rgb(0x1f, 0x1f, 0x24); // #1f1f24 inspector, modals, sidebar cards
pub const CONTROL_BG: Color32 = Color32::from_rgb(0x2a, 0x2a, 0x30); // #2a2a30 pills, inputs, secondary buttons
pub const CONTROL_HOVER: Color32 = Color32::from_rgb(0x34, 0x34, 0x3c); // #34343c hover & hairline border

pub const BORDER: Color32 = Color32::from_rgb(0x34, 0x34, 0x3c); // #34343c
pub const TRACK_BG: Color32 = Color32::from_rgb(0x30, 0x30, 0x30); // #303030 capacity bar track

pub const ACCENT_PRIMARY: Color32 = Color32::from_rgb(0x12, 0x69, 0xcc); // #1269cc
pub const ACCENT_PRIMARY_HOVER: Color32 = Color32::from_rgb(0x1a, 0x78, 0xe6); // #1a78e6
pub const ACCENT_SECONDARY: Color32 = Color32::from_rgb(0x6d, 0x9a, 0xc7); // #6d9ac7
pub const ACCENT_TELEMETRY: Color32 = Color32::from_rgb(0x51, 0xee, 0xfc); // #51eefc

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xff, 0xff, 0xff); // #ffffff
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(0xb4, 0xb4, 0xbc); // #b4b4bc
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x7c, 0x7c, 0x86); // #7c7c86

pub const STATUS_OK: Color32 = Color32::from_rgb(0x5f, 0xb0, 0x8a); // Longshot Go
#[allow(dead_code)]
pub const STATUS_WARN: Color32 = Color32::from_rgb(0xe2, 0xb8, 0x6b); // Longshot Warn
pub const STATUS_ERR: Color32 = Color32::from_rgb(0xe2, 0x77, 0x6b); // Longshot Bad

pub const RADIUS_CARD: CornerRadius = CornerRadius::same(4);
pub const RADIUS_CONTROL: CornerRadius = CornerRadius::same(6);
pub const RADIUS_PILL: CornerRadius = CornerRadius::same(255);

pub fn apply(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = CANVAS_BG;
    v.window_fill = ELEVATED_BG;
    v.window_stroke = Stroke::new(1.0_f32, BORDER);
    v.window_corner_radius = RADIUS_CONTROL;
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
