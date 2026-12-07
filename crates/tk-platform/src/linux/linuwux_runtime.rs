use crate::error::PlatformError;
use serde::Deserialize;
use std::path::{Path, PathBuf};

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

pub fn linuwux_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("runtimes").join("linuwux")
}

pub fn linuwux_so_path(data_dir: &Path) -> PathBuf {
    linuwux_dir(data_dir).join("LinUwUx.so")
}

pub fn installed_linuwux_version(data_dir: &Path) -> Option<String> {
    if !linuwux_so_path(data_dir).exists() {
        return None;
    }
    std::fs::read_to_string(linuwux_dir(data_dir).join("version.txt"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| Some("Installed".to_string()))
}

pub async fn install_or_update_linuwux(
    client: &reqwest::Client,
    data_dir: &Path,
) -> Result<String, PlatformError> {
    let release: GitHubRelease = client
        .get("https://api.github.com/repos/brcly/linuwux-runtime/releases/latest")
        .header("User-Agent", "Telekinesis/0.1.0")
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    let asset = release
        .assets
        .iter()
        .find(|a| {
            let n = a.name.to_ascii_lowercase();
            n.ends_with(".so") || n.ends_with(".tar.gz") || n.ends_with(".tar.xz")
        })
        .ok_or_else(|| {
            PlatformError::Archive("No compatible LinUwUx.so asset found in release".to_string())
        })?;

    let bytes = client
        .get(&asset.browser_download_url)
        .header("User-Agent", "Telekinesis/0.1.0")
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;

    let dest_dir = linuwux_dir(data_dir);
    std::fs::create_dir_all(&dest_dir)?;
    let so_dest = linuwux_so_path(data_dir);
    let lower = asset.name.to_ascii_lowercase();

    if lower.ends_with(".so") {
        std::fs::write(&so_dest, &bytes)?;
    } else if lower.ends_with(".tar.gz") || lower.ends_with(".tar.xz") {
        let reader: Box<dyn std::io::Read> = if lower.ends_with(".tar.xz") {
            Box::new(xz2::read::XzDecoder::new(bytes.as_ref()))
        } else {
            Box::new(flate2::read::GzDecoder::new(bytes.as_ref()))
        };
        let mut archive = tar::Archive::new(reader);
        let mut extracted = false;
        for entry in archive.entries()? {
            let mut entry = entry?;
            let path = entry.path()?.to_path_buf();
            if path
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
            {
                return Err(PlatformError::Archive(
                    "Unsafe parent traversal in LinUwUx archive".to_string(),
                ));
            }
            if path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case("LinUwUx.so") || n.ends_with(".so"))
            {
                let mut out = std::fs::File::create(&so_dest)?;
                std::io::copy(&mut entry, &mut out)?;
                extracted = true;
                break;
            }
        }
        if !extracted {
            return Err(PlatformError::Archive(
                "Archive did not contain LinUwUx.so".to_string(),
            ));
        }
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&so_dest, std::fs::Permissions::from_mode(0o755));
    }

    std::fs::write(dest_dir.join("version.txt"), &release.tag_name)?;
    Ok(release.tag_name)
}
