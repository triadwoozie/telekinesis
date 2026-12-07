# FitGirl Repack Pipeline

## 1. Archive Taxonomy

`tk-core::classifier` classifies every file in a resolved `.torrent` tree into three categories:

- **CoreRequired**: `setup.exe`, `fg-01.bin` .. `fg-99.bin`, `QuickSFV.exe`, `MD5/fitgirl-bins.md5` (always selected, locked).
- **Language** (`fg-selective-<lang>.bin`): Auto-checked if `<lang>` matches `settings.preferred_languages` (default `["english"]`).
- **Optional** (`fg-optional-<pack>.bin`): Unchecked by default (e.g., bonus OST, 4K videos, credits).

## 2. Automatic RAM Cap Heuristic

`sysinfo::System` inspects `total_memory()` and `available_memory()`:

- Automatically selects **2 GB** limit whenever `total_memory <= 16 GiB` or `available_memory < 10 GiB` so 32-bit `unarc.dll` stays within its 4 GiB address space and avoids swap thrashing.
- User override dropdown in the pre-flight modal: `Auto (2 GB)`, `2 GB`, `4 GB`, `Uncapped`.

## 3. Unattended Execution & Verification

1. **Download**: `tk-torrent` streams only selected file indices via `librqbit` and halts upload at 100% unless opt-in seeding is enabled.
2. **Pre-Execution Verify**: Multi-threaded pure-Rust MD5 verification checks `MD5/fitgirl-bins.md5` before any Wine/Proton invocation.
3. **Headless Unpack**: `setup.exe /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /DIR="<target>"` runs under `GE-Proton10-26` (`umu-run` on Linux; native `CreateProcess` on Windows).
4. **Post-Unpack Verify & Cleanup**: Checks `_Redist/fitgirl.md5` if present and removes `staging/<job_id>/` via the scoped cleanup guard when `auto_cleanup` is enabled and seeding is off.

## 4. PE Import Scanning & Native Dependency Lifecycle

- `pelite` inspects the primary game executable's PE import table for known runtime DLLs (`VCRUNTIME140.dll`, `MSVCP140.dll`, `d3dx9_43.dll`, `XINPUT1_3.dll`, `mfplat.dll`, etc.).
- Required runtimes from `_Redist/` or curated offline packages are installed silently (`msiexec /i ... /qn` or silent `.exe` flags) and native `user.reg` `[Software\\Wine\\DllOverrides]` entries are applied without shell scripts or `winetricks`.
- Each installed dependency is recorded in `prefix_dependencies` with its MSI Product GUID or exact file paths and `user.reg` keys, enabling clean 1-click removal (`msiexec /x {GUID} /qn`, file deletion, `user.reg` key removal, and `wineboot -u`).
