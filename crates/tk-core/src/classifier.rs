use crate::models::{RamCapMode, RamDecision};
use serde::{Deserialize, Serialize};
use sysinfo::System;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FitGirlFileCategory {
    CoreRequired,
    Language { code: String, label: String },
    Optional { slug: String, label: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClassifiedTorrentFile {
    pub index: usize,
    pub relative_path: String,
    pub size_bytes: u64,
    pub category: FitGirlFileCategory,
    pub selected: bool,
}

fn title_case_slug(raw: &str) -> String {
    raw.split(['-', '_'])
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => {
                    let mut out = first.to_uppercase().to_string();
                    out.push_str(&chars.as_str().to_lowercase());
                    out
                }
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_core_fg_bin(file_name_lower: &str) -> bool {
    if !file_name_lower.starts_with("fg-") || !file_name_lower.ends_with(".bin") {
        return false;
    }
    let middle = &file_name_lower[3..file_name_lower.len() - 4];
    middle.len() == 2 && middle.bytes().all(|b| b.is_ascii_digit())
}

fn preferred_language_matches(pref: &str, code: &str) -> bool {
    let p = pref.trim().to_ascii_lowercase();
    if p.is_empty() {
        return false;
    }
    if p == "all" {
        return true;
    }
    let base = code
        .strip_suffix("-vo")
        .or_else(|| code.strip_suffix("-text"))
        .unwrap_or(code);
    if p == base || p == code || base.starts_with(&format!("{p}-")) || code.starts_with(&p) {
        return true;
    }
    match p.as_str() {
        "english" | "en" => base == "english",
        "japanese" | "ja" | "jp" => base == "japanese",
        "russian" | "ru" => base == "russian",
        "french" | "fr" => base == "french",
        "german" | "de" => base == "german",
        "spanish" | "spanish-latin" | "es" => {
            matches!(base, "spanish" | "spanish-latin" | "mexican" | "latam")
                || base.contains("spanish")
                || base.contains("latin")
        }
        "italian" | "it" => base == "italian",
        "portuguese-brazil" | "portuguese" | "pt-br" | "pt" => {
            matches!(
                base,
                "brazilian" | "portuguese" | "portuguese-brazil" | "pt-br"
            ) || base.contains("brazil")
                || base.contains("portuguese")
        }
        "polish" | "pl" => base == "polish",
        "korean" | "ko" => base == "korean",
        "chinese-simplified" | "simplified-chinese" | "schinese" | "chs" => {
            matches!(
                base,
                "simplified-chinese" | "chinese-simplified" | "schinese" | "chs" | "chinese"
            )
        }
        "chinese-traditional" | "traditional-chinese" | "tchinese" | "cht" => {
            matches!(
                base,
                "traditional-chinese" | "chinese-traditional" | "tchinese" | "cht"
            )
        }
        "arabic" | "ar" => base == "arabic",
        "turkish" | "tr" => base == "turkish",
        "czech" | "cs" | "cz" => base == "czech",
        "dutch" | "nl" => base == "dutch",
        "hungarian" | "hu" => base == "hungarian",
        "thai" | "th" => base == "thai",
        "ukrainian" | "uk" | "ua" => base == "ukrainian",
        "swedish" | "sv" | "se" => base == "swedish",
        _ => false,
    }
}

/// Classifies a single file from a FitGirl repack torrent.
pub fn classify_torrent_file(
    index: usize,
    relative_path: &str,
    size_bytes: u64,
    preferred_languages: &[String],
) -> ClassifiedTorrentFile {
    let normalized = relative_path.replace('\\', "/");
    let lower = normalized.to_ascii_lowercase();
    let file_name = lower.rsplit('/').next().unwrap_or(&lower);

    let (category, selected) = if file_name == "setup.exe"
        || file_name == "quicksfv.exe"
        || lower.ends_with("md5/fitgirl-bins.md5")
        || file_name == "fitgirl-bins.md5"
        || is_core_fg_bin(file_name)
        || lower.starts_with("_redist/")
        || lower.contains("/_redist/")
    {
        (FitGirlFileCategory::CoreRequired, true)
    } else if let Some(rest) = file_name
        .strip_prefix("fg-selective-")
        .and_then(|s| s.strip_suffix(".bin"))
    {
        let code = rest.to_string();
        let label = title_case_slug(rest);
        let auto_selected = preferred_languages
            .iter()
            .any(|pref| preferred_language_matches(pref, &code));
        (FitGirlFileCategory::Language { code, label }, auto_selected)
    } else if let Some(rest) = file_name
        .strip_prefix("fg-optional-")
        .and_then(|s| s.strip_suffix(".bin"))
    {
        let slug = rest.to_string();
        let label = title_case_slug(rest);
        (FitGirlFileCategory::Optional { slug, label }, false)
    } else if file_name.ends_with(".txt")
        || file_name.ends_with(".nfo")
        || file_name.ends_with(".md5")
    {
        (FitGirlFileCategory::CoreRequired, true)
    } else {
        let slug = file_name.trim_end_matches(".bin").to_string();
        let label = title_case_slug(&slug);
        (FitGirlFileCategory::Optional { slug, label }, false)
    };

    ClassifiedTorrentFile {
        index,
        relative_path: normalized,
        size_bytes,
        category,
        selected,
    }
}

/// Evaluates whether the 2 GB RAM cap should be enabled based on `total_bytes` and `available_bytes`.
pub fn evaluate_ram_cap(mode: RamCapMode, total_bytes: u64, available_bytes: u64) -> RamDecision {
    const GIB: u64 = 1024 * 1024 * 1024;
    const MIB: u64 = 1024 * 1024;

    let total_ram_mb = total_bytes / MIB;
    let available_ram_mb = available_bytes / MIB;

    match mode {
        RamCapMode::Auto => {
            if total_bytes <= 16 * GIB || available_bytes < 10 * GIB {
                RamDecision {
                    mode,
                    effective_mb: Some(2048),
                    total_ram_mb,
                    available_ram_mb,
                    reason: format!(
                        "2 GB cap enabled automatically (total: {} MiB, available: {} MiB)",
                        total_ram_mb, available_ram_mb
                    ),
                }
            } else {
                RamDecision {
                    mode,
                    effective_mb: None,
                    total_ram_mb,
                    available_ram_mb,
                    reason: format!(
                        "Uncapped (total: {} MiB, available: {} MiB)",
                        total_ram_mb, available_ram_mb
                    ),
                }
            }
        }
        RamCapMode::Limit2Gb => RamDecision {
            mode,
            effective_mb: Some(2048),
            total_ram_mb,
            available_ram_mb,
            reason: "Manual 2 GB RAM cap".to_string(),
        },
        RamCapMode::Limit4Gb => RamDecision {
            mode,
            effective_mb: Some(4096),
            total_ram_mb,
            available_ram_mb,
            reason: "Manual 4 GB RAM cap".to_string(),
        },
        RamCapMode::Uncapped => RamDecision {
            mode,
            effective_mb: None,
            total_ram_mb,
            available_ram_mb,
            reason: "Manual uncapped mode".to_string(),
        },
    }
}

pub fn evaluate_system_ram_cap(mode: RamCapMode) -> RamDecision {
    match System::new() {
        Ok(mut sys) => {
            sys.refresh_memory();
            evaluate_ram_cap(mode, sys.total_memory(), sys.available_memory())
        }
        Err(_) => evaluate_ram_cap(mode, 16 * 1024 * 1024 * 1024, 8 * 1024 * 1024 * 1024),
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}
