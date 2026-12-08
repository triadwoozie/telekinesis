use std::path::PathBuf;
use std::time::Instant;
use tk_core::cleanup::safe_delete_managed_dir;
use tk_core::hash::verify_fitgirl_md5_manifest;
use tk_core::pe::find_primary_game_exe;
use tk_core::repack_verify::verify_repack_metadata;
use tk_core::steam::resolve_steam_art;
use tk_core::{
    AppPaths, Database, Fsr4Mode, GameEntry, GamePlatform, InstallOrigin, LinuwuxConfig,
};
use tk_platform::launch::{build_game_launch_plan_with_linuwux, build_repack_setup_plan};
use tk_torrent::{TorrentEngine, order_priority_indices};

#[tokio::test]
#[ignore = "Live E2E test against /home/triadwoozie/Downloads/test.torrent"]
async fn e2e_repack_pipeline_test_torrent() {
    let torrent_path = PathBuf::from("/home/triadwoozie/Downloads/test.torrent");
    assert!(torrent_path.exists(), "Missing {}", torrent_path.display());

    let sandbox = PathBuf::from("/tmp/tk-e2e-sandbox");
    let _ = std::fs::remove_dir_all(&sandbox);
    let staging_dir = sandbox.join("staging").join("job-e2e");
    let games_root = sandbox.join("games");
    let prefixes_root = sandbox.join("prefixes");
    let art_dir = sandbox.join("art");
    let db_path = sandbox.join("telekinesis_e2e.db");
    std::fs::create_dir_all(&staging_dir).unwrap();
    std::fs::create_dir_all(&games_root).unwrap();
    std::fs::create_dir_all(&prefixes_root).unwrap();
    std::fs::create_dir_all(&art_dir).unwrap();

    // 1. Torrent Parse & Selective Classification
    let t0 = Instant::now();
    let engine = TorrentEngine::new(staging_dir.clone(), 0, 0)
        .await
        .expect("init torrent engine");
    let resolved = engine
        .resolve_metadata(&torrent_path.to_string_lossy(), &["english".to_string()])
        .await
        .expect("resolve test.torrent metadata");
    println!(
        "[1] Torrent Parse: title='{}', files={}, origin_verified={}, elapsed={:.2?}",
        resolved.title,
        resolved.files.len(),
        resolved.verification.origin_verified,
        t0.elapsed()
    );
    let file_refs: Vec<&str> = resolved
        .files
        .iter()
        .map(|f| f.relative_path.as_str())
        .collect();
    let _re_verify = verify_repack_metadata(&Default::default(), &file_refs);

    let selected: Vec<usize> = resolved
        .files
        .iter()
        .filter(|f| f.selected)
        .map(|f| f.index)
        .collect();
    let ordered = order_priority_indices(&resolved.files, &selected);
    assert!(!ordered.is_empty(), "No files selected");

    // 2. LAN Download (up to 60s timeout if no LAN seeder is currently online)
    let t1 = Instant::now();
    let handle = engine
        .start_selective_download(&torrent_path.to_string_lossy(), &staging_dir, ordered, 0, 0)
        .await
        .expect("start download");

    let mut finished = false;
    for _ in 0..90 {
        let tel = TorrentEngine::read_telemetry(&handle);
        if tel.finished {
            finished = true;
            println!(
                "[2] LAN Download complete: {} bytes in {:.2?} ({:.2} MB/s)",
                tel.downloaded_bytes,
                t1.elapsed(),
                tel.download_mbps
            );
            break;
        }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
    let _ = engine.pause(&handle).await;
    if !finished {
        println!(
            "[2] LAN Download timed out after {:.2?} (no active LAN seeder reachable)",
            t1.elapsed()
        );
    }

    // 3. MD5 Verification (if download completed and manifest exists)
    let md5_rel = "MD5/fitgirl-bins.md5";
    if finished && staging_dir.join(md5_rel).exists() {
        let t2 = Instant::now();
        let rep = verify_fitgirl_md5_manifest(&staging_dir, md5_rel).expect("md5 check");
        println!(
            "[3] MD5 Verify: verified={}, failed={:?}, elapsed={:.2?}",
            rep.verified_files,
            rep.failed_files,
            t2.elapsed()
        );
        assert!(rep.failed_files.is_empty());
    } else {
        println!("[3] MD5 Verify: skipped (download did not complete)");
    }

    // 4. Unpack Plan & Steam Art Resolution
    let install_dir = games_root.join(&resolved.title);
    std::fs::create_dir_all(&install_dir).unwrap();
    let prefix_dir = prefixes_root.join("e2e-game");
    let setup_exe = staging_dir.join("setup.exe");
    let setup_plan =
        build_repack_setup_plan(&setup_exe, &install_dir, &prefix_dir, None, Some(2048));
    println!(
        "[4] Setup Plan: program='{}', args={:?}",
        setup_plan.program, setup_plan.args
    );

    let client = reqwest::Client::new();
    let t4 = Instant::now();
    let steam_art = resolve_steam_art(&client, &resolved.title, &art_dir)
        .await
        .ok()
        .flatten();
    println!(
        "[5] Steam Art: {:?} in {:.2?}",
        steam_art.as_ref().map(|a| (a.app_id, &a.name)),
        t4.elapsed()
    );

    // 5. Launch Config & Quick Delete Cleanup
    let exe_path = find_primary_game_exe(&install_dir)
        .map(|(p, _)| p)
        .unwrap_or_else(|| install_dir.join("game.exe"));
    let game = GameEntry {
        game_id: "e2e-game".to_string(),
        title: resolved.title.clone(),
        exe_path,
        install_dir: install_dir.clone(),
        prefix_path: prefix_dir.clone(),
        steam_app_id: steam_art.as_ref().map(|a| a.app_id),
        cover_path: steam_art.as_ref().map(|a| a.cover_path.clone()),
        hero_path: steam_art.as_ref().map(|a| a.hero_path.clone()),
        banner_path: steam_art.as_ref().map(|a| a.hero_path.clone()),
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
        platform: GamePlatform::WindowsProton,
        launch_args: String::new(),
        env_vars: Vec::new(),
        gamemode_enabled: false,
        ld_preload: None,
        ld_library_path: None,
        lutris_slug: None,
        linuwux_config: LinuwuxConfig::default(),
        install_origin: InstallOrigin::Managed,
        created_prefix_path: Some(prefix_dir.clone()),
        created_shortcut_path: None,
        staging_path: Some(staging_dir.clone()),
        working_dir: None,
        is_uninstalled: false,
        source_uri: None,
        cached_torrent_path: None,
        selected_packs: Vec::new(),
    };

    let db = Database::open(&db_path).expect("open sandbox db");
    db.upsert_game(&game).unwrap();
    let launch_plan = build_game_launch_plan_with_linuwux(&game, None, &[], None);
    println!(
        "[6] Launch Plan: program='{}', dir='{}'",
        launch_plan.program,
        launch_plan.working_dir.display()
    );

    let roots = [
        games_root.clone(),
        sandbox.join("staging"),
        prefixes_root.clone(),
        AppPaths::discover().builds_dir,
    ];
    safe_delete_managed_dir(&install_dir, &roots).unwrap();
    safe_delete_managed_dir(&staging_dir, &roots).unwrap();
    db.delete_game(&game.game_id).unwrap();
    assert!(!install_dir.exists());
    assert!(!staging_dir.exists());
    assert!(db.list_games().unwrap().is_empty());
    println!("[7] Quick Delete Cleanup: verified 0 leftovers");

    let _ = std::fs::remove_dir_all(&sandbox);
}
