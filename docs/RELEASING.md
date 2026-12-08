# Releasing Telekinesis

This guide documents the alpha versioning scheme, release checklist, package artifacts, and GitHub Release template for Telekinesis.

## 1. Versioning Scheme

Telekinesis uses SemVer pre-release tags for alpha builds (`0.1.0-alpha.N`, starting at `0.1.0-alpha.1`):

- **Tag format:** `v0.1.0-alpha.N` (must match `[workspace.package].version` in root `Cargo.toml`).
- **Pre-release comparison:** Telekinesis's built-in updater (`tk_core::updater`) compares SemVer tags cleanly across `alpha.1` -> `alpha.2` -> `0.1.0`.

## 2. Pre-Release Verification

Run all local gates before tagging:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --workspace
cargo xwin clippy --locked --target x86_64-pc-windows-msvc --workspace --all-targets -- -D warnings
```

## 3. Release Artifacts (Built by GitHub Actions)

Pushing a `v*` tag triggers `.github/workflows/build.yml` to build and publish:

| Platform | Artifact | Kind |
| --- | --- | --- |
| Linux (x86_64) | `telekinesis-linux-x86_64` | Standalone binary |
| Linux (x86_64) | `telekinesis-linux-x86_64.tar.gz` | Portable archive |
| Linux (x86_64) | `telekinesis-linux-x86_64.AppImage` | Portable AppImage |
| Linux (x86_64) | `telekinesis-installer-linux-x86_64` | Guided GUI installer |
| Linux (x86_64) | `telekinesis-installer-linux-x86_64.AppImage` | Guided GUI installer (AppImage) |
| Windows (x86_64) | `telekinesis-windows-x86_64.exe` | Standalone executable |
| Windows (x86_64) | `telekinesis-windows-x86_64-portable.zip` | Portable zip |
| Windows (x86_64) | `telekinesis-setup-windows-x86_64.exe` | Guided GUI installer |
| All | `SHA256SUMS` | SHA-256 checksums for all artifacts |

## 4. Tag & Publish

```bash
git tag -a "v0.1.0-alpha.1" -m "Telekinesis v0.1.0-alpha.1"
git push origin main
git push origin "v0.1.0-alpha.1"
```

## 5. GitHub Release Notes Template

```markdown
### Telekinesis v<VERSION>

Welcome to Telekinesis v<VERSION>, a pure-Rust desktop game launcher and FitGirl repack installer for Linux and Windows.

#### Downloads & Release Packages

| Platform | Package | Description |
| --- | --- | --- |
| Linux (x86_64) | `telekinesis-installer-linux-x86_64.AppImage` | Guided installer AppImage (sets up `~/.local/share/telekinesis`, desktop entry, and icon) |
| Linux (x86_64) | `telekinesis-installer-linux-x86_64` | Guided installer binary |
| Linux (x86_64) | `telekinesis-linux-x86_64.AppImage` | Portable Linux AppImage |
| Linux (x86_64) | `telekinesis-linux-x86_64.tar.gz` | Portable Linux archive |
| Windows (x86_64) | `telekinesis-setup-windows-x86_64.exe` | Guided installer (sets up `%LOCALAPPDATA%\Programs\Telekinesis` and shortcuts) |
| Windows (x86_64) | `telekinesis-windows-x86_64-portable.zip` | Portable Windows archive |
| Checksums | `SHA256SUMS` | SHA-256 checksums for all release artifacts |

#### What's New
- Standardized `Games/Titles` and `Games/Prefixes` directory layout.
- Uninstall (Keep Saves & Metadata) with cached `.torrent` payloads and single-click reinstall.
- Pure-Rust Steam library import, editable executable/working directory, automatic repack executable ranking, and process-tree game termination.
- In-app self-updater with SHA-256 verification.

> **Windows SmartScreen Notice:** Alpha Windows binaries are not Authenticode-signed yet. If Windows SmartScreen displays *"Windows protected your PC"*, click **More info** -> **Run anyway**.

Licensed under the GNU General Public License v3.0 or later.
```
