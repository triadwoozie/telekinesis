use crate::error::PlatformError;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_CANCELLED, ERROR_SHARING_VIOLATION, GetLastError, HANDLE, S_FALSE, S_OK,
};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_UNICODE_ENVIRONMENT, CreateProcessW, GetCurrentProcess,
    GetExitCodeProcess, INFINITE, OpenProcessToken, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION,
    STARTUPINFOW, WaitForSingleObject,
};
use windows::Win32::UI::Shell::{
    SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{PCWSTR, PWSTR};

fn to_wide_null(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

fn quote_win32_arg(arg: &str) -> String {
    if arg.is_empty() || arg.contains([' ', '\t', '"']) {
        let mut out = String::from("\"");
        let mut backslashes = 0usize;
        for ch in arg.chars() {
            if ch == '\\' {
                backslashes += 1;
            } else if ch == '"' {
                out.push_str(&"\\".repeat(backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            } else {
                out.push_str(&"\\".repeat(backslashes));
                backslashes = 0;
                out.push(ch);
            }
        }
        out.push_str(&"\\".repeat(backslashes * 2));
        out.push('"');
        out
    } else {
        arg.to_string()
    }
}

fn build_env_block(envs: &[(String, String)]) -> Option<Vec<u16>> {
    if envs.is_empty() {
        return None;
    }
    let mut merged: std::collections::BTreeMap<String, String> = std::env::vars().collect();
    for (k, v) in envs {
        merged.insert(k.clone(), v.clone());
    }
    let mut block = Vec::new();
    for (k, v) in merged {
        let entry = format!("{k}={v}");
        block.extend(OsStr::new(&entry).encode_wide());
        block.push(0);
    }
    block.push(0);
    Some(block)
}

/// Spawns a Windows process directly via Win32 `CreateProcessW`.
/// When `wait` is true, waits for completion and returns an error on non-zero exit code;
/// otherwise returns the spawned process ID immediately.
pub fn spawn_win32_process(
    program: &Path,
    args: &[String],
    working_dir: &Path,
    envs: &[(String, String)],
    wait: bool,
    hide_window: bool,
) -> Result<u32, PlatformError> {
    let mut cmd_parts = vec![quote_win32_arg(&program.to_string_lossy())];
    for a in args {
        cmd_parts.push(quote_win32_arg(a));
    }
    let cmd_line = cmd_parts.join(" ");
    let mut cmd_wide = to_wide_null(OsStr::new(&cmd_line));
    let dir_wide = to_wide_null(working_dir.as_os_str());
    let env_block = build_env_block(envs);

    let mut flags = PROCESS_CREATION_FLAGS(0);
    if hide_window {
        flags |= CREATE_NO_WINDOW;
    }
    if env_block.is_some() {
        flags |= CREATE_UNICODE_ENVIRONMENT;
    }

    let si = STARTUPINFOW {
        cb: std::mem::size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut pi = PROCESS_INFORMATION::default();

    unsafe {
        CreateProcessW(
            PCWSTR::null(),
            Some(PWSTR(cmd_wide.as_mut_ptr())),
            None,
            None,
            false,
            flags,
            env_block.as_ref().map(|b| b.as_ptr() as *const _),
            PCWSTR(dir_wide.as_ptr()),
            &si,
            &mut pi,
        )
        .map_err(|e| PlatformError::CommandFailed(format!("CreateProcessW failed: {e}")))?;

        let pid = pi.dwProcessId;
        let _ = CloseHandle(pi.hThread);

        if wait {
            WaitForSingleObject(pi.hProcess, INFINITE);
            let mut exit_code = 0u32;
            let _ = GetExitCodeProcess(pi.hProcess, &mut exit_code);
            let _ = CloseHandle(pi.hProcess);
            if exit_code != 0 {
                return Err(PlatformError::CommandFailed(format!(
                    "{} exited with code {exit_code}",
                    program.display()
                )));
            }
        } else {
            let _ = CloseHandle(pi.hProcess);
        }

        Ok(pid)
    }
}

struct ComStaGuard {
    should_uninit: bool,
}

impl ComStaGuard {
    fn init() -> Self {
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        Self {
            should_uninit: hr == S_OK || hr == S_FALSE,
        }
    }
}

impl Drop for ComStaGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe { CoUninitialize() };
        }
    }
}

fn is_current_process_elevated() -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut ret_len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some((&raw mut elevation).cast()),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elevation.TokenIsElevated != 0
    }
}

/// Launches `program` (such as FitGirl / Inno Setup `setup.exe`) with Windows UAC elevation
/// via `ShellExecuteExW` (`lpVerb = "runas"`, `SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC`),
/// or directly via `CreateProcessW` if the current process is already elevated, waits for
/// completion, closes `hProcess`, and returns an error on UAC cancellation or non-zero exit code.
pub fn run_elevated_setup_and_wait(
    program: &Path,
    args: &[String],
    working_dir: &Path,
) -> Result<(), PlatformError> {
    const MAX_ATTEMPTS: usize = 6;
    let _com_guard = ComStaGuard::init();

    if is_current_process_elevated() {
        for attempt in 0..MAX_ATTEMPTS {
            match spawn_win32_process(program, args, working_dir, &[], true, true) {
                Ok(_) => return Ok(()),
                Err(err) if attempt + 1 < MAX_ATTEMPTS => {
                    let is_sharing_violation = unsafe { GetLastError() } == ERROR_SHARING_VIOLATION
                        || matches!(
                            &err,
                            PlatformError::CommandFailed(m)
                                if m.contains("0x80070020") || m.contains("os error 32")
                        );
                    if is_sharing_violation {
                        std::thread::sleep(std::time::Duration::from_millis(300));
                        continue;
                    }
                    return Err(err);
                }
                Err(err) => return Err(err),
            }
        }
        unreachable!("elevated direct spawn loop always returns");
    }

    let verb_wide = to_wide_null(OsStr::new("runas"));
    let file_wide = to_wide_null(program.as_os_str());
    let params_str: String = args
        .iter()
        .map(|a| quote_win32_arg(a))
        .collect::<Vec<_>>()
        .join(" ");
    let params_wide = to_wide_null(OsStr::new(&params_str));
    let dir_wide = to_wide_null(working_dir.as_os_str());

    for attempt in 0..MAX_ATTEMPTS {
        let mut sei = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
            lpVerb: PCWSTR(verb_wide.as_ptr()),
            lpFile: PCWSTR(file_wide.as_ptr()),
            lpParameters: if args.is_empty() {
                PCWSTR::null()
            } else {
                PCWSTR(params_wide.as_ptr())
            },
            lpDirectory: PCWSTR(dir_wide.as_ptr()),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };

        unsafe {
            if let Err(err) = ShellExecuteExW(&mut sei) {
                let last_err = GetLastError();
                if last_err == ERROR_CANCELLED {
                    return Err(PlatformError::CommandFailed(
                        "UAC elevation was cancelled by the user".to_string(),
                    ));
                }
                let is_sharing_violation =
                    last_err == ERROR_SHARING_VIOLATION || err.code().0 as u32 == 0x8007_0020;
                if is_sharing_violation && attempt + 1 < MAX_ATTEMPTS {
                    std::thread::sleep(std::time::Duration::from_millis(300));
                    continue;
                }
                return Err(PlatformError::CommandFailed(format!(
                    "ShellExecuteExW failed: {err}"
                )));
            }

            if sei.hProcess.is_invalid() {
                return Err(PlatformError::CommandFailed(
                    "ShellExecuteExW succeeded without returning a process handle".to_string(),
                ));
            }

            WaitForSingleObject(sei.hProcess, INFINITE);
            let mut exit_code = 0u32;
            let _ = GetExitCodeProcess(sei.hProcess, &mut exit_code);
            let _ = CloseHandle(sei.hProcess);

            if exit_code != 0 {
                return Err(PlatformError::CommandFailed(format!(
                    "{} exited with code {exit_code}",
                    program.display()
                )));
            }
            return Ok(());
        }
    }

    unreachable!("run_elevated_setup_and_wait loop always returns")
}
