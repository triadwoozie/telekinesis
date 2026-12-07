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
    assert!(!loaded.opt_in_seeding);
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
