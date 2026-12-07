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

## 3. Dōri Design Consistency

Telekinesis adapts its visual language from Dōri (`prowave-app` and `douri-installer`):

- **Surfaces**: `#18181a` (window chrome), `#1f1f23` (cards/panels), `#303030` (elevated/hover), `#141518` (recessed canvas).
- **Borders**: Crisp `1px` strokes (`#38383c` / `#343439`).
- **Accents**: `#1269cc` (primary action), `#6d9ac7` (secondary), `#51eefc` (hover focus border / active highlight), `#ffffff` (high-contrast text/primary surface).
- **Geometry**: `4px` maximum corner rounding (`CornerRadius::same(4)`).
- **Icons & Text**: Custom `egui::Painter` Adwaita-style vector icons. No generic AI gradients. Strictly zero emojis anywhere in code, UI strings, or documentation.

## 4. OS Isolation & Build Gates

- Gate Linux-only syscalls and tooling (`nix`, `fuse-overlayfs`, `gamescope`, `umu-run`, `/proc/<pid>/cmdline` inspection) under `#[cfg(target_os = "linux")]`.
- Gate Windows execution (`CreateProcess` / native `.exe` handling) under `#[cfg(target_os = "windows")]`.
- Ensure `cargo check` compiles cleanly for both Linux and Windows targets.
- Before every commit, the following gates must pass with zero warnings:
  1. `cargo fmt --check`
  2. `cargo clippy --all-targets -- -D warnings`
  3. `cargo test`
