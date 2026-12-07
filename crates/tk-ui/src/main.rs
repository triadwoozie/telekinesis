#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod backend;
mod icons;
mod theme;
mod view_model;
mod widgets;

use app::TelekinesisApp;

fn main() -> eframe::Result<()> {
    tracing_subscriber::fmt::init();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size([1024.0, 660.0])
            .with_decorations(false)
            .with_transparent(true)
            .with_title("Telekinesis"),
        centered: true,
        ..Default::default()
    };

    eframe::run_native(
        "Telekinesis",
        options,
        Box::new(|cc| Ok(Box::new(TelekinesisApp::new(cc)))),
    )
}
