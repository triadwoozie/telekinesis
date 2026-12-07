use crate::error::CoreError;
use std::path::{Component, Path, PathBuf};

/// Normalizes a path without requiring the leaf directory to exist yet.
pub fn normalize_for_scope(path: &Path) -> PathBuf {
    if let Ok(canon) = std::fs::canonicalize(path) {
        return canon;
    }
    let mut existing = path;
    let mut tail = Vec::new();
    while !existing.exists() {
        let Some(name) = existing.file_name() else {
            break;
        };
        tail.push(name.to_os_string());
        let Some(parent) = existing.parent() else {
            break;
        };
        existing = parent;
    }
    let mut base = std::fs::canonicalize(existing).unwrap_or_else(|_| existing.to_path_buf());
    for part in tail.into_iter().rev() {
        base.push(part);
    }
    base
}

fn is_forbidden_root_or_system(norm_lower: &str, original: &Path) -> bool {
    let trimmed = norm_lower.trim_end_matches(['\\', '/']);
    if trimmed.is_empty() || trimmed == "/" {
        return true;
    }
    // Windows drive roots like "c:" or "\\?\c:"
    let stripped = trimmed.strip_prefix("\\\\?\\").unwrap_or(trimmed);
    if stripped.len() == 2 && stripped.as_bytes()[1] == b':' {
        return true;
    }

    let forbidden_prefixes_exact = [
        "c:\\windows",
        "c:\\program files",
        "c:\\program files (x86)",
        "/usr",
        "/etc",
        "/bin",
        "/sbin",
        "/var",
        "/tmp",
    ];
    if forbidden_prefixes_exact.contains(&stripped) || stripped.starts_with("c:\\windows\\") {
        return true;
    }

    for env_key in ["USERPROFILE", "HOME", "TEMP", "TMP"] {
        if let Ok(val) = std::env::var(env_key) {
            let env_norm = normalize_for_scope(Path::new(&val))
                .to_string_lossy()
                .to_ascii_lowercase();
            let env_stripped = env_norm.trim_end_matches(['\\', '/']);
            let env_stripped = env_stripped.strip_prefix("\\\\?\\").unwrap_or(env_stripped);
            if stripped == env_stripped
                || stripped == format!("{env_stripped}\\downloads")
                || stripped == format!("{env_stripped}/downloads")
                || stripped == format!("{env_stripped}\\desktop")
                || stripped == format!("{env_stripped}/desktop")
            {
                return true;
            }
        }
    }

    // Reject paths with parent traversal components
    original
        .components()
        .any(|c| matches!(c, Component::ParentDir))
}

/// Validates that `candidate` is strictly inside one of `allowed_bases` (never a drive root,
/// system directory, `%USERPROFILE%`, `Downloads`, `Desktop`, or `%TEMP%`).
pub fn validate_defender_exclusion_path(
    candidate: &Path,
    allowed_bases: &[&Path],
) -> Result<PathBuf, CoreError> {
    if candidate.as_os_str().is_empty() {
        return Err(CoreError::UnsafePath(
            "Exclusion path cannot be empty".to_string(),
        ));
    }
    let norm = normalize_for_scope(candidate);
    let norm_lower = norm.to_string_lossy().to_ascii_lowercase();

    if is_forbidden_root_or_system(&norm_lower, candidate) {
        return Err(CoreError::UnsafePath(format!(
            "Refusing to exclude broad or system path: {}",
            norm.display()
        )));
    }

    let in_allowed = allowed_bases.iter().any(|base| {
        let base_norm = normalize_for_scope(base);
        norm.starts_with(&base_norm) && norm != base_norm
    });
    if !in_allowed && !allowed_bases.is_empty() {
        return Err(CoreError::UnsafePath(format!(
            "Exclusion path {} is outside Telekinesis-managed directories",
            norm.display()
        )));
    }

    Ok(norm)
}
