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
