use std::collections::HashSet;
use std::path::Path;
use sysinfo::{Disks, ProcessRefreshKind, RefreshKind, System};
use tk_core::{DriveSpaceInfo, GameEntry, GamePlatform};

/// Polls live processes via `sysinfo::System` (native `.exe` on Windows, `/proc/<pid>/cmdline`
/// under Wine/Proton on Linux) and returns the `game_id`s currently running.
pub fn detect_running_game_ids(sys: &mut System, games: &[GameEntry]) -> HashSet<String> {
    sys.refresh_specifics(RefreshKind::nothing().with_processes(ProcessRefreshKind::everything()));
    let mut running = HashSet::new();

    for proc_info in sys.processes().values() {
        let cmdline_joined = proc_info
            .cmd()
            .iter()
            .map(|s| s.to_string_lossy().to_ascii_lowercase())
            .collect::<Vec<_>>()
            .join(" ");
        let proc_name = proc_info.name().to_string_lossy().to_ascii_lowercase();
        let proc_exe = proc_info
            .exe()
            .map(|p| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()));

        for game in games {
            if game.platform == GamePlatform::LinuxNative
                && let Some(ref pe) = proc_exe
            {
                let game_exe =
                    std::fs::canonicalize(&game.exe_path).unwrap_or_else(|_| game.exe_path.clone());
                if *pe == game_exe {
                    running.insert(game.game_id.clone());
                    continue;
                }
            }
            let exe_name = game
                .exe_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if exe_name.is_empty() {
                continue;
            }
            if proc_name == exe_name || cmdline_joined.contains(&exe_name) {
                running.insert(game.game_id.clone());
            }
        }
    }

    running
}

pub fn query_drive_spaces(paths: &[&Path]) -> Vec<DriveSpaceInfo> {
    let Ok(disks) = Disks::new_with_refreshed_list() else {
        return Vec::new();
    };
    let mut seen_mounts = HashSet::new();
    let mut out = Vec::new();

    for path in paths {
        let mut best_mount: Option<(usize, &sysinfo::Disk)> = None;
        for disk in disks.iter() {
            let mount = disk.mount_point();
            if path.starts_with(mount) {
                let len = mount.as_os_str().len();
                if best_mount.is_none_or(|(best_len, _)| len > best_len) {
                    best_mount = Some((len, disk));
                }
            }
        }
        if let Some((_, disk)) = best_mount {
            let mp = disk.mount_point().to_path_buf();
            if seen_mounts.insert(mp.clone()) {
                out.push(DriveSpaceInfo {
                    mount_point: mp,
                    total_bytes: disk.total_space(),
                    available_bytes: disk.available_space(),
                });
            }
        }
    }

    if out.is_empty() {
        for disk in disks.iter().take(2) {
            out.push(DriveSpaceInfo {
                mount_point: disk.mount_point().to_path_buf(),
                total_bytes: disk.total_space(),
                available_bytes: disk.available_space(),
            });
        }
    }

    out
}
