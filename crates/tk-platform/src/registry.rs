use crate::error::PlatformError;
use std::collections::BTreeMap;
use std::path::Path;

const DLL_OVERRIDES_HEADER: &str = "[Software\\\\Wine\\\\DllOverrides]";

/// Reads `[Software\\Wine\\DllOverrides]` entries from a Wine `user.reg` file.
pub fn read_dll_overrides(user_reg_path: &Path) -> Result<Vec<(String, String)>, PlatformError> {
    if !user_reg_path.exists() {
        return Ok(Vec::new());
    }
    let content = std::fs::read_to_string(user_reg_path)?;
    let mut in_section = false;
    let mut out = Vec::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_section = trimmed.starts_with(DLL_OVERRIDES_HEADER);
            continue;
        }
        if in_section && let Some((k, v)) = parse_reg_kv(trimmed) {
            out.push((k, v));
        }
    }
    Ok(out)
}

/// Applies `overrides` (`(dll_name, mode)` e.g. `("d3d11", "native,builtin")`) into Wine `user.reg`
/// using a pure-Rust parser/serializer without shell interpolation.
pub fn apply_dll_overrides(
    user_reg_path: &Path,
    overrides: &[(String, String)],
) -> Result<(), PlatformError> {
    mutate_dll_overrides(user_reg_path, |map| {
        for (dll, mode) in overrides {
            let key = dll.trim_matches('"').to_string();
            let val = mode.trim_matches('"').to_string();
            if !key.is_empty() {
                map.insert(key, val);
            }
        }
    })
}

/// Removes `keys` from `[Software\\Wine\\DllOverrides]` in Wine `user.reg`.
pub fn remove_dll_overrides(user_reg_path: &Path, keys: &[String]) -> Result<(), PlatformError> {
    mutate_dll_overrides(user_reg_path, |map| {
        for k in keys {
            map.remove(k.trim_matches('"'));
        }
    })
}

fn mutate_dll_overrides(
    user_reg_path: &Path,
    mutator: impl FnOnce(&mut BTreeMap<String, String>),
) -> Result<(), PlatformError> {
    if let Some(parent) = user_reg_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let existing = if user_reg_path.exists() {
        std::fs::read_to_string(user_reg_path)?
    } else {
        "WINE REGISTRY Version 2\n;; All keys relative to \\\\User\\\\S-1-5-21-0-0-0-1000\n\n"
            .to_string()
    };

    let mut before = Vec::new();
    let mut after = Vec::new();
    let mut map = BTreeMap::new();
    let mut section_header_line: Option<String> = None;

    enum State {
        Before,
        InSection,
        After,
    }
    let mut state = State::Before;

    for line in existing.lines() {
        let trimmed = line.trim();
        match state {
            State::Before => {
                if trimmed.starts_with(DLL_OVERRIDES_HEADER) {
                    section_header_line = Some(line.to_string());
                    state = State::InSection;
                } else {
                    before.push(line.to_string());
                }
            }
            State::InSection => {
                if trimmed.starts_with('[') {
                    state = State::After;
                    after.push(line.to_string());
                } else if let Some((k, v)) = parse_reg_kv(trimmed) {
                    map.insert(k, v);
                }
            }
            State::After => {
                after.push(line.to_string());
            }
        }
    }

    mutator(&mut map);

    let mut out = String::new();
    for line in &before {
        out.push_str(line);
        out.push('\n');
    }

    if !map.is_empty() {
        let header =
            section_header_line.unwrap_or_else(|| format!("{DLL_OVERRIDES_HEADER} 1700000000"));
        out.push_str(&header);
        out.push('\n');
        for (k, v) in &map {
            out.push_str(&format!("\"{}\"=\"{}\"\n", escape_reg(k), escape_reg(v)));
        }
        out.push('\n');
    }

    for line in &after {
        out.push_str(line);
        out.push('\n');
    }

    std::fs::write(user_reg_path, out)?;
    Ok(())
}

fn parse_reg_kv(line: &str) -> Option<(String, String)> {
    let (raw_k, raw_v) = line.split_once('=')?;
    let k = raw_k.trim().trim_matches('"').to_string();
    let v = raw_v.trim().trim_matches('"').to_string();
    if k.is_empty() { None } else { Some((k, v)) }
}

fn escape_reg(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}
