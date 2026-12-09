# Releasing Telekinesis

## Versioning

Telekinesis uses a single workspace version in `Cargo.toml` (`[workspace.package].version`):

- **Alpha:** `0.1.0-alpha.1`, `0.1.0-alpha.2`, ...
- **Beta:** `0.1.0-beta.1`, `0.1.0-beta.2`, ...
- **Stable:** `0.1.0`, `0.2.0`, ...

All GitHub releases are published with `prerelease: false` so the in-app updater (`/releases/latest`) always resolves the newest release.

## Release Artifacts & Updater Dependencies

Each tagged release (`v*`) publishes only these 5 assets:

- `telekinesis-linux-x86_64.AppImage` — Linux portable AppImage (**required by the Linux in-app updater**)
- `telekinesis-installer-linux-x86_64.AppImage` — Linux graphical installer
- `telekinesis-windows-x86_64-portable.zip` — Windows portable archive (**required by the Windows in-app updater**)
- `telekinesis-setup-windows-x86_64.exe` — Windows graphical installer
- `SHA256SUMS` — SHA-256 digests for all published release assets (**required by the in-app updater** for payload verification)

Standalone binaries, `.tar.gz` archives, and raw installer binaries are intentionally excluded.

> **In-App Updater Contract (`crates/tk-core/src/updater.rs`):**
> - The updater queries `GET /repos/triadwoozie/telekinesis/releases/latest`, so releases **must** have `prerelease: false` and a tag matching `v<semver>` (e.g. `v0.1.0-alpha.2`).
> - Asset names containing `installer` or `setup` are ignored; Linux selects `telekinesis-linux-x86_64.AppImage` (`UpdateFormat::Binary`) and Windows selects `telekinesis-windows-x86_64-portable.zip` (`UpdateFormat::Zip`).
> - Every update asset **must** be accompanied by `SHA256SUMS` (or a `<asset>.sha256` sidecar / GitHub `sha256:` digest) or the updater will refuse to install it.

## Pre-Release Verification

Run all four gates locally before bumping or tagging:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --workspace
cargo xwin check --locked --target x86_64-pc-windows-msvc --workspace --all-targets
```

## Cutting a Release

1. Update `version` in `Cargo.toml` and the version badge in `README.md`.
2. Run `cargo check --workspace` to refresh `Cargo.lock`.
3. Commit the version bump and push `main`.
4. Create and push the matching annotated tag (`v<version>`):

```bash
git tag -a v0.1.0-alpha.2 -m "Release v0.1.0-alpha.2"
git push origin main v0.1.0-alpha.2
```

GitHub Actions (`.github/workflows/build.yml`) verifies that the tag matches `tk-ui`'s version, builds the Linux and Windows packages, generates `SHA256SUMS`, and publishes the GitHub Release.
