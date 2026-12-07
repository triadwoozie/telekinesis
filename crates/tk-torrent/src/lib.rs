use librqbit::limits::LimitsConfig;
use librqbit::{
    AddTorrent, AddTorrentOptions, AddTorrentResponse, ManagedTorrent, Session, SessionOptions,
};
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use thiserror::Error;
use tk_core::classifier::{ClassifiedTorrentFile, classify_torrent_file};
use tk_core::paths::validate_relative_path;

#[derive(Debug, Error)]
pub enum TorrentError {
    #[error("core error: {0}")]
    Core(#[from] tk_core::CoreError),

    #[error("torrent engine error: {0}")]
    Engine(#[from] anyhow::Error),

    #[error("unexpected torrent response state")]
    UnexpectedState,
}

#[derive(Debug, Clone)]
pub struct ResolvedTorrent {
    pub title: String,
    pub info_hash: String,
    pub files: Vec<ClassifiedTorrentFile>,
}

#[derive(Debug, Clone, Default)]
pub struct TorrentTelemetry {
    pub progress: f32,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub download_mbps: f32,
    pub upload_mbps: f32,
    pub finished: bool,
}

pub struct TorrentEngine {
    session: Arc<Session>,
}

impl TorrentEngine {
    pub async fn new(
        default_staging_dir: PathBuf,
        max_download_kbps: u64,
        max_upload_kbps: u64,
    ) -> Result<Self, TorrentError> {
        std::fs::create_dir_all(&default_staging_dir).map_err(tk_core::CoreError::Io)?;
        let opts = SessionOptions {
            fastresume: false,
            ratelimits: build_limits(max_download_kbps, max_upload_kbps),
            ..Default::default()
        };
        let session = Session::new_with_opts(default_staging_dir, opts).await?;
        Ok(Self { session })
    }

    pub async fn resolve_metadata(
        &self,
        source_uri: &str,
        preferred_languages: &[String],
    ) -> Result<ResolvedTorrent, TorrentError> {
        let add = if source_uri.starts_with("magnet:")
            || source_uri.starts_with("http://")
            || source_uri.starts_with("https://")
        {
            AddTorrent::from_url(source_uri)
        } else {
            AddTorrent::from_local_filename(source_uri)?
        };

        let opts = AddTorrentOptions {
            list_only: true,
            ..Default::default()
        };

        let resp = self.session.add_torrent(add, Some(opts)).await?;
        let AddTorrentResponse::ListOnly(list) = resp else {
            return Err(TorrentError::UnexpectedState);
        };

        let title = list
            .info
            .name()
            .map(|s| s.into_owned())
            .unwrap_or_else(|| "FitGirl Repack".to_string());

        let mut files = Vec::new();
        for (idx, details) in list.info.iter_file_details().enumerate() {
            let rel = details.filename.to_string();
            // Enforce path-traversal defense on every torrent entry
            let validated = validate_relative_path(&rel)?;
            let rel_str = validated.to_string_lossy().replace('\\', "/");
            files.push(classify_torrent_file(
                idx,
                &rel_str,
                details.len,
                preferred_languages,
            ));
        }

        Ok(ResolvedTorrent {
            title,
            info_hash: list.info_hash.as_string(),
            files,
        })
    }

    pub async fn start_selective_download(
        &self,
        source_uri: &str,
        staging_dir: &Path,
        selected_indices: Vec<usize>,
        max_download_kbps: u64,
        max_upload_kbps: u64,
    ) -> Result<Arc<ManagedTorrent>, TorrentError> {
        std::fs::create_dir_all(staging_dir).map_err(tk_core::CoreError::Io)?;
        let add = if source_uri.starts_with("magnet:")
            || source_uri.starts_with("http://")
            || source_uri.starts_with("https://")
        {
            AddTorrent::from_url(source_uri)
        } else {
            AddTorrent::from_local_filename(source_uri)?
        };

        let opts = AddTorrentOptions {
            only_files: Some(selected_indices),
            overwrite: true,
            output_folder: Some(staging_dir.to_string_lossy().to_string()),
            ratelimits: build_limits(max_download_kbps, max_upload_kbps),
            ..Default::default()
        };

        let resp = self.session.add_torrent(add, Some(opts)).await?;
        match resp {
            AddTorrentResponse::Added(_, handle)
            | AddTorrentResponse::AlreadyManaged(_, handle) => Ok(handle),
            AddTorrentResponse::ListOnly(_) => Err(TorrentError::UnexpectedState),
        }
    }

    pub async fn pause(&self, handle: &Arc<ManagedTorrent>) -> Result<(), TorrentError> {
        self.session.pause(handle).await?;
        Ok(())
    }

    pub async fn unpause(&self, handle: &Arc<ManagedTorrent>) -> Result<(), TorrentError> {
        self.session.unpause(handle).await?;
        Ok(())
    }

    pub fn read_telemetry(handle: &ManagedTorrent) -> TorrentTelemetry {
        let stats = handle.stats();
        let total = stats.total_bytes.max(1);
        let progress = (stats.progress_bytes as f64 / total as f64).clamp(0.0, 1.0) as f32;
        let (dl, ul) = stats
            .live
            .as_ref()
            .map(|l| {
                (
                    l.download_speed.mbps as f32 / 8.0,
                    l.upload_speed.mbps as f32 / 8.0,
                )
            })
            .unwrap_or((0.0, 0.0));
        TorrentTelemetry {
            progress,
            downloaded_bytes: stats.progress_bytes,
            total_bytes: stats.total_bytes,
            download_mbps: dl,
            upload_mbps: ul,
            finished: stats.finished,
        }
    }
}

fn build_limits(max_download_kbps: u64, max_upload_kbps: u64) -> LimitsConfig {
    let dl = NonZeroU32::new((max_download_kbps.saturating_mul(1024)).min(u32::MAX as u64) as u32);
    let ul = NonZeroU32::new((max_upload_kbps.saturating_mul(1024)).min(u32::MAX as u64) as u32);
    LimitsConfig {
        download_bps: dl,
        upload_bps: ul,
    }
}
