<div align="center">

<img src="icons/3.svg" alt="Telekinesis" width="112">

<h1>Telekinesis</h1>

<p><b>A desktop game launcher and repack installer for Linux and Windows.</b></p>

<p>
  <img src="https://img.shields.io/badge/Platform-Linux%20%7C%20Windows-1e1f22?style=flat-square&labelColor=161618&color=c99a26" alt="Platform: Linux | Windows">
  <img src="https://img.shields.io/badge/Version-v0.1.0--alpha.3-1e1f22?style=flat-square&labelColor=161618&color=2e3036" alt="Version: v0.1.0-alpha.3">
  <img src="https://img.shields.io/badge/Language-Rust-1e1f22?style=flat-square&labelColor=161618&color=c99a26" alt="Language: Rust">
</p>

<p align="center">
  <a href="https://github.com/triadwoozie/telekinesis/releases/latest">
    <img src="https://img.shields.io/badge/Download-Latest%20Release-c99a26?style=for-the-badge&logo=github&logoColor=141416" alt="Download Latest Release">
  </a>
</p>

<p>
  <a href="#what-you-can-use-it-for">What You Can Use It For</a> &middot;
  <a href="#quick-start">Quick Start</a> &middot;
  <a href="#technical-architecture">Technical Architecture</a> &middot;
  <a href="#building-from-source">Building From Source</a> &middot;
  <a href="#attributions">Attributions</a>
</p>

</div>

Telekinesis brings your games into one library and handles the entire repack installation flow from start to finish — downloading, verifying files, unpacking, and setting up the game so you can play without juggling separate tools or cleaning up leftover installer folders manually.

![Telekinesis Library Grid](docs/screenshots/library.png)

<table>
  <tr>
    <td><img src="docs/screenshots/storage.png" alt="Telekinesis Storage & Proton Runners"></td>
    <td><img src="docs/screenshots/settings.png" alt="Telekinesis Settings"></td>
  </tr>
  <tr>
    <td align="center">Storage &amp; Proton Runners</td>
    <td align="center">Settings &amp; Repack Preferences</td>
  </tr>
</table>

> **Cover Art Copyright Notice:** All game titles, logos, and cover artwork shown in the screenshots above are trademarks and copyrights of their respective publishers and developers (including Rockstar Games, Sony Interactive Entertainment / Sucker Punch Productions / Santa Monica Studio, CD PROJEKT RED, Bandai Namco / FromSoftware, Larian Studios, Activision, Team Cherry, Supergiant Games, and Capcom). They are fetched dynamically at runtime for personal library display and shown here strictly for illustration.

## What You Can Use It For

- **Installing Repacks Without the Hassle:** Paste a magnet link or open a `.torrent` file, pick only the language packs and bonus content you want, and see upfront how much drive space setup will use during installation versus after cleanup.
- **Keeping One Unified Game Library:** Organize repacks, installed Steam games, and standalone local game folders side by side in a customizable poster grid or list view with favorites, search, sorting, and automatic cover art.
- **One-Click Play on Linux and Windows:** Automatically detects Proton runners on Linux, sets up an isolated environment per game, and skips redundant Windows-only redistributables like DirectX.
- **Tracking Playtime and Achievements:** Logs session playtime, reads unlocked achievements from local save files, and lets you stop a running game or edit launch options anytime.
- **Managing Disk Space Safely:** Paused or canceled downloads stay cached so you can resume later without starting over, temporary installer files are deleted automatically after setup finishes, and removing a game lets you choose between removing only the library entry or deleting the game folder.
- **Built-In Updates:** Checks for new Telekinesis releases inside Settings and updates the app in place.

## Quick Start

1. **Launch Telekinesis:** Open the app to land directly in your Library.
2. **Add a Game:** Click **Add a Game** in the top-right header to install a **Repack** from a magnet link or `.torrent` file, import an installed **Steam Game**, or add a **Local Game** folder or executable.
3. **Play:** Click any game card to open its Inspector, review launch options, executable path, or Proton settings, and click **Play** to start.

---

## Technical Architecture

```text
crates/
├── tk-core       Core models, SQLite persistence, FitGirl classifier, MD5/SHA-256 verification, Steam/Lutris import, PE inspection, achievement scanner, self-updater
├── tk-torrent    Pure-Rust BitTorrent engine (librqbit + rustls) with selective file streaming, resume, and bandwidth/seeding control
├── tk-platform   OS-isolated execution: Linux Proton/umu-run/LinUwUx/systemd-inhibit, Windows Job Objects/Defender/SetThreadExecutionState, atomic self-replace
└── tk-ui         Pure-Rust egui/eframe frontend with strict Tokio backend channel isolation, async SVG/image decoding, and live telemetry
```

- **Pure-Rust Repack Pipeline:** Classifies FitGirl selective voice/text packs and optional archives against user language preferences (`tk-core::classifier`), verifies `fitgirl-bins.md5` manifests incrementally (`tk-core::hash`), applies RAM-scaled installer caps (`Auto (2 GB)` / `2 GB` / `4 GB` / `Uncapped`), and ranks unpacked executables via `pelite` PE inspection and newly created `.lnk` shortcut targets (`tk-core::detect`).
- **Linux Integration:** Discovers `GE-Proton` and `Proton-CachyOS` runners (`tk-platform::runners`), provisions per-game isolated prefixes via Copy-on-Write reflinks or `fuse-overlayfs` (`umu-run`), detects and patches `LinUwUx` CPUID workarounds (`tk-core::linuwux`), and prevents sleep during active installs via `systemd-inhibit`.
- **Windows Integration:** Prevents display/system sleep with `SetThreadExecutionState`, tracks child process trees in Win32 Job Objects (`TerminateJobObject`), manages scoped Windows Defender exclusions via elevated helper (`tk-platform::defender`), and performs atomic `.exe` -> `.exe.old` self-replacement on update.
- **Canonical Path-Safety Guards:** Every deletion target (`remove_game_entry_only`, `safe_delete_managed_dir`, staging cleanup) is canonicalized and verified against managed root boundaries before touching disk.

## Building From Source

### Prerequisites

- **Rust:** Stable toolchain (`rustup toolchain install stable`)
- **Linux System Libraries:** `pkg-config`, OpenSSL, GTK3, `libxkbcommon`, Wayland, and ALSA development headers:
  ```bash
  # Fedora / Nobara
  sudo dnf install -y pkgconf-pkg-config openssl-devel gtk3-devel libxkbcommon-devel wayland-devel alsa-lib-devel

  # Debian / Ubuntu
  sudo apt-get update && sudo apt-get install -y pkg-config libssl-dev libgtk-3-dev libxkbcommon-dev libwayland-dev libasound2-dev
  ```
- **Windows Cross-Compilation (Optional, on Linux):** [`cargo-xwin`](https://github.com/rust-cross/cargo-xwin) with `x86_64-pc-windows-msvc` target.

### Commands

```bash
# Run in development
cargo run -p tk-ui

# Build release binary
cargo build --release -p tk-ui

# Verification gates
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --workspace
cargo xwin check --target x86_64-pc-windows-msvc --workspace --all-targets
```

## Attributions

- **FitGirl Repacks:** Selective/optional archive naming conventions (`fg-selective-*.bin`, `fg-optional-*.bin`) and `fitgirl-bins.md5` verification manifest layout.
- **Valve, WineHQ, DXVK & VKD3D-Proton:** Windows compatibility layer, Direct3D translation, and Steam store/library metadata conventions (`libraryfolders.vdf`, `appmanifest_*.acf`).
- **GloriousEggroll (`GE-Proton`), CachyOS (`Proton-CachyOS`) & Open Wine Components (`umu-launcher`):** Proton runtime distributions and unified game launcher bridge.
- **Goldberg Steam Emulator / `gbe_fork` & Community Steam Emulators:** Local achievement save schemas (`achievements.json`, `achievements.ini`) supported by the achievement scanner.
- **SteamGridDB & Steam Store Assets:** Vertical `600x900` poster and hero banner artwork conventions. Game artwork remains the intellectual property of its respective publishers and copyright holders.
- **Upstream Rust Crates:** [`egui` / `eframe`](https://github.com/emilk/egui), [`librqbit`](https://github.com/ikatson/rqbit), [`tokio`](https://tokio.rs), [`rusqlite`](https://github.com/rusqlite/rusqlite), [`resvg`](https://github.com/linebender/resvg), [`pelite`](https://github.com/CasualX/pelite), and [`rfd`](https://github.com/PolyMeilex/rfd).
