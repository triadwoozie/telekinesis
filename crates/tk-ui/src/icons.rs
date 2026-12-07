//! Phosphor icon support ported from Dori (`prowave-app/src/icons.rs` & `douri-installer`).
#![allow(dead_code)]

use egui::{Color32, FontFamily, FontId, Painter, Pos2, pos2};

pub use phosphor_egui::regular;

pub const CARET_LEFT: &str = regular::CARET_LEFT;
pub const CARET_RIGHT: &str = regular::CARET_RIGHT;
pub const CARET_DOWN: &str = regular::CARET_DOWN;
pub const CARET_UP: &str = regular::CARET_UP;
pub const MAGNIFYING_GLASS: &str = regular::MAGNIFYING_GLASS;
pub const SQUARES_FOUR: &str = regular::SQUARES_FOUR;
pub const LIST_BULLETS: &str = regular::LIST_BULLETS;
pub const SLIDERS_HORIZONTAL: &str = regular::SLIDERS_HORIZONTAL;
pub const DOWNLOAD_SIMPLE: &str = regular::DOWNLOAD_SIMPLE;
pub const FOLDER_OPEN: &str = regular::FOLDER_OPEN;
pub const PLAY: &str = regular::PLAY;
pub const PAUSE: &str = regular::PAUSE;
pub const X: &str = regular::X;
pub const MINUS: &str = regular::MINUS;
pub const SQUARE: &str = regular::SQUARE;
pub const PLUS: &str = regular::PLUS;
pub const CHECK: &str = regular::CHECK;
pub const GEAR: &str = regular::GEAR;
pub const CPU: &str = regular::CPU;
pub const HARD_DRIVES: &str = regular::HARD_DRIVES;
pub const CLOCK_COUNTER_CLOCKWISE: &str = regular::CLOCK_COUNTER_CLOCKWISE;
pub const SHIELD_CHECK: &str = regular::SHIELD_CHECK;
pub const PACKAGE: &str = regular::PACKAGE;
pub const ARROWS_CLOCKWISE: &str = regular::ARROWS_CLOCKWISE;
pub const TRASH: &str = regular::TRASH;
pub const BOOKS: &str = regular::BOOKS;
pub const SIDEBAR: &str = regular::SIDEBAR_SIMPLE;

fn add_font_bytes_as_family(fonts: &mut egui::FontDefinitions, name: &str, bytes: &'static [u8]) {
    fonts
        .font_data
        .insert(name.into(), egui::FontData::from_static(bytes).into());

    let mut keys = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    keys.insert(keys.len().min(1), name.into());
    fonts.families.insert(FontFamily::Name(name.into()), keys);
}

fn add_font_bytes_to_fonts(fonts: &mut egui::FontDefinitions, name: &str, bytes: &'static [u8]) {
    add_font_bytes_as_family(fonts, name, bytes);
    if let Some(font_keys) = fonts.families.get_mut(&FontFamily::Proportional) {
        let at = font_keys.len().min(1);
        font_keys.insert(at, name.into());
    }
}

/// Registers Phosphor Regular, Fill, and Bold font families into `egui::Context`.
pub fn install_phosphor_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    add_font_bytes_to_fonts(&mut fonts, "phosphor", phosphor_egui::bytes::regular::FONT);
    add_font_bytes_as_family(
        &mut fonts,
        "phosphor-fill",
        phosphor_egui::bytes::fill::FONT,
    );
    add_font_bytes_as_family(
        &mut fonts,
        "phosphor-bold",
        phosphor_egui::bytes::bold::FONT,
    );
    ctx.set_fonts(fonts);
}

/// Paints a Phosphor glyph centered at `center`.
pub fn paint_glyph(p: &Painter, center: Pos2, glyph: &str, size: f32, color: Color32) {
    let font_id = FontId::new(size, FontFamily::Name("phosphor".into()));
    let galley = p.layout_no_wrap(glyph.to_string(), font_id, color);
    let pos = pos2(
        (center.x - galley.size().x * 0.5).round(),
        (center.y - galley.size().y * 0.5).round(),
    );
    p.galley(pos, galley, color);
}
