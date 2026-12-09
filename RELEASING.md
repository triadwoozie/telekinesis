# Releasing Telekinesis

## Versioning

Telekinesis uses a single workspace version in `Cargo.toml` (`[workspace.package].version`):

- **Alpha:** `0.1.0-alpha.1`, `0.1.0-alpha.2`, ...
- **Beta:** `0.1.0-beta.1`, `0.1.0-beta.2`, ...
- **Stable:** `0.1.0`, `0.2.0`, ...

All GitHub releases are published with `prerelease: false` so the in-app updater (`/releases/latest`) always resolves the newest release.

## Release Artifacts

Each tagged release (`v*`) publishes only these 5 assets:

- `telekinesis-linux-x86_64.AppImage` (Linux portable AppImage + in-app update payload)
- `telekinesis-installer-linux-x86_64.AppImage` (Linux graphical installer)
- `telekinesis-windows-x86_64-portable.zip` (Windows portable archive + in-app update payload)
- `telekinesis-setup-windows-x86_64.exe` (Windows graphical installer)
- `SHA256SUMS` (SHA-256 digests for all published release assets)

Standalone binaries, `.tar.gz` archives, and raw installer binaries are intentionally excluded.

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
