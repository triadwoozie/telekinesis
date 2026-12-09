use std::path::PathBuf;
use tempfile::tempdir;
use tk_core::classifier::{FitGirlFileCategory, classify_torrent_file, evaluate_ram_cap};
use tk_core::hash::{md5_file_hex, parse_fitgirl_md5, verify_fitgirl_md5_manifest};
use tk_core::paths::{safe_join_under, scoped_remove_dir_all, validate_relative_path};
use tk_core::{
    Database, DependencyKind, Fsr4Mode, GameEntry, InstallJob, InstallStage, PrefixDependency,
    RamCapMode, Settings,
};

#[test]
fn fitgirl_filename_classification_respects_preferred_languages() {
    let prefs = vec!["english".to_string(), "japanese".to_string()];

    let setup = classify_torrent_file(0, "setup.exe", 1024, &prefs);
    assert_eq!(setup.category, FitGirlFileCategory::CoreRequired);
    assert!(setup.selected);

    let bin01 = classify_torrent_file(1, "fg-01.bin", 5_000_000_000, &prefs);
    assert_eq!(bin01.category, FitGirlFileCategory::CoreRequired);
    assert!(bin01.selected);

    let md5 = classify_torrent_file(2, "MD5/fitgirl-bins.md5", 512, &prefs);
    assert_eq!(md5.category, FitGirlFileCategory::CoreRequired);
    assert!(md5.selected);

    let en = classify_torrent_file(3, "fg-selective-english.bin", 1_000_000, &prefs);
    assert_eq!(
        en.category,
        FitGirlFileCategory::Language {
            code: "english".to_string(),
            label: "English".to_string()
        }
    );
    assert!(en.selected);

    let fr = classify_torrent_file(4, "fg-selective-french.bin", 1_000_000, &prefs);
    assert!(!fr.selected);

    let jp = classify_torrent_file(5, "fg-selective-japanese.bin", 1_000_000, &prefs);
    assert!(jp.selected);

    let opt = classify_torrent_file(6, "fg-optional-bonus-ost.bin", 500_000, &prefs);
    assert_eq!(
        opt.category,
        FitGirlFileCategory::Optional {
            slug: "bonus-ost".to_string(),
            label: "Bonus Ost".to_string()
        }
    );
    assert!(!opt.selected);
}

#[test]
fn ram_cap_auto_selection_matches_thresholds() {
    const GIB: u64 = 1024 * 1024 * 1024;

    // <= 16 GB total -> 2 GB cap
    let d1 = evaluate_ram_cap(RamCapMode::Auto, 16 * GIB, 12 * GIB);
    assert_eq!(d1.effective_mb, Some(2048));

    // > 16 GB total but < 10 GB available -> 2 GB cap
    let d2 = evaluate_ram_cap(RamCapMode::Auto, 32 * GIB, 9 * GIB);
    assert_eq!(d2.effective_mb, Some(2048));

    // > 16 GB total and >= 10 GB available -> uncapped
    let d3 = evaluate_ram_cap(RamCapMode::Auto, 32 * GIB, 20 * GIB);
    assert_eq!(d3.effective_mb, None);

    // Manual overrides
    assert_eq!(
        evaluate_ram_cap(RamCapMode::Limit2Gb, 64 * GIB, 48 * GIB).effective_mb,
        Some(2048)
    );
    assert_eq!(
        evaluate_ram_cap(RamCapMode::Limit4Gb, 16 * GIB, 8 * GIB).effective_mb,
        Some(4096)
    );
    assert_eq!(
        evaluate_ram_cap(RamCapMode::Uncapped, 8 * GIB, 4 * GIB).effective_mb,
        None
    );
}

#[test]
fn path_traversal_and_scoped_cleanup_are_enforced() {
    assert!(validate_relative_path("../etc/passwd").is_err());
    assert!(validate_relative_path("foo/../../bar").is_err());
    assert!(validate_relative_path("/etc/shadow").is_err());
    assert!(validate_relative_path("").is_err());
    assert!(validate_relative_path("foo\0bar").is_err());
    assert!(validate_relative_path("MD5/fitgirl-bins.md5").is_ok());

    let dir = tempdir().unwrap();
    let staging = dir.path().join("staging");
    let job_dir = staging.join("job-1");
    let outside = dir.path().join("outside");
    std::fs::create_dir_all(&job_dir).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(job_dir.join("fg-01.bin"), b"data").unwrap();

    assert!(safe_join_under(&staging, "../outside/evil").is_err());
    assert!(safe_join_under(&staging, "job-1/fg-01.bin").is_ok());

    let allowed = vec![staging.as_path()];
    // Refuses deleting root itself or outside directory
    assert!(scoped_remove_dir_all(&staging, &allowed).is_err());
    assert!(scoped_remove_dir_all(&outside, &allowed).is_err());
    // Allows deleting strict descendant under staging/
    assert!(scoped_remove_dir_all(&job_dir, &allowed).is_ok());
    assert!(!job_dir.exists());
}

#[test]
fn md5_manifest_verification_succeeds_and_catches_mismatch() {
    let dir = tempdir().unwrap();
    let md5_dir = dir.path().join("MD5");
    std::fs::create_dir_all(&md5_dir).unwrap();
    let bin_path = dir.path().join("fg-01.bin");
    std::fs::write(&bin_path, b"hello fitgirl").unwrap();
    let hex = md5_file_hex(&bin_path).unwrap();

    let manifest =
        format!("{hex} *fg-01.bin\nd41d8cd98f00b204e9800998ecf8427e *fg-optional-ost.bin\n");
    assert_eq!(parse_fitgirl_md5(&manifest).len(), 2);
    std::fs::write(md5_dir.join("fitgirl-bins.md5"), manifest).unwrap();

    let report = verify_fitgirl_md5_manifest(dir.path(), "MD5/fitgirl-bins.md5").unwrap();
    assert_eq!(report.verified_files, 1);
    assert_eq!(report.skipped_missing_optional, 1);
    assert!(report.failed_files.is_empty());

    std::fs::write(&bin_path, b"corrupted").unwrap();
    let bad_report = verify_fitgirl_md5_manifest(dir.path(), "MD5/fitgirl-bins.md5").unwrap();
    assert_eq!(bad_report.failed_files.len(), 1);
}

#[test]
fn sqlite_persistence_round_trips() {
    let db = Database::open_in_memory().unwrap();
    let defaults = Settings::with_defaults(PathBuf::from("/games"), PathBuf::from("/staging"));
    let loaded = db.load_settings(defaults.clone()).unwrap();
    assert!(!loaded.seed_after_install);
    assert_eq!(loaded.preferred_languages, vec!["english".to_string()]);

    let job = InstallJob {
        job_id: "job-1".to_string(),
        title: "Test Game".to_string(),
        source_uri: "magnet:?xt=urn:btih:1234".to_string(),
        staging_dir: PathBuf::from("/staging/job-1"),
        install_dir: PathBuf::from("/games/Test Game"),
        auto_cleanup: true,
        ram_cap_mb: Some(2048),
        stage: InstallStage::Downloading,
        progress: 0.42,
        status_text: "Downloading".to_string(),
        selected_files: vec![0, 1, 2],
        seed_override: None,
        error_message: None,
        created_at: 100,
        updated_at: 105,
        created_prefix_path: None,
        created_install_dir: false,
        downloaded_bytes: 0,
        total_bytes: 0,
        download_mbps: 0.0,
        upload_mbps: 0.0,
        eta_seconds: None,
        verified_archives: 0,
        total_archives: 0,
    };
    db.upsert_job(&job).unwrap();
    let jobs = db.list_jobs().unwrap();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].selected_files, vec![0, 1, 2]);

    let game = GameEntry {
        game_id: "game-1".to_string(),
        title: "Test Game".to_string(),
        exe_path: PathBuf::from("/games/Test Game/game.exe"),
        install_dir: PathBuf::from("/games/Test Game"),
        prefix_path: PathBuf::from("/prefixes/game-1"),
        steam_app_id: Some(12345),
        cover_path: None,
        hero_path: None,
        banner_path: None,
        runner_id: "Proton-CachyOS".to_string(),
        fsr4_mode: Fsr4Mode::Rdna4,
        fsr4_indicator: true,
        mlfg_upgrade: true,
        gamescope_enabled: true,
        gamescope_args: "-f -W 2560 -H 1440".to_string(),
        mangohud_enabled: true,
        mangohud_config: "fps,cpu_temp".to_string(),
        playtime_seconds: 600,
        last_played_at: Some(200),
        file_version: Some("1.0.0.0".to_string()),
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
    db.upsert_game(&game).unwrap();
    assert_eq!(db.list_games().unwrap().len(), 1);

    let dep = PrefixDependency {
        id: 0,
        game_id: "game-1".to_string(),
        name: "VC++ 2022".to_string(),
        kind: DependencyKind::VcRedist,
        msi_product_guid: Some("{GUID}".to_string()),
        installed_files: vec!["drive_c/windows/system32/vcruntime140.dll".to_string()],
        dll_overrides: vec![("vcruntime140".to_string(), "native,builtin".to_string())],
        installed_at: 300,
    };
    let dep_id = db.add_dependency(&dep).unwrap();
    assert_eq!(db.list_dependencies("game-1").unwrap().len(), 1);
    db.remove_dependency(dep_id).unwrap();
    assert!(db.list_dependencies("game-1").unwrap().is_empty());
}

#[cfg(target_os = "linux")]
#[test]
fn elf_header_and_native_binary_detection_filter_shared_libs() {
    use tk_core::detect::{detect_primary_executable, has_elf_magic};

    assert!(has_elf_magic(b"\x7fELF\x02\x01\x01\x00"));
    assert!(!has_elf_magic(b"MZ\x90\x00"));

    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempdir().unwrap();
        let so_path = dir.path().join("libfoo.so.1");
        std::fs::write(&so_path, b"\x7fELF_shared_lib_padding_1234567890").unwrap();
        std::fs::set_permissions(&so_path, std::fs::Permissions::from_mode(0o755)).unwrap();

        let bin_path = dir.path().join("MyNativeGame");
        std::fs::write(&bin_path, b"\x7fELF_main_binary").unwrap();
        std::fs::set_permissions(&bin_path, std::fs::Permissions::from_mode(0o755)).unwrap();

        let detected = detect_primary_executable(dir.path()).expect("should detect ELF game");
        assert_eq!(detected.platform, tk_core::GamePlatform::LinuxNative);
        assert_eq!(detected.path, bin_path);
    }
}

#[cfg(target_os = "linux")]
#[cfg(target_os = "linux")]
#[test]
fn lutris_importer_parses_yaml_and_pga_db_and_ignores_runners() {
    use rusqlite::Connection;
    use tk_core::lutris::{PrefixImportMode, convert_lutris_game, discover_lutris_in};

    let tmp = tempdir().unwrap();
    let data_dir = tmp.path().join("data");
    let config_dir = tmp.path().join("config");
    let games_cfg_dir = config_dir.join("games");
    std::fs::create_dir_all(&data_dir).unwrap();
    std::fs::create_dir_all(&games_cfg_dir).unwrap();

    // Global system.yml
    std::fs::write(
        config_dir.join("system.yml"),
        "system:\n  env:\n    GLOBAL_FLAG: '1'\n  gamemode: true\n",
    )
    .unwrap();

    // Wine game YAML with wine.version (MUST be ignored!) + overrides + gamescope/mangohud
    std::fs::write(
        games_cfg_dir.join("elden-ring-1.yml"),
        r#"
game:
  exe: /games/elden/eldenring.exe
  args: -nohmd
  working_dir: /games/elden
  prefix: /prefixes/lutris-elden
wine:
  version: lutris-GE-Proton7-43-x86_64
  custom_wine_path: /opt/old-wine/bin/wine
  overrides:
    dinput8: n,b
system:
  env:
    DXVK_HUD: fps
  mangohud: true
  gamescope: true
  gamescope_output_res: 2560x1440
  gamescope_fps_limit: 120
"#,
    )
    .unwrap();

    // Native Linux game YAML
    std::fs::write(
        games_cfg_dir.join("celeste-2.yml"),
        r#"
game:
  exe: /games/celeste/Celeste.bin.x86_64
  working_dir: /games/celeste
linux:
  ld_preload: /usr/lib/libgamemodeauto.so.0
  ld_library_path: /games/celeste/lib64
system:
  mangohud: true
"#,
    )
    .unwrap();

    // Populate pga.db
    let conn = Connection::open(data_dir.join("pga.db")).unwrap();
    conn.execute_batch(
        r#"
        CREATE TABLE games (
            id INTEGER PRIMARY KEY,
            name TEXT,
            slug TEXT,
            runner TEXT,
            executable TEXT,
            directory TEXT,
            configpath TEXT,
            playtime REAL,
            lastplayed INTEGER,
            installed INTEGER
        );
        INSERT INTO games (name, slug, runner, executable, directory, configpath, playtime, lastplayed, installed)
        VALUES
            ('Elden Ring', 'elden-ring', 'wine', '/games/elden/eldenring.exe', '/games/elden', 'elden-ring-1', 12.5, 1700000000, 1),
            ('Celeste', 'celeste', 'linux', '/games/celeste/Celeste.bin.x86_64', '/games/celeste', 'celeste-2', 2.0, 1700000500, 1);
        "#,
    )
    .unwrap();

    let found = discover_lutris_in(&data_dir, &config_dir, &[]).unwrap();
    assert_eq!(found.len(), 2);

    let elden = found.iter().find(|g| g.slug == "elden-ring").unwrap();
    assert_eq!(elden.platform, tk_core::GamePlatform::WindowsProton);
    assert_eq!(elden.launch_args, "-nohmd");
    assert_eq!(
        elden.dll_overrides,
        vec![("dinput8".to_string(), "n,b".to_string())]
    );
    assert!(
        elden
            .env_vars
            .contains(&("DXVK_HUD".to_string(), "fps".to_string()))
    );
    assert!(
        elden
            .env_vars
            .contains(&("GLOBAL_FLAG".to_string(), "1".to_string()))
    );
    assert!(elden.gamescope_enabled);
    assert!(elden.gamescope_args.contains("-W 2560 -H 1440"));
    assert!(elden.gamescope_args.contains("-r 120"));
    assert!(elden.mangohud_enabled);
    assert!(elden.gamemode_enabled);
    assert_eq!(elden.playtime_seconds, 45000);

    // Runner fields are ignored; Telekinesis assigns its default Proton-CachyOS runner
    let entry = convert_lutris_game(
        elden,
        PrefixImportMode::InPlace,
        &tmp.path().join("tk_prefixes"),
        "Proton-CachyOS-latest",
    )
    .unwrap();
    assert_eq!(entry.runner_id, "Proton-CachyOS-latest");
    assert_eq!(entry.prefix_path, PathBuf::from("/prefixes/lutris-elden"));

    let celeste = found.iter().find(|g| g.slug == "celeste").unwrap();
    assert_eq!(celeste.platform, tk_core::GamePlatform::LinuxNative);
    assert_eq!(
        celeste.ld_preload.as_deref(),
        Some("/usr/lib/libgamemodeauto.so.0")
    );
    assert_eq!(
        celeste.ld_library_path.as_deref(),
        Some("/games/celeste/lib64")
    );
    let celeste_entry = convert_lutris_game(
        celeste,
        PrefixImportMode::InPlace,
        &tmp.path().join("tk_prefixes"),
        "Proton-CachyOS-latest",
    )
    .unwrap();
    assert_eq!(celeste_entry.runner_id, "");
    assert_eq!(celeste_entry.fsr4_mode, Fsr4Mode::Off);
}

#[test]
fn defender_prompt_defaults_and_path_scope_validation() {
    use tk_core::DefenderPromptMode;
    use tk_core::defender_scope::validate_defender_exclusion_path;

    assert_eq!(
        DefenderPromptMode::default(),
        DefenderPromptMode::AskBeforeRepackInstalls
    );

    let tmp = tempdir().unwrap();
    let games_root = tmp.path().join("Games");
    let staging_root = tmp.path().join("Staging");
    std::fs::create_dir_all(&games_root).unwrap();
    std::fs::create_dir_all(&staging_root).unwrap();
    let allowed = [games_root.as_path(), staging_root.as_path()];

    assert!(validate_defender_exclusion_path(std::path::Path::new("/"), &allowed).is_err());
    assert!(validate_defender_exclusion_path(std::path::Path::new("C:\\"), &allowed).is_err());
    assert!(
        validate_defender_exclusion_path(std::path::Path::new("C:\\Windows"), &allowed).is_err()
    );
    assert!(validate_defender_exclusion_path(&games_root, &allowed).is_err());

    let valid_game = games_root.join("Cyberpunk 2077");
    let valid_stage = staging_root.join("job-123");
    assert!(validate_defender_exclusion_path(&valid_game, &allowed).is_ok());
    assert!(validate_defender_exclusion_path(&valid_stage, &allowed).is_ok());
}

#[cfg(target_os = "linux")]
#[test]
fn linuwux_ini_patcher_and_mirage_detection() {
    use tk_core::linuwux::{
        detect_and_patch_linuwux, is_assassins_creed_mirage, patch_ini_content,
    };

    assert!(is_assassins_creed_mirage("Assassin's Creed Mirage", None));
    assert!(is_assassins_creed_mirage("Unknown Title", Some(3035570)));
    assert!(!is_assassins_creed_mirage("Far Cry 6", Some(2369390)));

    let raw = "[Hypervisor]\nautoload=True\nAUTOLOADHV = true ; inline\nOtherKey=1\n";
    let (patched, changed) = patch_ini_content(raw);
    assert!(changed);
    assert!(patched.contains("autoload=false"));
    assert!(patched.contains("AUTOLOADHV=false"));
    assert!(patched.contains("OtherKey=1"));

    let dir = tempdir().unwrap();
    let ini_path = dir.path().join("DenuvOwO.ini");
    std::fs::write(&ini_path, raw).unwrap();

    let rep = detect_and_patch_linuwux(dir.path(), "Assassin's Creed Mirage", None);
    assert!(rep.detected);
    assert!(rep.is_ac_mirage);
    assert_eq!(rep.patched_inis.len(), 1);
    assert!(dir.path().join("DenuvOwO.ini.bak").exists());
    let updated = std::fs::read_to_string(&ini_path).unwrap();
    assert!(updated.contains("autoload=false"));
}

#[cfg(target_os = "linux")]
#[test]
fn lutris_discovery_handles_null_installed_custom_runners_hidden_and_standalone_yaml() {
    use rusqlite::Connection;
    use tk_core::lutris::{discover_all_lutris_with_report, discover_lutris_in};

    let tmp = tempdir().unwrap();
    let data_dir = tmp.path().join("data");
    let config_dir = tmp.path().join("config");
    let games_cfg_dir = config_dir.join("games");
    std::fs::create_dir_all(&data_dir).unwrap();
    std::fs::create_dir_all(&games_cfg_dir).unwrap();

    // Custom Proton/Wine YAML with installed = NULL in pga.db
    std::fs::write(
        games_cfg_dir.join("cyberpunk-1.yml"),
        "game:\n  exe: /games/cp2077/Cyberpunk2077.exe\n  prefix: /prefixes/cp2077\n",
    )
    .unwrap();
    // Standalone YAML not present in pga.db at all
    std::fs::write(
        games_cfg_dir.join("hades-2-9.yml"),
        "name: Hades II\nslug: hades-2\nrunner: umu-launcher\ngame:\n  exe: /games/hades2/Hades2.exe\n",
    )
    .unwrap();
    // Hidden game YAML
    std::fs::write(
        games_cfg_dir.join("hidden-game-3.yml"),
        "game:\n  exe: /games/hidden/game.exe\n",
    )
    .unwrap();

    let conn = Connection::open(data_dir.join("pga.db")).unwrap();
    conn.execute_batch(
        r#"
        CREATE TABLE games (
            id INTEGER PRIMARY KEY,
            name TEXT,
            slug TEXT,
            runner TEXT,
            executable TEXT,
            directory TEXT,
            configpath TEXT,
            installed INTEGER,
            playtime REAL,
            lastplayed INTEGER,
            hidden INTEGER
        );
        INSERT INTO games (name, slug, runner, executable, directory, configpath, installed, playtime, lastplayed, hidden)
        VALUES
            ('Cyberpunk 2077', 'cyberpunk', 'wine-ge-custom', '/games/cp2077/Cyberpunk2077.exe', '/games/cp2077', 'cyberpunk-1', NULL, 1.0, 1700000000, 0),
            ('Hidden Game', 'hidden-game', 'umu', '/games/hidden/game.exe', '/games/hidden', 'hidden-game-3', 1, 0.0, NULL, 1),
            ('Uninstalled Ghost', 'ghost', 'wine', '/nonexistent/ghost.exe', '/nonexistent', NULL, 0, 0.0, NULL, 0);
        "#,
    )
    .unwrap();

    let found = discover_lutris_in(&data_dir, &config_dir, &[]).unwrap();
    assert_eq!(found.len(), 2);

    let cp = found.iter().find(|g| g.slug == "cyberpunk").unwrap();
    assert_eq!(cp.platform, tk_core::GamePlatform::WindowsProton);

    let hades = found.iter().find(|g| g.slug == "hades-2").unwrap();
    assert_eq!(hades.name, "Hades II");
    assert_eq!(hades.platform, tk_core::GamePlatform::WindowsProton);

    let report = discover_all_lutris_with_report(&[]);
    assert!(!report.checked_paths.is_empty());
}

#[cfg(target_os = "linux")]
#[test]
fn lutris_cover_priority_prefers_coverart_over_banners() {
    use rusqlite::Connection;
    use tk_core::lutris::{PrefixImportMode, convert_lutris_game, discover_lutris_in};

    let tmp = tempdir().unwrap();
    let data_dir = tmp.path().join("data");
    let config_dir = tmp.path().join("config");
    let games_dir = data_dir.join("games");
    let cover_dir = data_dir.join("coverart");
    let banner_dir = data_dir.join("banners");
    std::fs::create_dir_all(&games_dir).unwrap();
    std::fs::create_dir_all(&cover_dir).unwrap();
    std::fs::create_dir_all(&banner_dir).unwrap();
    std::fs::create_dir_all(&config_dir).unwrap();

    std::fs::write(
        games_dir.join("blender-1.yml"),
        "game:\n  exe: /usr/bin/blender\n",
    )
    .unwrap();
    std::fs::write(cover_dir.join("blender.png"), b"png").unwrap();
    let mut wide_jpg = Vec::new();
    image::DynamicImage::new_rgb8(460, 215)
        .write_to(
            &mut std::io::Cursor::new(&mut wide_jpg),
            image::ImageFormat::Jpeg,
        )
        .unwrap();
    let mut tiny_jpg = Vec::new();
    image::DynamicImage::new_rgb8(184, 69)
        .write_to(
            &mut std::io::Cursor::new(&mut tiny_jpg),
            image::ImageFormat::Jpeg,
        )
        .unwrap();
    std::fs::write(banner_dir.join("blender.jpg"), &wide_jpg).unwrap();

    // Banner-only game should NOT populate cover_path from banners/
    std::fs::write(
        games_dir.join("banner-only-2.yml"),
        "game:\n  exe: /usr/bin/true\n",
    )
    .unwrap();
    std::fs::write(banner_dir.join("banner-only.jpg"), &wide_jpg).unwrap();

    // Tiny 184x69 Lutris banner must be rejected
    std::fs::write(
        games_dir.join("tiny-banner-3.yml"),
        "game:\n  exe: /usr/bin/true\n",
    )
    .unwrap();
    std::fs::write(banner_dir.join("tiny-banner.jpg"), &tiny_jpg).unwrap();

    let conn = Connection::open(data_dir.join("pga.db")).unwrap();
    conn.execute_batch(
        r#"
        CREATE TABLE games (
            id INTEGER PRIMARY KEY, name TEXT, slug TEXT, runner TEXT,
            executable TEXT, directory TEXT, configpath TEXT, installed INTEGER,
            playtime REAL, lastplayed INTEGER
        );
        INSERT INTO games (name, slug, runner, executable, directory, configpath, installed)
        VALUES
            ('Blender', 'blender', 'linux', NULL, '', 'blender-1', 1),
            ('Banner Only', 'banner-only', 'linux', NULL, '', 'banner-only-2', 1),
            ('Tiny Banner', 'tiny-banner', 'linux', NULL, '', 'tiny-banner-3', 1);
        "#,
    )
    .unwrap();

    let found = discover_lutris_in(&data_dir, &config_dir, &[]).unwrap();
    let blender = found.iter().find(|g| g.slug == "blender").unwrap();
    assert_eq!(blender.cover_path, Some(cover_dir.join("blender.png")));
    assert_eq!(blender.hero_path, Some(banner_dir.join("blender.jpg")));

    let banner_only = found.iter().find(|g| g.slug == "banner-only").unwrap();
    assert_eq!(banner_only.cover_path, None);
    assert_eq!(
        banner_only.hero_path,
        Some(banner_dir.join("banner-only.jpg"))
    );

    let tiny_banner = found.iter().find(|g| g.slug == "tiny-banner").unwrap();
    assert_eq!(tiny_banner.hero_path, None);

    let entry = convert_lutris_game(
        banner_only,
        PrefixImportMode::InPlace,
        &tmp.path().join("prefixes"),
        "Proton-CachyOS",
    )
    .unwrap();
    assert_eq!(entry.cover_path, None);
    assert_eq!(entry.hero_path, Some(banner_dir.join("banner-only.jpg")));

    // Test migration helper from banners/<slug>.jpg -> coverart/<slug>.png
    let replaced =
        tk_core::steam::find_lutris_coverart_replacement(&banner_dir.join("blender.jpg"));
    assert_eq!(replaced, Some(cover_dir.join("blender.png")));
    assert_eq!(
        tk_core::steam::find_lutris_coverart_replacement(&banner_dir.join("banner-only.jpg")),
        None
    );
}

#[test]
fn incremental_md5_and_path_safety_and_lnk_parser_work() {
    use tk_core::cleanup::validate_safe_delete_path;
    use tk_core::hash::{parse_fitgirl_md5_file, verify_single_file_md5};
    use tk_core::win_import::{is_uninstaller_or_helper_exe, parse_lnk_bytes};

    // 1. Incremental per-file MD5
    let tmp = tempdir().unwrap();
    let md5_dir = tmp.path().join("MD5");
    std::fs::create_dir_all(&md5_dir).unwrap();
    let payload = b"fitgirl-bin-chunk";
    std::fs::write(tmp.path().join("fg-01.bin"), payload).unwrap();
    let expected_hex = tk_core::hash::md5_file_hex(&tmp.path().join("fg-01.bin")).unwrap();
    std::fs::write(
        md5_dir.join("fitgirl-bins.md5"),
        format!("{expected_hex} *fg-01.bin\n"),
    )
    .unwrap();
    let parsed = parse_fitgirl_md5_file(tmp.path(), "MD5/fitgirl-bins.md5").unwrap();
    assert_eq!(parsed.len(), 1);
    assert!(verify_single_file_md5(tmp.path(), "fg-01.bin", &parsed[0].0).unwrap());

    // 2. Path-safety validator
    let games_root = tmp.path().join("Games");
    let staging_root = tmp.path().join("staging");
    std::fs::create_dir_all(games_root.join("MyGame")).unwrap();
    std::fs::create_dir_all(staging_root.join("job-1")).unwrap();
    let roots = [games_root.clone(), staging_root.clone()];

    assert!(validate_safe_delete_path(std::path::Path::new("/"), &roots).is_err());
    assert!(validate_safe_delete_path(std::path::Path::new("/home"), &roots).is_err());
    assert!(validate_safe_delete_path(std::path::Path::new("C:\\"), &roots).is_err());
    assert!(validate_safe_delete_path(std::path::Path::new("C:\\Games"), &roots).is_err());
    assert!(validate_safe_delete_path(&games_root, &roots).is_err());
    assert!(validate_safe_delete_path(&games_root.join("MyGame"), &roots).is_ok());
    assert!(validate_safe_delete_path(&staging_root.join("job-1"), &roots).is_ok());

    // 3. Pure-Rust .lnk binary shortcut parser
    let mut lnk = vec![0u8; 76];
    lnk[0..4].copy_from_slice(&0x4Cu32.to_le_bytes()); // HeaderSize
    // Flags: HasRelativePath (0x08) | HasWorkingDir (0x10) | HasArguments (0x20)
    lnk[20..24].copy_from_slice(&0x38u32.to_le_bytes());
    for s in [
        "C:\\Games\\Cyberpunk\\bin\\game.exe",
        "C:\\Games\\Cyberpunk",
        "--skip-launcher",
    ] {
        lnk.extend_from_slice(&(s.len() as u16).to_le_bytes());
        lnk.extend_from_slice(s.as_bytes());
    }
    let shortcut = parse_lnk_bytes(&lnk).unwrap();
    assert_eq!(
        shortcut.target_path,
        Some(PathBuf::from("C:\\Games\\Cyberpunk\\bin\\game.exe"))
    );
    assert_eq!(
        shortcut.working_dir,
        Some(PathBuf::from("C:\\Games\\Cyberpunk"))
    );
    assert_eq!(shortcut.arguments.as_deref(), Some("--skip-launcher"));
    assert!(is_uninstaller_or_helper_exe(std::path::Path::new(
        "C:\\Games\\MyGame\\unins000.exe"
    )));
    assert!(!is_uninstaller_or_helper_exe(std::path::Path::new(
        "C:\\Games\\MyGame\\game.exe"
    )));
}

#[test]
fn repack_verification_checks_fitgirl_origin_and_structure() {
    use tk_core::repack_verify::{
        RepackOriginMetadata, parse_magnet_origin_metadata, parse_torrent_bencode_metadata,
        verify_repack_metadata,
    };

    let valid_meta = RepackOriginMetadata {
        comment: Some("https://fitgirl-repacks.site/elden-ring/".to_string()),
        ..Default::default()
    };
    let valid_files = [
        "Elden Ring [FitGirl Repack]/setup.exe",
        "Elden Ring [FitGirl Repack]/fg-01.bin",
        "Elden Ring [FitGirl Repack]/fg-02.bin",
        "Elden Ring [FitGirl Repack]/MD5/fitgirl-bins.md5",
        "Elden Ring [FitGirl Repack]/_Redist/vcredist_x64.exe",
    ];
    let ok_report = verify_repack_metadata(&valid_meta, &valid_files);
    assert!(ok_report.origin_verified);
    assert!(!ok_report.has_warning());

    // Magnet-converted .torrent without comment metadata passes when core FitGirl files & allowlisted scripts match
    let no_origin = RepackOriginMetadata::default();
    let magnet_files = [
        "Elden Ring [FitGirl Repack]/setup.exe",
        "Elden Ring [FitGirl Repack]/fg-01.bin",
        "Elden Ring [FitGirl Repack]/fg-02.bin",
        "Elden Ring [FitGirl Repack]/Verify bin files before installation.bat",
        "Elden Ring [FitGirl Repack]/QuickSFV.exe",
        "Elden Ring [FitGirl Repack]/QuickSFV.ini",
        "Elden Ring [FitGirl Repack]/MD5/fitgirl.md5",
        "Elden Ring [FitGirl Repack]/_Redist/vcredist_x64.exe",
    ];
    let magnet_report = verify_repack_metadata(&no_origin, &magnet_files);
    assert!(!magnet_report.origin_verified);
    assert!(magnet_report.suspicious_files.is_empty());
    assert!(magnet_report.structure_warnings.is_empty());
    assert!(!magnet_report.has_warning());

    // Unexpected script and non-contiguous volume
    let bad_files = [
        "Repack/setup.exe",
        "Repack/fg-01.bin",
        "Repack/fg-03.bin",
        "Repack/MD5/fitgirl-bins.md5",
        "Repack/payload.ps1",
        "Repack/helper.exe",
    ];
    let bad_report = verify_repack_metadata(&valid_meta, &bad_files);
    assert!(bad_report.origin_verified);
    assert!(!bad_report.structure_warnings.is_empty());
    assert_eq!(
        bad_report.suspicious_files,
        vec![
            "Repack/payload.ps1".to_string(),
            "Repack/helper.exe".to_string()
        ]
    );
    assert!(bad_report.has_warning());

    // Magnet & bencode parsing
    let magnet_meta = parse_magnet_origin_metadata(
        "magnet:?xt=urn:btih:1234&dn=Game+%5BFitGirl+Repack%5D&ws=https%3A%2F%2Ffitgirl-repacks.site%2F",
    );
    assert!(
        magnet_meta
            .webseeds
            .iter()
            .any(|w| w.contains("fitgirl-repacks.site"))
    );

    let bencode =
        b"d7:comment31:https://fitgirl-repacks.site/fg4:infod6:source20:fitgirl-repacks.siteee";
    let b_meta = parse_torrent_bencode_metadata(bencode);
    assert_eq!(
        b_meta.comment.as_deref(),
        Some("https://fitgirl-repacks.site/fg")
    );
    assert_eq!(b_meta.source.as_deref(), Some("fitgirl-repacks.site"));
}

#[test]
fn playtime_formatting_accumulation_and_achievement_parsers_work() {
    use tk_core::achievements::{parse_achievements_ini, parse_achievements_json};
    use tk_core::{Database, GameEntry, GamePlatform, InstallOrigin, format_playtime};

    assert_eq!(format_playtime(0), "0m");
    assert_eq!(format_playtime(2700), "45m");
    assert_eq!(format_playtime(22680), "6h 18m");
    assert_eq!(format_playtime(7588 * 60), "126h 28m");

    let json = r#"{
        "ACH_FIRST_BLOOD": { "earned": true, "earned_time": 1700000000, "displayName": "First Blood", "description": "Defeat your first foe" },
        "ACH_LOCKED": { "earned": false, "earned_time": 0 }
    }"#;
    let parsed_json = parse_achievements_json(json, "goldberg");
    assert_eq!(parsed_json.len(), 1);
    assert_eq!(parsed_json[0].achievement_key, "ACH_FIRST_BLOOD");
    assert_eq!(parsed_json[0].display_name, "First Blood");
    assert_eq!(
        parsed_json[0].description.as_deref(),
        Some("Defeat your first foe")
    );

    let ini = r#"
[SteamAchievements]
Count=2
[ACH_CODEX_WIN]
Achieved=1
UnlockTime=1700000500
[ACH_CODEX_LOCKED]
Achieved=0
"#;
    let parsed_ini = parse_achievements_ini(ini, "steam_emu");
    assert_eq!(parsed_ini.len(), 1);
    assert_eq!(parsed_ini[0].achievement_key, "ACH_CODEX_WIN");
    assert_eq!(parsed_ini[0].display_name, "ACH_CODEX_WIN");

    let tmp = tempfile::tempdir().unwrap();
    let db = Database::open(&tmp.path().join("tk.db")).unwrap();
    let game = GameEntry {
        game_id: "g-ach".to_string(),
        title: "Test Game".to_string(),
        exe_path: tmp.path().join("game.exe"),
        install_dir: tmp.path().to_path_buf(),
        prefix_path: tmp.path().to_path_buf(),
        steam_app_id: Some(12345),
        cover_path: None,
        hero_path: None,
        banner_path: None,
        runner_id: "Proton-CachyOS".to_string(),
        fsr4_mode: tk_core::Fsr4Mode::Off,
        fsr4_indicator: false,
        mlfg_upgrade: false,
        gamescope_enabled: false,
        gamescope_args: String::new(),
        mangohud_enabled: false,
        mangohud_config: String::new(),
        playtime_seconds: 60,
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
        linuwux_config: Default::default(),
        install_origin: InstallOrigin::Managed,
        created_prefix_path: None,
        created_shortcut_path: None,
        staging_path: None,
        working_dir: None,
        is_uninstalled: false,
        source_uri: None,
        cached_torrent_path: None,
        selected_packs: Vec::new(),
    };
    db.upsert_game(&game).unwrap();
    let total = db
        .record_playtime_delta("g-ach", 120, Some(1700001000))
        .unwrap();
    assert_eq!(total, 180);

    let newly = db.upsert_achievements("g-ach", &parsed_json).unwrap();
    assert_eq!(newly.len(), 1);
    let newly_again = db.upsert_achievements("g-ach", &parsed_json).unwrap();
    assert!(newly_again.is_empty());
    let listed = db.list_achievements("g-ach").unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].display_name, "First Blood");
}

#[test]
fn inno_setup_dependency_filter_and_defaults_and_staging_cleanup_work() {
    use tk_core::cleanup::safe_delete_managed_dir;
    use tk_core::pe::{InnoRedistRuntime, inspect_repack_dependencies};

    let tmp = tempfile::tempdir().unwrap();
    let staging = tmp.path().join("staging");
    let install = tmp.path().join("install");
    let redist = staging.join("_Redist");
    std::fs::create_dir_all(&redist).unwrap();
    std::fs::create_dir_all(&install).unwrap();

    // Fake SetupLdr embedded strings + _Redist installers
    std::fs::write(
        staging.join("setup.exe"),
        b"Inno Setup Setup Data (6.2.0) vc_redist.x64.exe dxsetup.exe PhysX_SystemSoftware",
    )
    .unwrap();
    std::fs::write(redist.join("dxsetup.exe"), b"dx").unwrap();
    std::fs::write(redist.join("oalinst.exe"), b"oal").unwrap();

    let linux_deps = inspect_repack_dependencies(&staging, &install, true);
    assert!(linux_deps.contains(&InnoRedistRuntime::VcRedist2015To2022));
    assert!(linux_deps.contains(&InnoRedistRuntime::PhysX));
    assert!(linux_deps.contains(&InnoRedistRuntime::OpenAl));
    assert!(!linux_deps.contains(&InnoRedistRuntime::DirectX));

    let win_deps = inspect_repack_dependencies(&staging, &install, false);
    assert!(win_deps.contains(&InnoRedistRuntime::DirectX));

    // Default tile size 165.0 px & keep_screen_awake = true
    let settings = Settings::with_defaults(install.clone(), staging.clone());
    assert_eq!(settings.library_tile_width, 165.0);
    assert!(settings.keep_screen_awake);

    // Scoped temporary staging cache cleanup
    let cached_dir = staging.join("deadbeef");
    std::fs::create_dir_all(&cached_dir).unwrap();
    std::fs::write(cached_dir.join("fg-01.bin"), b"partial").unwrap();
    safe_delete_managed_dir(&cached_dir, &[staging]).unwrap();
    assert!(!cached_dir.exists());
}

#[test]
fn updater_semver_comparison_works() {
    use tk_core::updater::is_newer;

    assert!(is_newer("v1.4.0", "1.4.0-rc.9").unwrap());
    assert!(is_newer("1.4.0-rc.10", "1.4.0-rc.9").unwrap());
    assert!(is_newer("v0.2.0", "0.1.9").unwrap());
    assert!(!is_newer("0.1.0+build.2", "0.1.0+build.1").unwrap());
    assert!(!is_newer("0.1.0", "0.2.0").unwrap());
    for invalid in ["0.2", "vv0.2.0", "0.02.0", "0.2.0-01", "latest"] {
        assert!(is_newer(invalid, "0.1.0").is_err(), "{invalid}");
    }
}

#[test]
fn updater_startup_setting_defaults_to_enabled_and_persists_opt_out() {
    let defaults = Settings::with_defaults(PathBuf::from("/games"), PathBuf::from("/staging"));
    let mut legacy = serde_json::to_value(&defaults).unwrap();
    legacy.as_object_mut().unwrap().remove("auto_check_updates");
    let mut settings: Settings = serde_json::from_value(legacy).unwrap();
    assert!(settings.auto_check_updates);
    settings.auto_check_updates = false;
    let db = Database::open_in_memory().unwrap();
    db.save_settings(&settings).unwrap();
    assert!(!db.load_settings(defaults).unwrap().auto_check_updates);
}

#[test]
fn updater_github_release_json_and_asset_selection_works() {
    use tk_core::updater::parse_github_release_json;

    let json = r###"{
        "tag_name": "v0.2.0",
        "name": "Telekinesis 0.2.0",
        "body": "## Changes\n- Added pure-Rust in-app updater",
        "published_at": "2026-12-08T12:00:00Z",
        "html_url": "https://github.com/triadwoozie/telekinesis/releases/tag/v0.2.0",
        "assets": [
            {
                "name": "../telekinesis-linux-x86_64.zip",
                "browser_download_url": "https://example.com/invalid",
                "size": 10240
            },
            {
                "name": "telekinesis-linux-x86_64.tar.gz",
                "browser_download_url": "https://example.com/telekinesis-linux-x86_64.tar.gz",
                "size": 10240
            },
            {
                "name": "telekinesis-linux-x86_64",
                "browser_download_url": "https://example.com/telekinesis-linux-x86_64",
                "size": 10240
            },
            {
                "name": "telekinesis-windows-x86_64.zip",
                "browser_download_url": "https://example.com/telekinesis-windows-x86_64.zip",
                "size": 12288
            },
            {
                "name": "SHA256SUMS",
                "browser_download_url": "https://example.com/SHA256SUMS",
                "size": 256
            }
        ]
    }"###;

    let linux_info = parse_github_release_json(json, "linux", "x86_64").unwrap();
    assert_eq!(linux_info.version, "0.2.0");
    assert_eq!(linux_info.title, "Telekinesis 0.2.0");
    assert_eq!(
        linux_info.published_at.as_deref(),
        Some("2026-12-08T12:00:00Z")
    );
    assert!(linux_info.notes.starts_with("## Changes"));
    assert_eq!(
        linux_info.installable_asset().unwrap().name,
        "telekinesis-linux-x86_64"
    );
    assert_eq!(
        parse_github_release_json(json, "windows", "x86_64")
            .unwrap()
            .installable_asset()
            .unwrap()
            .name,
        "telekinesis-windows-x86_64.zip"
    );
    assert_eq!(
        parse_github_release_json(
            &json.replace(
                "telekinesis-windows-x86_64.zip",
                "telekinesis-windows-x86_64.exe"
            ),
            "windows",
            "x86_64",
        )
        .unwrap()
        .installable_asset()
        .unwrap()
        .name,
        "telekinesis-windows-x86_64.exe"
    );
    assert!(
        parse_github_release_json(json, "linux", "aarch64")
            .unwrap()
            .asset
            .is_none()
    );
}

#[test]
fn updater_sha256sums_verification_and_magic_validation_works() {
    use sha2::{Digest, Sha256};
    use tk_core::updater::{parse_sha256sums, validate_binary_magic, verify_sha256_file};

    let tmp = tempfile::tempdir().unwrap();
    let payload_path = tmp.path().join("telekinesis-linux-x86_64");
    let elf_bytes = b"\x7fELF\x02\x01\x01\x00dummy-payload";
    std::fs::write(&payload_path, elf_bytes).unwrap();

    let mut hasher = Sha256::new();
    hasher.update(elf_bytes);
    let expected_hex = format!("{:x}", hasher.finalize());

    let wrong = "0".repeat(64);
    let sums =
        format!("{wrong}\r\n{wrong}  other-file\r\n{expected_hex} *./telekinesis-linux-x86_64\r\n");
    assert_eq!(
        parse_sha256sums(&sums, "telekinesis-linux-x86_64").as_deref(),
        Some(expected_hex.as_str())
    );
    assert_eq!(parse_sha256sums(&sums, "missing-binary"), None);
    assert_eq!(
        parse_sha256sums(
            &format!("{sums}{wrong}  telekinesis-linux-x86_64\n"),
            "telekinesis-linux-x86_64"
        ),
        None
    );
    assert!(verify_sha256_file(&payload_path, &expected_hex).unwrap());
    assert!(
        !verify_sha256_file(
            &payload_path,
            "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff"
        )
        .unwrap()
    );

    assert!(validate_binary_magic(elf_bytes, "linux"));
    assert!(!validate_binary_magic(elf_bytes, "windows"));
    assert!(validate_binary_magic(b"MZ\x90\x00pe-payload", "windows"));
    assert!(!validate_binary_magic(b"MZ\x90\x00pe-payload", "linux"));
    assert!(!validate_binary_magic(b"\x7fEL", "linux"));
    assert!(!validate_binary_magic(b"M", "windows"));
}

#[test]
fn steam_library_vdf_acf_and_appid_parsing_works() {
    use tk_core::steam_import::{
        detect_local_steam_appid, discover_steam_games_in_roots, parse_appmanifest_acf,
        parse_library_folders_vdf, parse_steam_appid,
    };

    assert_eq!(parse_steam_appid("1091500"), Some(1091500));
    assert_eq!(
        parse_steam_appid("https://store.steampowered.com/app/1091500/Cyberpunk_2077/"),
        Some(1091500)
    );
    assert_eq!(
        parse_steam_appid("steam://rungameid/1245620"),
        Some(1245620)
    );
    assert_eq!(parse_steam_appid("not-an-appid"), None);

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("Steam");
    let extra = tmp.path().join("ExtraLibrary");
    std::fs::create_dir_all(root.join("steamapps/common")).unwrap();
    std::fs::create_dir_all(extra.join("steamapps/common/Cyberpunk 2077")).unwrap();

    let vdf = format!(
        r#""libraryfolders"
{{
    "0"
    {{
        "path" "{}"
    }}
    "1"
    {{
        "path" "{}"
    }}
}}"#,
        root.to_string_lossy().replace('\\', "\\\\"),
        extra.to_string_lossy().replace('\\', "\\\\")
    );
    let parsed_libs = parse_library_folders_vdf(&vdf);
    assert_eq!(parsed_libs, vec![root.clone(), extra.clone()]);
    std::fs::write(root.join("steamapps/libraryfolders.vdf"), &vdf).unwrap();

    let acf_game = r#""AppState"
{
    "appid" "1091500"
    "name" "Cyberpunk 2077"
    "installdir" "Cyberpunk 2077"
    "SizeOnDisk" "70000000000"
    "LastUpdated" "1700000000"
}"#;
    let parsed_acf = parse_appmanifest_acf(acf_game).unwrap();
    assert_eq!(parsed_acf.app_id, 1091500);
    assert_eq!(parsed_acf.name, "Cyberpunk 2077");
    std::fs::write(extra.join("steamapps/appmanifest_1091500.acf"), acf_game).unwrap();

    // Filtered Steamworks redistributable entry
    let acf_redist = r#""AppState"
{
    "appid" "228980"
    "name" "Steamworks Common Redistributables"
    "installdir" "Steamworks Shared"
}"#;
    std::fs::create_dir_all(root.join("steamapps/common/Steamworks Shared")).unwrap();
    std::fs::write(root.join("steamapps/appmanifest_228980.acf"), acf_redist).unwrap();

    let discovered = discover_steam_games_in_roots(&[root]);
    assert_eq!(discovered.len(), 1);
    assert_eq!(discovered[0].app_id, 1091500);
    assert_eq!(discovered[0].title, "Cyberpunk 2077");

    // Local folder steam_appid.txt & emulator .ini detection
    let local_dir = tmp.path().join("LocalGame");
    std::fs::create_dir_all(&local_dir).unwrap();
    std::fs::write(
        local_dir.join("steam_emu.ini"),
        "[Settings]\nAppId=1245620\n",
    )
    .unwrap();
    assert_eq!(detect_local_steam_appid(&local_dir), Some(1245620));
    std::fs::write(local_dir.join("steam_appid.txt"), "999999\n").unwrap();
    assert_eq!(detect_local_steam_appid(&local_dir), Some(999999));
}

fn minimal_pe32plus_exe(extra_pad: usize) -> Vec<u8> {
    // Minimal valid PE32+ (x64) header accepted by `pelite::PeFile::from_bytes`.
    let mut buf = vec![0u8; 0x200 + extra_pad];
    buf[0..2].copy_from_slice(b"MZ");
    // e_lfanew = 0x80
    buf[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
    // PE signature
    buf[0x80..0x84].copy_from_slice(b"PE\0\0");
    // COFF FileHeader: Machine = AMD64 (0x8664), NumberOfSections = 0, SizeOfOptionalHeader = 0xF0
    buf[0x84..0x86].copy_from_slice(&0x8664u16.to_le_bytes());
    buf[0x94..0x96].copy_from_slice(&0x00F0u16.to_le_bytes());
    // Characteristics = IMAGE_FILE_EXECUTABLE_IMAGE (0x0002)
    buf[0x96..0x98].copy_from_slice(&0x0002u16.to_le_bytes());
    // OptionalHeader Magic = PE32+ (0x020B)
    buf[0x98..0x9A].copy_from_slice(&0x020Bu16.to_le_bytes());
    // SectionAlignment = 0x1000, FileAlignment = 0x200
    buf[0xB8..0xBC].copy_from_slice(&0x1000u32.to_le_bytes());
    buf[0xBC..0xC0].copy_from_slice(&0x0200u32.to_le_bytes());
    // SizeOfImage = 0x1000, SizeOfHeaders = 0x200
    buf[0xD0..0xD4].copy_from_slice(&0x1000u32.to_le_bytes());
    buf[0xD4..0xD8].copy_from_slice(&0x0200u32.to_le_bytes());
    // NumberOfRvaAndSizes = 16
    buf[0x104..0x108].copy_from_slice(&16u32.to_le_bytes());
    buf
}

#[test]
fn repack_executable_ranking_prefers_shipping_or_shortcut_and_rejects_helpers() {
    use tk_core::detect::select_repack_executable;

    let tmp = tempfile::tempdir().unwrap();
    let install_dir = tmp.path().join("MyGame");
    let bin_dir = install_dir.join("Binaries/Win64");
    std::fs::create_dir_all(&bin_dir).unwrap();

    // Non-game helpers (even if huge) must be rejected
    std::fs::write(
        install_dir.join("unins000.exe"),
        minimal_pe32plus_exe(64 * 1024),
    )
    .unwrap();
    std::fs::write(
        install_dir.join("dxsetup.exe"),
        minimal_pe32plus_exe(64 * 1024),
    )
    .unwrap();
    std::fs::write(
        install_dir.join("UnityCrashHandler64.exe"),
        minimal_pe32plus_exe(64 * 1024),
    )
    .unwrap();

    let shipping = bin_dir.join("MyGame-Win64-Shipping.exe");
    std::fs::write(&shipping, minimal_pe32plus_exe(4096)).unwrap();
    std::fs::write(install_dir.join("Launcher.exe"), minimal_pe32plus_exe(1024)).unwrap();

    let picked = select_repack_executable(&install_dir, "MyGame [FitGirl Repack]", &[]).unwrap();
    assert_eq!(picked.path, shipping);
}

#[test]
fn remove_game_entry_only_preserves_install_dir_and_clears_db_and_art() {
    use tk_core::cleanup::remove_game_entry_only;
    use tk_core::{GamePlatform, InstallOrigin, LinuwuxConfig};

    let tmp = tempfile::tempdir().unwrap();
    let install_dir = tmp.path().join("Games/PreservedGame");
    let art_dir = tmp.path().join("cache/art");
    let snapshots_dir = tmp.path().join("data/builds");
    std::fs::create_dir_all(&install_dir).unwrap();
    std::fs::create_dir_all(art_dir.join("1091500")).unwrap();
    std::fs::create_dir_all(snapshots_dir.join("g-remove-test")).unwrap();

    let game_file = install_dir.join("game.exe");
    std::fs::write(&game_file, b"keep-me").unwrap();
    let cover_file = art_dir.join("1091500/library_600x900.jpg");
    std::fs::write(&cover_file, b"art").unwrap();

    let db = Database::open_in_memory().unwrap();
    let game = GameEntry {
        game_id: "g-remove-test".to_string(),
        title: "Preserved Game".to_string(),
        exe_path: game_file.clone(),
        install_dir: install_dir.clone(),
        prefix_path: PathBuf::new(),
        steam_app_id: Some(1091500),
        cover_path: Some(cover_file.clone()),
        hero_path: None,
        banner_path: None,
        runner_id: "Proton-CachyOS".to_string(),
        fsr4_mode: Fsr4Mode::Off,
        fsr4_indicator: false,
        mlfg_upgrade: false,
        gamescope_enabled: false,
        gamescope_args: String::new(),
        mangohud_enabled: false,
        mangohud_config: String::new(),
        playtime_seconds: 120,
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
        created_prefix_path: None,
        created_shortcut_path: None,
        staging_path: None,
        working_dir: Some(install_dir.clone()),
        is_uninstalled: false,
        source_uri: None,
        cached_torrent_path: None,
        selected_packs: Vec::new(),
    };
    db.upsert_game(&game).unwrap();
    assert_eq!(db.list_games().unwrap().len(), 1);

    remove_game_entry_only(&db, "g-remove-test", &art_dir, &snapshots_dir).unwrap();

    assert!(db.list_games().unwrap().is_empty());
    assert!(!cover_file.exists());
    assert!(!snapshots_dir.join("g-remove-test").exists());
    assert!(game_file.exists(), "install_dir files must be preserved");
}

#[test]
fn fitgirl_all_20_languages_and_suffixes_match() {
    use tk_core::classifier::classify_torrent_file;

    let cases = [
        ("english", "fg-selective-english.bin"),
        ("japanese", "fg-selective-japanese-vo.bin"),
        ("russian", "fg-selective-russian.bin"),
        ("french", "fg-selective-french-text.bin"),
        ("german", "fg-selective-german.bin"),
        ("spanish", "fg-selective-spanish.bin"),
        ("italian", "fg-selective-italian.bin"),
        ("portuguese-brazil", "fg-selective-brazilian.bin"),
        ("polish", "fg-selective-polish.bin"),
        ("korean", "fg-selective-korean.bin"),
        ("chinese-simplified", "fg-selective-schinese.bin"),
        ("chinese-traditional", "fg-selective-tchinese.bin"),
        ("arabic", "fg-selective-arabic.bin"),
        ("turkish", "fg-selective-turkish.bin"),
        ("czech", "fg-selective-czech.bin"),
        ("dutch", "fg-selective-dutch.bin"),
        ("hungarian", "fg-selective-hungarian.bin"),
        ("thai", "fg-selective-thai.bin"),
        ("ukrainian", "fg-selective-ukrainian.bin"),
        ("swedish", "fg-selective-swedish.bin"),
    ];
    for (pref, file) in cases {
        let classified = classify_torrent_file(0, file, 1024, &[pref.to_string()]);
        assert!(classified.selected, "expected {pref} to auto-select {file}");
    }
}

#[test]
fn steam_emulator_achievement_scanning_across_goldberg_codex_rune_works() {
    use tk_core::achievements::scan_game_achievements;
    use tk_core::{GamePlatform, InstallOrigin, LinuwuxConfig};

    let tmp = tempfile::tempdir().unwrap();
    let install_dir = tmp.path().join("MyGame");
    let prefix_dir = tmp.path().join("prefixes/g-ach");
    let drive_c = prefix_dir.join("pfx/drive_c");
    std::fs::create_dir_all(install_dir.join("steam_settings")).unwrap();
    std::fs::create_dir_all(drive_c.join("users/steamuser/AppData/Roaming/GSE Saves/1091500"))
        .unwrap();
    std::fs::create_dir_all(drive_c.join("users/Public/Documents/Steam/RUNE/1091500")).unwrap();

    // Auto-resolve AppID via steam_appid.txt even when game.steam_app_id is None
    std::fs::write(install_dir.join("steam_appid.txt"), "1091500\n").unwrap();
    std::fs::write(
        install_dir.join("steam_settings/achievements.json"),
        r#"[{"name":"ACH_CODEX_1","displayName":"Night City Legend","description":"Reach street cred 50"}]"#,
    )
    .unwrap();
    std::fs::write(
        drive_c.join("users/steamuser/AppData/Roaming/GSE Saves/1091500/achievements.json"),
        r#"{"ACH_GBE_1":{"earned":true,"earned_time":1700000000,"displayName":"First Blood"}}"#,
    )
    .unwrap();
    std::fs::write(
        drive_c.join("users/Public/Documents/Steam/RUNE/1091500/achievements.ini"),
        "[ACH_CODEX_1]\nAchieved=1\nUnlockTime=1700001000\n",
    )
    .unwrap();

    let game = GameEntry {
        game_id: "g-ach".to_string(),
        title: "MyGame".to_string(),
        exe_path: install_dir.join("game.exe"),
        install_dir,
        prefix_path: prefix_dir,
        steam_app_id: None,
        cover_path: None,
        hero_path: None,
        banner_path: None,
        runner_id: "Proton-CachyOS".to_string(),
        fsr4_mode: Fsr4Mode::Off,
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
        created_prefix_path: None,
        created_shortcut_path: None,
        staging_path: None,
        working_dir: None,
        is_uninstalled: false,
        source_uri: None,
        cached_torrent_path: None,
        selected_packs: Vec::new(),
    };

    let found = scan_game_achievements(&game);
    let gbe = found
        .iter()
        .find(|a| a.achievement_key == "ACH_GBE_1")
        .expect("Goldberg achievement should be scanned from pfx/drive_c");
    assert_eq!(gbe.display_name, "First Blood");

    let rune = found
        .iter()
        .find(|a| a.achievement_key == "ACH_CODEX_1")
        .expect("RUNE achievement should be scanned and enriched");
    assert_eq!(rune.display_name, "Night City Legend");
    assert_eq!(rune.description.as_deref(), Some("Reach street cred 50"));
}

#[test]
fn games_titles_and_prefixes_layout_and_root_protection() {
    use tk_core::cleanup::validate_safe_delete_path;
    use tk_core::paths::{
        game_title_install_dir, game_title_prefix_dir, games_prefixes_root, games_titles_root,
    };

    let tmp = tempfile::tempdir().unwrap();
    let games_root = tmp.path().join("Games");
    let titles_root = games_titles_root(&games_root);
    let prefixes_root = games_prefixes_root(&games_root);
    let install_dir = game_title_install_dir(&games_root, "Slay: The Princess?");
    let prefix_dir = game_title_prefix_dir(&games_root, "Slay: The Princess?");

    std::fs::create_dir_all(&install_dir).unwrap();
    std::fs::create_dir_all(&prefix_dir).unwrap();

    assert_eq!(install_dir, titles_root.join("Slay The Princess"));
    assert_eq!(prefix_dir, prefixes_root.join("Slay The Princess"));

    let roots = [
        games_root.clone(),
        titles_root.clone(),
        prefixes_root.clone(),
    ];
    assert!(validate_safe_delete_path(&titles_root, &roots).is_err());
    assert!(validate_safe_delete_path(&prefixes_root, &roots).is_err());
    assert!(validate_safe_delete_path(&install_dir, &roots).is_ok());
    assert!(validate_safe_delete_path(&prefix_dir, &roots).is_ok());
}

#[test]
fn uninstall_game_keep_metadata_preserves_prefix_and_sets_flag() {
    use tk_core::cleanup::uninstall_game_keep_metadata;
    use tk_core::paths::{game_title_install_dir, game_title_prefix_dir};
    use tk_core::{GamePlatform, InstallOrigin, LinuwuxConfig};

    let tmp = tempfile::tempdir().unwrap();
    let games_root = tmp.path().join("Games");
    let install_dir = game_title_install_dir(&games_root, "My Repack");
    let prefix_dir = game_title_prefix_dir(&games_root, "My Repack");
    let save_file = prefix_dir.join("pfx/save.dat");
    let exe_file = install_dir.join("game.exe");
    let cached_torrent = tmp.path().join("torrents/g-uninst.torrent");

    std::fs::create_dir_all(&install_dir).unwrap();
    std::fs::create_dir_all(save_file.parent().unwrap()).unwrap();
    std::fs::create_dir_all(cached_torrent.parent().unwrap()).unwrap();
    std::fs::write(&exe_file, b"mz").unwrap();
    std::fs::write(&save_file, b"save-data").unwrap();
    std::fs::write(&cached_torrent, b"d8:announce0:e").unwrap();

    let db = Database::open(&tmp.path().join("test.db")).unwrap();
    let game = GameEntry {
        game_id: "g-uninst".to_string(),
        title: "My Repack".to_string(),
        exe_path: exe_file,
        install_dir: install_dir.clone(),
        prefix_path: prefix_dir,
        steam_app_id: None,
        cover_path: None,
        hero_path: None,
        banner_path: None,
        runner_id: "Proton-CachyOS".to_string(),
        fsr4_mode: Fsr4Mode::Off,
        fsr4_indicator: false,
        mlfg_upgrade: false,
        gamescope_enabled: false,
        gamescope_args: String::new(),
        mangohud_enabled: false,
        mangohud_config: String::new(),
        playtime_seconds: 3600,
        last_played_at: Some(1700000000),
        file_version: None,
        is_running: false,
        platform: GamePlatform::WindowsProton,
        launch_args: "-windowed".to_string(),
        env_vars: Vec::new(),
        gamemode_enabled: false,
        ld_preload: None,
        ld_library_path: None,
        lutris_slug: None,
        linuwux_config: LinuwuxConfig::default(),
        install_origin: InstallOrigin::Managed,
        created_prefix_path: None,
        created_shortcut_path: None,
        staging_path: None,
        working_dir: Some(install_dir.clone()),
        is_uninstalled: false,
        source_uri: Some("magnet:?xt=urn:btih:deadbeef".to_string()),
        cached_torrent_path: Some(cached_torrent.clone()),
        selected_packs: vec!["fg-selective-english.bin".to_string()],
    };
    db.upsert_game(&game).unwrap();

    let roots = [
        games_root.clone(),
        games_root.join("Titles"),
        games_root.join("Prefixes"),
    ];
    uninstall_game_keep_metadata(&db, "g-uninst", &roots).unwrap();

    assert!(!install_dir.exists(), "Titles/<Game> should be deleted");
    assert!(save_file.exists(), "Prefixes/<Game> saves must be kept");
    assert!(cached_torrent.exists(), "Cached torrent must be kept");

    let list = db.list_games().unwrap();
    assert_eq!(list.len(), 1);
    assert!(list[0].is_uninstalled);
    assert_eq!(list[0].playtime_seconds, 3600);
    assert_eq!(list[0].launch_args, "-windowed");
    assert_eq!(
        list[0].selected_packs,
        vec!["fg-selective-english.bin".to_string()]
    );
}

#[test]
fn steam_demo_and_edition_title_normalization() {
    use tk_core::steam::strip_demo_and_edition_suffixes;

    assert_eq!(
        strip_demo_and_edition_suffixes("Persona 3 Reload Demo"),
        "Persona 3 Reload"
    );
    assert_eq!(
        strip_demo_and_edition_suffixes("Elden Ring - Definitive Edition"),
        "Elden Ring"
    );
    assert_eq!(
        strip_demo_and_edition_suffixes("Hades II (Open Beta)"),
        "Hades II"
    );
    assert_eq!(
        strip_demo_and_edition_suffixes("Cyberpunk 2077 [FitGirl Repack]"),
        "Cyberpunk 2077"
    );
}

#[test]
fn local_steam_librarycache_cover_discovery() {
    use tk_core::steam::find_local_steam_librarycache_cover_in_roots;

    let mut vert_jpg = Vec::new();
    image::DynamicImage::new_rgb8(2, 3)
        .write_to(
            &mut std::io::Cursor::new(&mut vert_jpg),
            image::ImageFormat::Jpeg,
        )
        .unwrap();
    let mut hdr_jpg = Vec::new();
    image::DynamicImage::new_rgb8(4, 2)
        .write_to(
            &mut std::io::Cursor::new(&mut hdr_jpg),
            image::ImageFormat::Jpeg,
        )
        .unwrap();

    let tmp = tempfile::tempdir().unwrap();
    let steam_root = tmp.path().join("Steam");
    let cache_dir = steam_root.join("appcache/librarycache");
    std::fs::create_dir_all(cache_dir.join("999000")).unwrap();

    let vertical = cache_dir.join("2161700_library_600x900.jpg");
    let header_only = cache_dir.join("999000/header.jpg");
    let header_also = cache_dir.join("2161700_header.jpg");
    std::fs::write(&vertical, &vert_jpg).unwrap();
    std::fs::write(&header_also, &hdr_jpg).unwrap();
    std::fs::write(&header_only, &hdr_jpg).unwrap();

    let found_vert =
        find_local_steam_librarycache_cover_in_roots(2161700, std::slice::from_ref(&steam_root));
    assert_eq!(found_vert.as_deref(), Some(vertical.as_path()));

    let found_hdr = find_local_steam_librarycache_cover_in_roots(999000, &[steam_root]);
    assert_eq!(found_hdr.as_deref(), Some(header_only.as_path()));
}

fn build_test_lnk_bytes(target: &str, working_dir: &str, args: &str) -> Vec<u8> {
    let mut buf = vec![0u8; 76];
    buf[0..4].copy_from_slice(&0x0000_004Cu32.to_le_bytes());
    // LinkFlags: HasLinkInfo (0x02) | HasWorkingDir (0x10) | HasArguments (0x20) | IsUnicode (0x80)
    let flags: u32 = 0x02 | 0x10 | 0x20 | 0x80;
    buf[20..24].copy_from_slice(&flags.to_le_bytes());

    // LinkInfo block (28-byte header + ANSI LocalBasePath + 1-byte NUL CommonPathSuffix)
    let target_bytes = target.as_bytes();
    let local_base_offset: u32 = 28;
    let suffix_offset: u32 = local_base_offset + target_bytes.len() as u32 + 1;
    let link_info_size: u32 = suffix_offset + 1;
    let mut li = vec![0u8; link_info_size as usize];
    li[0..4].copy_from_slice(&link_info_size.to_le_bytes());
    li[4..8].copy_from_slice(&28u32.to_le_bytes());
    li[8..12].copy_from_slice(&1u32.to_le_bytes()); // VolumeIDAndLocalBasePath
    li[16..20].copy_from_slice(&local_base_offset.to_le_bytes());
    li[24..28].copy_from_slice(&suffix_offset.to_le_bytes());
    li[28..28 + target_bytes.len()].copy_from_slice(target_bytes);
    buf.extend_from_slice(&li);

    let push_utf16_str = |out: &mut Vec<u8>, s: &str| {
        let units: Vec<u16> = s.encode_utf16().collect();
        out.extend_from_slice(&(units.len() as u16).to_le_bytes());
        for u in units {
            out.extend_from_slice(&u.to_le_bytes());
        }
    };
    push_utf16_str(&mut buf, working_dir);
    push_utf16_str(&mut buf, args);
    buf
}

#[test]
fn lnk_shortcut_extraction_translates_z_drive_and_filters_uninstaller() {
    use std::collections::HashSet;
    use tk_core::detect::collect_new_lnk_shortcuts;

    let tmp = tempfile::tempdir().unwrap();
    let pfx = tmp.path().join("pfx");
    let desktop = pfx.join("drive_c/users/Public/Desktop");
    std::fs::create_dir_all(&desktop).unwrap();

    let game_lnk = desktop.join("DDLC Plus.lnk");
    let unins_lnk = desktop.join("Uninstall DDLC.lnk");
    let before: HashSet<PathBuf> = HashSet::new();

    std::fs::write(
        &game_lnk,
        build_test_lnk_bytes(
            r"Z:\home\user\Games\Titles\Doki Doki Literature Club Plus!\Doki Doki Literature Club Plus.exe",
            r"Z:\home\user\Games\Titles\Doki Doki Literature Club Plus!",
            "-dx11 --skip",
        ),
    )
    .unwrap();
    std::fs::write(
        &unins_lnk,
        build_test_lnk_bytes(
            r"Z:\home\user\Games\Titles\Doki Doki Literature Club Plus!\unins000.exe",
            r"Z:\home\user\Games\Titles\Doki Doki Literature Club Plus!",
            "",
        ),
    )
    .unwrap();

    let resolved = collect_new_lnk_shortcuts(&[desktop], &before, Some(&pfx));
    assert_eq!(resolved.len(), 1);
    assert_eq!(
        resolved[0].target_path,
        PathBuf::from(
            "/home/user/Games/Titles/Doki Doki Literature Club Plus!/Doki Doki Literature Club Plus.exe"
        )
    );
    assert_eq!(
        resolved[0].working_dir.as_deref(),
        Some(std::path::Path::new(
            "/home/user/Games/Titles/Doki Doki Literature Club Plus!"
        ))
    );
    assert_eq!(resolved[0].arguments.as_deref(), Some("-dx11 --skip"));
}

#[test]
fn fallback_executable_scoring_excludes_x3_and_patch_helpers_and_strips_repack_tags() {
    use tk_core::detect::select_repack_executable;
    use tk_core::paths::sanitize_game_dir_name;

    assert_eq!(
        sanitize_game_dir_name("Doki Doki Literature Club Plus! [FitGirl Repack]"),
        "Doki Doki Literature Club Plus!"
    );
    assert_eq!(
        sanitize_game_dir_name("Cyberpunk 2077 [v2.12] [DODI Repack]"),
        "Cyberpunk 2077"
    );

    let tmp = tempfile::tempdir().unwrap();
    let game_dir = tmp.path().join("DDLC");
    std::fs::create_dir_all(&game_dir).unwrap();
    let dummy_pe = minimal_pe32plus_exe(4096);

    std::fs::write(game_dir.join("x3.exe"), &dummy_pe).unwrap();
    std::fs::write(game_dir.join("xdelta3.exe"), &dummy_pe).unwrap();
    std::fs::write(game_dir.join("patch.exe"), &dummy_pe).unwrap();
    std::fs::write(game_dir.join("UnityPlayer.dll"), b"unity").unwrap();
    let main_exe = game_dir.join("Doki Doki Literature Club Plus.exe");
    std::fs::write(&main_exe, &dummy_pe).unwrap();

    let picked = select_repack_executable(&game_dir, "Doki Doki Literature Club Plus!", &[])
        .expect("main executable should be selected");
    assert_eq!(picked.path, main_exe);
}

#[test]
fn partial_unpack_size_guard_rejects_stub_extraction() {
    use tk_core::detect::{check_unpacked_size_ok, dir_total_bytes};

    // 2.4 GB downloaded, only 2.9 MB unpacked -> must fail
    let err = check_unpacked_size_ok(2_900_000, 2_400_000_000)
        .expect_err("2.9 MB unpacked from 2.4 GB download must be rejected");
    assert!(err.contains("archive extraction aborted"));

    // 500 MB downloaded, 200 MB unpacked (< 70%) -> must fail
    assert!(check_unpacked_size_ok(200 * 1024 * 1024, 500 * 1024 * 1024).is_err());

    // 500 MB downloaded, 450 MB unpacked (>= 70%) -> ok
    assert!(check_unpacked_size_ok(450 * 1024 * 1024, 500 * 1024 * 1024).is_ok());

    let tmp = tempfile::tempdir().unwrap();
    let sub = tmp.path().join("sub");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(tmp.path().join("a.bin"), vec![0u8; 1024]).unwrap();
    std::fs::write(sub.join("b.bin"), vec![0u8; 2048]).unwrap();
    assert_eq!(dir_total_bytes(tmp.path()), 3072);
}
