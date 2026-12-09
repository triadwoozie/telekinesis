use librqbit::api::TorrentIdOrHash;
use librqbit::limits::LimitsConfig;
use librqbit::{
    AddTorrent, AddTorrentOptions, AddTorrentResponse, ManagedTorrent, Session, SessionOptions,
};
use std::net::SocketAddr;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use thiserror::Error;
use tk_core::classifier::{ClassifiedTorrentFile, classify_torrent_file};
use tk_core::paths::validate_relative_path;
use tk_core::repack_verify::{
    RepackOriginMetadata, RepackVerificationReport, parse_magnet_origin_metadata,
    parse_torrent_bencode_metadata, verify_repack_metadata,
};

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
    pub verification: RepackVerificationReport,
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

        let mut origin_meta = if source_uri.starts_with("magnet:") {
            parse_magnet_origin_metadata(source_uri)
        } else if !source_uri.starts_with("http://") && !source_uri.starts_with("https://") {
            std::fs::read(source_uri)
                .map(|bytes| parse_torrent_bencode_metadata(&bytes))
                .unwrap_or_default()
        } else {
            RepackOriginMetadata::default()
        };
        let torrent_bytes = list.torrent_bytes.as_ref();
        if !torrent_bytes.is_empty() {
            let bencode_meta = parse_torrent_bencode_metadata(torrent_bytes);
            if origin_meta.comment.is_none() {
                origin_meta.comment = bencode_meta.comment;
            }
            if origin_meta.created_by.is_none() {
                origin_meta.created_by = bencode_meta.created_by;
            }
            if origin_meta.source.is_none() {
                origin_meta.source = bencode_meta.source;
            }
            origin_meta.trackers.extend(bencode_meta.trackers);
            origin_meta.webseeds.extend(bencode_meta.webseeds);
        }
        let file_refs: Vec<&str> = files.iter().map(|f| f.relative_path.as_str()).collect();
        let verification = verify_repack_metadata(&origin_meta, &file_refs);

        Ok(ResolvedTorrent {
            title,
            info_hash: list.info_hash.as_string(),
            files,
            verification,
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
        self.start_selective_download_with_peers(
            source_uri,
            staging_dir,
            selected_indices,
            max_download_kbps,
            max_upload_kbps,
            Vec::new(),
        )
        .await
    }

    pub async fn start_selective_download_with_peers(
        &self,
        source_uri: &str,
        staging_dir: &Path,
        selected_indices: Vec<usize>,
        max_download_kbps: u64,
        max_upload_kbps: u64,
        initial_peers: Vec<SocketAddr>,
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
            initial_peers: if initial_peers.is_empty() {
                None
            } else {
                Some(initial_peers)
            },
            ..Default::default()
        };

        let resp = self.session.add_torrent(add, Some(opts)).await?;
        match resp {
            AddTorrentResponse::Added(_, handle)
            | AddTorrentResponse::AlreadyManaged(_, handle) => Ok(handle),
            AddTorrentResponse::ListOnly(_) => Err(TorrentError::UnexpectedState),
        }
    }

    pub async fn delete_torrent(&self, id: usize, delete_files: bool) -> Result<(), TorrentError> {
        self.session
            .delete(TorrentIdOrHash::Id(id), delete_files)
            .await?;
        // On Windows, librqbit may still be closing file handles asynchronously;
        // yield briefly so OS handles are released before setup.exe or cleanup runs.
        #[cfg(target_os = "windows")]
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        Ok(())
    }

    pub fn read_file_progress(handle: &ManagedTorrent) -> Vec<(usize, u64)> {
        let stats = handle.stats();
        stats.file_progress.into_iter().enumerate().collect()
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

/// Orders selected file indices so small control/hash/redist files (`MD5/*.md5`,
/// `setup.exe`, `_Redist/*`) are prioritized ahead of large `.bin` data volumes.
pub fn order_priority_indices(files: &[ClassifiedTorrentFile], selected: &[usize]) -> Vec<usize> {
    let mut out = selected.to_vec();
    out.sort_by_key(|&idx| {
        let Some(f) = files.iter().find(|f| f.index == idx) else {
            return (3u8, u64::MAX);
        };
        let lower = f.relative_path.to_ascii_lowercase();
        let tier =
            if lower.ends_with(".md5") || lower.contains("md5/") || lower.ends_with("quicksfv.exe")
            {
                0
            } else if lower.ends_with("setup.exe") || lower.contains("_redist/") {
                1
            } else if !lower.ends_with(".bin") {
                2
            } else {
                3
            };
        (tier, f.size_bytes)
    });
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PostDownloadAction {
    StopAtComplete,
    ContinueSeeding,
}

/// Active peer upload remains enabled while downloading (`None` before completion)
/// so tit-for-tat piece exchange is never throttled. Once `finished == true`,
/// upload stops unless `seed_after_install` or `job_seed_override` enables it.
pub fn post_download_action(
    finished: bool,
    seed_after_install: bool,
    job_seed_override: Option<bool>,
) -> Option<PostDownloadAction> {
    if !finished {
        return None;
    }
    if job_seed_override.unwrap_or(seed_after_install) {
        Some(PostDownloadAction::ContinueSeeding)
    } else {
        Some(PostDownloadAction::StopAtComplete)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_upload_stays_enabled_during_download_and_stops_at_100_when_seed_off() {
        assert_eq!(post_download_action(false, false, None), None);
        assert_eq!(post_download_action(false, true, None), None);
        assert_eq!(
            post_download_action(true, false, None),
            Some(PostDownloadAction::StopAtComplete)
        );
        assert_eq!(
            post_download_action(true, true, None),
            Some(PostDownloadAction::ContinueSeeding)
        );
        assert_eq!(
            post_download_action(true, false, Some(true)),
            Some(PostDownloadAction::ContinueSeeding)
        );
        assert_eq!(
            post_download_action(true, true, Some(false)),
            Some(PostDownloadAction::StopAtComplete)
        );
    }
}
