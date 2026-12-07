# Telekinesis Architecture

## 1. Cargo Workspace

Telekinesis is structured as a 4-crate pure-Rust workspace:

```text
telekinesis/
├── crates/
│   ├── tk-core/      # Domain models, SQLite DB, Steam CDN resolver, FitGirl classifier, PE inspector, InstallJob state machine
│   ├── tk-torrent/   # Embedded librqbit BitTorrent engine, selective file streaming, speed/seeding telemetry
│   ├── tk-platform/  # Linux (reflink/fuse-overlayfs, dual-Proton, gamescope, MangoHud, FSR 4) & Windows backends
│   └── tk-ui/        # eframe/egui desktop frontend built on Dori's theme and installer widget primitives
```

## 2. SQLite Schema (`tk-core`)

Persisted via `rusqlite` (`bundled` feature) at `~/.local/share/telekinesis/telekinesis.db` (Linux) or `%LOCALAPPDATA%\Telekinesis\telekinesis.db` (Windows):

- `settings`: Key-value store for `preferred_languages`, `default_install_dir`, `default_staging_dir`, `opt_in_seeding`, `max_download_kbps`, `max_upload_kbps`, `seed_ratio_cap`, and `ram_cap_mode`.
- `install_jobs`: Tracks `job_id`, `title`, `source_uri`, `staging_dir`, `install_dir`, `auto_cleanup`, `ram_cap_mb`, `stage`, `progress`, `selected_files_json`, `seed_override`, `error_message`, `created_at`, `updated_at`. Enables clean recovery across restarts.
- `games`: Library entries with `game_id`, `title`, `exe_path`, `install_dir`, `prefix_path`, `steam_app_id`, `cover_path`, `hero_path`, `runner_id`, `fsr4_mode`, `fsr4_indicator`, `mlfg_upgrade`, `gamescope_enabled`, `gamescope_args`, `mangohud_enabled`, `mangohud_config`, `playtime_seconds`, `last_played_at`.
- `prefix_dependencies`: Tracks installed Wine runtimes/DLLs per `game_id` (`id`, `game_id`, `name`, `kind`, `msi_product_guid`, `installed_files_json`, `dll_overrides_json`, `installed_at`).
- `game_snapshots`: Tracks PE `FileVersion` snapshots (`id`, `game_id`, `version`, `snapshot_dir`, `created_at`) for zero-cost `reflink_copy` rollback.
- `runners`: Tracks installed `GE-Proton10-26` and `Proton-CachyOS` releases (`runner_id`, `kind`, `version`, `install_dir`, `sha512`, `is_active`, `is_previous`).

## 3. Tokio `InstallJob` State Machine

All long-running pipeline stages execute on a Tokio runtime and emit `UiEvent` updates over bounded `mpsc` / `watch` channels:

```text
Pending -> Downloading -> VerifyingBins -> PreparingPrefix -> UnpackingRepack -> InstallingDependencies -> FinalizingLibrary -> Completed
                                                                                                                               \-> Failed / Paused / Cancelled
```

## 4. Zero-Overhead Prefix Architecture (Linux)

- `_base_template/pfx` holds a clean initialized Wine/Proton prefix.
- On Btrfs/XFS, `reflink_copy::reflink_or_copy` clones `_base_template/` into `prefixes/<game_id>/` with 0-byte copy-on-write overhead.
- On ext4 (where reflinks are unavailable), `fuse-overlayfs` mounts `lowerdir=_base_template/pfx,upperdir=prefixes/<game_id>/upper,workdir=prefixes/<game_id>/work` onto `prefixes/<game_id>/pfx`.

## 5. Dual-Proton Runner Lifecycle

- **Installer Runner**: Pinned `GE-Proton10-26` runs `setup.exe` headlessly via `umu-run` on Linux (or native `CreateProcess` on Windows) for deterministic InnoSetup/unarc compatibility.
- **Gameplay Runner**: Latest `Proton-CachyOS` (`-slr-x86_64.tar.xz`) is bound on library finalization with FSR 4 flags (`PROTON_FSR4_UPGRADE=1` / `PROTON_FSR4_RDNA3_UPGRADE=1`) and keeps the previous release for 1-click rollback.
