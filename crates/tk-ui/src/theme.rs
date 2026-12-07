//! Longshot Launcher v1.3.1 layered charcoal surfaces with Telekinesis cyan-blue accents.
#![allow(dead_code)]

use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke};

// Layered charcoal surfaces
pub const CANVAS_BG: Color32 = Color32::from_rgb(0x19, 0x1a, 0x1d); // #191a1d window background
pub const CHROME_BG: Color32 = Color32::from_rgb(0x19, 0x1a, 0x1d); // #191a1d top/bottom chrome
pub const CARD_BG: Color32 = Color32::from_rgb(0x23, 0x24, 0x28); // #232428 primary cards & panels
pub const ELEVATED_BG: Color32 = Color32::from_rgb(0x23, 0x24, 0x28); // #232428
pub const SURFACE_BG: Color32 = Color32::from_rgb(0x23, 0x24, 0x28); // #232428
pub const INSET_BG: Color32 = Color32::from_rgb(0x1b, 0x1c, 0x1f); // #1b1c1f nested rows & inset path fields
pub const CONTROL_BG: Color32 = Color32::from_rgb(0x2b, 0x2d, 0x32); // #2b2d32 secondary pills & active nav fill
pub const CONTROL_HOVER: Color32 = Color32::from_rgb(0x34, 0x37, 0x3e); // #34373e hover

// Borders
pub const BORDER: Color32 = Color32::from_rgb(0x2e, 0x30, 0x36); // #2e3036 1px hairline
pub const BORDER_CONTROL: Color32 = Color32::from_rgb(0x34, 0x37, 0x3e);
pub const CARD_BORDER: Color32 = Color32::from_rgb(0x2e, 0x30, 0x36);
pub const TRACK_BG: Color32 = Color32::from_rgb(0x1b, 0x1c, 0x1f);
pub const TAIL_SEGMENT: Color32 = Color32::from_rgb(0x4a, 0x4d, 0x55); // #4a4d55

// Accents
pub const ACCENT_PRIMARY: Color32 = Color32::from_rgb(0x12, 0x69, 0xcc); // #1269cc
pub const ACCENT_PRIMARY_HOVER: Color32 = Color32::from_rgb(0x19, 0x76, 0xe2); // #1976e2
pub const ACCENT_SECONDARY: Color32 = Color32::from_rgb(0x6d, 0x9a, 0xc7); // #6d9ac7
pub const ACCENT_TELEMETRY: Color32 = Color32::from_rgb(0x51, 0xee, 0xfc); // #51eefc

// Storage category accents
pub const CAT_GAMES: Color32 = Color32::from_rgb(0x6d, 0x9a, 0xc7); // #6d9ac7
pub const CAT_STAGING: Color32 = Color32::from_rgb(0xd4, 0xa2, 0x59); // #d4a259
pub const CAT_RUNNERS: Color32 = Color32::from_rgb(0x51, 0xee, 0xfc); // #51eefc
pub const CAT_PREFIXES: Color32 = Color32::from_rgb(0x51, 0xb6, 0x88); // #51b688
pub const CAT_SNAPSHOTS: Color32 = Color32::from_rgb(0x8b, 0x7c, 0xf6); // #8b7cf6
pub const CAT_ART: Color32 = Color32::from_rgb(0xe4, 0xe4, 0xe7); // #e4e4e7

// Destructive & Positive badges
pub const CORAL_BG: Color32 = Color32::from_rgb(0xe5, 0x73, 0x68); // #e57368
pub const CORAL_HOVER: Color32 = Color32::from_rgb(0xec, 0x86, 0x7c);
pub const BADGE_OK_BG: Color32 = Color32::from_rgb(0x22, 0x38, 0x2e); // #22382e
pub const BADGE_OK_FG: Color32 = Color32::from_rgb(0x51, 0xb6, 0x88); // #51b688

// Text hierarchy
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xff, 0xff, 0xff); // #ffffff
pub const TEXT_SECTION: Color32 = Color32::from_rgb(0xe4, 0xe4, 0xe7); // #e4e4e7
pub const TEXT_BODY: Color32 = Color32::from_rgb(0xd4, 0xd4, 0xd8); // #d4d4d8
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x9c, 0xa0, 0xaa); // #9ca0aa
pub const TEXT_FAINT: Color32 = Color32::from_rgb(0x8e, 0x92, 0x9b); // #8e929b

pub const STATUS_OK: Color32 = BADGE_OK_FG;
pub const STATUS_WARN: Color32 = CAT_STAGING;
pub const STATUS_ERR: Color32 = CORAL_BG;

// Type scale
pub const FONT_TITLE: f32 = 18.0;
pub const FONT_SECTION: f32 = 13.0;
pub const FONT_BODY: f32 = 12.5;
pub const FONT_CAPTION: f32 = 11.5;

// Geometry
pub const RADIUS_CARD: CornerRadius = CornerRadius::same(12);
pub const RADIUS_INSET: CornerRadius = CornerRadius::same(10);
pub const RADIUS_CONTROL: CornerRadius = CornerRadius::same(8);
pub const RADIUS_COVER: CornerRadius = CornerRadius::same(6);
pub const RADIUS_PILL: CornerRadius = CornerRadius::same(255);

pub fn title_font() -> FontId {
    FontId::proportional(FONT_TITLE)
}

pub fn section_font() -> FontId {
    FontId::proportional(FONT_SECTION)
}

pub fn body_font() -> FontId {
    FontId::proportional(FONT_BODY)
}

pub fn caption_font() -> FontId {
    FontId::proportional(FONT_CAPTION)
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let sans_candidates = [
        "/usr/share/fonts/google-noto-vf/NotoSans[wght].ttf",
        "/usr/share/fonts/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/inter/Inter-Regular.ttf",
        "C:\\Windows\\Fonts\\segoeui.ttf",
    ];
    for path in sans_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("tk-sans".into(), FontData::from_owned(bytes).into());
            if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
                fam.insert(0, "tk-sans".into());
            }
            break;
        }
    }

    let mono_candidates = [
        "/usr/share/fonts/jetbrains-mono/JetBrainsMono-Regular.ttf",
        "/usr/share/fonts/google-noto-vf/NotoSansMono[wght].ttf",
        "/usr/share/fonts/dejavu-sans-mono-fonts/DejaVuSansMono.ttf",
        "C:\\Windows\\Fonts\\consola.ttf",
    ];
    for path in mono_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("tk-mono".into(), FontData::from_owned(bytes).into());
            if let Some(fam) = fonts.families.get_mut(&FontFamily::Monospace) {
                fam.insert(0, "tk-mono".into());
            }
            break;
        }
    }

    for (name, bytes) in [
        ("phosphor", phosphor_egui::bytes::regular::FONT),
        ("phosphor-fill", phosphor_egui::bytes::fill::FONT),
        ("phosphor-bold", phosphor_egui::bytes::bold::FONT),
    ] {
        fonts
            .font_data
            .insert(name.into(), FontData::from_static(bytes).into());
        let mut keys = fonts
            .families
            .get(&FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
        keys.insert(keys.len().min(1), name.into());
        fonts.families.insert(FontFamily::Name(name.into()), keys);
    }

    if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
        let at = fam.len().min(1);
        fam.insert(at, "phosphor".into());
    }

    ctx.set_fonts(fonts);
}

pub fn apply(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = CARD_BG;
    v.window_stroke = Stroke::new(1.0_f32, BORDER);
    v.window_corner_radius = RADIUS_CARD;
    v.extreme_bg_color = INSET_BG;
    v.faint_bg_color = CARD_BG;
    v.override_text_color = Some(TEXT_BODY);

    v.widgets.noninteractive.bg_fill = CARD_BG;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_BODY);
    v.widgets.noninteractive.corner_radius = RADIUS_CONTROL;

    v.widgets.inactive.bg_fill = CONTROL_BG;
    v.widgets.inactive.weak_bg_fill = CONTROL_BG;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_BODY);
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
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(12.0, 6.0);
        s.spacing.menu_margin = egui::Margin::same(8);
        s.spacing.window_margin = egui::Margin::same(16);
        s.text_styles.insert(egui::TextStyle::Body, body_font());
        s.text_styles.insert(egui::TextStyle::Button, body_font());
        s.text_styles.insert(egui::TextStyle::Small, caption_font());
    });
}
