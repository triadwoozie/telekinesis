use crate::error::CoreError;
use std::path::{Component, Path, PathBuf};

/// Validates that `candidate` is a dedicated managed subdirectory (never a drive root,
/// `/`, `/home`, `%USERPROFILE%`, `C:\Games` root, `~/Games` root, or OS system folder)
/// before any recursive deletion.
pub fn validate_safe_delete_path<P: AsRef<Path>>(
    candidate: &Path,
    managed_roots: &[P],
) -> Result<PathBuf, CoreError> {
    if candidate.as_os_str().is_empty() {
        return Err(CoreError::UnsafeCleanupPath(candidate.to_path_buf()));
    }

    let resolved = canonicalize_or_parent(candidate)?;
    let norm = normalize_for_cmp(&resolved);

    // Reject root, /home, /home/<user>, %USERPROFILE%, OS system dirs
    let component_count = resolved
        .components()
        .filter(|c| matches!(c, Component::Normal(_)))
        .count();
    if component_count < 2 {
        return Err(CoreError::UnsafeCleanupPath(resolved));
    }

    if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        let home_norm = normalize_for_cmp(&canonicalize_or_raw(&PathBuf::from(home)));
        if norm == home_norm {
            return Err(CoreError::UnsafeCleanupPath(resolved));
        }
    }

    for forbidden in [
        "/",
        "/home",
        "/usr",
        "/etc",
        "/var",
        "/bin",
        "/sbin",
        "/lib",
        "/lib64",
        "c:/",
        "c:/windows",
        "c:/program files",
        "c:/program files (x86)",
        "c:/games",
        "c:/users",
    ] {
        if norm == forbidden {
            return Err(CoreError::UnsafeCleanupPath(resolved));
        }
    }

    // Must be a strict child (at least 1 component deeper) of one of the managed roots,
    // and never a protected `<games_root>/Titles` or `<games_root>/Prefixes` container itself.
    let is_strict_child = managed_roots.iter().any(|root| {
        let root_canon = canonicalize_or_raw(root.as_ref());
        let root_norm = normalize_for_cmp(&root_canon);
        let root_trimmed = root_norm.trim_end_matches('/');
        if norm == root_norm
            || norm == format!("{root_trimmed}/titles")
            || norm == format!("{root_trimmed}/prefixes")
        {
            return false;
        }
        resolved.starts_with(&root_canon)
    });

    if !is_strict_child {
        return Err(CoreError::UnsafeCleanupPath(resolved));
    }

    Ok(resolved)
}

/// Safely deletes `candidate` only if `validate_safe_delete_path` approves it.
pub fn safe_delete_managed_dir<P: AsRef<Path>>(
    candidate: &Path,
    managed_roots: &[P],
) -> Result<(), CoreError> {
    if !candidate.exists() {
        return Ok(());
    }
    let validated = validate_safe_delete_path(candidate, managed_roots)?;
    if validated.is_dir() {
        std::fs::remove_dir_all(&validated)?;
    } else if validated.is_file() {
        std::fs::remove_file(&validated)?;
    }
    Ok(())
}

/// Removes only Telekinesis's SQLite rows, cached cover/hero art inside `art_dir`,
/// and build snapshots inside `snapshots_dir`, leaving `install_dir` and external
/// prefixes untouched on disk.
pub fn remove_game_entry_only(
    db: &crate::Database,
    game_id: &str,
    art_dir: &Path,
    snapshots_dir: &Path,
) -> Result<(), CoreError> {
    let game = db.list_games()?.into_iter().find(|g| g.game_id == game_id);

    if let Some(ref entry) = game {
        let art_roots = [art_dir];
        for path_opt in [&entry.cover_path, &entry.hero_path] {
            if let Some(p) = path_opt
                && p.exists()
                && validate_safe_delete_path(p, &art_roots).is_ok()
            {
                let _ = std::fs::remove_file(p);
            }
        }
        let game_art_dir = art_dir.join(game_id);
        let _ = safe_delete_managed_dir(&game_art_dir, &art_roots);
    }

    let snap_dir = snapshots_dir.join(game_id);
    let _ = safe_delete_managed_dir(&snap_dir, &[snapshots_dir]);

    db.delete_game(game_id)?;
    Ok(())
}

/// Uninstalls game files from `install_dir` (and optional `staging_path`) while
/// preserving `prefix_path` (saves), cached `.torrent`, artwork, snapshots, and
/// SQLite metadata (`is_uninstalled = true`) for single-click reinstall.
pub fn uninstall_game_keep_metadata(
    db: &crate::Database,
    game_id: &str,
    managed_roots: &[PathBuf],
) -> Result<(), CoreError> {
    let game = db.list_games()?.into_iter().find(|g| g.game_id == game_id);

    if let Some(ref entry) = game {
        if entry.install_dir.exists() {
            safe_delete_managed_dir(&entry.install_dir, managed_roots)?;
        }
        if let Some(ref st) = entry.staging_path
            && st.exists()
        {
            let _ = safe_delete_managed_dir(st, managed_roots);
        }
        db.set_game_uninstalled(game_id, true)?;
    }

    Ok(())
}

fn canonicalize_or_parent(path: &Path) -> Result<PathBuf, CoreError> {
    if path.exists() {
        return Ok(std::fs::canonicalize(path)?);
    }
    let parent = path
        .parent()
        .ok_or_else(|| CoreError::UnsafeCleanupPath(path.to_path_buf()))?;
    let name = path
        .file_name()
        .ok_or_else(|| CoreError::UnsafeCleanupPath(path.to_path_buf()))?;
    let canon_parent = if parent.exists() {
        std::fs::canonicalize(parent)?
    } else {
        parent.to_path_buf()
    };
    Ok(canon_parent.join(name))
}

fn canonicalize_or_raw(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn normalize_for_cmp(path: &Path) -> String {
    let s = path.to_string_lossy().replace('\\', "/");
    let stripped = s.strip_prefix("//?/").unwrap_or(&s);
    stripped.trim_end_matches('/').to_ascii_lowercase()
}
