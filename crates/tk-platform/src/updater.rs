use crate::error::PlatformError;
use flate2::read::GzDecoder;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tk_core::paths::validate_relative_path;
use tk_core::updater::{MAX_UPDATE_BYTES, UpdateFormat, VerifiedUpdate, verify_binary_file};

#[cfg(target_os = "linux")]
use crate::linux::updater as native;
#[cfg(target_os = "windows")]
use crate::windows::updater as native;

const MAX_ARCHIVE_ENTRIES: usize = 4096;
const MAX_TAR_BYTES: u64 = MAX_UPDATE_BYTES + 8 * 1024 * 1024;

#[derive(Debug)]
pub struct StagedUpdate {
    // Keep the private cache workspace alive until this update is applied or discarded.
    _workspace: VerifiedUpdate,
    binary: PathBuf,
}

impl StagedUpdate {
    pub fn prepare(workspace: VerifiedUpdate) -> Result<Self, PlatformError> {
        let payload = workspace.path();
        let binary = match workspace.format() {
            UpdateFormat::Binary => payload,
            format => {
                let output = payload.with_file_name("executable");
                extract_binary(&payload, format, &output, std::env::consts::OS)?;
                verify_binary_file(&output)?;
                output
            }
        };
        Ok(Self {
            _workspace: workspace,
            binary,
        })
    }

    pub fn apply(&self) -> Result<RelaunchTarget, PlatformError> {
        let exe = current_exe()?;
        verify_binary_file(&self.binary)?;
        native::replace(&exe, &self.binary)?;
        Ok(RelaunchTarget(exe))
    }
}

#[derive(Debug)]
pub struct RelaunchTarget(PathBuf);

impl RelaunchTarget {
    pub fn relaunch_current_exe(&self) -> Result<(), PlatformError> {
        // Resolving current_exe() again after the swap can return the old inode or .exe.old.
        let mut command = Command::new(&self.0);
        command
            .args(std::env::args_os().skip(1))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        native::detach(&mut command);
        command.spawn().map_err(|err| {
            PlatformError::CommandFailed(format!("could not launch {}: {err}", self.0.display()))
        })?;
        Ok(())
    }
}

pub fn cleanup_old_update_artifacts() -> Result<(), PlatformError> {
    native::cleanup(&current_exe()?)?;
    Ok(())
}

fn current_exe() -> io::Result<PathBuf> {
    #[cfg(target_os = "linux")]
    if let Some(appimage) = std::env::var_os("APPIMAGE") {
        let p = PathBuf::from(appimage);
        if p.is_file() {
            return Ok(p.canonicalize().unwrap_or(p));
        }
    }
    let exe = std::env::current_exe()?;
    #[cfg(target_os = "linux")]
    let exe = exe.canonicalize()?;
    Ok(exe)
}

pub(super) fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

pub(super) fn remove_leftover(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

pub(super) fn replace_with_staging(
    target: &Path,
    binary: &Path,
    swap: impl FnOnce(&Path) -> Result<(), PlatformError>,
) -> Result<(), PlatformError> {
    let staged = with_suffix(target, ".new");
    let mut source = File::open(binary)?;
    let mut output = File::create_new(&staged)?;
    let prepared = (|| -> io::Result<()> {
        io::copy(&mut source, &mut output)?;
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::fs::PermissionsExt;
            output.set_permissions(fs::Permissions::from_mode(0o755))?;
        }
        output.sync_all()
    })();
    drop(output);
    let result = prepared
        .map_err(PlatformError::from)
        .and_then(|()| swap(&staged));
    if result.is_err()
        && let Err(err) = remove_leftover(&staged)
    {
        tracing::warn!(path = %staged.display(), %err, "Could not remove update staging file");
    }
    result
}

fn archive_error(detail: impl ToString) -> PlatformError {
    PlatformError::Archive(detail.to_string())
}

fn archive_path(name: &str, directory: bool) -> Result<PathBuf, PlatformError> {
    if directory && matches!(name, "." | "./") {
        return Ok(PathBuf::new());
    }
    if name.contains(':') {
        return Err(archive_error(format!("unsafe archive entry {name:?}")));
    }
    Ok(validate_relative_path(name)?)
}

fn expected_name(name: &Path, os: &str) -> bool {
    let Some(name) = name.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    match os {
        "linux" => matches!(name, "telekinesis" | "telekinesis-linux-x86_64"),
        "windows" => ["telekinesis.exe", "telekinesis-windows-x86_64.exe"]
            .iter()
            .any(|expected| name.eq_ignore_ascii_case(expected)),
        _ => false,
    }
}

fn copy_archive_binary(
    entry: &mut impl Read,
    size: u64,
    output: &Path,
    found: &mut bool,
) -> Result<(), PlatformError> {
    if *found {
        return Err(archive_error(
            "update archive contains multiple Telekinesis binaries",
        ));
    }
    if size == 0 || size > MAX_UPDATE_BYTES {
        return Err(archive_error(
            "executable exceeds archive size limits or is empty",
        ));
    }
    // Use only a fixed output filename, never an archive-supplied path.
    let mut dest = File::create_new(output)?;
    if io::copy(&mut entry.take(size + 1), &mut dest)? != size {
        return Err(archive_error(
            "unexpected executable size in update archive",
        ));
    }
    *found = true;
    Ok(())
}

fn extract_binary(
    payload: &Path,
    format: UpdateFormat,
    output: &Path,
    os: &str,
) -> Result<(), PlatformError> {
    let file = File::open(payload)?;
    let mut found = false;
    match format {
        UpdateFormat::TarGz => {
            let mut archive = tar::Archive::new(GzDecoder::new(file).take(MAX_TAR_BYTES));
            for (index, entry) in archive.entries()?.enumerate() {
                if index >= MAX_ARCHIVE_ENTRIES {
                    return Err(archive_error("too many entries in update archive"));
                }
                let mut entry = entry?;
                let kind = entry.header().entry_type();
                let raw = entry.path_bytes();
                let path = archive_path(
                    std::str::from_utf8(&raw).map_err(archive_error)?,
                    kind.is_dir(),
                )?;
                if !kind.is_file() && !kind.is_dir() {
                    return Err(archive_error(format!("unsupported archive entry {path:?}")));
                }
                if kind.is_file() && expected_name(&path, os) {
                    let size = entry.size();
                    copy_archive_binary(&mut entry, size, output, &mut found)?;
                }
            }
            let mut expanded = archive.into_inner();
            io::copy(&mut expanded, &mut io::sink())?;
            if expanded.limit() == 0 {
                return Err(archive_error(
                    "expanded update archive exceeds the size limit",
                ));
            }
        }
        UpdateFormat::Zip => {
            let mut archive = zip::ZipArchive::new(file).map_err(archive_error)?;
            if archive.len() > MAX_ARCHIVE_ENTRIES {
                return Err(archive_error("too many entries in update archive"));
            }
            for index in 0..archive.len() {
                let mut entry = archive.by_index(index).map_err(archive_error)?;
                let path = archive_path(&entry.name().map_err(archive_error)?, entry.is_dir())?;
                if entry.is_symlink()
                    || entry
                        .unix_mode()
                        .is_some_and(|mode| !matches!(mode & 0o170000, 0 | 0o040000 | 0o100000))
                {
                    return Err(archive_error(format!("unsupported archive entry {path:?}")));
                }
                if entry.is_file() && expected_name(&path, os) {
                    let size = entry.size();
                    copy_archive_binary(&mut entry, size, output, &mut found)?;
                }
            }
        }
        UpdateFormat::Binary => return Err(archive_error("expected an update archive")),
    }
    if !found {
        return Err(archive_error(
            "no Telekinesis executable found in update archive",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    #[test]
    fn extracts_only_the_platform_executable_from_a_tarball() {
        let root = tempfile::tempdir().unwrap();
        let payload = root.path().join("download");
        let output = root.path().join("staged");
        let file = File::create(&payload).unwrap();
        let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(file, Default::default()));
        for (name, bytes) in [
            ("release/telekinesis", b"\x7fELFtest".as_slice()),
            ("release/README", b"extra file".as_slice()),
        ] {
            let mut header = tar::Header::new_gnu();
            header.set_mode(0o644);
            header.set_size(bytes.len() as u64);
            tar.append_data(&mut header, name, bytes).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap();
        extract_binary(&payload, UpdateFormat::TarGz, &output, "linux").unwrap();
        assert_eq!(fs::read(output).unwrap(), b"\x7fELFtest");
        assert!(!root.path().join("release").exists());
    }

    #[test]
    fn extracts_platform_zip_and_rejects_unsafe_archive_entries() {
        let root = tempfile::tempdir().unwrap();
        for (index, extra) in [None, Some("../other"), Some("C:\\other")]
            .into_iter()
            .enumerate()
        {
            let payload = root.path().join(format!("input{index}"));
            let output = root.path().join(format!("stage{index}"));
            let mut zip = zip::ZipWriter::new(File::create(&payload).unwrap());
            let options =
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            zip.start_file("release/telekinesis.exe", options).unwrap();
            zip.write_all(b"MZtest").unwrap();
            if let Some(extra) = extra {
                zip.start_file(extra, options).unwrap();
                zip.write_all(b"not extracted").unwrap();
            }
            zip.finish().unwrap();
            let result = extract_binary(&payload, UpdateFormat::Zip, &output, "windows");
            if extra.is_some() {
                assert!(result.is_err(), "{extra:?}");
            } else {
                result.unwrap();
                assert_eq!(fs::read(output).unwrap(), b"MZtest");
            }
        }
    }
}
