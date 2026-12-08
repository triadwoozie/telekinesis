# Telekinesis Security Policy (`security.md`)

## 1. Path Traversal & Zip-Slip Defense

- Every relative path inside `.torrent` file lists and `.tar.xz`/`.tar.gz`/`.zip` Proton archives MUST be canonicalized and validated before creating any directory or file on disk.
- Reject any path containing `..` (`Component::ParentDir`), root prefixes (`Component::RootDir`, `Component::Prefix`), or null bytes.
- Verify that the resolved destination path remains strictly inside Telekinesis's designated `staging/` or `runners/` root directory. Reject symlink escapes.

## 2. Mandatory Pre-Execution Integrity Checks

- Before executing `setup.exe` under Wine/Proton (or natively on Windows), verify `MD5/fitgirl-bins.md5` using multi-threaded pure-Rust `md-5` hashing. Abort and surface an error if any bin file fails verification.
- Verify SHA-512 checksums (`sha2::Sha512`) on all downloaded `GE-Proton` and `Proton-CachyOS` archives before extraction.

## 3. Scoped Cleanup Guard

- Recursive directory deletion (`std::fs::remove_dir_all`) is strictly restricted to canonicalized paths verified to be strict descendants of Telekinesis's managed `staging/`, `prefixes/`, or `builds/` directories.
- Never traverse `dosdevices/z:` or follow external symlinks during prefix cleanup or uninstall operations.

## 4. Safe Registry & Environment Handling

- Mutate Wine `user.reg` (`[Software\\Wine\\DllOverrides]`) exclusively through a native Rust parser/serializer without shell interpolation or `reg.exe` command injection.
- Pass `MANGOHUD_CONFIG`, `PROTON_FSR4_UPGRADE`, `PROTON_FSR4_RDNA3_UPGRADE`, `PROTON_FSR4_INDICATOR`, `PROTON_MLFG_UPGRADE`, and `WINEPREFIX` exclusively via `std::process::Command::envs`.

## 5. Opt-In Seeding Default

- BitTorrent upload/seeding is disabled by default (`opt_in_seeding = false`).
- Upon reaching 100% completion of selected torrent pieces, upload/seeding stops immediately unless the user has explicitly enabled seeding globally or per-torrent.


## Windows Defender Pre-Install Consent & UAC Policy

- **Unprivileged by Default:** `telekinesis.exe` always runs as a standard unprivileged user and never requests UAC elevation on startup, background polling, or post-unpack cleanup.
- **Pre-Install Consent & Path Disclosure:** Before starting a repack install on Windows (unless set to `Never Ask (Manual Only)` in Settings), Telekinesis displays the exact canonical **Temporary Staging Directory** and **Target Game Directory** to be excluded, explains why they prevent `MsMpEng.exe` throttling and false-positive quarantines, and asks for explicit confirmation.
- **Single-Prompt UAC:** Clicking **Allow & Continue** invokes `ShellExecuteExW(..., "runas", ...)` once to execute `telekinesis.exe --elevated-defender add-paths <staging_path> <game_path>`. Clicking **Skip** or declining UAC (`ERROR_CANCELLED`) starts the install immediately as a standard user.
- **Path Scope Validator:** `validate_defender_exclusion_path` rejects drive roots (`C:\`, `D:\`), `%USERPROFILE%`, `Downloads`, `Desktop`, `%TEMP%`, `C:\Windows`, and `C:\Program Files*` roots, permitting only specific game folders, job-scoped staging subdirectories, and Telekinesis's own data directory. All exclusions added by Telekinesis are recorded in SQLite `defender_exclusions` for auditing and removal.

## Linux `LinUwUx.so` & `pkexec` Consent Boundaries

- **Userspace First:** Hypervisor/CPUID-faulting repacks run on standard `Proton-CachyOS` / `GE-Proton10-26` using `brcly/linuwux-runtime` (`~/.local/share/telekinesis/runtimes/linuwux/LinUwUx.so`) injected via `LD_PRELOAD`.
- **Non-Destructive `.ini` Patching:** Any `DenuvOwO.ini` or `Reflex.ini` found in a game directory is backed up to `<file>.bak` (if not already present) before rewriting `AutoLoad`/`AutoLoadHV` to `false`.
- **Consent-Gated `pkexec`:** Telekinesis never runs `pkexec` or `sudo` automatically in the background. Bootloader `clearcpuid=umip` changes require the user to inspect the exact command and click **Apply & Reboot Later**; optional DKMS `cpuid_fault_emulation` swapping (`manage_dkms_module`) is opt-in per game and restores `kvm` / `kvm_amd` on process exit.

## Quick Delete, Cancel Cleanup & Path Safety (`tk-core/src/cleanup.rs`)

- **Ownership Tracking (`InstallOrigin`):** Every game in SQLite records `InstallOrigin::Managed` (installed by Telekinesis) or `InstallOrigin::Imported` (Lutris, folder scan, or Windows `C:\Games` / Start Menu import).
- **Quick Delete Safeguard:** `Managed` games delete their game folder, staging directory, snapshots, shortcuts, and Telekinesis-owned prefix. `Imported` games only remove the library entry unless the user explicitly checks `Also delete game files from disk`.
- **Path Safety Guard (`validate_safe_delete_path`):** Canonicalizes candidate paths before any recursive deletion and rejects `/`, drive roots (`C:\`), `/home`, `%USERPROFILE%`, `C:\Games` root, `~/Games` root, and OS system directories. Only strict child subdirectories under managed roots are permitted.
- **Complete Cancel Cleanup:** Cancelling an active job terminates any spawned `setup.exe` process tree, deletes the torrent and partial files from `librqbit`, wipes `staging/<job_id>/` and any newly created install/prefix directory, and removes owned `defender_exclusions` and `install_jobs` rows.
