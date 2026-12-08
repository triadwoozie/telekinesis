use crate::error::PlatformError;
use flate2::read::GzDecoder;
use serde::Deserialize;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use tar::Archive;
use tk_core::hash::verify_sha512_file;
use tk_core::paths::safe_join_under;
use tk_core::{RunnerEntry, RunnerKind};
use xz2::read::XzDecoder;

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    assets: Vec<GitHubAsset>,
}

#[derive(Debug, Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
}

/// Safely extracts a `.tar.xz` or `.tar.gz` archive into `dest_root`, rejecting any
/// path-traversal (`..`), root paths, or symlink escapes outside `dest_root`.
pub fn extract_tar_archive_safe(
    archive_path: &Path,
    dest_root: &Path,
) -> Result<(), PlatformError> {
    std::fs::create_dir_all(dest_root)?;
    let canon_root = std::fs::canonicalize(dest_root)?;
    let file = File::open(archive_path)?;
    let name_lower = archive_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    if name_lower.ends_with(".tar.xz") || name_lower.ends_with(".txz") {
        let decoder = XzDecoder::new(file);
        let mut archive = Archive::new(decoder);
        unpack_entries(&mut archive, &canon_root)?;
    } else if name_lower.ends_with(".tar.gz") || name_lower.ends_with(".tgz") {
        let decoder = GzDecoder::new(file);
        let mut archive = Archive::new(decoder);
        unpack_entries(&mut archive, &canon_root)?;
    } else {
        return Err(PlatformError::Archive(format!(
            "unsupported archive format: {}",
            archive_path.display()
        )));
    }

    Ok(())
}

fn unpack_entries<R: std::io::Read>(
    archive: &mut Archive<R>,
    canon_root: &Path,
) -> Result<(), PlatformError> {
    for entry in archive.entries()? {
        let mut entry = entry?;
        let raw_path = entry.path()?.to_string_lossy().to_string();
        let target = safe_join_under(canon_root, &raw_path)?;

        if entry.header().entry_type().is_symlink() || entry.header().entry_type().is_hard_link() {
            if let Some(link_name) = entry.link_name()? {
                let link_str = link_name.to_string_lossy();
                // Reject absolute symlinks or symlinks that escape canon_root
                if link_name.is_absolute() || link_str.contains("..") {
                    return Err(PlatformError::Archive(format!(
                        "unsafe symlink target rejected: {raw_path} -> {link_str}"
                    )));
                }
            }
            continue;
        }

        if entry.header().entry_type().is_dir() {
            std::fs::create_dir_all(&target)?;
        } else {
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            entry.unpack(&target)?;
        }
    }
    Ok(())
}

/// Fetches release metadata from GitHub for `GE-Proton10-26` or latest `Proton-CachyOS` (`-slr-x86_64.tar.xz`),
/// downloads and verifies SHA-512, and extracts into `runners_dir`.
pub async fn download_runner(
    client: &reqwest::Client,
    kind: RunnerKind,
    runners_dir: &Path,
) -> Result<RunnerEntry, PlatformError> {
    let url = match kind {
        RunnerKind::GeProton => {
            "https://api.github.com/repos/GloriousEggroll/proton-ge-custom/releases/tags/GE-Proton10-26"
        }
        RunnerKind::ProtonCachyOs => {
            "https://api.github.com/repos/CachyOS/proton-cachyos/releases/latest"
        }
    };

    let release: GitHubRelease = client
        .get(url)
        .header("User-Agent", "telekinesis/0.1")
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    let archive_asset = release
        .assets
        .iter()
        .find(|a| match kind {
            RunnerKind::GeProton => a.name.ends_with(".tar.gz"),
            RunnerKind::ProtonCachyOs => a.name.ends_with("-slr-x86_64.tar.xz"),
        })
        .ok_or_else(|| {
            PlatformError::Archive(format!(
                "no matching runner archive in {}",
                release.tag_name
            ))
        })?;

    let sha_asset = release
        .assets
        .iter()
        .find(|a| a.name.ends_with(".sha512sum") || a.name.ends_with(".sha512"));

    std::fs::create_dir_all(runners_dir)?;
    let archive_path = safe_join_under(runners_dir, &archive_asset.name)?;
    download_to_file(client, &archive_asset.browser_download_url, &archive_path).await?;

    let mut expected_sha = String::new();
    if let Some(sha) = sha_asset {
        let text = client
            .get(&sha.browser_download_url)
            .header("User-Agent", "telekinesis/0.1")
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;
        if let Some(hex) = text.split_whitespace().next() {
            expected_sha = hex.to_string();
            let valid = verify_sha512_file(&archive_path, &expected_sha)?;
            if !valid {
                let _ = std::fs::remove_file(&archive_path);
                return Err(PlatformError::Archive(format!(
                    "SHA-512 verification failed for {}",
                    archive_asset.name
                )));
            }
        }
    }

    let extract_dir = runners_dir.join(&release.tag_name);
    extract_tar_archive_safe(&archive_path, &extract_dir)?;
    let _ = std::fs::remove_file(&archive_path);

    let resolved_dir = resolve_extracted_root(&extract_dir);
    Ok(RunnerEntry {
        runner_id: format!("{}-{}", kind.to_db(), release.tag_name),
        kind,
        version: release.tag_name,
        install_dir: resolved_dir,
        sha512: expected_sha,
        is_active: true,
        is_previous: false,
    })
}

fn resolve_extracted_root(extract_dir: &Path) -> PathBuf {
    if let Ok(mut entries) = std::fs::read_dir(extract_dir)
        && let Some(Ok(first)) = entries.next()
        && entries.next().is_none()
        && first.path().is_dir()
    {
        return first.path();
    }
    extract_dir.to_path_buf()
}

async fn download_to_file(
    client: &reqwest::Client,
    url: &str,
    dest: &Path,
) -> Result<(), PlatformError> {
    let mut resp = client
        .get(url)
        .header("User-Agent", "telekinesis/0.1")
        .send()
        .await?
        .error_for_status()?;
    let mut out = File::create(dest)?;
    while let Some(chunk) = resp.chunk().await? {
        out.write_all(&chunk)?;
    }
    Ok(())
}

/// Scans Telekinesis's managed runners directory plus standard Steam/Heroic compatibility tool
/// paths for existing `GE-Proton` and `Proton-CachyOS` installations.
pub fn discover_proton_runners(managed_runners_dir: &Path) -> Vec<RunnerEntry> {
    let mut dirs = vec![managed_runners_dir.to_path_buf()];
    if let Some(xdg_data) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        dirs.push(PathBuf::from(xdg_data).join("Steam/compatibilitytools.d"));
    }
    if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        let home_dir = PathBuf::from(home);
        dirs.push(home_dir.join(".local/share/Steam/compatibilitytools.d"));
        dirs.push(home_dir.join(".config/heroic/tools/proton"));
    }
    dirs.push(PathBuf::from("/usr/share/steam/compatibilitytools.d"));
    discover_proton_runners_in_dirs(&dirs)
}

/// Scans an explicit list of directories for `GE-Proton` and `Proton-CachyOS` builds.
pub fn discover_proton_runners_in_dirs(dirs: &[PathBuf]) -> Vec<RunnerEntry> {
    let mut found = Vec::new();
    let mut seen_dirs = std::collections::HashSet::new();

    for root in dirs {
        let Ok(canon_root) = std::fs::canonicalize(root) else {
            continue;
        };
        if !seen_dirs.insert(canon_root.clone()) {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&canon_root) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let resolved = resolve_extracted_root(&path);
            let dir_name = resolved
                .file_name()
                .and_then(|n| n.to_str())
                .or_else(|| path.file_name().and_then(|n| n.to_str()))
                .unwrap_or("")
                .to_string();
            let lower = dir_name.to_ascii_lowercase();

            let kind = if lower.contains("ge-proton") {
                RunnerKind::GeProton
            } else if lower.contains("proton-cachyos") || lower.contains("cachyos") {
                RunnerKind::ProtonCachyOs
            } else {
                continue;
            };

            let has_proton_bin = resolved.join("proton").exists()
                || resolved.join("files/bin/wine").exists()
                || resolved.join("dist/bin/wine").exists();
            if !has_proton_bin {
                continue;
            }

            let version = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(&dir_name)
                .to_string();

            found.push(RunnerEntry {
                runner_id: format!("{}-{}", kind.to_db(), version),
                kind,
                version,
                install_dir: resolved,
                sha512: String::new(),
                is_active: false,
                is_previous: false,
            });
        }
    }

    // Mark active entries: prefer exact GE-Proton10-26 for GeProton, and latest version for ProtonCachyOs.
    if let Some(best_ge) = found
        .iter()
        .enumerate()
        .filter(|(_, r)| r.kind == RunnerKind::GeProton)
        .max_by_key(|(_, r)| (r.version == "GE-Proton10-26", r.version.clone()))
        .map(|(i, _)| i)
    {
        found[best_ge].is_active = true;
    }

    if let Some(best_cachy) = found
        .iter()
        .enumerate()
        .filter(|(_, r)| r.kind == RunnerKind::ProtonCachyOs)
        .max_by_key(|(_, r)| r.version.clone())
        .map(|(i, _)| i)
    {
        found[best_cachy].is_active = true;
    }

    found
}
