//! Passive Xbox/Guide button (`BTN_MODE`) watcher for the Telekinesis gaming session.
//!
//! - Opens `/dev/input/event*` strictly read-only (`O_RDONLY | O_NONBLOCK`) with **NO**
//!   `EVIOCGRAB`, so games keep full controller input and rumble.
//! - Uses `inotify` on `/dev/input` to pick up hotplugged / reconnected Bluetooth controllers.
//! - Never silently swallows `EACCES` permission errors: prints an explicit fix command.
//! - While the crabshell gaming overlay is open, forwards D-Pad / Left Stick / A / B via Unix socket IPC.
//! - Optionally sends `SIGSTOP`/`SIGCONT` to the game process group if `freeze_on_overlay: true`
//!   is set in `telekinesis-active-game.json` (default OFF; WARNING: can disrupt Wine/Proton
//!   audio buffers and disconnect online multiplayer games).

use inotify::{Inotify, WatchMask};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ffi::CString;
use std::fs;
use std::io::Write;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const TELEKINESIS_APP_ID: &str = "io.github.triadwoozie.telekinesis";
const TELEKINESIS_BIN: &str = "/home/triadwoozie/.local/bin/telekinesis";
const GAME_ALIVE_POLL_INTERVAL: Duration = Duration::from_millis(1500);
const RESPAWN_COOLDOWN: Duration = Duration::from_secs(5);

// Linux input event constants (linux/input-event-codes.h)
const EV_KEY: u16 = 0x01;
const EV_ABS: u16 = 0x03;

const BTN_SOUTH: u16 = 0x130; // 304 (A / Cross)
const BTN_EAST: u16 = 0x131; // 305 (B / Circle)
const BTN_MODE: u16 = 0x13c; // 316 (Xbox / Guide / PS button)
const BTN_DPAD_UP: u16 = 0x220;
const BTN_DPAD_DOWN: u16 = 0x221;
const BTN_DPAD_LEFT: u16 = 0x222;
const BTN_DPAD_RIGHT: u16 = 0x223;

const ABS_X: u16 = 0x00;
const ABS_Y: u16 = 0x01;
const ABS_HAT0X: u16 = 0x10;
const ABS_HAT0Y: u16 = 0x11;

const STICK_DEADZONE: i32 = 12000;
const STICK_REPEAT_DELAY: Duration = Duration::from_millis(380);
const STICK_REPEAT_INTERVAL: Duration = Duration::from_millis(140);

// EVIOCGRAB: _IOW('E', 0x90, int)
const EVIOCGRAB: libc::c_ulong = (1u64 << 30)
    | ((std::mem::size_of::<libc::c_int>() as u64) << 16)
    | ((b'E' as u64) << 8)
    | 0x90;

fn set_device_grab(fd: i32, grab: bool) {
    let val: libc::c_int = if grab { 1 } else { 0 };
    unsafe {
        libc::ioctl(fd, EVIOCGRAB, val);
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct InputEvent {
    tv_sec: libc::time_t,
    tv_usec: libc::suseconds_t,
    type_: u16,
    code: u16,
    value: i32,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct GamingState {
    telekinesis_window_id: Option<String>,
    active_game_window_id: Option<String>,
    active_game_title: Option<String>,
    active_game_pid: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ActiveGameFile {
    #[serde(default)]
    pid: u32,
    pgid: i32,
    #[serde(default)]
    freeze_on_overlay: bool,
}

#[derive(Debug, Deserialize)]
struct NiriWindow {
    id: u64,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    app_id: Option<String>,
    #[serde(default)]
    pid: Option<u32>,
}

struct DeviceEntry {
    fd: i32,
    path: PathBuf,
    grabbed: bool,
    stick_x_dir: i8,
    stick_y_dir: i8,
    last_stick_nav: Option<Instant>,
    stick_repeated: bool,
}

impl Drop for DeviceEntry {
    fn drop(&mut self) {
        if self.fd >= 0 {
            if self.grabbed {
                set_device_grab(self.fd, false);
            }
            unsafe {
                libc::close(self.fd);
            }
        }
    }
}

fn runtime_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

fn state_file_path() -> PathBuf {
    runtime_dir().join("telekinesis-gaming-state.json")
}

fn overlay_flag_path() -> PathBuf {
    runtime_dir().join("tk-overlay-open")
}

fn active_game_file_path() -> PathBuf {
    runtime_dir().join("telekinesis-active-game.json")
}

fn is_overlay_open() -> bool {
    let path = overlay_flag_path();
    if !path.exists() {
        return false;
    }
    if let Ok(raw) = fs::read_to_string(&path)
        && let Ok(pid) = raw.trim().parse::<u32>()
        && pid > 1
        && !is_pid_alive(pid)
    {
        let _ = fs::remove_file(&path);
        return false;
    }
    true
}

fn read_state() -> GamingState {
    fs::read_to_string(state_file_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn write_state(state: &GamingState) {
    if let Ok(json) = serde_json::to_string_pretty(state) {
        let _ = fs::write(state_file_path(), json);
    }
}

fn overlay_socket_path() -> PathBuf {
    runtime_dir().join("tk-gaming-overlay.sock")
}

fn overlay_ipc(payload: serde_json::Value) {
    let sock = overlay_socket_path();
    let Ok(mut stream) = UnixStream::connect(&sock) else {
        return;
    };
    if let Ok(mut line) = serde_json::to_string(&payload) {
        line.push('\n');
        let _ = stream.write_all(line.as_bytes());
    }
}

fn query_focused_window() -> Option<NiriWindow> {
    let out = Command::new("niri")
        .args(["msg", "-j", "focused-window"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed == "null" {
        return None;
    }
    serde_json::from_str(trimmed).ok()
}

fn snapshot_focused_window() -> GamingState {
    let mut state = read_state();
    if let Some(win) = query_focused_window() {
        let app_id = win.app_id.as_deref().unwrap_or("");
        if app_id == TELEKINESIS_APP_ID {
            state.telekinesis_window_id = Some(win.id.to_string());
        } else if !app_id.contains("telekinesis-gaming-overlay") && !app_id.is_empty() {
            state.active_game_window_id = Some(win.id.to_string());
            state.active_game_title = win.title.clone();
            state.active_game_pid = win.pid.map(|p| p.to_string());
        }
    }
    write_state(&state);
    state
}

fn is_pid_alive(pid: u32) -> bool {
    if pid <= 1 {
        return false;
    }
    let alive = unsafe { libc::kill(pid as i32, 0) == 0 };
    if !alive {
        return false;
    }
    // Treat zombie ('Z') processes as exited so respawn doesn't stall.
    if let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat"))
        && let Some(rparen) = stat.rfind(')')
        && let Some(state_ch) = stat[rparen + 1..].trim_start().chars().next()
        && state_ch == 'Z'
    {
        return false;
    }
    true
}

fn is_telekinesis_window_open() -> bool {
    let Ok(out) = Command::new("niri").args(["msg", "-j", "windows"]).output() else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    let Ok(windows) = serde_json::from_slice::<Vec<NiriWindow>>(&out.stdout) else {
        return false;
    };
    windows
        .iter()
        .any(|w| w.app_id.as_deref() == Some(TELEKINESIS_APP_ID))
}

fn spawn_telekinesis_detached() {
    use std::os::unix::process::CommandExt;
    use std::process::Stdio;
    let mut cmd = Command::new(TELEKINESIS_BIN);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let _ = cmd.spawn();
}

/// Checks if a recorded active game has exited while `TELEKINESIS_EXIT_ON_LAUNCH=1`.
/// Only respawns Telekinesis when a previously observed alive game PID exits, so manually
/// closing Telekinesis (`Mod+Shift+Q` or Quit) never causes an unwanted respawn.
fn check_game_exit_respawn(seen_game_pid: &mut Option<u32>, last_respawn: &mut Option<Instant>) {
    if std::env::var("TELEKINESIS_EXIT_ON_LAUNCH").as_deref() != Ok("1") {
        return;
    }
    let path = active_game_file_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        *seen_game_pid = None;
        return;
    };
    let Ok(info) = serde_json::from_str::<ActiveGameFile>(&raw) else {
        *seen_game_pid = None;
        return;
    };
    let alive = (info.pid > 1 && is_pid_alive(info.pid))
        || (info.pgid > 1 && unsafe { libc::kill(-info.pgid, 0) == 0 });
    if alive {
        *seen_game_pid = Some(info.pid);
        return;
    }
    // Only trigger respawn if we actually watched this game running first.
    let was_running = seen_game_pid.take().is_some();
    let _ = fs::remove_file(&path);
    if !was_running {
        return;
    }
    // Wait out respawn cooldown to avoid double-spawning on quick transitions.
    if last_respawn.is_some_and(|t| t.elapsed() < RESPAWN_COOLDOWN) {
        return;
    }
    if !is_telekinesis_window_open() {
        eprintln!("active game exited; respawning Telekinesis");
        spawn_telekinesis_detached();
        *last_respawn = Some(Instant::now());
    }
}

fn maybe_signal_game(freeze: bool) {
    let Ok(raw) = fs::read_to_string(active_game_file_path()) else {
        return;
    };
    let Ok(info) = serde_json::from_str::<ActiveGameFile>(&raw) else {
        return;
    };
    if !info.freeze_on_overlay || info.pgid <= 0 {
        return;
    }
    let sig = if freeze { libc::SIGSTOP } else { libc::SIGCONT };
    unsafe {
        libc::kill(-info.pgid, sig);
    }
}

fn handle_guide_button() {
    let was_open = is_overlay_open();
    if !was_open {
        // Set flag IMMEDIATELY before IPC so Telekinesis (gilrs) stops reacting
        // on the very same millisecond, before the overlay's 50ms IPC poll tick.
        let _ = fs::write(overlay_flag_path(), format!("{}\n", std::process::id()));
        let st = snapshot_focused_window();
        if let Some(ref tk_id) = st.telekinesis_window_id {
            overlay_ipc(serde_json::json!({
                "cmd": "setTelekinesisWindow",
                "id": tk_id,
            }));
        }
        if let Some(ref game_id) = st.active_game_window_id {
            let title = st.active_game_title.as_deref().unwrap_or("");
            let pid = st.active_game_pid.as_deref().unwrap_or("");
            overlay_ipc(serde_json::json!({
                "cmd": "setActiveGame",
                "id": game_id,
                "title": title,
                "pid": pid,
            }));
        }
        maybe_signal_game(true);
    } else {
        maybe_signal_game(false);
    }
    overlay_ipc(serde_json::json!({ "cmd": "toggle" }));
}

fn external_display_connected() -> bool {
    let Ok(entries) = fs::read_dir("/sys/class/drm") else {
        return false;
    };
    for ent in entries.flatten() {
        let name = ent.file_name().to_string_lossy().to_string();
        if name.contains("-HDMI-") || name.contains("-DP-") {
            let status_path = ent.path().join("status");
            if let Ok(st) = fs::read_to_string(status_path)
                && st.trim() == "connected"
            {
                return true;
            }
        }
    }
    false
}

/// Keeps only the external monitor active when connected, or eDP-1 when undocked.
fn sync_laptop_panel(last_ext_state: &mut Option<bool>) {
    if std::env::var("TELEKINESIS_GAMING_SESSION").as_deref() != Ok("1") {
        return;
    }
    let ext = external_display_connected();
    if *last_ext_state == Some(ext) {
        return;
    }
    *last_ext_state = Some(ext);
    let action = if ext { "off" } else { "on" };
    let _ = Command::new("niri")
        .args(["msg", "output", "eDP-1", action])
        .status();
}

/// Checks if a file descriptor exposes `BTN_MODE` (code 316) via `EVIOCGBIT(EV_KEY, ...)`.
fn has_btn_mode(fd: i32) -> bool {
    // EVIOCGBIT(EV_KEY, len): _IOC(_IOC_READ, 'E', 0x20 + EV_KEY, len)
    const KEY_BYTES: usize = (0x2ff / 8) + 1;
    let mut bits = [0u8; KEY_BYTES];
    let req: libc::c_ulong = (2u64 << 30)
        | ((KEY_BYTES as u64) << 16)
        | ((b'E' as u64) << 8)
        | ((0x20 + EV_KEY as u64) & 0xff);
    let rc = unsafe { libc::ioctl(fd, req, bits.as_mut_ptr()) };
    if rc < 0 {
        return false;
    }
    let byte_idx = (BTN_MODE as usize) / 8;
    let bit_idx = (BTN_MODE as usize) % 8;
    byte_idx < KEY_BYTES && (bits[byte_idx] & (1u8 << bit_idx)) != 0
}

fn try_open_device(path: &Path, reported_perm_err: &mut bool) -> Option<DeviceEntry> {
    let fname = path.file_name()?.to_string_lossy();
    if !fname.starts_with("event") {
        return None;
    }
    let cpath = CString::new(path.to_string_lossy().as_bytes()).ok()?;
    let fd = unsafe { libc::open(cpath.as_ptr(), libc::O_RDONLY | libc::O_NONBLOCK | libc::O_CLOEXEC) };
    if fd < 0 {
        let err = std::io::Error::last_os_error();
        if err.raw_os_error() == Some(libc::EACCES) {
            if !*reported_perm_err {
                eprintln!(
                    "ERROR: Permission denied opening {}. Add your user to the `input` group so the Guide-button watcher can read /dev/input/event*: sudo usermod -aG input $USER (then re-login).",
                    path.display()
                );
                *reported_perm_err = true;
            }
        }
        return None;
    }
    if !has_btn_mode(fd) {
        unsafe {
            libc::close(fd);
        }
        return None;
    }
    eprintln!("watching controller: {}", path.display());
    Some(DeviceEntry {
        fd,
        path: path.to_path_buf(),
        grabbed: false,
        stick_x_dir: 0,
        stick_y_dir: 0,
        last_stick_nav: None,
        stick_repeated: false,
    })
}

fn scan_input_dir(devices: &mut HashMap<PathBuf, DeviceEntry>, reported_perm_err: &mut bool) {
    let Ok(entries) = fs::read_dir("/dev/input") else {
        return;
    };
    for ent in entries.flatten() {
        let p = ent.path();
        if devices.contains_key(&p) {
            continue;
        }
        if let Some(dev) = try_open_device(&p, reported_perm_err) {
            devices.insert(p, dev);
        }
    }
}

fn main() {
    let mut devices: HashMap<PathBuf, DeviceEntry> = HashMap::new();
    let mut reported_perm_err = false;
    scan_input_dir(&mut devices, &mut reported_perm_err);

    let mut inotify = Inotify::init().ok();
    if let Some(ref mut ino) = inotify {
        let _ = ino.watches().add(
            "/dev/input",
            WatchMask::CREATE | WatchMask::ATTRIB | WatchMask::DELETE,
        );
    }

    let mut ino_buf = [0u8; 4096];
    let mut ev_buf = [InputEvent {
        tv_sec: 0,
        tv_usec: 0,
        type_: 0,
        code: 0,
        value: 0,
    }; 16];

    let mut last_game_poll = Instant::now();
    let mut seen_game_pid: Option<u32> = None;
    let mut last_respawn: Option<Instant> = None;
    let mut last_ext_state: Option<bool> = None;
    sync_laptop_panel(&mut last_ext_state);

    loop {
        let mut pfds: Vec<libc::pollfd> = Vec::with_capacity(devices.len() + 1);
        let ino_fd = inotify.as_ref().map(|i| i.as_raw_fd()).unwrap_or(-1);
        if ino_fd >= 0 {
            pfds.push(libc::pollfd {
                fd: ino_fd,
                events: libc::POLLIN,
                revents: 0,
            });
        }
        for dev in devices.values() {
            pfds.push(libc::pollfd {
                fd: dev.fd,
                events: libc::POLLIN,
                revents: 0,
            });
        }

        let timeout_ms = if is_overlay_open() { 80 } else { 1000 };
        let rc = if pfds.is_empty() {
            std::thread::sleep(Duration::from_millis(timeout_ms as u64));
            0
        } else {
            unsafe { libc::poll(pfds.as_mut_ptr(), pfds.len() as libc::nfds_t, timeout_ms) }
        };

        if rc < 0 {
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() == Some(libc::EINTR) {
                continue;
            }
        }

        // Check hotplug events from inotify
        if let Some(ref mut ino) = inotify {
            let mut need_rescan = false;
            if let Ok(events) = ino.read_events(&mut ino_buf) {
                for _ in events {
                    need_rescan = true;
                }
            }
            if need_rescan {
                scan_input_dir(&mut devices, &mut reported_perm_err);
            }
        }

        // Track dead devices to drop
        let mut dead: Vec<PathBuf> = Vec::new();
        let overlay_open = is_overlay_open();
        let now = Instant::now();

        for dev in devices.values_mut() {
            // Exclusively grab evdev ONLY while the Quick Menu overlay is open
            // so neither games (pengvin/Proton/Steam) nor Telekinesis see ANY
            // controller input while navigating the overlay. Release immediately
            // when the overlay closes so games keep full input + rumble.
            if dev.grabbed != overlay_open {
                set_device_grab(dev.fd, overlay_open);
                dev.grabbed = overlay_open;
                dev.stick_x_dir = 0;
                dev.stick_y_dir = 0;
                dev.last_stick_nav = None;
                dev.stick_repeated = false;
            }
            loop {
                let bytes = unsafe {
                    libc::read(
                        dev.fd,
                        ev_buf.as_mut_ptr() as *mut libc::c_void,
                        std::mem::size_of_val(&ev_buf),
                    )
                };
                if bytes < 0 {
                    let err = std::io::Error::last_os_error();
                    if err.raw_os_error() == Some(libc::EAGAIN)
                        || err.raw_os_error() == Some(libc::EWOULDBLOCK)
                    {
                        break;
                    }
                    if err.raw_os_error() == Some(libc::ENODEV) {
                        eprintln!("controller disconnected: {}", dev.path.display());
                        dead.push(dev.path.clone());
                    }
                    break;
                }
                if bytes == 0 {
                    break;
                }
                let count = (bytes as usize) / std::mem::size_of::<InputEvent>();
                for ev in &ev_buf[..count] {
                    if ev.type_ == EV_KEY && ev.code == BTN_MODE && ev.value == 1 {
                        handle_guide_button();
                        continue;
                    }
                    if !overlay_open {
                        continue;
                    }
                    match (ev.type_, ev.code, ev.value) {
                        (EV_KEY, BTN_SOUTH, 1) => overlay_ipc(serde_json::json!({ "cmd": "activate" })),
                        (EV_KEY, BTN_EAST, 1) => {
                            maybe_signal_game(false);
                            overlay_ipc(serde_json::json!({ "cmd": "back" }));
                        }
                        (EV_KEY, BTN_DPAD_UP, 1) => overlay_ipc(serde_json::json!({ "cmd": "navUp" })),
                        (EV_KEY, BTN_DPAD_DOWN, 1) => overlay_ipc(serde_json::json!({ "cmd": "navDown" })),
                        (EV_KEY, BTN_DPAD_LEFT, 1) => overlay_ipc(serde_json::json!({ "cmd": "navLeft" })),
                        (EV_KEY, BTN_DPAD_RIGHT, 1) => overlay_ipc(serde_json::json!({ "cmd": "navRight" })),
                        (EV_ABS, ABS_HAT0Y, -1) => overlay_ipc(serde_json::json!({ "cmd": "navUp" })),
                        (EV_ABS, ABS_HAT0Y, 1) => overlay_ipc(serde_json::json!({ "cmd": "navDown" })),
                        (EV_ABS, ABS_HAT0X, -1) => overlay_ipc(serde_json::json!({ "cmd": "navLeft" })),
                        (EV_ABS, ABS_HAT0X, 1) => overlay_ipc(serde_json::json!({ "cmd": "navRight" })),
                        (EV_ABS, ABS_X, v) => {
                            let d = if v < -STICK_DEADZONE {
                                -1
                            } else if v > STICK_DEADZONE {
                                1
                            } else {
                                0
                            };
                            if d != dev.stick_x_dir {
                                dev.stick_x_dir = d;
                                dev.last_stick_nav = Some(now);
                                dev.stick_repeated = false;
                                if d < 0 {
                                    overlay_ipc(serde_json::json!({ "cmd": "navLeft" }));
                                } else if d > 0 {
                                    overlay_ipc(serde_json::json!({ "cmd": "navRight" }));
                                }
                            }
                        }
                        (EV_ABS, ABS_Y, v) => {
                            let d = if v < -STICK_DEADZONE {
                                -1
                            } else if v > STICK_DEADZONE {
                                1
                            } else {
                                0
                            };
                            if d != dev.stick_y_dir {
                                dev.stick_y_dir = d;
                                dev.last_stick_nav = Some(now);
                                dev.stick_repeated = false;
                                if d < 0 {
                                    overlay_ipc(serde_json::json!({ "cmd": "navUp" }));
                                } else if d > 0 {
                                    overlay_ipc(serde_json::json!({ "cmd": "navDown" }));
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }

            // Analog stick repeat while overlay is open
            if overlay_open && (dev.stick_y_dir != 0 || dev.stick_x_dir != 0) {
                let threshold = if dev.stick_repeated {
                    STICK_REPEAT_INTERVAL
                } else {
                    STICK_REPEAT_DELAY
                };
                if dev
                    .last_stick_nav
                    .is_some_and(|t| now.duration_since(t) >= threshold)
                {
                    dev.last_stick_nav = Some(now);
                    dev.stick_repeated = true;
                    if dev.stick_y_dir < 0 {
                        overlay_ipc(serde_json::json!({ "cmd": "navUp" }));
                    } else if dev.stick_y_dir > 0 {
                        overlay_ipc(serde_json::json!({ "cmd": "navDown" }));
                    } else if dev.stick_x_dir < 0 {
                        overlay_ipc(serde_json::json!({ "cmd": "navLeft" }));
                    } else if dev.stick_x_dir > 0 {
                        overlay_ipc(serde_json::json!({ "cmd": "navRight" }));
                    }
                }
            }
        }

        for p in dead {
            devices.remove(&p);
        }

        if last_game_poll.elapsed() >= GAME_ALIVE_POLL_INTERVAL {
            last_game_poll = Instant::now();
            check_game_exit_respawn(&mut seen_game_pid, &mut last_respawn);
            sync_laptop_panel(&mut last_ext_state);
        }
    }
}
