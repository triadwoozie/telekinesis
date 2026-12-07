use crate::error::PlatformError;
use crate::snapshots::reflink_clone_dir;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrefixBackendMode {
    ReflinkCow,
    FuseOverlayFs,
    NativeWindows,
}

impl PrefixBackendMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::ReflinkCow => "Btrfs/XFS Reflink (0-byte CoW)",
            Self::FuseOverlayFs => "fuse-overlayfs (ext4 CoW)",
            Self::NativeWindows => "Native Windows",
        }
    }
}

/// Prepares a game prefix from `_base_template/` into `prefix_root/` using zero-overhead CoW
/// (`reflink_copy` on Btrfs/XFS, falling back to `fuse-overlayfs` on Linux ext4).
pub fn prepare_prefix(
    base_template_dir: &Path,
    prefix_root: &Path,
) -> Result<PrefixBackendMode, PlatformError> {
    #[cfg(target_os = "windows")]
    {
        let _ = base_template_dir;
        std::fs::create_dir_all(prefix_root)?;
        return Ok(PrefixBackendMode::NativeWindows);
    }

    #[cfg(not(target_os = "windows"))]
    {
        let base_pfx = base_template_dir.join("pfx");
        std::fs::create_dir_all(&base_pfx)?;
        let target_pfx = prefix_root.join("pfx");
        std::fs::create_dir_all(prefix_root)?;

        // Probe reflink capability on a small sentinel file when base_pfx has content,
        // otherwise clone via reflink_or_copy.
        let probe_src = base_pfx.join(".telekinesis_template");
        if !probe_src.exists() {
            std::fs::write(&probe_src, b"telekinesis-base-prefix\n")?;
        }
        let probe_dst = prefix_root.join(".reflink_probe");
        let reflink_ok = reflink_copy::reflink(&probe_src, &probe_dst).is_ok();
        let _ = std::fs::remove_file(&probe_dst);

        if reflink_ok {
            reflink_clone_dir(&base_pfx, &target_pfx)?;
            return Ok(PrefixBackendMode::ReflinkCow);
        }

        #[cfg(target_os = "linux")]
        {
            let upper = prefix_root.join("upper");
            let work = prefix_root.join("work");
            std::fs::create_dir_all(&upper)?;
            std::fs::create_dir_all(&work)?;
            std::fs::create_dir_all(&target_pfx)?;

            let opts = format!(
                "lowerdir={},upperdir={},workdir={}",
                base_pfx.display(),
                upper.display(),
                work.display()
            );
            let status = std::process::Command::new("fuse-overlayfs")
                .args(["-o", &opts])
                .arg(&target_pfx)
                .status();

            if let Ok(s) = status
                && s.success()
            {
                return Ok(PrefixBackendMode::FuseOverlayFs);
            }
        }

        // Fallback: copy base template directory
        reflink_clone_dir(&base_pfx, &target_pfx)?;
        Ok(PrefixBackendMode::ReflinkCow)
    }
}

#[cfg(target_os = "linux")]
pub fn unmount_overlay_prefix(prefix_root: &Path) -> Result<(), PlatformError> {
    let target_pfx = prefix_root.join("pfx");
    if target_pfx.exists() {
        let _ = std::process::Command::new("fusermount3")
            .args(["-u", "-z"])
            .arg(&target_pfx)
            .status();
    }
    Ok(())
}

/// Computes total apparent bytes under `dir` for prefix/template storage telemetry.
pub fn dir_size_bytes(dir: &Path) -> u64 {
    if !dir.exists() {
        return 0;
    }
    let mut total = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&cur) else {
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
