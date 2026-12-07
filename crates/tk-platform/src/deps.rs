use crate::error::PlatformError;
use crate::registry::{apply_dll_overrides, remove_dll_overrides};
use std::path::Path;
use tk_core::{DependencyKind, PrefixDependency};

#[derive(Debug, Clone)]
pub struct CuratedRuntime {
    pub id: &'static str,
    pub name: &'static str,
    pub kind: DependencyKind,
    pub dll_overrides: Vec<(&'static str, &'static str)>,
}

pub fn curated_runtimes() -> Vec<CuratedRuntime> {
    vec![
        CuratedRuntime {
            id: "vcrun2022",
            name: "Visual C++ 2015-2022 Redistributable",
            kind: DependencyKind::VcRedist,
            dll_overrides: vec![
                ("vcruntime140", "native,builtin"),
                ("vcruntime140_1", "native,builtin"),
                ("msvcp140", "native,builtin"),
            ],
        },
        CuratedRuntime {
            id: "d3dx9_43",
            name: "DirectX 9 Runtime (d3dx9_43)",
            kind: DependencyKind::DirectX,
            dll_overrides: vec![
                ("d3dx9_43", "native,builtin"),
                ("d3dcompiler_43", "native,builtin"),
            ],
        },
        CuratedRuntime {
            id: "xinput1_3",
            name: "XInput 1.3 Controller Runtime",
            kind: DependencyKind::DirectX,
            dll_overrides: vec![("xinput1_3", "native,builtin")],
        },
        CuratedRuntime {
            id: "mfplat",
            name: "Media Foundation (mfplat)",
            kind: DependencyKind::MediaFoundation,
            dll_overrides: vec![
                ("mfplat", "native,builtin"),
                ("mfreadwrite", "native,builtin"),
            ],
        },
    ]
}

/// Applies a curated runtime or custom DLL override to a prefix's `user.reg`.
#[allow(clippy::too_many_arguments)]
pub fn install_dll_dependency(
    prefix_path: &Path,
    game_id: &str,
    name: &str,
    kind: DependencyKind,
    msi_product_guid: Option<String>,
    installed_files: Vec<String>,
    dll_overrides: Vec<(String, String)>,
    now_ts: i64,
) -> Result<PrefixDependency, PlatformError> {
    let user_reg = prefix_path.join("pfx").join("user.reg");
    if !dll_overrides.is_empty() {
        apply_dll_overrides(&user_reg, &dll_overrides)?;
    }
    Ok(PrefixDependency {
        id: 0,
        game_id: game_id.to_string(),
        name: name.to_string(),
        kind,
        msi_product_guid,
        installed_files,
        dll_overrides,
        installed_at: now_ts,
    })
}

/// Cleanly removes an installed dependency from a prefix:
/// 1. Runs `msiexec /x {GUID} /qn` if `msi_product_guid` is present (Linux via `umu-run`, Windows native).
/// 2. Deletes tracked `installed_files` inside the prefix.
/// 3. Strips `dll_overrides` from `user.reg`.
/// 4. Runs `wineboot -u` on Linux to refresh the prefix.
pub fn uninstall_dependency(
    prefix_path: &Path,
    dep: &PrefixDependency,
) -> Result<(), PlatformError> {
    let pfx_dir = prefix_path.join("pfx");

    if let Some(guid) = &dep.msi_product_guid {
        #[cfg(target_os = "windows")]
        {
            let _ = std::process::Command::new("msiexec")
                .args(["/x", guid, "/qn"])
                .status();
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = std::process::Command::new("umu-run")
                .args(["msiexec", "/x", guid, "/qn"])
                .env("WINEPREFIX", &pfx_dir)
                .env("GAMEID", "umu-0")
                .status();
        }
    }

    for rel in &dep.installed_files {
        if let Ok(safe) = tk_core::paths::safe_join_under(&pfx_dir, rel)
            && safe.is_file()
        {
            let _ = std::fs::remove_file(safe);
        }
    }

    if !dep.dll_overrides.is_empty() {
        let keys: Vec<String> = dep.dll_overrides.iter().map(|(k, _)| k.clone()).collect();
        let user_reg = pfx_dir.join("user.reg");
        remove_dll_overrides(&user_reg, &keys)?;
    }

    #[cfg(target_os = "linux")]
    {
        let _ = std::process::Command::new("umu-run")
            .args(["wineboot", "-u"])
            .env("WINEPREFIX", &pfx_dir)
            .env("GAMEID", "umu-0")
            .status();
    }

    Ok(())
}
