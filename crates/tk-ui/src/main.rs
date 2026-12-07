#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod backend;
mod theme;
mod widgets;

use app::TelekinesisApp;

fn main() -> eframe::Result<()> {
    tracing_subscriber::fmt::init();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([960.0, 620.0])
            .with_title("Telekinesis"),
        ..Default::default()
    };

    eframe::run_native(
        "Telekinesis",
        options,
        Box::new(|cc| Ok(Box::new(TelekinesisApp::new(cc)))),
    )
}
