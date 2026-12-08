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

/// Strips trailing demo, trial, prologue, benchmark, playtest, and edition qualifiers
/// from a game title so demo/edition titles can resolve the base game's Steam artwork.
pub fn strip_demo_and_edition_suffixes(raw: &str) -> String {
    let mut s = normalize_game_title(raw);
    const SUFFIXES: &[&str] = &[
        "game of the year edition",
        "digital deluxe edition",
        "collector's edition",
        "definitive edition",
        "complete edition",
        "enhanced edition",
        "ultimate edition",
        "standard edition",
        "deluxe edition",
        "goty edition",
        "closed beta",
        "open beta",
        "free trial",
        "benchmark",
        "prologue",
        "playtest",
        "remastered",
        "goty",
        "demo",
        "trial",
        "beta",
    ];
    loop {
        let trimmed = s.trim();
        let trimmed = trimmed
            .strip_suffix(')')
            .or_else(|| trimmed.strip_suffix(']'))
            .unwrap_or(trimmed)
            .trim();
        let lower = trimmed.to_ascii_lowercase();
        let mut stripped = None;
        for suf in SUFFIXES {
            if lower.ends_with(suf) && lower.len() > suf.len() {
                let prefix = &trimmed[..trimmed.len() - suf.len()];
                if let Some(last) = prefix.chars().last()
                    && (last.is_whitespace() || matches!(last, '-' | ':' | '|' | '(' | '[' | '/'))
                {
                    let next = prefix
                        .trim_end_matches(|c: char| {
                            c.is_whitespace() || matches!(c, '-' | ':' | '|' | '(' | '[' | '/')
                        })
                        .to_string();
                    if !next.is_empty() {
                        stripped = Some(next);
                        break;
                    }
                }
            }
        }
        match stripped {
            Some(next) => s = next,
            None => return s.trim().trim_matches(['-', ':', '|']).trim().to_string(),
        }
    }
}

fn is_valid_image_file(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.len() > 0) && image::image_dimensions(path).is_ok()
}

/// Searches discovered Steam `librarycache` directories for local cover art for `app_id`,
/// preferring `library_600x900` before falling back to `header.jpg`.
pub fn find_local_steam_librarycache_cover_in_roots(
    app_id: u32,
    steam_roots: &[PathBuf],
) -> Option<PathBuf> {
    let mut header_fallback: Option<PathBuf> = None;
    for root in steam_roots {
        let cache_dir = root.join("appcache").join("librarycache");
        for rel in [
            format!("{app_id}_library_600x900.jpg"),
            format!("{app_id}/library_600x900.jpg"),
        ] {
            let candidate = cache_dir.join(rel);
            if is_valid_image_file(&candidate) {
                return Some(candidate);
            }
        }
        if header_fallback.is_none() {
            for rel in [
                format!("{app_id}_header.jpg"),
                format!("{app_id}/header.jpg"),
            ] {
                let candidate = cache_dir.join(rel);
                if is_valid_image_file(&candidate) {
                    header_fallback = Some(candidate);
                    break;
                }
            }
        }
    }
    header_fallback
}

/// Searches default Steam `librarycache` roots for local cover art for `app_id`.
pub fn find_local_steam_librarycache_cover(app_id: u32) -> Option<PathBuf> {
    find_local_steam_librarycache_cover_in_roots(
        app_id,
        &crate::steam_import::default_steam_roots(),
    )
}

fn find_local_steam_librarycache_hero(app_id: u32) -> Option<PathBuf> {
    for root in crate::steam_import::default_steam_roots() {
        let cache_dir = root.join("appcache").join("librarycache");
        for rel in [
            format!("{app_id}_library_hero.jpg"),
            format!("{app_id}/library_hero.jpg"),
        ] {
            let candidate = cache_dir.join(rel);
            if is_valid_image_file(&candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

async fn download_first_valid_image(
    client: &reqwest::Client,
    urls: &[String],
    dest: &Path,
) -> bool {
    for url in urls {
        if let Ok(r) = client.get(url).send().await
            && r.status().is_success()
            && let Ok(bytes) = r.bytes().await
            && !bytes.is_empty()
            && image::guess_format(&bytes).is_ok()
            && tokio::fs::write(dest, &bytes).await.is_ok()
        {
            return true;
        }
    }
    false
}

async fn try_fetch_vertical_cover(client: &reqwest::Client, app_id: u32, dest: &Path) -> bool {
    let urls = [
        format!(
            "https://shared.cloudflare.steamstatic.com/store_item_assets/steam/apps/{app_id}/library_600x900_2x.jpg"
        ),
        format!(
            "https://shared.cloudflare.steamstatic.com/store_item_assets/steam/apps/{app_id}/library_600x900.jpg"
        ),
        format!("https://cdn.akamai.steamstatic.com/steam/apps/{app_id}/library_600x900.jpg"),
        format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{app_id}/library_600x900_2x.jpg"
        ),
    ];
    download_first_valid_image(client, &urls, dest).await
}

async fn try_fetch_header_cover(client: &reqwest::Client, app_id: u32, dest: &Path) -> bool {
    let urls = [
        format!(
            "https://shared.cloudflare.steamstatic.com/store_item_assets/steam/apps/{app_id}/header.jpg"
        ),
        format!("https://cdn.akamai.steamstatic.com/steam/apps/{app_id}/header.jpg"),
        format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{app_id}/header.jpg"
        ),
    ];
    download_first_valid_image(client, &urls, dest).await
}

async fn try_fetch_hero_art(client: &reqwest::Client, app_id: u32, dest: &Path) -> bool {
    if is_valid_image_file(dest) {
        return true;
    }
    if let Some(local) = find_local_steam_librarycache_hero(app_id)
        && tokio::fs::copy(&local, dest).await.is_ok()
    {
        return true;
    }
    let urls = [
        format!(
            "https://shared.cloudflare.steamstatic.com/store_item_assets/steam/apps/{app_id}/library_hero.jpg"
        ),
        format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{app_id}/library_hero.jpg"
        ),
        format!(
            "https://shared.cloudflare.steamstatic.com/store_item_assets/steam/apps/{app_id}/header_2x.jpg"
        ),
        format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{app_id}/header_2x.jpg"
        ),
        format!(
            "https://shared.cloudflare.steamstatic.com/store_item_assets/steam/apps/{app_id}/header.jpg"
        ),
        format!("https://cdn.akamai.steamstatic.com/steam/apps/{app_id}/header.jpg"),
    ];
    if download_first_valid_image(client, &urls, dest).await {
        return true;
    }
    if let Some(local) = find_local_steam_librarycache_cover(app_id)
        && is_landscape_image(&local)
        && tokio::fs::copy(&local, dest).await.is_ok()
    {
        return true;
    }
    false
}

async fn search_steam_app_by_title(
    client: &reqwest::Client,
    title: &str,
) -> Result<Option<StoreSearchItem>, CoreError> {
    let resp: StoreSearchResponse = client
        .get("https://store.steampowered.com/api/storesearch/")
        .query(&[("term", title), ("l", "english"), ("cc", "US")])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(resp.items.and_then(|v| v.into_iter().next()))
}

async fn resolve_art_for_known_appid(
    client: &reqwest::Client,
    app_id: u32,
    title_hint: Option<&str>,
    art_cache_dir: &Path,
) -> Result<Option<(PathBuf, PathBuf, Option<u32>)>, CoreError> {
    let app_dir = art_cache_dir.join(app_id.to_string());
    tokio::fs::create_dir_all(&app_dir).await?;

    let cover_path = app_dir.join("library_600x900.jpg");
    let hero_path = app_dir.join("library_hero.jpg");

    let mut base_app_id: Option<u32> = None;

    if !is_valid_image_file(&cover_path) {
        // 1. Check local Steam librarycache first (instant, offline-capable)
        let local_cover = find_local_steam_librarycache_cover(app_id);
        let local_is_vertical = local_cover
            .as_deref()
            .is_some_and(|p| !is_landscape_image(p));
        if local_is_vertical && let Some(ref src) = local_cover {
            let _ = tokio::fs::copy(src, &cover_path).await;
        }

        // 2. Try high-res vertical CDN assets for exact AppID
        if !is_valid_image_file(&cover_path) {
            let _ = try_fetch_vertical_cover(client, app_id, &cover_path).await;
        }

        // 3. Strip Demo / Edition suffixes & retry base game lookup
        if !is_valid_image_file(&cover_path)
            && let Some(raw) = title_hint
        {
            let base_title = strip_demo_and_edition_suffixes(raw);
            if !base_title.is_empty()
                && !base_title.eq_ignore_ascii_case(raw.trim())
                && let Ok(Some(base_item)) = search_steam_app_by_title(client, &base_title).await
            {
                base_app_id = Some(base_item.id);
                if let Some(local_base) = find_local_steam_librarycache_cover(base_item.id)
                    && !is_landscape_image(&local_base)
                {
                    let _ = tokio::fs::copy(&local_base, &cover_path).await;
                }
                if !is_valid_image_file(&cover_path) {
                    let _ = try_fetch_vertical_cover(client, base_item.id, &cover_path).await;
                }
            }
        }

        // 4. Final header.jpg fallback (local or CDN) so card is never blank
        if !is_valid_image_file(&cover_path) {
            if let Some(ref local_hdr) = local_cover {
                let _ = tokio::fs::copy(local_hdr, &cover_path).await;
            }
            if !is_valid_image_file(&cover_path) {
                let _ = try_fetch_header_cover(client, app_id, &cover_path).await;
            }
            if !is_valid_image_file(&cover_path)
                && let Some(bid) = base_app_id
            {
                let _ = try_fetch_header_cover(client, bid, &cover_path).await;
            }
        }
    }

    if !try_fetch_hero_art(client, app_id, &hero_path).await
        && let Some(bid) = base_app_id
    {
        let _ = try_fetch_hero_art(client, bid, &hero_path).await;
    }

    if is_valid_image_file(&cover_path) {
        Ok(Some((cover_path, hero_path, base_app_id)))
    } else {
        Ok(None)
    }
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

    let first = match search_steam_app_by_title(client, &clean_title).await? {
        Some(item) => item,
        None => {
            let base = strip_demo_and_edition_suffixes(raw_title);
            if base.is_empty() || base.eq_ignore_ascii_case(&clean_title) {
                return Ok(None);
            }
            match search_steam_app_by_title(client, &base).await? {
                Some(item) => item,
                None => return Ok(None),
            }
        }
    };

    let Some((cover_path, hero_path, _)) =
        resolve_art_for_known_appid(client, first.id, Some(&first.name), art_cache_dir).await?
    else {
        return Ok(None);
    };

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
    let mut fetched_name: Option<String> = None;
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
        let clean = name.trim().to_string();
        resolved_name = clean.clone();
        fetched_name = Some(clean);
    }

    let Some((cover_path, hero_path, _)) =
        resolve_art_for_known_appid(client, app_id, fetched_name.as_deref(), art_cache_dir).await?
    else {
        return Ok(None);
    };

    Ok(Some(SteamArt {
        app_id,
        name: resolved_name,
        cover_path,
        hero_path,
    }))
}
