use eframe::egui;
use image::imageops::FilterType;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use tokio::sync::mpsc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArtKind {
    Cover,
    Hero,
    Banner,
}

impl ArtKind {
    fn target_dims(self) -> (u32, u32) {
        match self {
            Self::Cover => (300, 450),
            Self::Hero => (960, 310),
            Self::Banner => (1024, 1024),
        }
    }

    fn tag(self) -> &'static str {
        match self {
            Self::Cover => "cover",
            Self::Hero => "hero",
            Self::Banner => "banner",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ArtCacheKey {
    pub game_id: String,
    pub kind: ArtKind,
    pub path: PathBuf,
}

impl ArtCacheKey {
    pub fn cache_id(&self) -> String {
        format!(
            "{}:{}:{}",
            self.kind.tag(),
            self.game_id,
            self.path.to_string_lossy()
        )
    }
}

pub struct DecodedArt {
    pub key: ArtCacheKey,
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// Asynchronous downscaled thumbnail cache that decodes and resizes artwork
/// off the UI thread (`tokio::task::spawn_blocking`) and uploads each
/// texture to GPU memory at most once.
pub struct ArtCache {
    textures: HashMap<String, egui::TextureHandle>,
    pending: HashSet<ArtCacheKey>,
    failed: HashSet<ArtCacheKey>,
    tx: mpsc::Sender<Result<DecodedArt, ArtCacheKey>>,
    rx: mpsc::Receiver<Result<DecodedArt, ArtCacheKey>>,
}

impl Default for ArtCache {
    fn default() -> Self {
        Self::new()
    }
}

impl ArtCache {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel(128);
        Self {
            textures: HashMap::new(),
            pending: HashSet::new(),
            failed: HashSet::new(),
            tx,
            rx,
        }
    }

    /// Drains any background-decoded images and uploads them to `egui` once.
    pub fn poll_decoded(&mut self, ctx: &egui::Context) {
        while let Ok(res) = self.rx.try_recv() {
            match res {
                Ok(decoded) => {
                    self.pending.remove(&decoded.key);
                    let id = decoded.key.cache_id();
                    let color_img = egui::ColorImage::from_rgba_unmultiplied(
                        [decoded.width, decoded.height],
                        &decoded.rgba,
                    );
                    let handle =
                        ctx.load_texture(id.clone(), color_img, egui::TextureOptions::LINEAR);
                    self.textures.insert(id, handle);
                }
                Err(key) => {
                    self.pending.remove(&key);
                    self.failed.insert(key);
                }
            }
        }
    }

    /// Clears previously failed decode keys so updated or newly written cover files can retry.
    pub fn clear_failed(&mut self) {
        self.failed.clear();
    }

    /// Returns a cached `TextureHandle` if already uploaded, or schedules a
    /// background decode/resize job without blocking the UI thread.
    pub fn get_or_request(
        &mut self,
        rt: &tokio::runtime::Handle,
        ctx: &egui::Context,
        game_id: &str,
        kind: ArtKind,
        path: &Path,
    ) -> Option<egui::TextureHandle> {
        let key = ArtCacheKey {
            game_id: game_id.to_string(),
            kind,
            path: path.to_path_buf(),
        };
        let id = key.cache_id();
        if let Some(tex) = self.textures.get(&id) {
            return Some(tex.clone());
        }
        if self.pending.contains(&key) || self.failed.contains(&key) {
            return None;
        }

        self.pending.insert(key.clone());
        let tx = self.tx.clone();
        let ctx_c = ctx.clone();
        rt.spawn(async move {
            let key_for_decode = key.clone();
            let decoded = tokio::task::spawn_blocking(move || decode_and_resize(&key_for_decode))
                .await
                .ok()
                .flatten();
            let msg = match decoded {
                Some(art) => Ok(art),
                None => Err(key),
            };
            let _ = tx.send(msg).await;
            ctx_c.request_repaint();
        });

        None
    }
}

fn decode_and_resize(key: &ArtCacheKey) -> Option<DecodedArt> {
    let bytes = std::fs::read(&key.path).ok()?;
    let img = image::load_from_memory(&bytes).ok()?;
    let (max_w, max_h) = key.kind.target_dims();
    let resized = if img.width() > max_w || img.height() > max_h {
        img.resize(max_w, max_h, FilterType::Triangle)
    } else {
        img
    };
    let rgba = resized.to_rgba8();
    Some(DecodedArt {
        key: key.clone(),
        width: rgba.width() as usize,
        height: rgba.height() as usize,
        rgba: rgba.into_raw(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn art_cache_key_deduplicates_by_kind_game_and_path() {
        let k1 = ArtCacheKey {
            game_id: "elden".to_string(),
            kind: ArtKind::Cover,
            path: PathBuf::from("/art/elden.jpg"),
        };
        let k2 = ArtCacheKey {
            game_id: "elden".to_string(),
            kind: ArtKind::Cover,
            path: PathBuf::from("/art/elden.jpg"),
        };
        let k3 = ArtCacheKey {
            game_id: "elden".to_string(),
            kind: ArtKind::Hero,
            path: PathBuf::from("/art/elden.jpg"),
        };
        assert_eq!(k1, k2);
        assert_eq!(k1.cache_id(), k2.cache_id());
        assert_ne!(k1.cache_id(), k3.cache_id());
    }
}
