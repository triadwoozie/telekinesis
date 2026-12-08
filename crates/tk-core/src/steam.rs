use crate::error::CoreError;
use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct SteamArt {
    pub app_id: u32,
    pub name: String,
    pub cover_path: PathBuf,
    pub hero_path: PathBuf,
}

#[derive(Debug, Deserialize)]
struct StoreSearchResponse {
    items: Option<Vec<StoreSearchItem>>,
}

#[derive(Debug, Deserialize)]
struct StoreSearchItem {
    id: u32,
    name: String,
}

/// If `cover_path` points into a Lutris `banners/` folder, checks the sibling
/// `coverart/` directory for `<stem>.jpg` / `.png` / `.jpeg` / `.webp`.
pub fn find_lutris_coverart_replacement(cover_path: &Path) -> Option<PathBuf> {
    let parent = cover_path.parent()?;
    if parent.file_name().and_then(|n| n.to_str()) != Some("banners") {
        return None;
    }
    let root = parent.parent()?;
    let stem = cover_path.file_stem()?.to_str()?;
    let coverart_dir = root.join("coverart");
    for ext in ["jpg", "png", "jpeg", "webp"] {
        let candidate = coverart_dir.join(format!("{stem}.{ext}"));
        if candidate.exists() {
            return Some(candidate);
        }
    }
    None
}

/// Returns `true` if `path` is a readable image whose width exceeds its height.
pub fn is_landscape_image(path: &Path) -> bool {
    image::image_dimensions(path).is_ok_and(|(w, h)| w > h)
}

/// Cleans FitGirl repack suffixes from a title before querying Steam Store Search.
pub fn normalize_game_title(raw: &str) -> String {
    let mut s = raw.to_string();
    for marker in [
        "[FitGirl Repack]",
        "(FitGirl Repack)",
        "FitGirl Repack",
        "- FitGirl",
        "Selective Download",
    ] {
        if let Some(idx) = s.to_ascii_lowercase().find(&marker.to_ascii_lowercase()) {
            s.truncate(idx);
        }
    }
    s.trim().trim_matches(['-', ':', '|']).trim().to_string()
}

/// Resolves the Steam `app_id` and downloads 600x900 vertical cover art + hero art into `art_cache_dir/<appid>/`.
pub async fn resolve_steam_art(
    client: &reqwest::Client,
    raw_title: &str,
    art_cache_dir: &Path,
) -> Result<Option<SteamArt>, CoreError> {
    let clean_title = normalize_game_title(raw_title);
    if clean_title.is_empty() {
        return Ok(None);
    }

    let resp: StoreSearchResponse = client
        .get("https://store.steampowered.com/api/storesearch/")
        .query(&[
            ("term", clean_title.as_str()),
            ("l", "english"),
            ("cc", "US"),
        ])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    let Some(first) = resp.items.and_then(|v| v.into_iter().next()) else {
        return Ok(None);
    };

    let app_dir = art_cache_dir.join(first.id.to_string());
    tokio::fs::create_dir_all(&app_dir).await?;

    let cover_path = app_dir.join("library_600x900.jpg");
    let hero_path = app_dir.join("library_hero.jpg");

    if !cover_path.exists() {
        let urls = [
            format!(
                "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{}/library_600x900_2x.jpg",
                first.id
            ),
            format!(
                "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{}/library_600x900.jpg",
                first.id
            ),
            format!(
                "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{}/header.jpg",
                first.id
            ),
        ];
        for url in urls {
            if let Ok(r) = client.get(&url).send().await
                && r.status().is_success()
                && let Ok(bytes) = r.bytes().await
            {
                tokio::fs::write(&cover_path, &bytes).await?;
                break;
            }
        }
    }

    if !hero_path.exists() {
        let hero_url = format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{}/library_hero.jpg",
            first.id
        );
        if let Ok(r) = client.get(&hero_url).send().await
            && r.status().is_success()
            && let Ok(bytes) = r.bytes().await
        {
            tokio::fs::write(&hero_path, &bytes).await?;
        }
    }

    Ok(Some(SteamArt {
        app_id: first.id,
        name: first.name,
        cover_path,
        hero_path,
    }))
}

/// Resolves metadata (game name) and downloads `600x900` vertical cover art + hero art
/// for a known Steam `app_id` into `art_cache_dir/<app_id>/`.
pub async fn resolve_steam_art_by_appid(
    client: &reqwest::Client,
    app_id: u32,
    art_cache_dir: &Path,
) -> Result<Option<SteamArt>, CoreError> {
    if app_id == 0 {
        return Ok(None);
    }

    let mut resolved_name = format!("Steam App {app_id}");
    if let Ok(resp) = client
        .get("https://store.steampowered.com/api/appdetails")
        .query(&[
            ("appids", app_id.to_string()),
            ("l", "english".to_string()),
            ("cc", "US".to_string()),
        ])
        .send()
        .await
        && resp.status().is_success()
        && let Ok(val) = resp.json::<serde_json::Value>().await
        && let Some(name) = val
            .get(app_id.to_string())
            .and_then(|entry| entry.get("data"))
            .and_then(|data| data.get("name"))
            .and_then(|n| n.as_str())
        && !name.trim().is_empty()
    {
        resolved_name = name.trim().to_string();
    }

    let app_dir = art_cache_dir.join(app_id.to_string());
    tokio::fs::create_dir_all(&app_dir).await?;

    let cover_path = app_dir.join("library_600x900.jpg");
    let hero_path = app_dir.join("library_hero.jpg");

    if !cover_path.exists() {
        let urls = [
            format!(
                "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{app_id}/library_600x900_2x.jpg"
            ),
            format!(
                "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{app_id}/library_600x900.jpg"
            ),
            format!(
                "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{app_id}/header.jpg"
            ),
        ];
        for url in urls {
            if let Ok(r) = client.get(&url).send().await
                && r.status().is_success()
                && let Ok(bytes) = r.bytes().await
            {
                tokio::fs::write(&cover_path, &bytes).await?;
                break;
            }
        }
    }

    if !hero_path.exists() {
        let hero_url = format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{app_id}/library_hero.jpg"
        );
        if let Ok(r) = client.get(&hero_url).send().await
            && r.status().is_success()
            && let Ok(bytes) = r.bytes().await
        {
            tokio::fs::write(&hero_path, &bytes).await?;
        }
    }

    Ok(Some(SteamArt {
        app_id,
        name: resolved_name,
        cover_path,
        hero_path,
    }))
}
