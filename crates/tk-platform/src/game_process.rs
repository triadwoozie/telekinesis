use crate::error::PlatformError;
use crate::launch::LaunchPlan;
use std::path::Path;
#[cfg(target_os = "linux")]
use std::path::PathBuf;
use std::process::Child;

/// Persisted metadata for the currently active Telekinesis-launched game so external
/// tooling (e.g. the gaming Quick Menu overlay or Guide-button watcher) can stop the
/// exact process group cleanly.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ActiveGameState {
    pub game_id: String,
    pub title: String,
    pub pid: u32,
    pub pgid: i32,
    pub prefix_path: Option<String>,
    pub runner_dir: Option<String>,
    /// Optional, default-OFF flag for sending SIGSTOP/SIGCONT to offline single-player
    /// games while the Quick Menu overlay is open. WARNING: can disrupt Wine/Proton audio
    /// buffers and will disconnect online multiplayer games — leave false unless desired.
    #[serde(default)]
    pub freeze_on_overlay: bool,
}

#[cfg(target_os = "linux")]
pub fn active_game_state_path() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    dir.join("telekinesis-active-game.json")
}

#[cfg(target_os = "linux")]
pub fn write_active_game_state(state: &ActiveGameState) {
    use std::io::Write;
    let path = active_game_state_path();
    if let Ok(json) = serde_json::to_string_pretty(state)
        && let Ok(mut f) = std::fs::File::create(&path)
    {
        let _ = f.write_all(json.as_bytes());
        let _ = f.sync_all();
    }
}

#[cfg(target_os = "linux")]
pub fn read_active_game_state() -> Option<ActiveGameState> {
    let path = active_game_state_path();
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

#[cfg(target_os = "linux")]
pub fn clear_active_game_state(expected_pid: Option<u32>) {
    let path = active_game_state_path();
    if let Some(pid) = expected_pid
        && let Some(st) = read_active_game_state()
        && st.pid != pid
    {
        return;
    }
    let _ = std::fs::remove_file(path);
}

/// Stops whichever game is recorded in `telekinesis-active-game.json` using the
/// standard process-group SIGTERM -> wineserver -k -> 2.5s wait -> SIGKILL sequence.
#[cfg(target_os = "linux")]
pub fn stop_active_game_from_state() -> Result<bool, PlatformError> {
    let Some(state) = read_active_game_state() else {
        return Ok(false);
    };
    let handle = RunningGameHandle {
        pid: state.pid,
        pgid: state.pgid,
        prefix_path: state.prefix_path.map(PathBuf::from),
        runner_dir: state.runner_dir.map(PathBuf::from),
    };
    stop_managed_game_process(&handle)?;
    clear_active_game_state(Some(state.pid));
    Ok(true)
}

/// Immediately force-stops (`SIGKILL`) the game recorded in `telekinesis-active-game.json`
/// without waiting for graceful `SIGTERM` shutdown.
#[cfg(target_os = "linux")]
pub fn force_stop_active_game_from_state() -> Result<bool, PlatformError> {
    let Some(state) = read_active_game_state() else {
        return Ok(false);
    };
    if state.pgid > 0 {
        unsafe {
            libc::kill(-state.pgid, libc::SIGKILL);
        }
    }
    if state.pid > 0 {
        unsafe {
            libc::kill(state.pid as i32, libc::SIGKILL);
        }
    }
    if let Some(ref prefix) = state.prefix_path {
        let pfx = PathBuf::from(prefix);
        if pfx.exists() {
            let runner = state.runner_dir.as_deref().map(Path::new);
            let wineserver_bin = find_wineserver_bin(runner);
            let _ = std::process::Command::new(&wineserver_bin)
                .arg("-k9")
                .env("WINEPREFIX", pfx)
                .status();
        }
    }
    clear_active_game_state(Some(state.pid));
    Ok(true)
}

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
        use std::process::Stdio;
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        unsafe {
            cmd.pre_exec(|| {
                libc::setsid();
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
            let deadline = std::time::Instant::now() + std::time::Duration::from_millis(2500);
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
        use std::os::unix::process::CommandExt;
        use std::process::Stdio;
        let has_steam = std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).any(|d| d.join("steam").is_file()))
            .unwrap_or(false);
        let program = if has_steam { "steam" } else { "xdg-open" };
        let mut cmd = std::process::Command::new(program);
        cmd.arg(&uri)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        unsafe {
            cmd.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
        cmd.spawn()?;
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
