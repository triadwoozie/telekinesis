use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BootManagerKind {
    Grubby,
    RpmOstree,
    Grub2UpdateGrub,
    Unknown,
}

/// Detects the active Linux boot manager and returns `(kind, exact_single_command)`
/// to append `clearcpuid=umip` to the kernel cmdline.
pub fn detect_umip_bootloader_command() -> (BootManagerKind, String) {
    if Path::new("/run/ostree-booted").exists() {
        return (
            BootManagerKind::RpmOstree,
            "rpm-ostree kargs --append-if-missing=clearcpuid=umip".to_string(),
        );
    }
    if std::process::Command::new("which")
        .arg("grubby")
        .output()
        .is_ok_and(|o| o.status.success())
    {
        return (
            BootManagerKind::Grubby,
            "grubby --update-kernel=ALL --args=\"clearcpuid=umip\"".to_string(),
        );
    }
    if Path::new("/etc/default/grub").exists() {
        return (
            BootManagerKind::Grub2UpdateGrub,
            "sed -i 's/GRUB_CMDLINE_LINUX_DEFAULT=\"/GRUB_CMDLINE_LINUX_DEFAULT=\"clearcpuid=umip /' /etc/default/grub && update-grub".to_string(),
        );
    }
    (
        BootManagerKind::Unknown,
        "Append 'clearcpuid=umip' to your bootloader kernel parameters and reboot.".to_string(),
    )
}

/// Runs the user-approved bootloader command via `pkexec` (never called automatically).
pub fn run_pkexec_umip_setup(cmd: &str) -> Result<(), String> {
    let status = std::process::Command::new("pkexec")
        .args(["sh", "-c", cmd])
        .status()
        .map_err(|e| format!("Failed to invoke pkexec: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("pkexec exited with {status}"))
    }
}

pub fn run_pkexec_dkms_load() -> Result<(), String> {
    let status = std::process::Command::new("pkexec")
        .args([
            "sh",
            "-c",
            "modprobe -r kvm_amd kvm 2>/dev/null || true; modprobe cpuid_fault_emulation",
        ])
        .status()
        .map_err(|e| format!("Failed to invoke pkexec: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("Failed to load cpuid_fault_emulation: {status}"))
    }
}

pub fn run_pkexec_dkms_restore() -> Result<(), String> {
    let status = std::process::Command::new("pkexec")
        .args([
            "sh",
            "-c",
            "modprobe -r cpuid_fault_emulation 2>/dev/null || true; modprobe kvm 2>/dev/null || true; modprobe kvm_amd 2>/dev/null || true",
        ])
        .status()
        .map_err(|e| format!("Failed to invoke pkexec: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("Failed to restore KVM modules: {status}"))
    }
}
