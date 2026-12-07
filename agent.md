# Telekinesis Engineering Governance (`agent.md`)

This document defines the non-negotiable architectural, UI, security, and build invariants for **Telekinesis** (`telekinesis`).

## 1. Pure-Rust Mandate

All core subsystems MUST be implemented in pure Rust:

- **BitTorrent**: `librqbit` (with `rust-tls`) for magnet/torrent resolution, selective file streaming, and bandwidth/seeding control. Never shell out to `qbittorrent`, `aria2c`, or `transmission`.
- **PE Metadata & Import Inspection**: `pelite` for reading Windows PE `VS_VERSION_INFO` and import tables (`VCRUNTIME140.dll`, `MSVCP140.dll`, `d3dx9_43.dll`, `XINPUT1_3.dll`, `mfplat.dll`, etc.).
- **System Telemetry & Live Process Detection**: `sysinfo` for RAM capacity heuristics and live game process polling.
- **Copy-on-Write Cloning**: `reflink-copy` for zero-overhead Wine/Proton prefix cloning and game build snapshots on Btrfs/XFS/APFS, falling back to `fuse-overlayfs` on Linux ext4.
- **Persistence**: `rusqlite` with `bundled` SQLite for job recovery, library metadata, prefix dependencies, and build snapshots.
- **Networking & Hashing**: `reqwest` (`rustls-tls`), `md-5`, and `sha2`.
- **Archive Extraction**: `tar`, `xz2`, and `flate2` for `GE-Proton` and `Proton-CachyOS` archives.

Never shell out to Python, `winetricks`, `protontricks`, or external BitTorrent daemons.

## 2. Strict UI Thread Isolation

- Never perform network requests, torrent polling, MD5/SHA-512 hashing, archive extraction, SQLite migrations, or child process spawning inside `eframe::App::update`.
- Run all background work on a dedicated Tokio runtime (`tokio::runtime::Runtime`).
- Communicate between the Tokio backend and `egui` UI exclusively via bounded `tokio::sync::mpsc` / `watch` channels and wake the UI with `egui::Context::request_repaint()`.

## 3. UI Design & Architecture Consistency

Telekinesis's `crates/tk-ui` frontend uses **Dōri's installer (`douri-installer`)** as its frameless window & Phosphor icon base, combined with **LongshotLauncher (`9b3d202b`)** card density and **Astryx** component/spacing discipline, implemented in pure-Rust `eframe`/`egui` (`theme.rs`, `icons.rs`, `widgets.rs`, `view_model.rs`, `backend.rs`, `app.rs`):

- **Surfaces**: `#121214` (deep canvas), `#18181a` (primary surface), `#1f1f24` (elevated inspector/modals/sidebar), `#2a2a30` (interactive pills/controls), `#34343c` (hover & `1px` hairline borders).
- **Accents**: `#1269cc` (primary action), `#6d9ac7` (secondary), `#51eefc` (telemetry & focus highlight), `#ffffff` / `#b4b4bc` / `#7c7c86` (text hierarchy).
- **Geometry**: `4px`–`6px` rounding on cards/buttons/panels; pill rounding (`255px`) reserved for search inputs and status badges.
- **Icons & Text**: Dedicated `crates/tk-ui/src/icons.rs` using `egui::Painter` symbolic vector paths (`1.5px` stroke). No generic AI gradients. Strictly zero emojis anywhere in code, UI strings, or documentation.

## 4. OS Isolation & Build Gates

- Gate Linux-only syscalls and tooling (`nix`, `fuse-overlayfs`, `gamescope`, `umu-run`, `/proc/<pid>/cmdline` inspection) under `#[cfg(target_os = "linux")]`.
- Gate Windows execution (`CreateProcess` / native `.exe` handling) under `#[cfg(target_os = "windows")]`.
- Ensure `cargo check` compiles cleanly for both Linux and Windows targets.
- Before every commit, the following gates must pass with zero warnings:
  1. `cargo fmt --check`
  2. `cargo clippy --all-targets -- -D warnings`
  3. `cargo test`
