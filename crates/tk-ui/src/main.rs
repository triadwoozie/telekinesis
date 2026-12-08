#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod art_cache;
mod backend;
mod icons;
mod theme;
mod updates;
mod view_model;
mod views;
mod widgets;

use app::TelekinesisApp;
use std::path::PathBuf;

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--elevated-defender") {
        let code = tk_platform::defender::DefenderManager::run_elevated_cli(&args[pos + 1..]);
        std::process::exit(code);
    }

    tracing_subscriber::fmt::init();

    let screenshot_path = std::env::args()
        .position(|a| a == "--screenshot")
        .and_then(|idx| std::env::args().nth(idx + 1))
        .map(PathBuf::from);

    let initial_tab = std::env::args()
        .position(|a| a == "--tab")
        .and_then(|idx| std::env::args().nth(idx + 1));

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1060.0, 700.0])
            .with_min_inner_size([880.0, 580.0])
            .with_decorations(false)
            .with_transparent(true)
            .with_title("Telekinesis"),
        centered: true,
        ..Default::default()
    };

    eframe::run_native(
        "Telekinesis",
        options,
        Box::new(move |cc| {
            Ok(Box::new(TelekinesisApp::new(
                cc,
                screenshot_path,
                initial_tab.as_deref(),
            )))
        }),
    )
}
