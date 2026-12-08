use crate::error::CoreError;
use pelite::PeFile;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum DetectedRuntime {
    VcRedist2015To2022,
    DirectX9,
    XInput,
    MediaFoundation,
    XAudio,
}

impl DetectedRuntime {
    pub fn label(self) -> &'static str {
        match self {
            Self::VcRedist2015To2022 => "Visual C++ 2015-2022 Redistributable",
            Self::DirectX9 => "DirectX 9 Runtime (d3dx9)",
            Self::XInput => "XInput 1.3 Runtime",
            Self::MediaFoundation => "Windows Media Foundation",
            Self::XAudio => "XAudio 2.7 Runtime",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PeMetadata {
    pub file_version: Option<String>,
    pub product_name: Option<String>,
    pub imported_dlls: Vec<String>,
    pub detected_runtimes: Vec<DetectedRuntime>,
}

pub fn inspect_pe_file(path: &Path) -> Result<PeMetadata, CoreError> {
    let bytes = std::fs::read(path)?;
    inspect_pe_bytes(&bytes)
}

pub fn inspect_pe_bytes(bytes: &[u8]) -> Result<PeMetadata, CoreError> {
    let pe = PeFile::from_bytes(bytes).map_err(|e| CoreError::Pe(e.to_string()))?;

    let mut imported_dlls = Vec::new();
    let mut runtimes = BTreeSet::new();

    if let Ok(imports) = pe.imports() {
        for desc in imports {
            if let Ok(name_cstr) = desc.dll_name()
                && let Ok(name) = name_cstr.to_str()
            {
                let dll = name.to_string();
                let lower = dll.to_ascii_lowercase();
                if lower.starts_with("vcruntime140") || lower.starts_with("msvcp140") {
                    runtimes.insert(DetectedRuntime::VcRedist2015To2022);
                } else if lower.starts_with("d3dx9_") || lower.starts_with("d3dcompiler_") {
                    runtimes.insert(DetectedRuntime::DirectX9);
                } else if lower.starts_with("xinput1_") {
                    runtimes.insert(DetectedRuntime::XInput);
                } else if lower == "mfplat.dll" || lower == "mfreadwrite.dll" {
                    runtimes.insert(DetectedRuntime::MediaFoundation);
                } else if lower.starts_with("xaudio2_") || lower.starts_with("xapofx") {
                    runtimes.insert(DetectedRuntime::XAudio);
                }
                imported_dlls.push(dll);
            }
        }
    }

    let mut file_version = None;
    let mut product_name = None;

    if let Ok(resources) = pe.resources()
        && let Ok(version_info) = resources.version_info()
    {
        if let Some(fixed) = version_info.fixed() {
            let v = fixed.dwFileVersion;
            file_version = Some(format!("{}.{}.{}.{}", v.Major, v.Minor, v.Patch, v.Build));
        }
        let mut extracted_product = None;
        for lang in version_info.translation() {
            version_info.strings(*lang, |k, v| {
                if k == "ProductName" && !v.trim().is_empty() && extracted_product.is_none() {
                    extracted_product = Some(v.trim().to_string());
                }
            });
        }
        product_name = extracted_product;
    }

    Ok(PeMetadata {
        file_version,
        product_name,
        imported_dlls,
        detected_runtimes: runtimes.into_iter().collect(),
    })
}

/// Finds the most likely primary game `.exe` under `install_dir`.
pub fn find_primary_game_exe(install_dir: &Path) -> Option<(PathBuf, PeMetadata)> {
    let mut stack = vec![install_dir.to_path_buf()];
    let mut candidates: Vec<(u64, PathBuf, PeMetadata)> = Vec::new();

    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if name != "_redist" && name != "redist" && name != "__pycache__" {
                    stack.push(path);
                }
                continue;
            }
            if !path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
            {
                continue;
            }
            let file_name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if file_name.starts_with("unins")
                || file_name == "setup.exe"
                || file_name == "quicksfv.exe"
                || file_name.contains("crashreporter")
                || file_name.contains("dxsetup")
                || file_name.contains("vc_redist")
            {
                continue;
            }
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            if let Ok(meta) = inspect_pe_file(&path) {
                candidates.push((size, path, meta));
            }
        }
    }

    candidates.sort_by_key(|a| std::cmp::Reverse(a.0));
    candidates
        .into_iter()
        .next()
        .map(|(_, path, meta)| (path, meta))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum InnoRedistRuntime {
    VcRedist2015To2022,
    DotNet,
    PhysX,
    OpenAl,
    DirectX,
}

impl InnoRedistRuntime {
    pub fn label(self) -> &'static str {
        match self {
            Self::VcRedist2015To2022 => "Visual C++ 2015-2022 Redistributable",
            Self::DotNet => ".NET Desktop Runtime",
            Self::PhysX => "NVIDIA PhysX System Software",
            Self::OpenAl => "OpenAL Audio Runtime",
            Self::DirectX => "DirectX End-User Runtime",
        }
    }
}

fn contains_ascii_or_utf16le(haystack: &[u8], needle_lower: &[u8]) -> bool {
    if haystack.len() >= needle_lower.len()
        && haystack
            .windows(needle_lower.len())
            .any(|w| w.eq_ignore_ascii_case(needle_lower))
    {
        return true;
    }
    let wide_len = needle_lower.len() * 2;
    if haystack.len() >= wide_len {
        return haystack.windows(wide_len).any(|w| {
            needle_lower
                .iter()
                .enumerate()
                .all(|(i, &b)| w[i * 2].to_ascii_lowercase() == b && w[i * 2 + 1] == 0)
        });
    }
    false
}

/// Scans embedded Inno Setup `SetupLdr` / manifest bytes for redistributable tokens.
pub fn inspect_inno_setup_bytes(bytes: &[u8]) -> Vec<InnoRedistRuntime> {
    let mut found = BTreeSet::new();
    if contains_ascii_or_utf16le(bytes, b"vcredist")
        || contains_ascii_or_utf16le(bytes, b"vc_redist")
        || contains_ascii_or_utf16le(bytes, b"vcruntime140")
    {
        found.insert(InnoRedistRuntime::VcRedist2015To2022);
    }
    if contains_ascii_or_utf16le(bytes, b"dotnet")
        || contains_ascii_or_utf16le(bytes, b"ndp4")
        || contains_ascii_or_utf16le(bytes, b"netfx")
    {
        found.insert(InnoRedistRuntime::DotNet);
    }
    if contains_ascii_or_utf16le(bytes, b"physx") {
        found.insert(InnoRedistRuntime::PhysX);
    }
    if contains_ascii_or_utf16le(bytes, b"openal") || contains_ascii_or_utf16le(bytes, b"oalinst") {
        found.insert(InnoRedistRuntime::OpenAl);
    }
    if contains_ascii_or_utf16le(bytes, b"dxsetup") || contains_ascii_or_utf16le(bytes, b"directx")
    {
        found.insert(InnoRedistRuntime::DirectX);
    }
    found.into_iter().collect()
}

/// Inspects `setup.exe` Inno Setup metadata and `_Redist/` directories for required runtimes.
/// On Linux (`skip_directx == true`), DirectX redistributables are skipped because DXVK/VKD3D-Proton
/// handles Direct3D 9-12 natively.
pub fn inspect_repack_dependencies(
    staging_dir: &Path,
    install_dir: &Path,
    skip_directx: bool,
) -> Vec<InnoRedistRuntime> {
    let mut found = BTreeSet::new();
    let setup_exe = staging_dir.join("setup.exe");
    if let Ok(mut file) = std::fs::File::open(&setup_exe) {
        use std::io::Read;
        let mut buf = vec![0u8; 8 * 1024 * 1024];
        if let Ok(n) = file.read(&mut buf) {
            for rt in inspect_inno_setup_bytes(&buf[..n]) {
                found.insert(rt);
            }
        }
    }

    for base in [staging_dir, install_dir] {
        for sub in ["_Redist", "Redist"] {
            let dir = base.join(sub);
            if !dir.is_dir() {
                continue;
            }
            let mut stack = vec![dir];
            while let Some(cur) = stack.pop() {
                let Ok(entries) = std::fs::read_dir(&cur) else {
                    continue;
                };
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_dir() {
                        stack.push(p);
                        continue;
                    }
                    let name = p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    if name.contains("vcredist") || name.contains("vc_redist") {
                        found.insert(InnoRedistRuntime::VcRedist2015To2022);
                    } else if name.contains("dotnet")
                        || name.contains("ndp4")
                        || name.contains("netfx")
                    {
                        found.insert(InnoRedistRuntime::DotNet);
                    } else if name.contains("physx") {
                        found.insert(InnoRedistRuntime::PhysX);
                    } else if name.contains("openal") || name.contains("oalinst") {
                        found.insert(InnoRedistRuntime::OpenAl);
                    } else if name.contains("dxsetup") || name.contains("directx") {
                        found.insert(InnoRedistRuntime::DirectX);
                    }
                }
            }
        }
    }

    if skip_directx {
        found.remove(&InnoRedistRuntime::DirectX);
    }
    found.into_iter().collect()
}
