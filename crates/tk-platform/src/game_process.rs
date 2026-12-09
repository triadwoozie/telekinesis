use crate::error::PlatformError;
use crate::launch::LaunchPlan;
use std::path::Path;
#[cfg(target_os = "linux")]
use std::path::PathBuf;
use std::process::Child;

#[derive(Debug, Clone)]
pub struct RunningGameHandle {
    pub pid: u32,
    #[cfg(target_os = "linux")]
    pub pgid: i32,
    #[cfg(target_os = "linux")]
    pub prefix_path: Option<PathBuf>,
    #[cfg(target_os = "linux")]
    pub runner_dir: Option<PathBuf>,
    #[cfg(target_os = "windows")]
    pub job_handle: isize,
}

/// Spawns a game process inside an isolated process group (Linux) or Win32 Job Object (Windows)
/// so the entire process tree can be terminated cleanly when stopping the game.
pub fn spawn_managed_game_process(
    plan: &LaunchPlan,
    prefix_path: Option<&Path>,
    runner_dir: Option<&Path>,
) -> Result<(RunningGameHandle, Child), PlatformError> {
    let prog_path = Path::new(&plan.program);
    if (cfg!(target_os = "windows") || prog_path.is_absolute()) && !prog_path.is_file() {
        return Err(PlatformError::CommandFailed(format!(
            "Executable not found: {}",
            prog_path.display()
        )));
    }

    let mut cmd = std::process::Command::new(&plan.program);
    cmd.args(&plan.args);
    if !plan.working_dir.as_os_str().is_empty() && plan.working_dir.exists() {
        cmd.current_dir(&plan.working_dir);
    }
    for (k, v) in &plan.envs {
        cmd.env(k, v);
    }

    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        unsafe {
            cmd.pre_exec(|| {
                libc::setpgid(0, 0);
                Ok(())
            });
        }
        let child = cmd.spawn()?;
        let pid = child.id();
        let pgid = pid as i32;
        let _ = (prefix_path, runner_dir);
        let handle = RunningGameHandle {
            pid,
            pgid,
            prefix_path: prefix_path.map(Path::to_path_buf),
            runner_dir: runner_dir.map(Path::to_path_buf),
        };
        Ok((handle, child))
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::Foundation::{CloseHandle, HANDLE};
        use windows::Win32::System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW};

        let _ = (prefix_path, runner_dir);
        let child = cmd.spawn()?;
        let pid = child.id();
        let mut job_raw: isize = 0;
        unsafe {
            if let Ok(job) = CreateJobObjectW(None, None) {
                let proc_handle = HANDLE(child.as_raw_handle());
                if AssignProcessToJobObject(job, proc_handle).is_ok() {
                    job_raw = job.0 as isize;
                } else {
                    let _ = CloseHandle(job);
                }
            }
        }
        let handle = RunningGameHandle {
            pid,
            job_handle: job_raw,
        };
        Ok((handle, child))
    }
}

/// Stops a running game process tree cleanly:
/// - Linux: sends `SIGTERM` to `-pgid`, runs `WINEPREFIX=<prefix> wineserver -k` if applicable,
///   and escalates to `SIGKILL` after 1.5s if any process in the group remains.
/// - Windows: terminates the Win32 Job Object (`TerminateJobObject`) or falls back to `TerminateProcess`.
pub fn stop_managed_game_process(handle: &RunningGameHandle) -> Result<(), PlatformError> {
    #[cfg(target_os = "linux")]
    {
        let pgid = handle.pgid;
        if pgid > 0 {
            unsafe {
                libc::kill(-pgid, libc::SIGTERM);
            }
        }

        if let Some(ref prefix) = handle.prefix_path
            && prefix.exists()
        {
            let wineserver_bin = find_wineserver_bin(handle.runner_dir.as_deref());
            let mut ws_cmd = std::process::Command::new(&wineserver_bin);
            ws_cmd.arg("-k");
            ws_cmd.env("WINEPREFIX", prefix);
            let _ = ws_cmd.status();
        }

        if pgid > 0 {
            let deadline = std::time::Instant::now() + std::time::Duration::from_millis(1500);
            while std::time::Instant::now() < deadline {
                let alive = unsafe { libc::kill(-pgid, 0) == 0 };
                if !alive {
                    return Ok(());
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            unsafe {
                libc::kill(-pgid, libc::SIGKILL);
            }
        }
        Ok(())
    }

    #[cfg(target_os = "windows")]
    {
        use windows::Win32::Foundation::{CloseHandle, HANDLE};
        use windows::Win32::System::JobObjects::TerminateJobObject;
        use windows::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};

        unsafe {
            if handle.job_handle != 0 {
                let job = HANDLE(handle.job_handle as *mut std::ffi::c_void);
                let _ = TerminateJobObject(job, 1);
                let _ = CloseHandle(job);
            } else if let Ok(proc_handle) = OpenProcess(PROCESS_TERMINATE, false, handle.pid) {
                let _ = TerminateProcess(proc_handle, 1);
                let _ = CloseHandle(proc_handle);
            }
        }
        Ok(())
    }
}

#[cfg(target_os = "linux")]
fn find_wineserver_bin(runner_dir: Option<&Path>) -> PathBuf {
    if let Some(dir) = runner_dir {
        for rel in [
            "files/bin/wineserver",
            "dist/bin/wineserver",
            "bin/wineserver",
        ] {
            let cand = dir.join(rel);
            if cand.exists() {
                return cand;
            }
        }
    }
    PathBuf::from("wineserver")
}

/// Launches a Steam game via its `steam://rungameid/<app_id>` URI (with optional launch args).
pub fn launch_steam_uri(app_id: u32, launch_args: &str) -> Result<(), PlatformError> {
    let args_trimmed = launch_args.trim();
    let uri = if args_trimmed.is_empty() {
        format!("steam://rungameid/{app_id}")
    } else {
        let encoded = args_trimmed.replace(' ', "%20");
        format!("steam://run/{app_id}//{encoded}/")
    };

    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open").arg(&uri).spawn()?;
        Ok(())
    }

    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", &uri])
            .spawn()?;
        Ok(())
    }
}
