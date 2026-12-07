use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DkmsModuleState {
    Loaded,
    InstalledNotLoaded,
    Missing,
}

impl DkmsModuleState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Loaded => "Loaded",
            Self::InstalledNotLoaded => "Installed (Not Loaded)",
            Self::Missing => "Missing",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CpuTierSummary {
    NativeCpuidFaultingReady,
    NeedsKernelOrDkmsZen4,
    NeedsDkmsModule,
    UnsupportedCpu,
}

impl CpuTierSummary {
    pub fn label(self) -> &'static str {
        match self {
            Self::NativeCpuidFaultingReady => "Native CPUID Faulting Ready",
            Self::NeedsKernelOrDkmsZen4 => "Needs Kernel >= 6.18 or DKMS Module (Zen 4+)",
            Self::NeedsDkmsModule => {
                "Needs cpuid_fault_emulation DKMS Module (AMD AM4 / Steam Deck)"
            }
            Self::UnsupportedCpu => "Unsupported CPU (< Intel 4th Gen / Ryzen 1st Gen)",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CpuidAuditReport {
    pub model_name: String,
    pub vendor_id: String,
    pub cpu_family: u32,
    pub model: u32,
    pub kernel_version: String,
    pub umip_active: bool,
    pub cpuid_fault_native: bool,
    pub dkms_state: DkmsModuleState,
    pub kvm_loaded: bool,
    pub tier: CpuTierSummary,
}

impl CpuidAuditReport {
    pub fn is_linuwux_ready(&self) -> bool {
        !self.umip_active && (self.cpuid_fault_native || self.dkms_state == DkmsModuleState::Loaded)
    }
}

fn parse_kernel_major_minor(ver: &str) -> (u32, u32) {
    let tok = ver
        .split_whitespace()
        .find(|t| t.chars().next().is_some_and(|c| c.is_ascii_digit()))
        .unwrap_or("0.0");
    let mut parts = tok.split('.');
    let maj = parts
        .next()
        .and_then(|p| p.parse::<u32>().ok())
        .unwrap_or(0);
    let min = parts
        .next()
        .and_then(|p| p.split('-').next().and_then(|n| n.parse::<u32>().ok()))
        .unwrap_or(0);
    (maj, min)
}

/// Parses `/proc/cpuinfo` and kernel version string into a `CpuidAuditReport`.
pub fn parse_cpuinfo_and_kernel(
    cpuinfo: &str,
    kernel_version: &str,
    dkms_state: DkmsModuleState,
    kvm_loaded: bool,
) -> CpuidAuditReport {
    let mut model_name = String::new();
    let mut vendor_id = String::new();
    let mut cpu_family = 0u32;
    let mut model = 0u32;
    let mut flags_line = String::new();

    for line in cpuinfo.lines() {
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        match key {
            "model name" if model_name.is_empty() => model_name = val.to_string(),
            "vendor_id" if vendor_id.is_empty() => vendor_id = val.to_string(),
            "cpu family" if cpu_family == 0 => cpu_family = val.parse().unwrap_or(0),
            "model" if model == 0 => model = val.parse().unwrap_or(0),
            "flags" if flags_line.is_empty() => flags_line = val.to_string(),
            _ => {}
        }
    }

    let flags: Vec<&str> = flags_line.split_whitespace().collect();
    let umip_active = flags.contains(&"umip");
    let cpuid_fault_native = flags.contains(&"cpuid_fault");
    let (kmaj, kmin) = parse_kernel_major_minor(kernel_version);

    let tier = if cpuid_fault_native {
        CpuTierSummary::NativeCpuidFaultingReady
    } else if vendor_id == "AuthenticAMD" {
        if cpu_family < 23 {
            CpuTierSummary::UnsupportedCpu
        } else if cpu_family >= 25 && (model >= 0x60 || cpu_family >= 26) && (kmaj, kmin) < (6, 18)
        {
            CpuTierSummary::NeedsKernelOrDkmsZen4
        } else {
            CpuTierSummary::NeedsDkmsModule
        }
    } else if vendor_id == "GenuineIntel" {
        if !flags.contains(&"avx2") {
            CpuTierSummary::UnsupportedCpu
        } else {
            CpuTierSummary::NativeCpuidFaultingReady
        }
    } else {
        CpuTierSummary::UnsupportedCpu
    };

    CpuidAuditReport {
        model_name,
        vendor_id,
        cpu_family,
        model,
        kernel_version: kernel_version.trim().to_string(),
        umip_active,
        cpuid_fault_native,
        dkms_state,
        kvm_loaded,
        tier,
    }
}

pub fn audit_host_cpuid() -> CpuidAuditReport {
    let cpuinfo = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    let kernel_ver = std::fs::read_to_string("/proc/sys/kernel/osrelease")
        .or_else(|_| std::fs::read_to_string("/proc/version"))
        .unwrap_or_else(|_| "unknown".to_string());

    let dkms_state = if Path::new("/sys/module/cpuid_fault_emulation").exists() {
        DkmsModuleState::Loaded
    } else if Path::new("/var/lib/dkms/cpuid_fault_emulation").exists()
        || Path::new("/usr/src").join("cpuid_fault_emulation").exists()
    {
        DkmsModuleState::InstalledNotLoaded
    } else {
        DkmsModuleState::Missing
    };

    let kvm_loaded =
        Path::new("/sys/module/kvm").exists() || Path::new("/sys/module/kvm_amd").exists();

    parse_cpuinfo_and_kernel(&cpuinfo, &kernel_ver, dkms_state, kvm_loaded)
}
