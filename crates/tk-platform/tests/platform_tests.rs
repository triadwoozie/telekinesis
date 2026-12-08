#[cfg(not(target_os = "windows"))]
use std::path::PathBuf;
use tempfile::tempdir;
#[cfg(not(target_os = "windows"))]
use tk_core::{Fsr4Mode, GameEntry, RunnerEntry, RunnerKind};
#[cfg(not(target_os = "windows"))]
use tk_platform::launch::build_game_launch_plan;
#[cfg(target_os = "linux")]
use tk_platform::registry::{apply_dll_overrides, read_dll_overrides, remove_dll_overrides};
use tk_platform::snapshots::{create_build_snapshot, restore_build_snapshot};

#[cfg(target_os = "linux")]
#[test]
fn user_reg_dll_overrides_round_trip() {
    let dir = tempdir().unwrap();
    let user_reg = dir.path().join("user.reg");

    apply_dll_overrides(
        &user_reg,
        &[
            ("vcruntime140".to_string(), "native,builtin".to_string()),
            ("d3dx9_43".to_string(), "native,builtin".to_string()),
        ],
    )
    .unwrap();

    let entries = read_dll_overrides(&user_reg).unwrap();
    assert_eq!(entries.len(), 2);
    assert!(entries.contains(&("vcruntime140".to_string(), "native,builtin".to_string())));

    remove_dll_overrides(&user_reg, &["vcruntime140".to_string()]).unwrap();
    let after = read_dll_overrides(&user_reg).unwrap();
    assert_eq!(
        after,
        vec![("d3dx9_43".to_string(), "native,builtin".to_string())]
    );
}

#[test]
#[cfg(not(target_os = "windows"))]
fn linux_launch_plan_assembles_gamescope_mangohud_and_fsr4_envs() {
    let game = GameEntry {
        game_id: "g1".to_string(),
        title: "Cyberpunk 2077".to_string(),
        exe_path: PathBuf::from("/games/cp2077/bin/x64/Cyberpunk2077.exe"),
        install_dir: PathBuf::from("/games/cp2077"),
        prefix_path: PathBuf::from("/prefixes/g1"),
        steam_app_id: Some(1091500),
        cover_path: None,
        hero_path: None,
        banner_path: None,
        runner_id: "ProtonCachyOs-latest".to_string(),
        fsr4_mode: Fsr4Mode::Rdna4,
        fsr4_indicator: true,
        mlfg_upgrade: true,
        gamescope_enabled: true,
        gamescope_args: "-f -W 2560 -H 1440".to_string(),
        mangohud_enabled: true,
        mangohud_config: "fps,gpu_temp".to_string(),
        playtime_seconds: 0,
        last_played_at: None,
        file_version: None,
        is_running: false,
        platform: tk_core::GamePlatform::WindowsProton,
        launch_args: String::new(),
        env_vars: Vec::new(),
        gamemode_enabled: false,
        ld_preload: None,
        ld_library_path: None,
        lutris_slug: None,
        linuwux_config: Default::default(),
        install_origin: tk_core::InstallOrigin::Managed,
        created_prefix_path: None,
        created_shortcut_path: None,
        staging_path: None,
        working_dir: None,
        is_uninstalled: false,
        source_uri: None,
        cached_torrent_path: None,
        selected_packs: Vec::new(),
    };

    let runner = RunnerEntry {
        runner_id: "ProtonCachyOs-latest".to_string(),
        kind: RunnerKind::ProtonCachyOs,
        version: "proton-cachyos-10".to_string(),
        install_dir: PathBuf::from("/runners/proton-cachyos-10"),
        sha512: String::new(),
        is_active: true,
        is_previous: false,
    };

    let plan = build_game_launch_plan(&game, Some(&runner), &["--launcher-skip".to_string()]);
    assert_eq!(plan.program, "gamescope");
    assert_eq!(
        plan.args,
        vec![
            "-f",
            "-W",
            "2560",
            "-H",
            "1440",
            "--",
            "mangohud",
            "umu-run",
            "/games/cp2077/bin/x64/Cyberpunk2077.exe",
            "--launcher-skip"
        ]
    );
    assert!(
        plan.envs
            .contains(&("PROTON_FSR4_UPGRADE".to_string(), "1".to_string()))
    );
    assert!(
        plan.envs
            .contains(&("PROTON_FSR4_INDICATOR".to_string(), "1".to_string()))
    );
    assert!(
        plan.envs
            .contains(&("PROTON_MLFG_UPGRADE".to_string(), "1".to_string()))
    );
    assert!(
        plan.envs
            .contains(&("MANGOHUD_CONFIG".to_string(), "fps,gpu_temp".to_string()))
    );
    assert!(
        plan.envs
            .contains(&("GAMEID".to_string(), "umu-1091500".to_string()))
    );
}

#[test]
fn build_snapshot_create_and_restore_round_trip() {
    let dir = tempdir().unwrap();
    let install_dir = dir.path().join("game");
    let builds_dir = dir.path().join("builds");
    std::fs::create_dir_all(&install_dir).unwrap();
    std::fs::write(install_dir.join("game.exe"), b"v1.0").unwrap();

    let snap_dir = create_build_snapshot(&install_dir, &builds_dir, "g1", "1.0.0.0").unwrap();
    std::fs::write(install_dir.join("game.exe"), b"v1.1-broken").unwrap();
    restore_build_snapshot(&snap_dir, &install_dir).unwrap();

    let restored = std::fs::read(install_dir.join("game.exe")).unwrap();
    assert_eq!(restored, b"v1.0");
}

#[test]
#[cfg(not(target_os = "windows"))]
fn linux_native_launch_plan_bypasses_proton_and_uses_mangoapp() {
    let game = GameEntry {
        game_id: "lutris-celeste".to_string(),
        title: "Celeste".to_string(),
        exe_path: PathBuf::from("/games/celeste/Celeste.bin.x86_64"),
        install_dir: PathBuf::from("/games/celeste"),
        prefix_path: PathBuf::new(),
        steam_app_id: None,
        cover_path: None,
        hero_path: None,
        banner_path: None,
        runner_id: String::new(),
        fsr4_mode: Fsr4Mode::Off,
        fsr4_indicator: false,
        mlfg_upgrade: false,
        gamescope_enabled: true,
        gamescope_args: "-f -W 1920 -H 1080".to_string(),
        mangohud_enabled: true,
        mangohud_config: "fps,cpu_temp".to_string(),
        playtime_seconds: 0,
        last_played_at: None,
        file_version: None,
        is_running: false,
        platform: tk_core::GamePlatform::LinuxNative,
        launch_args: "--windowed".to_string(),
        env_vars: vec![("SDL_VIDEODRIVER".to_string(), "wayland".to_string())],
        gamemode_enabled: true,
        ld_preload: Some("/usr/lib/libcustom.so".to_string()),
        ld_library_path: Some("/games/celeste/lib".to_string()),
        lutris_slug: Some("celeste".to_string()),
        linuwux_config: Default::default(),
        install_origin: tk_core::InstallOrigin::Managed,
        created_prefix_path: None,
        created_shortcut_path: None,
        staging_path: None,
        working_dir: None,
        is_uninstalled: false,
        source_uri: None,
        cached_torrent_path: None,
        selected_packs: Vec::new(),
    };

    let plan = build_game_launch_plan(&game, None, &["--extra".to_string()]);
    assert_eq!(plan.program, "gamescope");
    assert_eq!(
        plan.args,
        vec![
            "-f",
            "-W",
            "1920",
            "-H",
            "1080",
            "--mangoapp",
            "--",
            "gamemoderun",
            "/games/celeste/Celeste.bin.x86_64",
            "--windowed",
            "--extra",
        ]
    );
    assert!(
        !plan
            .envs
            .iter()
            .any(|(k, _)| k == "WINEPREFIX" || k.starts_with("PROTON"))
    );
    assert!(plan.envs.contains(&(
        "LD_PRELOAD".to_string(),
        "/usr/lib/libcustom.so".to_string()
    )));
    assert!(plan.envs.contains(&(
        "LD_LIBRARY_PATH".to_string(),
        "/games/celeste/lib".to_string()
    )));
    assert!(
        plan.envs
            .contains(&("SDL_VIDEODRIVER".to_string(), "wayland".to_string()))
    );
}

#[test]
fn mpcmdrun_discovery_picks_highest_version() {
    use tk_platform::defender::find_latest_mpcmdrun_in;

    let tmp = tempdir().unwrap();
    let prog_data = tmp.path().join("ProgramData");
    let v1 = prog_data
        .join("Microsoft")
        .join("Windows Defender")
        .join("Platform")
        .join("4.18.24010.12-0");
    let v2 = prog_data
        .join("Microsoft")
        .join("Windows Defender")
        .join("Platform")
        .join("4.18.25020.5-0");
    std::fs::create_dir_all(&v1).unwrap();
    std::fs::create_dir_all(&v2).unwrap();
    std::fs::write(v1.join("MpCmdRun.exe"), b"old").unwrap();
    std::fs::write(v2.join("MpCmdRun.exe"), b"new").unwrap();

    let found = find_latest_mpcmdrun_in(&prog_data, None).unwrap();
    assert_eq!(found, v2.join("MpCmdRun.exe"));
}

#[test]
#[cfg(target_os = "linux")]
fn cpuid_audit_parses_umip_and_cpuid_fault_flags() {
    use tk_platform::linux::cpuid_audit::{
        CpuTierSummary, DkmsModuleState, parse_cpuinfo_and_kernel,
    };

    let zen3 = "vendor_id\t: AuthenticAMD\ncpu family\t: 25\nmodel\t\t: 33\nmodel name\t: AMD Ryzen 7 5800X\nflags\t\t: fpu avx2 umip\n";
    let rep_zen3 = parse_cpuinfo_and_kernel(zen3, "6.14.0", DkmsModuleState::Missing, true);
    assert!(rep_zen3.umip_active);
    assert!(!rep_zen3.cpuid_fault_native);
    assert_eq!(rep_zen3.tier, CpuTierSummary::NeedsDkmsModule);

    let zen4_ready = "vendor_id\t: AuthenticAMD\ncpu family\t: 25\nmodel\t\t: 97\nmodel name\t: AMD Ryzen 9 7950X\nflags\t\t: fpu avx2 cpuid_fault\n";
    let rep_zen4 = parse_cpuinfo_and_kernel(zen4_ready, "6.18.0", DkmsModuleState::Missing, false);
    assert!(!rep_zen4.umip_active);
    assert!(rep_zen4.cpuid_fault_native);
    assert!(rep_zen4.is_linuwux_ready());
    assert_eq!(rep_zen4.tier, CpuTierSummary::NativeCpuidFaultingReady);

    let intel = "vendor_id\t: GenuineIntel\ncpu family\t: 6\nmodel\t\t: 154\nmodel name\t: Intel Core i7-12700K\nflags\t\t: fpu avx2 cpuid_fault\n";
    let rep_intel = parse_cpuinfo_and_kernel(intel, "6.11.0", DkmsModuleState::Missing, false);
    assert!(!rep_intel.umip_active);
    assert!(rep_intel.cpuid_fault_native);
}

#[test]
#[cfg(not(target_os = "windows"))]
fn linuwux_launch_plan_injects_ld_preload_and_env_flags() {
    use tk_core::LinuwuxConfig;
    use tk_platform::launch::build_game_launch_plan_with_linuwux;

    let game = GameEntry {
        game_id: "g-mirage".to_string(),
        title: "Assassin's Creed Mirage".to_string(),
        exe_path: PathBuf::from("/games/ACMirage/ACMirage.exe"),
        install_dir: PathBuf::from("/games/ACMirage"),
        prefix_path: PathBuf::from("/prefixes/g-mirage"),
        steam_app_id: Some(3035570),
        cover_path: None,
        hero_path: None,
        banner_path: None,
        runner_id: "Proton-CachyOS".to_string(),
        fsr4_mode: Fsr4Mode::Rdna4,
        fsr4_indicator: false,
        mlfg_upgrade: false,
        gamescope_enabled: false,
        gamescope_args: String::new(),
        mangohud_enabled: false,
        mangohud_config: String::new(),
        playtime_seconds: 0,
        last_played_at: None,
        file_version: None,
        is_running: false,
        platform: tk_core::GamePlatform::WindowsProton,
        launch_args: String::new(),
        env_vars: vec![("LD_PRELOAD".to_string(), "/usr/lib/existing.so".to_string())],
        gamemode_enabled: false,
        ld_preload: None,
        ld_library_path: None,
        lutris_slug: None,
        linuwux_config: LinuwuxConfig {
            enabled: true,
            proton_avx: true,
            syscall_hack: true,
            win32u_free_guard: true,
            manage_dkms_module: false,
        },
        install_origin: tk_core::InstallOrigin::Managed,
        created_prefix_path: None,
        created_shortcut_path: None,
        staging_path: None,
        working_dir: None,
        is_uninstalled: false,
        source_uri: None,
        cached_torrent_path: None,
        selected_packs: Vec::new(),
    };

    let so_path = PathBuf::from("/home/user/.local/share/telekinesis/runtimes/linuwux/LinUwUx.so");
    let plan = build_game_launch_plan_with_linuwux(&game, None, &[], Some(&so_path));
    assert!(
        plan.envs.contains(&(
            "LD_PRELOAD".to_string(),
            "/home/user/.local/share/telekinesis/runtimes/linuwux/LinUwUx.so:/usr/lib/existing.so"
                .to_string()
        ))
    );
    assert!(
        plan.envs
            .contains(&("PROTON_AVX".to_string(), "1".to_string()))
    );
    assert!(
        plan.envs
            .contains(&("LINUWUX_SYSCALL_HACK".to_string(), "1".to_string()))
    );
    assert!(
        plan.envs
            .contains(&("LINUWUX_WIN32U_FREE_GUARD".to_string(), "1".to_string()))
    );
}

#[test]
#[cfg(not(target_os = "windows"))]
fn proton_runner_discovery_finds_ge_and_cachyos_across_dirs() {
    let dir = tempfile::tempdir().unwrap();
    let steam_compat = dir.path().join("Steam/compatibilitytools.d");
    let ge_dir = steam_compat.join("GE-Proton10-26");
    let cachy_dir = dir
        .path()
        .join("telekinesis/runners/proton-cachyos-10.0-slr");
    std::fs::create_dir_all(&ge_dir).unwrap();
    std::fs::create_dir_all(&cachy_dir).unwrap();
    std::fs::write(ge_dir.join("proton"), "#!/bin/sh\n").unwrap();
    std::fs::write(cachy_dir.join("proton"), "#!/bin/sh\n").unwrap();

    let found = tk_platform::runners::discover_proton_runners_in_dirs(&[
        dir.path().join("telekinesis/runners"),
        steam_compat,
    ]);
    assert_eq!(found.len(), 2);
    let ge = found
        .iter()
        .find(|r| r.kind == tk_core::RunnerKind::GeProton)
        .expect("GE-Proton10-26 should be discovered");
    assert_eq!(ge.version, "GE-Proton10-26");
    assert!(ge.is_active);
    let cachy = found
        .iter()
        .find(|r| r.kind == tk_core::RunnerKind::ProtonCachyOs)
        .expect("Proton-CachyOS should be discovered");
    assert!(cachy.is_active);
}
