pub mod awake;
pub mod defender;
#[cfg(target_os = "linux")]
pub mod deps;
pub mod error;
pub mod game_process;
pub mod launch;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "linux")]
pub mod prefix;
#[cfg(target_os = "linux")]
pub mod registry;
#[cfg(target_os = "linux")]
pub mod runners;
pub mod snapshots;
pub mod telemetry;
pub mod updater;
#[cfg(target_os = "windows")]
pub mod windows;

pub use error::PlatformError;

/// Computes total apparent byte size of a directory recursively.
pub fn dir_size_bytes(path: &std::path::Path) -> u64 {
    let mut total = 0u64;
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_dir() {
                stack.push(entry.path());
            } else if meta.is_file() {
                total = total.saturating_add(meta.len());
            }
        }
    }
    total
}
