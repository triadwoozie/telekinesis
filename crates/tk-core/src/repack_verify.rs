use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const FITGIRL_ORIGIN_DOMAIN: &str = "fitgirl-repacks.site";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepackOriginMetadata {
    pub comment: Option<String>,
    pub created_by: Option<String>,
    pub source: Option<String>,
    pub magnet_dn: Option<String>,
    pub trackers: Vec<String>,
    pub webseeds: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepackVerificationReport {
    pub origin_verified: bool,
    pub structure_warnings: Vec<String>,
    pub suspicious_files: Vec<String>,
}

impl RepackVerificationReport {
    pub fn has_warning(&self) -> bool {
        !self.structure_warnings.is_empty() || !self.suspicious_files.is_empty()
    }
}

/// Parses `dn`, `tr`, and `ws` parameters from a `magnet:` URI.
pub fn parse_magnet_origin_metadata(uri: &str) -> RepackOriginMetadata {
    let mut meta = RepackOriginMetadata::default();
    let Some(query) = uri
        .strip_prefix("magnet:?")
        .or_else(|| uri.split_once('?').map(|(_, q)| q))
    else {
        return meta;
    };

    for pair in query.split('&') {
        let Some((k, v)) = pair.split_once('=') else {
            continue;
        };
        let decoded = percent_decode_plus(v);
        match k {
            "dn" => meta.magnet_dn = Some(decoded),
            "tr" => meta.trackers.push(decoded),
            "ws" => meta.webseeds.push(decoded),
            _ => {}
        }
    }
    meta
}

/// Extracts `comment`, `created by`, `info.source`, `announce`/`announce-list`,
/// and `url-list` from raw `.torrent` bencode bytes without external dependencies.
pub fn parse_torrent_bencode_metadata(bytes: &[u8]) -> RepackOriginMetadata {
    let mut meta = RepackOriginMetadata::default();
    let Some((BencodeVal::Dict(root), _)) = parse_bencode(bytes) else {
        return meta;
    };

    for (k, v) in root {
        match k.as_slice() {
            b"comment" => meta.comment = bencode_as_string(&v),
            b"created by" => meta.created_by = bencode_as_string(&v),
            b"announce" => {
                if let Some(s) = bencode_as_string(&v) {
                    meta.trackers.push(s);
                }
            }
            b"announce-list" => collect_bencode_strings(&v, &mut meta.trackers),
            b"url-list" => collect_bencode_strings(&v, &mut meta.webseeds),
            b"info" => {
                if let BencodeVal::Dict(info_dict) = v {
                    for (ik, iv) in info_dict {
                        if ik.as_slice() == b"source" {
                            meta.source = bencode_as_string(&iv);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    meta
}

/// Verifies `fitgirl-repacks.site` origin attribution and repack structural invariants.
pub fn verify_repack_metadata(
    meta: &RepackOriginMetadata,
    file_paths: &[&str],
) -> RepackVerificationReport {
    let contains_origin = |s: &str| s.to_ascii_lowercase().contains(FITGIRL_ORIGIN_DOMAIN);

    let origin_verified = meta.comment.as_deref().is_some_and(contains_origin)
        || meta.created_by.as_deref().is_some_and(contains_origin)
        || meta.source.as_deref().is_some_and(contains_origin)
        || meta.magnet_dn.as_deref().is_some_and(contains_origin)
        || meta.trackers.iter().any(|t| contains_origin(t))
        || meta.webseeds.iter().any(|w| contains_origin(w));

    let mut has_setup = false;
    let mut has_checksum = false;
    let mut fg_bin_numbers = BTreeSet::new();
    let mut structure_warnings = Vec::new();
    let mut suspicious_files = Vec::new();

    for raw_path in file_paths {
        let norm = raw_path.replace('\\', "/");
        let lower = norm.to_ascii_lowercase();
        let file_name = lower.rsplit('/').next().unwrap_or(lower.as_str());

        if file_name == "setup.exe" {
            has_setup = true;
        }
        if lower.ends_with("md5/fitgirl-bins.md5")
            || lower.ends_with("md5/fitgirl.md5")
            || file_name == "fitgirl-bins.md5"
            || file_name == "fitgirl.md5"
            || file_name == "quicksfv.exe"
            || file_name == "verify bin files before installation.bat"
        {
            has_checksum = true;
        }

        if let Some(num) = parse_fg_bin_number(file_name) {
            fg_bin_numbers.insert(num);
        }

        let in_redist = lower.starts_with("_redist/") || lower.contains("/_redist/");
        let is_script = file_name.ends_with(".bat")
            || file_name.ends_with(".cmd")
            || file_name.ends_with(".ps1")
            || file_name.ends_with(".vbs")
            || file_name.ends_with(".scr");
        if is_script {
            if file_name != "verify bin files before installation.bat" {
                suspicious_files.push((*raw_path).to_string());
            }
            continue;
        }

        if file_name.ends_with(".exe") || file_name.ends_with(".msi") {
            let is_known_exe = file_name == "setup.exe" || file_name == "quicksfv.exe";
            if !in_redist && !is_known_exe {
                suspicious_files.push((*raw_path).to_string());
            }
        }
    }

    if !has_setup {
        structure_warnings.push("Missing setup.exe installer".to_string());
    }
    if !has_checksum {
        structure_warnings
            .push("Missing MD5/fitgirl-bins.md5 or QuickSFV.exe verification file".to_string());
    }
    if fg_bin_numbers.is_empty() {
        structure_warnings.push("Missing fg-01.bin..fg-XX.bin repack volumes".to_string());
    } else {
        let max_num = *fg_bin_numbers.iter().next_back().unwrap_or(&0);
        for expected in 1..=max_num {
            if !fg_bin_numbers.contains(&expected) {
                structure_warnings.push(format!(
                    "Non-contiguous repack volumes: missing fg-{expected:02}.bin"
                ));
                break;
            }
        }
    }

    RepackVerificationReport {
        origin_verified,
        structure_warnings,
        suspicious_files,
    }
}

fn parse_fg_bin_number(file_name: &str) -> Option<u32> {
    let rest = file_name.strip_prefix("fg-")?;
    let digits = rest.strip_suffix(".bin")?;
    if digits.len() >= 2 && digits.chars().all(|c| c.is_ascii_digit()) {
        digits.parse::<u32>().ok().filter(|&n| n >= 1)
    } else {
        None
    }
}

fn percent_decode_plus(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                    out.push((hi << 4) | lo);
                    i += 3;
                } else {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

enum BencodeVal<'a> {
    Bytes(&'a [u8]),
    Int,
    List(Vec<BencodeVal<'a>>),
    Dict(Vec<(Vec<u8>, BencodeVal<'a>)>),
}

fn parse_bencode(input: &[u8]) -> Option<(BencodeVal<'_>, &[u8])> {
    let &first = input.first()?;
    match first {
        b'i' => {
            let end = input[1..].iter().position(|&b| b == b'e')?;
            Some((BencodeVal::Int, &input[1 + end + 1..]))
        }
        b'l' => {
            let mut rest = &input[1..];
            let mut items = Vec::new();
            while rest.first() != Some(&b'e') {
                let (val, next) = parse_bencode(rest)?;
                items.push(val);
                rest = next;
            }
            Some((BencodeVal::List(items), &rest[1..]))
        }
        b'd' => {
            let mut rest = &input[1..];
            let mut entries = Vec::new();
            while rest.first() != Some(&b'e') {
                let (BencodeVal::Bytes(key), after_key) = parse_bencode(rest)? else {
                    return None;
                };
                let (val, after_val) = parse_bencode(after_key)?;
                entries.push((key.to_vec(), val));
                rest = after_val;
            }
            Some((BencodeVal::Dict(entries), &rest[1..]))
        }
        b'0'..=b'9' => {
            let colon = input.iter().position(|&b| b == b':')?;
            let len: usize = std::str::from_utf8(&input[..colon]).ok()?.parse().ok()?;
            let start = colon + 1;
            let end = start.checked_add(len)?;
            if end > input.len() {
                return None;
            }
            Some((BencodeVal::Bytes(&input[start..end]), &input[end..]))
        }
        _ => None,
    }
}

fn bencode_as_string(val: &BencodeVal<'_>) -> Option<String> {
    match val {
        BencodeVal::Bytes(b) => Some(String::from_utf8_lossy(b).into_owned()),
        _ => None,
    }
}

fn collect_bencode_strings(val: &BencodeVal<'_>, out: &mut Vec<String>) {
    match val {
        BencodeVal::Bytes(b) => out.push(String::from_utf8_lossy(b).into_owned()),
        BencodeVal::List(items) => {
            for item in items {
                collect_bencode_strings(item, out);
            }
        }
        _ => {}
    }
}
