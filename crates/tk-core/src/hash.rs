use crate::error::CoreError;
use crate::paths::safe_join_under;
use md5::{Digest as Md5Digest, Md5};
use sha2::Sha512;
use std::fs::File;
use std::io::Read;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct Md5Report {
    pub total_entries: usize,
    pub verified_files: usize,
    pub skipped_missing_optional: usize,
    pub failed_files: Vec<String>,
}

/// Parses a FitGirl `.md5` manifest (`<32-hex> *<relative/path>` or `<32-hex>  <relative/path>`).
pub fn parse_fitgirl_md5(content: &str) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with(';') || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.len() < 34 {
            continue;
        }
        let (hex_part, rest) = trimmed.split_at(32);
        if !hex_part.chars().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        let raw_rel = rest.trim_start_matches([' ', '\t', '*']).replace('\\', "/");
        let rel = raw_rel.strip_prefix("../").unwrap_or(&raw_rel).to_string();
        if !rel.is_empty() {
            entries.push((hex_part.to_ascii_lowercase(), rel));
        }
    }
    entries
}

pub fn md5_file_hex(path: &Path) -> Result<String, CoreError> {
    let mut file = File::open(path)?;
    let mut hasher = Md5::new();
    let mut buf = [0u8; 256 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
}

/// Verifies `manifest_rel` under `base_dir` using multi-threaded pure-Rust MD5.
/// Optional/selective `.bin` files that were not downloaded are skipped; any core file
/// or present file whose digest mismatches is recorded in `failed_files`.
pub fn verify_fitgirl_md5_manifest(
    base_dir: &Path,
    manifest_rel: &str,
) -> Result<Md5Report, CoreError> {
    let manifest_path = safe_join_under(base_dir, manifest_rel)?;
    let content = std::fs::read_to_string(&manifest_path)?;
    let entries = parse_fitgirl_md5(&content);

    let mut targets = Vec::new();
    let mut skipped_missing_optional = 0usize;
    let mut failed_files = Vec::new();

    for (expected, rel) in entries {
        let full_path = safe_join_under(base_dir, &rel)?;
        let lower = rel.to_ascii_lowercase();
        let is_optional = lower.contains("fg-selective-") || lower.contains("fg-optional-");
        if !full_path.exists() {
            if is_optional {
                skipped_missing_optional += 1;
            } else {
                failed_files.push(format!("{rel} (missing)"));
            }
            continue;
        }
        targets.push((expected, rel, full_path));
    }

    let total_entries = targets.len() + skipped_missing_optional + failed_files.len();
    let workers = std::thread::available_parallelism()
        .map(|n| n.get().min(8))
        .unwrap_or(4);
    let chunk_size = targets.len().div_ceil(workers).max(1);

    let mut verified_files = 0usize;
    let results: Vec<(usize, Vec<String>)> = std::thread::scope(|scope| {
        let mut handles = Vec::new();
        for chunk in targets.chunks(chunk_size) {
            handles.push(scope.spawn(move || {
                let mut ok_count = 0usize;
                let mut bad = Vec::new();
                for (expected, rel, path) in chunk {
                    match md5_file_hex(path) {
                        Ok(actual) if actual == *expected => ok_count += 1,
                        Ok(actual) => {
                            bad.push(format!("{rel} (expected {expected}, got {actual})"))
                        }
                        Err(err) => bad.push(format!("{rel} ({err})")),
                    }
                }
                (ok_count, bad)
            }));
        }
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or((0, vec!["worker panic".to_string()])))
            .collect()
    });

    for (ok, bad) in results {
        verified_files += ok;
        failed_files.extend(bad);
    }

    Ok(Md5Report {
        total_entries,
        verified_files,
        skipped_missing_optional,
        failed_files,
    })
}

pub fn sha512_file_hex(path: &Path) -> Result<String, CoreError> {
    let mut file = File::open(path)?;
    let mut hasher = Sha512::new();
    let mut buf = [0u8; 256 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
}

pub fn verify_sha512_file(path: &Path, expected_hex: &str) -> Result<bool, CoreError> {
    let actual = sha512_file_hex(path)?;
    Ok(actual.eq_ignore_ascii_case(expected_hex.trim()))
}

/// Parses a FitGirl `.md5` manifest file under `base_dir` into `(expected_hex, rel_path)` pairs.
pub fn parse_fitgirl_md5_file(
    base_dir: &Path,
    manifest_rel: &str,
) -> Result<Vec<(String, String)>, CoreError> {
    let manifest_path = safe_join_under(base_dir, manifest_rel)?;
    let content = std::fs::read_to_string(&manifest_path)?;
    Ok(parse_fitgirl_md5(&content))
}

/// Verifies a single file under `base_dir` against an expected MD5 hex digest.
pub fn verify_single_file_md5(
    base_dir: &Path,
    rel_path: &str,
    expected_hex: &str,
) -> Result<bool, CoreError> {
    let target = safe_join_under(base_dir, rel_path)?;
    let actual = md5_file_hex(&target)?;
    Ok(actual.eq_ignore_ascii_case(expected_hex))
}
