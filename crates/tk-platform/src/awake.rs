/// Cross-platform screen/sleep inhibitor guard used while downloads or installs are active.
#[derive(Default)]
pub struct ScreenAwakeGuard {
    active: bool,
    #[cfg(target_os = "linux")]
    child: Option<std::process::Child>,
}

impl ScreenAwakeGuard {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn set_active(&mut self, enable: bool) {
        if enable == self.active {
            return;
        }
        self.active = enable;

        #[cfg(target_os = "linux")]
        {
            if enable {
                let child = std::process::Command::new("systemd-inhibit")
                    .args([
                        "--what=idle:sleep",
                        "--who=Telekinesis",
                        "--why=Downloading or installing repack",
                        "--mode=block",
                        "sleep",
                        "infinity",
                    ])
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                    .ok();
                self.child = child;
            } else if let Some(mut ch) = self.child.take() {
                let _ = ch.kill();
                let _ = ch.wait();
            }
        }

        #[cfg(target_os = "windows")]
        {
            use windows::Win32::System::Power::{
                ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
            };
            unsafe {
                if enable {
                    let _ = SetThreadExecutionState(
                        ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED,
                    );
                } else {
                    let _ = SetThreadExecutionState(ES_CONTINUOUS);
                }
            }
        }
    }
}

impl Drop for ScreenAwakeGuard {
    fn drop(&mut self) {
        self.set_active(false);
    }
}
