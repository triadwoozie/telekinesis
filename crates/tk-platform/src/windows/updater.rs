use crate::error::PlatformError;
use crate::updater::{remove_leftover, replace_with_staging, with_suffix};
use std::fs;
use std::io;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};
use windows::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, DETACHED_PROCESS};

pub(crate) fn replace(exe: &Path, binary: &Path) -> Result<(), PlatformError> {
    replace_with_staging(exe, binary, |staged| swap(exe, staged))
}

fn swap(exe: &Path, staged: &Path) -> Result<(), PlatformError> {
    let old = with_suffix(exe, ".old");
    remove_leftover(&old)?;
    fs::rename(exe, &old)?;
    if let Err(err) = fs::rename(staged, exe) {
        return match fs::rename(&old, exe) {
            Ok(()) => Err(err.into()),
            Err(rollback) => Err(PlatformError::CommandFailed(format!(
                "could not place update: {err}; could not restore {}: {rollback}",
                old.display()
            ))),
        };
    }
    Ok(())
}

pub(crate) fn cleanup(exe: &Path) -> io::Result<()> {
    let staged = remove_leftover(&with_suffix(exe, ".new"));
    let old = with_suffix(exe, ".old");
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match remove_leftover(&old) {
            // The previous instance may still be closing on relaunch.
            Err(err) if matches!(err.raw_os_error(), Some(5 | 32)) && Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(250));
            }
            result => return staged.and(result),
        }
    }
}

pub(crate) fn detach(command: &mut Command) {
    command.creation_flags(DETACHED_PROCESS.0 | CREATE_NEW_PROCESS_GROUP.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restores_the_executable_after_a_failed_swap_and_cleans_its_own_backup() {
        let root = tempfile::tempdir().unwrap();
        let exe = root.path().join("telekinesis.exe");
        let unrelated = root.path().join("other.exe.old");
        let binary = root.path().join("verified");
        let staged = with_suffix(&exe, ".new");
        let old = with_suffix(&exe, ".old");
        fs::write(&exe, b"old").unwrap();
        fs::write(&unrelated, b"untouched").unwrap();
        fs::write(&binary, b"new").unwrap();

        assert!(swap(&exe, &staged).is_err());
        assert_eq!(fs::read(&exe).unwrap(), b"old");
        assert!(!old.exists());

        replace(&exe, &binary).unwrap();
        assert_eq!(fs::read(&exe).unwrap(), b"new");
        assert_eq!(fs::read(&old).unwrap(), b"old");
        cleanup(&exe).unwrap();
        assert!(!old.exists());
        assert!(!staged.exists());
        assert!(unrelated.exists());
    }
}
