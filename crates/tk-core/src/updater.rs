use crate::error::CoreError;
use reqwest::header::{ACCEPT, AUTHORIZATION, HeaderValue};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tempfile::TempDir;
use tokio::io::{AsyncWriteExt, BufWriter};

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const RELEASES_API: &str = "https://api.github.com/repos/triadwoozie/telekinesis/releases";
const USER_AGENT: &str = concat!("Telekinesis/", env!("CARGO_PKG_VERSION"));
pub const TOKEN_FILENAME: &str = "github-update-token";
const MAX_METADATA_BYTES: usize = 2 * 1024 * 1024;
const MAX_CHECKSUM_BYTES: usize = 64 * 1024;
pub const MAX_UPDATE_BYTES: u64 = 256 * 1024 * 1024;

pub struct UpdateClient {
    http: reqwest::Client,
    authorization: Option<HeaderValue>,
}

impl UpdateClient {
    pub async fn new(token_path: &Path) -> Result<Self, CoreError> {
        let authorization = match tokio::fs::read_to_string(token_path).await {
            Ok(token) if !token.trim().is_empty() => {
                let mut header = HeaderValue::from_str(&format!("Bearer {}", token.trim()))
                    .map_err(|_| CoreError::Update(format!("invalid token in {TOKEN_FILENAME}")))?;
                header.set_sensitive(true);
                Some(header)
            }
            Ok(_) => return Err(CoreError::Update(format!("{TOKEN_FILENAME} is empty"))),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
            Err(err) => {
                return Err(CoreError::Update(format!(
                    "cannot read {TOKEN_FILENAME}: {err}"
                )));
            }
        };
        let http = reqwest::Client::builder()
            .https_only(true)
            .user_agent(USER_AGENT)
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(30))
            .build()?;
        Ok(Self {
            http,
            authorization,
        })
    }

    fn github_api(&self, path: &str) -> reqwest::RequestBuilder {
        let request = self.http.get(format!("{RELEASES_API}{path}"));
        if let Some(authorization) = &self.authorization {
            request.header(AUTHORIZATION, authorization)
        } else {
            request
        }
    }

    fn asset(&self, asset: &AssetDownload) -> Result<reqwest::RequestBuilder, CoreError> {
        if self.authorization.is_some() {
            let id = asset
                .id
                .ok_or_else(|| CoreError::Update("GitHub asset ID is missing".into()))?;
            // Credentials only go to the fixed GitHub API; reqwest strips authorization on cross-host redirects.
            return Ok(self
                .github_api(&format!("/assets/{id}"))
                .header(ACCEPT, "application/octet-stream"));
        }
        Ok(self.http.get(&asset.public_url))
    }
}

fn parse_semver(text: &str) -> Result<Version, CoreError> {
    let text = text.trim();
    Version::parse(text.strip_prefix('v').unwrap_or(text))
        .map_err(|err| CoreError::Update(format!("invalid version {text:?}: {err}")))
}

pub fn is_newer(candidate: &str, current: &str) -> Result<bool, CoreError> {
    Ok(parse_semver(candidate)?
        .cmp_precedence(&parse_semver(current)?)
        .is_gt())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateFormat {
    Binary,
    TarGz,
    Zip,
}

#[derive(Clone, Debug)]
pub struct ReleaseAsset {
    pub name: String,
    pub size: u64,
    format: UpdateFormat,
    download: AssetDownload,
    checksum: Option<ChecksumAsset>,
    github_digest: Option<String>,
}

impl ReleaseAsset {
    pub fn has_checksum(&self) -> bool {
        self.checksum.is_some() || self.github_digest.is_some()
    }
}

#[derive(Clone, Debug)]
struct ChecksumAsset {
    download: AssetDownload,
    allow_bare_digest: bool,
}

#[derive(Clone, Debug)]
struct AssetDownload {
    id: Option<u64>,
    public_url: String,
}

#[derive(Clone, Debug)]
pub struct AppUpdateInfo {
    pub version: String,
    pub title: String,
    pub notes: String,
    pub published_at: Option<String>,
    pub asset: Option<ReleaseAsset>,
}

impl AppUpdateInfo {
    pub fn installable_asset(&self) -> Result<&ReleaseAsset, CoreError> {
        let asset = self.asset.as_ref().ok_or_else(|| {
            CoreError::Update("no compatible release asset for this platform".into())
        })?;
        if !asset.has_checksum() {
            return Err(CoreError::IntegrityFailed(format!(
                "no SHA-256 checksum published for {}",
                asset.name
            )));
        }
        Ok(asset)
    }
}

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    name: Option<String>,
    body: Option<String>,
    published_at: Option<String>,
    assets: Vec<GitHubAsset>,
}

#[derive(Deserialize)]
struct GitHubAsset {
    id: Option<u64>,
    name: String,
    browser_download_url: String,
    size: u64,
    digest: Option<String>,
}

impl GitHubAsset {
    fn download(&self) -> AssetDownload {
        AssetDownload {
            id: self.id,
            public_url: self.browser_download_url.clone(),
        }
    }
}

fn asset_format(name: &str, os: &str, arch: &str) -> Option<UpdateFormat> {
    let name = name.to_ascii_lowercase();
    let canonical = match (os, arch) {
        ("linux", "x86_64") => "telekinesis-linux-x86_64",
        ("windows", "x86_64") => "telekinesis-windows-x86_64.exe",
        _ => return None,
    };
    if name == canonical {
        return Some(UpdateFormat::Binary);
    }
    let (stem, format) = if let Some(stem) = name
        .strip_suffix(".tar.gz")
        .or_else(|| name.strip_suffix(".tgz"))
    {
        (stem, UpdateFormat::TarGz)
    } else if let Some(stem) = name.strip_suffix(".appimage").filter(|_| os == "linux") {
        (stem, UpdateFormat::Binary)
    } else {
        (name.strip_suffix(".zip")?, UpdateFormat::Zip)
    };
    let stem = stem.strip_prefix("telekinesis-")?;
    let tokens = || stem.split(['-', '.']);
    (!tokens().any(|part| part == "installer" || part == "setup")
        && tokens().any(|part| part == os)
        && tokens().any(|part| part == arch))
    .then_some(format)
}

pub fn parse_github_release_json(
    json: &str,
    os: &str,
    arch: &str,
) -> Result<AppUpdateInfo, CoreError> {
    let release: GitHubRelease = serde_json::from_str(json)?;
    let version = parse_semver(&release.tag_name)?.to_string();
    let asset = release
        .assets
        .iter()
        .filter(|asset| {
            asset
                .name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
        .filter_map(|asset| {
            let format = asset_format(&asset.name, os, arch)?;
            let find_checksum = |name: &str| {
                release
                    .assets
                    .iter()
                    .find(|candidate| candidate.name.eq_ignore_ascii_case(name))
            };
            let sidecar = find_checksum(&format!("{}.sha256", asset.name))
                .or_else(|| find_checksum(&format!("{}.sha256sum", asset.name)));
            let checksum = sidecar
                .or_else(|| find_checksum("SHA256SUMS"))
                .or_else(|| find_checksum("SHA256SUMS.txt"))
                .map(|checksum| ChecksumAsset {
                    download: checksum.download(),
                    allow_bare_digest: sidecar.is_some(),
                });
            let github_digest = asset
                .digest
                .as_deref()
                .and_then(|digest| digest.strip_prefix("sha256:"))
                .and_then(normalize_digest);
            Some(ReleaseAsset {
                name: asset.name.clone(),
                size: asset.size,
                format,
                download: asset.download(),
                checksum,
                github_digest,
            })
        })
        .min_by_key(|asset| (!asset.has_checksum(), asset.format != UpdateFormat::Binary));
    Ok(AppUpdateInfo {
        title: release
            .name
            .map(|name| name.trim().to_owned())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| format!("Telekinesis v{version}")),
        version,
        notes: release.body.unwrap_or_default().trim().to_owned(),
        published_at: release.published_at,
        asset,
    })
}

fn normalize_digest(digest: &str) -> Option<String> {
    (digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| digest.to_ascii_lowercase())
}

fn checksum_lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
}

pub fn parse_sha256sums(text: &str, asset_name: &str) -> Option<String> {
    let mut expected = None;
    for line in checksum_lines(text) {
        let Some((digest, filename)) = line.split_once(char::is_whitespace) else {
            continue;
        };
        let filename = filename.trim_start();
        let filename = filename.strip_prefix('*').unwrap_or(filename);
        let filename = filename.strip_prefix("./").unwrap_or(filename);
        if filename == asset_name {
            let digest = normalize_digest(digest)?;
            if expected.as_ref().is_some_and(|old| *old != digest) {
                return None;
            }
            expected = Some(digest);
        }
    }
    expected
}

impl ReleaseAsset {
    async fn expected_digest(&self, client: &UpdateClient) -> Result<String, CoreError> {
        if let Some(checksum) = &self.checksum {
            let response = client
                .asset(&checksum.download)?
                .timeout(Duration::from_secs(30))
                .send()
                .await
                .map_err(reqwest::Error::without_url)?;
            let body = bounded_text(response, MAX_CHECKSUM_BYTES).await?;
            let expected = parse_sha256sums(&body, &self.name).or_else(|| {
                let mut lines = checksum_lines(&body);
                let line = lines.next()?;
                (checksum.allow_bare_digest && lines.next().is_none())
                    .then(|| normalize_digest(line))
                    .flatten()
            });
            let expected = expected.ok_or_else(|| {
                CoreError::IntegrityFailed(format!(
                    "missing or invalid SHA-256 entry for {}",
                    self.name
                ))
            })?;
            if self
                .github_digest
                .as_ref()
                .is_some_and(|digest| *digest != expected)
            {
                return Err(CoreError::IntegrityFailed(format!(
                    "release checksum and GitHub digest disagree for {}",
                    self.name
                )));
            }
            return Ok(expected);
        }
        self.github_digest.clone().ok_or_else(|| {
            CoreError::IntegrityFailed(format!("no SHA-256 checksum published for {}", self.name))
        })
    }
}

pub fn verify_sha256_file(path: &Path, expected_hex: &str) -> Result<bool, CoreError> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher)?;
    Ok(format!("{:x}", hasher.finalize()).eq_ignore_ascii_case(expected_hex))
}

pub fn validate_binary_magic(bytes: &[u8], os: &str) -> bool {
    match os {
        "linux" => bytes.starts_with(b"\x7fELF"),
        "windows" => bytes.starts_with(b"MZ"),
        _ => false,
    }
}

pub fn verify_binary_file(path: &Path) -> Result<(), CoreError> {
    let mut header = Vec::new();
    File::open(path)?.take(4).read_to_end(&mut header)?;
    if !validate_binary_magic(&header, std::env::consts::OS) {
        return Err(CoreError::IntegrityFailed(
            "update has an invalid executable header".into(),
        ));
    }
    Ok(())
}

async fn bounded_text(mut response: reqwest::Response, limit: usize) -> Result<String, CoreError> {
    response = response
        .error_for_status()
        .map_err(reqwest::Error::without_url)?;
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(reqwest::Error::without_url)?
    {
        if body.len() + chunk.len() > limit {
            return Err(CoreError::Update(
                "GitHub response exceeded the metadata size limit".into(),
            ));
        }
        body.extend_from_slice(&chunk);
    }
    String::from_utf8(body)
        .map_err(|err| CoreError::Update(format!("invalid UTF-8 from GitHub: {err}")))
}

pub async fn check_for_updates(client: &UpdateClient) -> Result<Option<AppUpdateInfo>, CoreError> {
    let response = client
        .github_api("/latest")
        .header(ACCEPT, "application/vnd.github+json")
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .map_err(reqwest::Error::without_url)?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        // GitHub returns 404 for both an inaccessible repository and a missing stable release.
        let access = client
            .github_api("?per_page=1")
            .header(ACCEPT, "application/vnd.github+json")
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .map_err(reqwest::Error::without_url)?;
        if access.status() == reqwest::StatusCode::NOT_FOUND {
            let message = if client.authorization.is_some() {
                format!(
                    "Cannot access Telekinesis releases. Check the repository permissions for {TOKEN_FILENAME}."
                )
            } else {
                format!(
                    "Cannot access the private GitHub repository. Add {TOKEN_FILENAME} to your Telekinesis data directory."
                )
            };
            return Err(CoreError::Update(message));
        }
        access
            .error_for_status()
            .map_err(reqwest::Error::without_url)?;
        return Ok(None);
    }
    let body = bounded_text(response, MAX_METADATA_BYTES).await?;
    let info = parse_github_release_json(&body, std::env::consts::OS, std::env::consts::ARCH)?;
    Ok(is_newer(&info.version, CURRENT_VERSION)?.then_some(info))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DownloadProgress {
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub verifying: bool,
}

#[derive(Debug)]
pub struct VerifiedUpdate {
    workspace: TempDir,
    format: UpdateFormat,
}

impl VerifiedUpdate {
    pub fn path(&self) -> PathBuf {
        self.workspace.path().join("payload")
    }

    pub fn format(&self) -> UpdateFormat {
        self.format
    }
}

pub async fn download_and_verify_update(
    client: &UpdateClient,
    asset: &ReleaseAsset,
    updates_dir: &Path,
    mut on_progress: impl FnMut(DownloadProgress),
) -> Result<VerifiedUpdate, CoreError> {
    if asset.size > MAX_UPDATE_BYTES {
        return Err(CoreError::IntegrityFailed(
            "release asset exceeds the download size limit".into(),
        ));
    }
    let expected = asset.expected_digest(client).await?;
    let mut response = client
        .asset(&asset.download)?
        .timeout(Duration::from_secs(15 * 60))
        .send()
        .await
        .map_err(reqwest::Error::without_url)?
        .error_for_status()
        .map_err(reqwest::Error::without_url)?;
    let size = (asset.size != 0).then_some(asset.size);
    let known_length = response.content_length();
    let total = known_length.or(size);
    if total.is_some_and(|total| total > MAX_UPDATE_BYTES)
        || matches!((known_length, size), (Some(length), Some(size)) if length != size)
    {
        return Err(CoreError::IntegrityFailed(
            "release asset has an unexpected download size".into(),
        ));
    }
    tokio::fs::create_dir_all(updates_dir).await?;
    let mut builder = tempfile::Builder::new();
    builder.prefix("update-");
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(std::fs::Permissions::from_mode(0o700));
    }
    let workspace = builder.tempdir_in(updates_dir)?;
    let update = VerifiedUpdate {
        workspace,
        format: asset.format,
    };
    let path = update.path();
    let mut file = BufWriter::new(tokio::fs::File::create_new(&path).await?);
    let mut progress = DownloadProgress {
        total_bytes: total,
        ..Default::default()
    };
    on_progress(progress);
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(reqwest::Error::without_url)?
    {
        progress.downloaded_bytes += chunk.len() as u64;
        if progress.downloaded_bytes > total.unwrap_or(MAX_UPDATE_BYTES) {
            return Err(CoreError::IntegrityFailed(
                "release download exceeded its expected size".into(),
            ));
        }
        file.write_all(&chunk).await?;
        on_progress(progress);
    }
    file.flush().await?;
    drop(file);
    if progress.downloaded_bytes == 0
        || total.is_some_and(|total| total != progress.downloaded_bytes)
    {
        return Err(CoreError::IntegrityFailed(
            "release download was incomplete".into(),
        ));
    }
    progress.total_bytes = Some(progress.downloaded_bytes);
    progress.verifying = true;
    on_progress(progress);
    let format = asset.format;
    tokio::task::spawn_blocking(move || {
        if !verify_sha256_file(&path, &expected)? {
            return Err(CoreError::IntegrityFailed(
                "SHA-256 mismatch for downloaded update".into(),
            ));
        }
        if format == UpdateFormat::Binary {
            verify_binary_file(&path)?;
        }
        Ok(update)
    })
    .await
    .map_err(|err| CoreError::Update(format!("verification task stopped: {err}")))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[test]
    fn private_asset_requests_use_the_fixed_api_url() {
        let client = UpdateClient {
            http: reqwest::Client::new(),
            authorization: Some(HeaderValue::from_static("Bearer test-only")),
        };
        let download = AssetDownload {
            id: Some(42),
            public_url: "https://example.invalid/binary".into(),
        };
        let request = client.asset(&download).unwrap().build().unwrap();
        assert_eq!(request.url().as_str(), format!("{RELEASES_API}/assets/42"));
        assert_eq!(request.headers()[ACCEPT], "application/octet-stream");
        assert_eq!(request.headers()[AUTHORIZATION], "Bearer test-only");
    }

    #[tokio::test]
    async fn streaming_download_requires_integrity_and_removes_rejected_payloads() {
        let client = UpdateClient {
            http: reqwest::Client::builder()
                .no_proxy()
                .user_agent(USER_AGENT)
                .build()
                .unwrap(),
            authorization: None,
        };
        let (name, executable) = if cfg!(target_os = "windows") {
            ("telekinesis-windows-x86_64.exe", &b"MZ test binary"[..])
        } else {
            ("telekinesis-linux-x86_64", &b"\x7fELF test binary"[..])
        };
        let digest = format!("{:x}", Sha256::digest(executable));
        let invalid = b"not an executable";
        let invalid_digest = format!("{:x}", Sha256::digest(invalid));
        let cases = [
            (
                "SHA256SUMS",
                Some(format!("{digest}  {name}\n")),
                executable,
                None,
            ),
            (
                "SHA256SUMS",
                Some(format!("{}  {name}\n", "0".repeat(64))),
                executable,
                Some("SHA-256 mismatch"),
            ),
            (
                "SHA256SUMS",
                Some(format!("{invalid_digest}  {name}\n")),
                invalid.as_slice(),
                Some("invalid executable header"),
            ),
            (
                "SHA256SUMS",
                Some(digest.clone()),
                executable,
                Some("missing or invalid SHA-256"),
            ),
            (".sha256", Some(digest), executable, None),
            ("", None, executable, Some("no SHA-256")),
        ];
        for (checksum, body, payload, expected_error) in cases {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let base = format!("http://{}", listener.local_addr().unwrap());
            let checksum = if checksum == ".sha256" {
                format!("{name}.sha256")
            } else {
                checksum.to_owned()
            };
            let mut assets = vec![serde_json::json!({
                "name": name, "size": payload.len(), "browser_download_url": format!("{base}/payload"),
            })];
            if let Some(body) = &body {
                assets.push(serde_json::json!({
                    "name": checksum, "size": body.len(), "browser_download_url": format!("{base}/checksum"),
                }));
            }
            let release = parse_github_release_json(
                &serde_json::json!({"tag_name":"v9.0.0", "assets": assets}).to_string(),
                std::env::consts::OS,
                "x86_64",
            )
            .unwrap();
            let mut responses = Vec::new();
            if let Some(body) = body {
                responses.push(("/checksum", body.into_bytes()));
                if expected_error != Some("missing or invalid SHA-256") {
                    responses.push(("/payload", payload.to_vec()));
                }
            }
            let server = tokio::spawn(async move {
                for (path, contents) in responses {
                    let (stream, _) = listener.accept().await.unwrap();
                    let mut stream = tokio::io::BufReader::new(stream);
                    let mut line = String::new();
                    stream.read_line(&mut line).await.unwrap();
                    assert_eq!(line.trim_end(), format!("GET {path} HTTP/1.1"));
                    loop {
                        line.clear();
                        assert_ne!(stream.read_line(&mut line).await.unwrap(), 0);
                        if line == "\r\n" {
                            break;
                        }
                    }
                    let stream = stream.get_mut();
                    stream.write_all(format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        contents.len()
                    ).as_bytes()).await.unwrap();
                    stream.write_all(&contents).await.unwrap();
                }
            });
            let cache = tempfile::tempdir().unwrap();
            let mut progress = Vec::new();
            let result = download_and_verify_update(
                &client,
                release.asset.as_ref().unwrap(),
                cache.path(),
                |value| progress.push(value),
            )
            .await;
            if let Some(expected) = expected_error {
                assert!(
                    result.unwrap_err().to_string().contains(expected),
                    "{expected}"
                );
            } else {
                let verified = result.unwrap();
                assert_eq!(std::fs::read(verified.path()).unwrap(), payload);
                assert_eq!(progress.first().unwrap().downloaded_bytes, 0);
                assert_eq!(
                    progress.last().unwrap(),
                    &DownloadProgress {
                        downloaded_bytes: payload.len() as u64,
                        total_bytes: Some(payload.len() as u64),
                        verifying: true,
                    }
                );
            }
            assert!(std::fs::read_dir(cache.path()).unwrap().next().is_none());
            server.await.unwrap();
        }
    }
}
