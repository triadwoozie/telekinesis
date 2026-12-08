# Telekinesis

Cross-platform (Linux & Windows) pure-Rust game launcher, FitGirl repack installer, and Wine/Proton prefix manager built with `eframe`/`egui` and `librqbit`.

## Features

- **Embedded Pure-Rust BitTorrent (`tk-torrent`)**: Resolves `.torrent` files and `magnet:` URIs via `librqbit` (`list_only`), supports selective file streaming (`fg-selective-<lang>.bin`, `fg-optional-<pack>.bin`), bandwidth caps, and disables seeding by default (`opt_in_seeding = false`).
- **Unattended FitGirl Repack Pipeline (`tk-core`)**:
  - Automatic 2 GB RAM cap heuristic via `sysinfo` when total RAM <= 16 GiB or available RAM < 10 GiB.
  - Multi-threaded pure-Rust MD5 verification against `MD5/fitgirl-bins.md5` before execution.
  - Headless `setup.exe` unpacking under pinned `GE-Proton10-26` (`umu-run` on Linux, native `CreateProcess` on Windows).
  - PE import & `VS_VERSION_INFO` inspection via `pelite` plus Steam Store/CDN `600x900` cover & hero art resolution.
  - Persistent SQLite (`rusqlite` bundled) job state machine for crash-safe recovery.
- **Zero-Overhead CoW Prefixes & Dual-Proton (`tk-platform`)**:
  - Clones `_base_template` prefixes via `reflink-copy` on Btrfs/XFS with `fuse-overlayfs` fallback on Linux ext4.
  - Manages pinned `GE-Proton10-26` (installs) and latest `Proton-CachyOS` (gameplay + FSR 4 flags, with 1-click rollback).
  - Native Rust `user.reg` `[Software\Wine\DllOverrides]` parser/serializer for adding and cleanly removing Wine dependencies (`VC++`, `DirectX`, `Media Foundation`, custom `.exe`/`.msi`/`.dll`).
  - `gamescope` + `mangohud` + FSR 4 launch wrapper assembly and `reflink-copy` build snapshots/rollback.
  - Live game process detection via `sysinfo` and Windows Defender `ExclusionPath` management on Windows.
- **Desktop UI (`tk-ui`)**:
  - Top navigation chrome, persistent bottom status bar (`Recent` popover + live `Downloads` status), 6-column `2:3` cover grid & high-density list view, dockable right `Inspector` / `Activity` panel, FitGirl Pre-Flight Modal, and 2-column Downloads & Infrastructure telemetry view.

## Workspace Structure

```text
telekinesis/
├── crates/
│   ├── tk-core/      # Domain models, SQLite DB, Steam art resolver, FitGirl classifier, PE inspector
│   ├── tk-torrent/   # Embedded librqbit BitTorrent engine and selective file streaming
│   ├── tk-platform/  # Linux (reflink/fuse-overlayfs, dual-Proton, gamescope, MangoHud, FSR 4) & Windows backends
│   └── tk-ui/        # eframe/egui desktop frontend
└── docs/
    ├── architecture.md
    ├── repack-pipeline.md
    └── ui-spec.md
```

## Build & Verification

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --workspace
cargo run -p tk-ui
```

## App Updates

Open **Settings → App Updates** to check for a release, download it, and restart into the verified version. The executable's directory must be writable by your account.

The GitHub repository is private. To enable release checks, store a fine-grained GitHub token with read-only **Contents** access to `triadwoozie/telekinesis` in a file named `github-update-token` in the Telekinesis data directory. This is `~/.local/share/telekinesis/` on Linux by default and `%LOCALAPPDATA%\telekinesis\Telekinesis\data\` on Windows. Keep the file private (`chmod 600` on Linux) and out of the repository.

## Credits & References

Telekinesis draws architectural inspiration, UI patterns, and core capabilities from the following projects:

- **Dōri** (`douri-installer` / `prowave-app`) — Base frameless installer window shell, dark slate palette, high-contrast button treatments, and Phosphor icon font integration.
- **LongshotLauncher** (`https://git.magicbean.dev/MagicBeanDev/LongshotLauncher/` at commit `9b3d202b`) — Launcher layout hierarchy, card density, tabular numeric styling, and onboarding ergonomics.
- **Astryx** (`https://github.com/meta/astryx`) — Surface layering, spacing rhythm, minimal chrome, disclosure idioms, and control state discipline translated into `eframe`/`egui`.
- **Phosphor Icons** (`egui-phosphor`) — Symbolic vector icon font family used across navigation, controls, and status bars.
- **Core Rust Ecosystem**: `eframe` / `egui`, `librqbit`, `pelite`, `sysinfo`, `reflink-copy`, `rusqlite`, `reqwest`, `tokio`, `md-5`, `sha2`, `tar`, `xz2`, `flate2`.
- **Linux Gaming Tooling**: `GE-Proton` (GloriousEggroll), `Proton-CachyOS` (CachyOS), `umu-launcher`, `Gamescope`, `MangoHud`, and `fuse-overlayfs`.

## License

GPL-3.0-or-later
