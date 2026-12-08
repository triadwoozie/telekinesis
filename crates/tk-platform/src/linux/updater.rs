use crate::error::PlatformError;
use crate::updater::{remove_leftover, replace_with_staging, with_suffix};
use std::fs;
use std::io;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;

pub(crate) fn replace(exe: &Path, binary: &Path) -> Result<(), PlatformError> {
    replace_with_staging(exe, binary, |staged| {
        fs::rename(staged, exe)?;
        Ok(())
    })
}

pub(crate) fn cleanup(exe: &Path) -> io::Result<()> {
    remove_leftover(&with_suffix(exe, ".new"))
}

pub(crate) fn detach(command: &mut Command) {
    // setsid is async-signal-safe and keeps the replacement independent of this terminal.
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn replaces_executable_atomically_without_following_a_staging_symlink() {
        let root = tempfile::tempdir().unwrap();
        let exe = root.path().join("app");
        let binary = root.path().join("verified");
        fs::write(&exe, b"old").unwrap();
        fs::write(&binary, b"new").unwrap();
        let mut old = fs::File::open(&exe).unwrap();
        let staging = with_suffix(&exe, ".new");
        symlink(&exe, &staging).unwrap();
        assert!(replace(&exe, &binary).is_err());
        assert_eq!(fs::read(&exe).unwrap(), b"old");
        cleanup(&exe).unwrap();

        replace(&exe, &binary).unwrap();
        assert_eq!(fs::read(&exe).unwrap(), b"new");
        assert_eq!(
            fs::metadata(&exe).unwrap().permissions().mode() & 0o777,
            0o755
        );
        let mut old_bytes = Vec::new();
        old.read_to_end(&mut old_bytes).unwrap();
        assert_eq!(old_bytes, b"old");
        assert!(!staging.exists());
    }
}
