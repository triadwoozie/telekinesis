#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod art_cache;
mod backend;
mod gamepad;
mod i18n;
mod icons;
mod theme;
mod updates;
mod view_model;
mod views;
mod widgets;

use app::TelekinesisApp;
use std::path::PathBuf;

const APP_ICON_PNG: &[u8] = include_bytes!("../../../appicon.png");

fn load_app_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(APP_ICON_PNG).ok()?;
    let resized = img.resize_exact(128, 128, image::imageops::FilterType::Lanczos3);
    let rgba = resized.to_rgba8();
    Some(egui::IconData {
        rgba: rgba.into_raw(),
        width: 128,
        height: 128,
    })
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--elevated-defender") {
        let code = tk_platform::defender::DefenderManager::run_elevated_cli(&args[pos + 1..]);
        std::process::exit(code);
    }

    if args.iter().any(|a| a == "--stop-active-game") {
        #[cfg(target_os = "linux")]
        {
            match tk_platform::game_process::stop_active_game_from_state() {
                Ok(true) => std::process::exit(0),
                Ok(false) => std::process::exit(1),
                Err(e) => {
                    eprintln!("failed to stop active game: {e}");
                    std::process::exit(2);
                }
            }
        }
        #[cfg(not(target_os = "linux"))]
        std::process::exit(1);
    }

    if args.iter().any(|a| a == "--force-stop-active-game") {
        #[cfg(target_os = "linux")]
        {
            match tk_platform::game_process::force_stop_active_game_from_state() {
                Ok(true) => std::process::exit(0),
                Ok(false) => std::process::exit(1),
                Err(e) => {
                    eprintln!("failed to force stop active game: {e}");
                    std::process::exit(2);
                }
            }
        }
        #[cfg(not(target_os = "linux"))]
        std::process::exit(1);
    }

    tracing_subscriber::fmt::init();

    // Enforce single running instance (Linux): hold a non-blocking flock for the
    // lifetime of the process. If already running, focus the existing Niri window
    // and exit cleanly instead of spawning a duplicate.
    #[cfg(target_os = "linux")]
    let _single_instance_lock = {
        use std::os::fd::AsRawFd;
        let lock_path = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/tmp"))
            .join("telekinesis.instance.lock");
        if let Ok(file) = std::fs::OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&lock_path)
        {
            let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
            if rc != 0 {
                if let Ok(out) = std::process::Command::new("niri")
                    .args(["msg", "-j", "windows"])
                    .output()
                    && let Ok(list) = serde_json::from_slice::<Vec<serde_json::Value>>(&out.stdout)
                    && let Some(id) = list.iter().find_map(|w| {
                        (w.get("app_id").and_then(|a| a.as_str())
                            == Some("io.github.triadwoozie.telekinesis"))
                        .then(|| w.get("id").and_then(|i| i.as_u64()))
                        .flatten()
                    })
                {
                    let _ = std::process::Command::new("niri")
                        .args(["msg", "action", "focus-window", "--id", &id.to_string()])
                        .status();
                }
                std::process::exit(0);
            }
            Some(file)
        } else {
            None
        }
    };

    let screenshot_path = std::env::args()
        .position(|a| a == "--screenshot")
        .and_then(|idx| std::env::args().nth(idx + 1))
        .map(PathBuf::from);

    let initial_tab = std::env::args()
        .position(|a| a == "--tab")
        .and_then(|idx| std::env::args().nth(idx + 1));

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1060.0, 700.0])
        .with_min_inner_size([880.0, 580.0])
        .with_decorations(false)
        .with_transparent(true)
        .with_app_id("io.github.triadwoozie.telekinesis")
        .with_title("Telekinesis");
    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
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
