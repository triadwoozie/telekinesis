use std::path::PathBuf;
use tempfile::tempdir;
use tk_core::{Fsr4Mode, GameEntry, RunnerEntry, RunnerKind};
use tk_platform::launch::build_game_launch_plan;
use tk_platform::registry::{apply_dll_overrides, read_dll_overrides, remove_dll_overrides};
use tk_platform::snapshots::{create_build_snapshot, restore_build_snapshot};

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
