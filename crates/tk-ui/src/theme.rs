//! Longshot Launcher charcoal surfaces with Alakazam yellow/gold Telekinesis palette.
#![allow(dead_code)]

use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke};

// Darkened Alakazam surfaces
pub const CANVAS_BG: Color32 = Color32::from_rgb(0x14, 0x12, 0x10); // #141210 base window canvas
pub const GRADIENT_TOP_LEFT: Color32 = Color32::from_rgb(0x1f, 0x19, 0x12); // #1f1912 warm gradient origin
pub const GRADIENT_MID: Color32 = Color32::from_rgb(0x18, 0x15, 0x12); // #181512 mid-canvas
pub const CHROME_BG: Color32 = Color32::from_rgb(0x14, 0x12, 0x10);
pub const CARD_BG: Color32 = Color32::from_rgb(0x1d, 0x19, 0x15); // #1d1915 primary cards & panels
pub const INSET_BG: Color32 = Color32::from_rgb(0x17, 0x14, 0x11); // #171411 inset rows & path fields
pub const CONTROL_BG: Color32 = Color32::from_rgb(0x28, 0x22, 0x1c); // #28221c secondary pills & active nav
pub const CONTROL_HOVER: Color32 = Color32::from_rgb(0x32, 0x2a, 0x23); // #322a23 hover

// Borders
pub const BORDER: Color32 = Color32::from_rgb(0x33, 0x29, 0x1f); // #33291f
pub const BORDER_CONTROL: Color32 = Color32::from_rgb(0x3e, 0x32, 0x26); // #3e3226
pub const CARD_BORDER: Color32 = Color32::from_rgb(0x33, 0x29, 0x1f); // #33291f
pub const TRACK_BG: Color32 = Color32::from_rgb(0x17, 0x14, 0x11);
pub const TAIL_SEGMENT: Color32 = Color32::from_rgb(0x3e, 0x35, 0x2b);

// Darkened Alakazam Yellow / Gold Palette
pub const ACCENT_PRIMARY: Color32 = Color32::from_rgb(0x8a, 0x63, 0x19); // #8a6319 primary ochre
pub const ACCENT_PRIMARY_HOVER: Color32 = Color32::from_rgb(0x9d, 0x72, 0x20);
pub const ACCENT_PRIMARY_PRESSED: Color32 = Color32::from_rgb(0x73, 0x51, 0x13);
pub const ACCENT_SECONDARY: Color32 = Color32::from_rgb(0x7b, 0x80, 0x8a); // #7b808a spoon pewter
pub const ACCENT_TELEMETRY: Color32 = Color32::from_rgb(0xb0, 0x81, 0x27); // #b08127 antique gold highlights
pub const GOLD_TINT_BG: Color32 = Color32::from_rgb(0x25, 0x1e, 0x14);
pub const GOLD_TINT_BORDER: Color32 = Color32::from_rgb(0xb0, 0x81, 0x27);
pub const ON_GOLD_INK: Color32 = Color32::from_rgb(0xf2, 0xea, 0xdc); // #f2eadc cream text on ochre

// Storage category accents
pub const CAT_GAMES: Color32 = Color32::from_rgb(0xb0, 0x81, 0x27); // #b08127
pub const CAT_STAGING: Color32 = Color32::from_rgb(0x8a, 0x63, 0x19); // #8a6319
pub const CAT_RUNNERS: Color32 = Color32::from_rgb(0xd1, 0x9b, 0x35);
pub const CAT_PREFIXES: Color32 = Color32::from_rgb(0x51, 0xb6, 0x88); // #51b688
pub const CAT_SNAPSHOTS: Color32 = Color32::from_rgb(0x8b, 0x7c, 0xf6); // #8b7cf6
pub const CAT_ART: Color32 = Color32::from_rgb(0x7b, 0x80, 0x8a); // #7b808a spoon pewter

// Destructive & Positive badges
pub const CORAL_BG: Color32 = Color32::from_rgb(0xe5, 0x73, 0x68); // #e57368
pub const CORAL_HOVER: Color32 = Color32::from_rgb(0xec, 0x86, 0x7c);
pub const BADGE_OK_BG: Color32 = Color32::from_rgb(0x22, 0x38, 0x2e); // #22382e
pub const BADGE_OK_FG: Color32 = Color32::from_rgb(0x51, 0xb6, 0x88); // #51b688

// Text hierarchy
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xed, 0xe5, 0xd5); // #ede5d5 cream text
pub const TEXT_SECTION: Color32 = Color32::from_rgb(0xd9, 0xcf, 0xbe);
pub const TEXT_BODY: Color32 = Color32::from_rgb(0xcc, 0xc2, 0xb1);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x7d, 0x74, 0x65); // #7d7465 taupe captions
pub const TEXT_FAINT: Color32 = Color32::from_rgb(0x7d, 0x74, 0x65); // #7d7465

pub const STATUS_OK: Color32 = BADGE_OK_FG;
pub const STATUS_WARN: Color32 = ACCENT_PRIMARY;
pub const STATUS_ERR: Color32 = CORAL_BG;

// Type scale
pub const FONT_TITLE: f32 = 18.0;
pub const FONT_SECTION: f32 = 13.0;
pub const FONT_BODY: f32 = 12.5;
pub const FONT_CAPTION: f32 = 11.5;

pub mod updates {
    use egui::Color32;

    pub const CANVAS: Color32 = Color32::from_rgb(0x16, 0x16, 0x18);
    pub const CARD: Color32 = Color32::from_rgb(0x16, 0x17, 0x1a);
    pub const INSET: Color32 = Color32::from_rgb(0x1e, 0x1f, 0x22);
    pub const OUTLINE: Color32 = Color32::from_rgb(0x2e, 0x30, 0x36);
    pub const CONTROL: Color32 = Color32::from_rgb(0x28, 0x29, 0x2e);
    pub const GOLD: Color32 = Color32::from_rgb(0xc9, 0x9a, 0x26);
    pub const GOLD_TEXT: Color32 = Color32::from_rgb(0xde, 0xb0, 0x32);
    pub const GOLD_BG: Color32 = Color32::from_rgb(0x25, 0x22, 0x16);
    pub const GOLD_BORDER: Color32 = Color32::from_rgb(0x59, 0x43, 0x1b);
    pub const TITLE: Color32 = Color32::from_rgb(0xf0, 0xed, 0xe6);
    pub const TEXT: Color32 = Color32::from_rgb(0xb4, 0xb4, 0xbc);
    pub const MUTED: Color32 = Color32::from_rgb(0x7e, 0x80, 0x8a);
    pub const SUCCESS_BG: Color32 = Color32::from_rgb(0x1c, 0x2d, 0x24);
    pub const SUCCESS: Color32 = Color32::from_rgb(0x4e, 0xa6, 0x7a);
    pub const ERROR_BG: Color32 = Color32::from_rgb(0x2a, 0x1b, 0x19);
    pub const ERROR: Color32 = Color32::from_rgb(0x96, 0x44, 0x3a);
}

// Geometry
pub const WINDOW_RADIUS: u8 = 12;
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

pub fn update_pill_font() -> FontId {
    FontId::new(FONT_CAPTION, FontFamily::Name("tk-semibold".into()))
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

    let mut semibold = fonts.families[&FontFamily::Proportional].clone();
    for path in [
        "/usr/share/fonts/inter/Inter-SemiBold.otf",
        "/usr/share/fonts/open-sans/OpenSans-Semibold.ttf",
        "/usr/share/fonts/truetype/open-sans/OpenSans-Semibold.ttf",
        "/usr/share/fonts/noto/NotoSans-SemiBold.ttf",
        "C:\\Windows\\Fonts\\seguisb.ttf",
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("tk-semibold".into(), FontData::from_owned(bytes).into());
            semibold.insert(0, "tk-semibold".into());
            break;
        }
    }
    fonts
        .families
        .insert(FontFamily::Name("tk-semibold".into()), semibold);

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

    for path in [
        "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "C:\\Windows\\Fonts\\msyh.ttc",
        "C:\\Windows\\Fonts\\YuGothR.ttc",
        "C:\\Windows\\Fonts\\malgun.ttf",
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("tk-cjk".into(), FontData::from_owned(bytes).into());
            if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
                fam.push("tk-cjk".into());
            }
            if let Some(fam) = fonts
                .families
                .get_mut(&FontFamily::Name("tk-semibold".into()))
            {
                fam.push("tk-cjk".into());
            }
            break;
        }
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
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, ON_GOLD_INK);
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
