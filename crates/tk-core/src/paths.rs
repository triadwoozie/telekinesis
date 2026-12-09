use crate::error::CoreError;
use directories::ProjectDirs;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub db_path: PathBuf,
    pub staging_dir: PathBuf,
    pub torrents_dir: PathBuf,
    pub updates_dir: PathBuf,
    pub art_dir: PathBuf,
    pub prefixes_dir: PathBuf,
    pub base_template_dir: PathBuf,
    pub builds_dir: PathBuf,
    pub runners_dir: PathBuf,
    pub default_games_dir: PathBuf,
}

impl AppPaths {
    pub fn discover() -> Self {
        let proj = ProjectDirs::from("io", "telekinesis", "Telekinesis");
        let data_dir = proj
            .as_ref()
            .map(|p| p.data_local_dir().to_path_buf())
            .unwrap_or_else(|| PathBuf::from(".telekinesis/data"));
        let cache_dir = proj
            .as_ref()
            .map(|p| p.cache_dir().to_path_buf())
            .unwrap_or_else(|| PathBuf::from(".telekinesis/cache"));
        #[cfg(target_os = "windows")]
        let updates_dir = directories::BaseDirs::new()
            .map(|dirs| dirs.data_local_dir().join("Telekinesis").join("cache"))
            .unwrap_or_else(|| cache_dir.clone())
            .join("updates");
        #[cfg(not(target_os = "windows"))]
        let updates_dir = cache_dir.join("updates");

        let default_games_dir = directories::UserDirs::new()
            .map(|u| u.home_dir().join("Games"))
            .unwrap_or_else(|| data_dir.join("games"));

        Self {
            db_path: data_dir.join("telekinesis.db"),
            staging_dir: cache_dir.join("staging"),
            torrents_dir: cache_dir.join("torrents"),
            updates_dir,
            art_dir: cache_dir.join("art"),
            prefixes_dir: data_dir.join("prefixes"),
            base_template_dir: data_dir.join("prefixes").join("_base_template"),
            builds_dir: data_dir.join("builds"),
            runners_dir: data_dir.join("runners"),
            default_games_dir,
            data_dir,
            cache_dir,
        }
    }

    pub fn ensure_dirs(&self) -> Result<(), CoreError> {
        for dir in [
            &self.data_dir,
            &self.cache_dir,
            &self.staging_dir,
            &self.torrents_dir,
            &self.art_dir,
            &self.prefixes_dir,
            &self.base_template_dir,
            &self.builds_dir,
            &self.runners_dir,
            &self.default_games_dir,
        ] {
            std::fs::create_dir_all(dir)?;
        }
        Ok(())
    }

    pub fn managed_cleanup_roots(&self) -> Vec<&Path> {
        vec![
            self.staging_dir.as_path(),
            self.prefixes_dir.as_path(),
            self.builds_dir.as_path(),
        ]
    }

    pub fn managed_cleanup_roots_with_games(&self, games_root: &Path) -> Vec<PathBuf> {
        vec![
            self.staging_dir.clone(),
            self.prefixes_dir.clone(),
            self.builds_dir.clone(),
            games_titles_root(games_root),
            games_prefixes_root(games_root),
        ]
    }
}

/// Sanitizes a game title into a safe single directory name for `Games/Titles/<Title>`
/// and `Games/Prefixes/<Title>`, stripping `[FitGirl Repack]` and trailing repack/version
/// bracket tags.
pub fn sanitize_game_dir_name(title: &str) -> String {
    let mut base = crate::steam::normalize_game_title(title);
    loop {
        let trimmed = base.trim_end();
        if trimmed.ends_with(']')
            && let Some(open_idx) = trimmed.rfind('[')
        {
            base = trimmed[..open_idx].trim_end().to_string();
            continue;
        }
        break;
    }
    let cleaned: String = base
        .trim()
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\0' => ' ',
            _ => c,
        })
        .collect();
    let collapsed: String = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed.trim_matches('.').trim();
    if trimmed.is_empty() {
        "Game".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Returns `<games_root>/Titles`.
pub fn games_titles_root(games_root: &Path) -> PathBuf {
    games_root.join("Titles")
}

/// Returns `<games_root>/Prefixes`.
pub fn games_prefixes_root(games_root: &Path) -> PathBuf {
    games_root.join("Prefixes")
}

/// Returns `<games_root>/Titles/<Sanitized Title>`.
pub fn game_title_install_dir(games_root: &Path, title: &str) -> PathBuf {
    games_titles_root(games_root).join(sanitize_game_dir_name(title))
}

/// Returns `<games_root>/Prefixes/<Sanitized Title>`.
pub fn game_title_prefix_dir(games_root: &Path, title: &str) -> PathBuf {
    games_prefixes_root(games_root).join(sanitize_game_dir_name(title))
}

/// Validates a relative path from an untrusted `.torrent` or archive entry.
/// Rejects `..`, root paths, Windows drive prefixes, null bytes, and empty paths.
pub fn validate_relative_path(raw: &str) -> Result<PathBuf, CoreError> {
    if raw.is_empty() || raw.contains('\0') {
        return Err(CoreError::UnsafePath(raw.to_string()));
    }

    let normalized = raw.replace('\\', "/");
    let path = Path::new(&normalized);
    let mut clean = PathBuf::new();

    for comp in path.components() {
        match comp {
            Component::Normal(part) => {
                let s = part.to_string_lossy();
                if s.is_empty() || s == "." || s == ".." {
                    return Err(CoreError::UnsafePath(raw.to_string()));
                }
                clean.push(part);
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(CoreError::UnsafePath(raw.to_string()));
            }
        }
    }

    if clean.as_os_str().is_empty() {
        return Err(CoreError::UnsafePath(raw.to_string()));
    }

    Ok(clean)
}

/// Joins a validated relative path onto `root` and verifies that no symlink escape occurs
/// for existing parent directories.
pub fn safe_join_under(root: &Path, raw_rel: &str) -> Result<PathBuf, CoreError> {
    let rel = validate_relative_path(raw_rel)?;
    std::fs::create_dir_all(root)?;
    let canon_root = std::fs::canonicalize(root)?;
    let candidate = canon_root.join(&rel);

    // Check any existing ancestor to ensure it does not resolve outside canon_root via symlink.
    let mut check = candidate.as_path();
    while let Some(parent) = check.parent() {
        if parent.exists() {
            let canon_parent = std::fs::canonicalize(parent)?;
            if !canon_parent.starts_with(&canon_root) {
                return Err(CoreError::UnsafePath(raw_rel.to_string()));
            }
            break;
        }
        check = parent;
    }

    Ok(candidate)
}

/// Restricts recursive directory deletion strictly to canonicalized paths that are
/// strict descendants of Telekinesis's managed `staging/`, `prefixes/`, or `builds/` roots.
pub fn scoped_remove_dir_all(target: &Path, allowed_roots: &[&Path]) -> Result<(), CoreError> {
    if !target.exists() {
        return Ok(());
    }

    let meta = std::fs::symlink_metadata(target)?;
    if meta.file_type().is_symlink() {
        return Err(CoreError::UnsafeCleanupTarget(target.display().to_string()));
    }

    let canon_target = std::fs::canonicalize(target)?;
    if canon_target.to_string_lossy().contains("dosdevices") {
        return Err(CoreError::UnsafeCleanupTarget(target.display().to_string()));
    }

    let mut allowed = false;
    for root in allowed_roots {
        if !root.exists() {
            continue;
        }
        let canon_root = std::fs::canonicalize(root)?;
        if canon_target.starts_with(&canon_root) && canon_target != canon_root {
            allowed = true;
            break;
        }
    }

    if !allowed {
        return Err(CoreError::UnsafeCleanupTarget(target.display().to_string()));
    }

    std::fs::remove_dir_all(&canon_target)?;
    Ok(())
}
