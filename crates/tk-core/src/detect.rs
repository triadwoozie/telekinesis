use crate::models::GamePlatform;
use crate::pe::{PeMetadata, inspect_pe_file};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct DetectedExecutable {
    pub path: PathBuf,
    pub platform: GamePlatform,
    pub pe_metadata: Option<PeMetadata>,
}

pub fn has_elf_magic(bytes: &[u8]) -> bool {
    bytes.len() >= 4 && bytes[0..4] == [0x7f, b'E', b'L', b'F']
}

pub fn has_mz_magic(bytes: &[u8]) -> bool {
    bytes.len() >= 2 && bytes[0..2] == *b"MZ"
}

fn is_ignored_binary_name(file_name_lower: &str) -> bool {
    file_name_lower.starts_with("unins")
        || file_name_lower == "setup.exe"
        || file_name_lower == "setup.sh"
        || file_name_lower == "quicksfv.exe"
        || file_name_lower.contains("crashreporter")
        || file_name_lower.contains("crashpad")
        || file_name_lower.contains("dxsetup")
        || file_name_lower.contains("vc_redist")
        || file_name_lower.ends_with(".so")
        || file_name_lower.contains(".so.")
}

fn read_header(path: &Path) -> Option<[u8; 4]> {
    let mut f = File::open(path).ok()?;
    let mut buf = [0u8; 4];
    let n = f.read(&mut buf).ok()?;
    if n < 2 {
        return None;
    }
    Some(buf)
}

#[cfg(target_os = "linux")]
fn is_executable_unix(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    (meta.permissions().mode() & 0o111) != 0
}

#[cfg(not(target_os = "linux"))]
#[allow(dead_code)]
fn is_executable_unix(_meta: &std::fs::Metadata) -> bool {
    false
}

/// Scans `install_dir` for the most likely primary game executable:
/// - `MZ` PE `.exe` -> `GamePlatform::WindowsProton`
/// - On Linux: `+x` `\x7fELF` binaries, `.AppImage`, or `.sh` entrypoints -> `GamePlatform::LinuxNative`
pub fn detect_primary_executable(install_dir: &Path) -> Option<DetectedExecutable> {
    let mut stack = vec![install_dir.to_path_buf()];
    let mut candidates: Vec<(u64, DetectedExecutable)> = Vec::new();

    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if name != "_redist" && name != "redist" && name != "__pycache__" && name != "lib" {
                    stack.push(path);
                }
                continue;
            }

            let file_name_lower = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if is_ignored_binary_name(&file_name_lower) {
                continue;
            }

            let Ok(meta) = entry.metadata() else {
                continue;
            };
            let size = meta.len();

            if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
            {
                if let Some(hdr) = read_header(&path)
                    && has_mz_magic(&hdr)
                    && let Ok(pe_meta) = inspect_pe_file(&path)
                {
                    candidates.push((
                        size,
                        DetectedExecutable {
                            path,
                            platform: GamePlatform::WindowsProton,
                            pe_metadata: Some(pe_meta),
                        },
                    ));
                }
                continue;
            }

            #[cfg(target_os = "linux")]
            {
                let is_appimage = file_name_lower.ends_with(".appimage");
                let is_sh = file_name_lower.ends_with(".sh");
                let is_exec = is_executable_unix(&meta);
                let is_elf = if let Some(hdr) = read_header(&path) {
                    has_elf_magic(&hdr)
                } else {
                    false
                };

                if (is_elf && is_exec) || is_appimage || (is_sh && is_exec) {
                    // Weight native ELF/AppImage slightly above .sh wrappers of the same dir
                    let score = if is_sh { size / 4 + 1 } else { size };
                    candidates.push((
                        score,
                        DetectedExecutable {
                            path,
                            platform: GamePlatform::LinuxNative,
                            pe_metadata: None,
                        },
                    ));
                }
            }
        }
    }

    candidates.sort_by_key(|a| std::cmp::Reverse(a.0));
    candidates.into_iter().next().map(|(_, d)| d)
}
