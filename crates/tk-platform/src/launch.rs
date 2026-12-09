use std::path::{Path, PathBuf};
#[cfg(not(target_os = "windows"))]
use tk_core::{Fsr4Mode, GameEntry, GamePlatform, RunnerEntry};
#[cfg(target_os = "windows")]
use tk_core::{GameEntry, RunnerEntry};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchPlan {
    pub program: String,
    pub args: Vec<String>,
    pub envs: Vec<(String, String)>,
    pub working_dir: PathBuf,
}

/// Builds the OS-appropriate launch plan (Linux `gamescope`/`mangohud`/`umu-run` + FSR 4 envs,
/// or native Windows `.exe` launch).
pub fn build_game_launch_plan(
    game: &GameEntry,
    runner: Option<&RunnerEntry>,
    extra_args: &[String],
) -> LaunchPlan {
    build_game_launch_plan_with_linuwux(game, runner, extra_args, None)
}

pub fn split_launch_args(raw: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut quote_char = '"';
    for ch in raw.chars() {
        if in_quotes {
            if ch == quote_char {
                in_quotes = false;
            } else {
                cur.push(ch);
            }
        } else if ch == '"' || ch == '\'' {
            in_quotes = true;
            quote_char = ch;
        } else if ch.is_whitespace() {
            if !cur.is_empty() {
                args.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        args.push(cur);
    }
    args
}

pub fn build_game_launch_plan_with_linuwux(
    game: &GameEntry,
    runner: Option<&RunnerEntry>,
    extra_args: &[String],
    linuwux_so: Option<&Path>,
) -> LaunchPlan {
    let working_dir = game
        .working_dir
        .clone()
        .filter(|p| !p.as_os_str().is_empty())
        .or_else(|| game.exe_path.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| game.install_dir.clone());

    #[cfg(target_os = "windows")]
    {
        let _ = (runner, linuwux_so);
        let mut args = split_launch_args(&game.launch_args);
        args.extend(extra_args.iter().cloned());
        LaunchPlan {
            program: game.exe_path.to_string_lossy().to_string(),
            args,
            envs: game.env_vars.clone(),
            working_dir,
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        if game.platform == GamePlatform::LinuxNative {
            let mut envs = game.env_vars.clone();
            if game.mangohud_enabled && !game.mangohud_config.trim().is_empty() {
                envs.push((
                    "MANGOHUD_CONFIG".to_string(),
                    game.mangohud_config.trim().to_string(),
                ));
            }
            if let Some(preload) = game.ld_preload.as_deref().filter(|s| !s.trim().is_empty()) {
                envs.push(("LD_PRELOAD".to_string(), preload.trim().to_string()));
            }
            if let Some(lib_path) = game
                .ld_library_path
                .as_deref()
                .filter(|s| !s.trim().is_empty())
            {
                envs.push(("LD_LIBRARY_PATH".to_string(), lib_path.trim().to_string()));
            }

            let mut chain = Vec::new();
            if game.gamescope_enabled {
                chain.push("gamescope".to_string());
                for tok in game.gamescope_args.split_whitespace() {
                    chain.push(tok.to_string());
                }
                if game.mangohud_enabled {
                    chain.push("--mangoapp".to_string());
                }
                chain.push("--".to_string());
            } else if game.mangohud_enabled {
                chain.push("mangohud".to_string());
            }
            if game.gamemode_enabled {
                chain.push("gamemoderun".to_string());
            }
            chain.push(game.exe_path.to_string_lossy().to_string());
            chain.extend(split_launch_args(&game.launch_args));
            chain.extend(extra_args.iter().cloned());

            let program = chain.remove(0);
            return LaunchPlan {
                program,
                args: chain,
                envs,
                working_dir,
            };
        }

        let mut envs = game.env_vars.clone();
        envs.push((
            "WINEPREFIX".to_string(),
            game.prefix_path.join("pfx").to_string_lossy().to_string(),
        ));
        envs.push((
            "GAMEID".to_string(),
            game.steam_app_id
                .map(|id| format!("umu-{id}"))
                .unwrap_or_else(|| "umu-0".to_string()),
        ));

        if let Some(r) = runner {
            envs.push((
                "PROTONPATH".to_string(),
                r.install_dir.to_string_lossy().to_string(),
            ));
        }

        match game.fsr4_mode {
            Fsr4Mode::Off => {}
            Fsr4Mode::Rdna4 => {
                envs.push(("PROTON_FSR4_UPGRADE".to_string(), "1".to_string()));
            }
            Fsr4Mode::Rdna3 => {
                envs.push(("PROTON_FSR4_RDNA3_UPGRADE".to_string(), "1".to_string()));
            }
        }
        if game.fsr4_indicator {
            envs.push(("PROTON_FSR4_INDICATOR".to_string(), "1".to_string()));
        }
        if game.mlfg_upgrade {
            envs.push(("PROTON_MLFG_UPGRADE".to_string(), "1".to_string()));
        }
        if game.mangohud_enabled && !game.mangohud_config.trim().is_empty() {
            envs.push((
                "MANGOHUD_CONFIG".to_string(),
                game.mangohud_config.trim().to_string(),
            ));
        }

        if game.linuwux_config.enabled {
            if let Some(so_path) = linuwux_so {
                let so_str = so_path.to_string_lossy().to_string();
                if let Some((_, existing)) = envs.iter_mut().find(|(k, _)| k == "LD_PRELOAD") {
                    if existing.trim().is_empty() {
                        *existing = so_str;
                    } else {
                        *existing = format!("{so_str}:{}", existing.trim());
                    }
                } else if let Some(existing) =
                    game.ld_preload.as_deref().filter(|s| !s.trim().is_empty())
                {
                    envs.push((
                        "LD_PRELOAD".to_string(),
                        format!("{so_str}:{}", existing.trim()),
                    ));
                } else {
                    envs.push(("LD_PRELOAD".to_string(), so_str));
                }
            }
            if game.linuwux_config.proton_avx {
                envs.push(("PROTON_AVX".to_string(), "1".to_string()));
            }
            if game.linuwux_config.syscall_hack {
                envs.push(("LINUWUX_SYSCALL_HACK".to_string(), "1".to_string()));
            }
            if game.linuwux_config.win32u_free_guard {
                envs.push(("LINUWUX_WIN32U_FREE_GUARD".to_string(), "1".to_string()));
            }
        }

        let mut chain = Vec::new();
        if game.gamescope_enabled {
            chain.push("gamescope".to_string());
            for tok in game.gamescope_args.split_whitespace() {
                chain.push(tok.to_string());
            }
            chain.push("--".to_string());
        }
        if game.mangohud_enabled {
            chain.push("mangohud".to_string());
        }
        if game.gamemode_enabled {
            chain.push("gamemoderun".to_string());
        }
        chain.push("umu-run".to_string());
        chain.push(game.exe_path.to_string_lossy().to_string());
        chain.extend(split_launch_args(&game.launch_args));
        chain.extend(extra_args.iter().cloned());

        let program = chain.remove(0);
        LaunchPlan {
            program,
            args: chain,
            envs,
            working_dir,
        }
    }
}

/// Builds the headless `setup.exe` invocation plan for FitGirl repacks.
#[cfg(not(target_os = "windows"))]
fn posix_to_wine_z_path(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let trimmed = raw.trim_start_matches('/');
    format!("Z:\\{}", trimmed.replace('/', "\\"))
}

pub fn build_repack_setup_plan(
    setup_exe: &Path,
    install_dir: &Path,
    prefix_dir: &Path,
    ge_proton_dir: Option<&Path>,
    ram_cap_mb: Option<u32>,
) -> LaunchPlan {
    let working_dir = setup_exe
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| install_dir.to_path_buf());

    #[cfg(target_os = "windows")]
    {
        let _ = (prefix_dir, ge_proton_dir, ram_cap_mb);
        let log_path = working_dir.join("setup.log");
        let silent_args = vec![
            "/VERYSILENT".to_string(),
            "/SUPPRESSMSGBOXES".to_string(),
            "/NORESTART".to_string(),
            "/SP-".to_string(),
            format!("/DIR={}", install_dir.to_string_lossy()),
            format!("/LOG={}", log_path.to_string_lossy()),
        ];
        LaunchPlan {
            program: setup_exe.to_string_lossy().to_string(),
            args: silent_args,
            envs: Vec::new(),
            working_dir,
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let log_path = working_dir.join("setup.log");
        let silent_args = vec![
            "/VERYSILENT".to_string(),
            "/SUPPRESSMSGBOXES".to_string(),
            "/NORESTART".to_string(),
            "/SP-".to_string(),
            format!("/DIR={}", posix_to_wine_z_path(install_dir)),
            format!("/LOG={}", posix_to_wine_z_path(&log_path)),
        ];
        let mut envs = vec![
            (
                "WINEPREFIX".to_string(),
                prefix_dir.join("pfx").to_string_lossy().to_string(),
            ),
            ("GAMEID".to_string(), "umu-default".to_string()),
            (
                "WINEDLLOVERRIDES".to_string(),
                concat!(
                    "winemenubuilder.exe=d;mshtml=d;winebrowser.exe=d;",
                    "winepulse.drv=d;winealsa.drv=d;",
                    "QuickSFV.exe=d;quicksfv.exe=d;",
                    "dxwebsetup.exe=d;dxwsetup.exe=d;DXSETUP.exe=d;dxsetup.exe=d;",
                    "vcredist_x86.exe=d;vcredist_x64.exe=d;",
                    "VC_redist.x86.exe=d;VC_redist.x64.exe=d;",
                    "vc_redist.x86.exe=d;vc_redist.x64.exe=d;",
                    "dotNetFx40_Full_setup.exe=d;NDP452-KB2901907-x86-x64-AllOS-ENU.exe=d"
                )
                .to_string(),
            ),
            ("SDL_AUDIODRIVER".to_string(), "dummy".to_string()),
        ];
        if let Some(proton) = ge_proton_dir {
            envs.push((
                "PROTONPATH".to_string(),
                proton.to_string_lossy().to_string(),
            ));
        }
        if let Some(mb) = ram_cap_mb {
            envs.push(("TELEKINESIS_RAM_CAP_MB".to_string(), mb.to_string()));
        }

        let has_gamescope = std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).any(|dir| dir.join("gamescope").is_file()))
            .unwrap_or(false);

        if has_gamescope {
            let mut args = vec![
                "--backend".to_string(),
                "headless".to_string(),
                "--".to_string(),
                "umu-run".to_string(),
                setup_exe.to_string_lossy().to_string(),
            ];
            args.extend(silent_args);
            LaunchPlan {
                program: "gamescope".to_string(),
                args,
                envs,
                working_dir,
            }
        } else {
            let mut args = vec![setup_exe.to_string_lossy().to_string()];
            args.extend(silent_args);
            LaunchPlan {
                program: "umu-run".to_string(),
                args,
                envs,
                working_dir,
            }
        }
    }
}
