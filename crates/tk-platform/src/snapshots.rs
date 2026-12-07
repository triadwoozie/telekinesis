use crate::error::PlatformError;
use std::path::{Path, PathBuf};

/// Recursively clones `src_dir` into `dst_dir` using `reflink_copy::reflink_or_copy`.
pub fn reflink_clone_dir(src_dir: &Path, dst_dir: &Path) -> Result<u64, PlatformError> {
    std::fs::create_dir_all(dst_dir)?;
    let mut copied_files = 0u64;
    let mut stack = vec![(src_dir.to_path_buf(), dst_dir.to_path_buf())];

    while let Some((src, dst)) = stack.pop() {
        std::fs::create_dir_all(&dst)?;
        for entry in std::fs::read_dir(&src)? {
            let entry = entry?;
            let file_type = entry.file_type()?;
            let src_path = entry.path();
            let dst_path = dst.join(entry.file_name());
            if file_type.is_dir() {
                stack.push((src_path, dst_path));
            } else if file_type.is_file() {
                if dst_path.exists() {
                    std::fs::remove_file(&dst_path)?;
                }
                reflink_copy::reflink_or_copy(&src_path, &dst_path)?;
                copied_files += 1;
            }
        }
    }

    Ok(copied_files)
}

/// Creates a zero-storage-cost CoW build snapshot under `builds_dir/<game_id>/<version>/`.
pub fn create_build_snapshot(
    install_dir: &Path,
    builds_dir: &Path,
    game_id: &str,
    version: &str,
) -> Result<PathBuf, PlatformError> {
    let safe_ver = version.replace(['/', '\\', ' '], "_");
    let snapshot_dir = builds_dir.join(game_id).join(safe_ver);
    reflink_clone_dir(install_dir, &snapshot_dir)?;
    Ok(snapshot_dir)
}

/// Restores a previously captured snapshot back into `install_dir`.
pub fn restore_build_snapshot(
    snapshot_dir: &Path,
    install_dir: &Path,
) -> Result<(), PlatformError> {
    reflink_clone_dir(snapshot_dir, install_dir)?;
    Ok(())
}
