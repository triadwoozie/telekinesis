use crate::defender::{
    DefenderComputerStatus, DefenderStatus, ElevatedDefenderResult, QuarantineAlert,
    find_latest_mpcmdrun_in,
};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{ERROR_CANCELLED, HANDLE};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    CoSetProxyBlanket, CoUninitialize, EOLE_AUTHENTICATION_CAPABILITIES, RPC_C_AUTHN_LEVEL_CALL,
    RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use windows::Win32::System::Registry::{
    HKEY_LOCAL_MACHINE, KEY_READ, REG_DWORD, RegCloseKey, RegOpenKeyExW, RegQueryValueExW,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetExitCodeProcess, INFINITE, OpenProcessToken, WaitForSingleObject,
};
use windows::Win32::System::Variant::{VARIANT, VT_ARRAY, VT_BSTR};
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemLocator, IWbemServices, WBEM_FLAG_FORWARD_ONLY,
    WBEM_FLAG_RETURN_IMMEDIATELY, WbemLocator,
};
use windows::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
use windows::core::{BSTR, PCWSTR, w};

fn to_wide_null(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

struct ComGuard;

impl ComGuard {
    fn init() -> Result<Self, String> {
        unsafe {
            let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
            if hr.is_err() {
                return Err(format!("CoInitializeEx failed: {hr:?}"));
            }
        }
        Ok(Self)
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

fn connect_defender_wmi() -> Result<IWbemServices, String> {
    unsafe {
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| format!("WbemLocator failed: {e}"))?;
        let ns = BSTR::from("ROOT\\Microsoft\\Windows\\Defender");
        let services = locator
            .ConnectServer(
                &ns,
                &BSTR::new(),
                &BSTR::new(),
                &BSTR::new(),
                0,
                &BSTR::new(),
                None,
            )
            .map_err(|e| format!("WMI ConnectServer failed: {e}"))?;
        let _ = CoSetProxyBlanket(
            &services,
            10, // RPC_C_AUTHN_WINNT
            0,  // RPC_C_AUTHZ_NONE
            None,
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOLE_AUTHENTICATION_CAPABILITIES(0),
        );
        Ok(services)
    }
}

fn get_wmi_bool(obj: &IWbemClassObject, prop: PCWSTR) -> Option<bool> {
    unsafe {
        let mut var = VARIANT::default();
        obj.Get(prop, 0, &mut var, None, None).ok()?;
        let val = bool::try_from(&var).ok();
        let _ = windows::Win32::System::Variant::VariantClear(&mut var);
        val
    }
}

fn get_wmi_string(obj: &IWbemClassObject, prop: PCWSTR) -> Option<String> {
    unsafe {
        let mut var = VARIANT::default();
        obj.Get(prop, 0, &mut var, None, None).ok()?;
        let val = if (*var.Anonymous.Anonymous).vt == VT_BSTR {
            Some((*var.Anonymous.Anonymous).Anonymous.bstrVal.to_string())
        } else {
            None
        };
        let _ = windows::Win32::System::Variant::VariantClear(&mut var);
        val
    }
}

fn read_hide_exclusions_policy() -> bool {
    unsafe {
        let mut hkey = Default::default();
        let subkey = w!("SOFTWARE\\Policies\\Microsoft\\Windows Defender");
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, subkey, Some(0), KEY_READ, &mut hkey).is_err() {
            return false;
        }
        let mut data: u32 = 0;
        let mut size: u32 = std::mem::size_of::<u32>() as u32;
        let mut ty = REG_DWORD;
        let ok = RegQueryValueExW(
            hkey,
            w!("HideExclusionsFromLocalAdmins"),
            None,
            Some(&mut ty),
            Some((&mut data as *mut u32).cast::<u8>()),
            Some(&mut size),
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        ok && data != 0
    }
}

pub fn query_computer_status() -> DefenderComputerStatus {
    let hide_policy = read_hide_exclusions_policy();
    let Ok(_com) = ComGuard::init() else {
        return DefenderComputerStatus {
            hide_exclusions_from_local_admins: hide_policy,
            ..Default::default()
        };
    };
    let Ok(svc) = connect_defender_wmi() else {
        return DefenderComputerStatus {
            hide_exclusions_from_local_admins: hide_policy,
            ..Default::default()
        };
    };

    unsafe {
        let query = BSTR::from(
            "SELECT AntivirusEnabled, RealTimeProtectionEnabled, IsTamperProtected, AntivirusSignatureVersion FROM MSFT_MpComputerStatus",
        );
        let wql = BSTR::from("WQL");
        let Ok(enumerator) = svc.ExecQuery(
            &wql,
            &query,
            WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
            None,
        ) else {
            return DefenderComputerStatus {
                hide_exclusions_from_local_admins: hide_policy,
                ..Default::default()
            };
        };

        let mut objs = [None; 1];
        let mut returned = 0u32;
        if enumerator.Next(-1, &mut objs, &mut returned).is_ok()
            && returned > 0
            && let Some(ref obj) = objs[0]
        {
            return DefenderComputerStatus {
                antivirus_enabled: get_wmi_bool(obj, w!("AntivirusEnabled")).unwrap_or(true),
                real_time_protection_enabled: get_wmi_bool(obj, w!("RealTimeProtectionEnabled"))
                    .unwrap_or(true),
                is_tamper_protected: get_wmi_bool(obj, w!("IsTamperProtected")).unwrap_or(false),
                signature_version: get_wmi_string(obj, w!("AntivirusSignatureVersion"))
                    .unwrap_or_else(|| "Unknown".to_string()),
                hide_exclusions_from_local_admins: hide_policy,
            };
        }
    }

    DefenderComputerStatus {
        hide_exclusions_from_local_admins: hide_policy,
        ..Default::default()
    }
}

pub fn query_quarantine_alerts(filter_prefixes: &[&Path]) -> Vec<QuarantineAlert> {
    let Ok(_com) = ComGuard::init() else {
        return Vec::new();
    };
    let Ok(svc) = connect_defender_wmi() else {
        return Vec::new();
    };

    let mut alerts = Vec::new();
    unsafe {
        let query = BSTR::from(
            "SELECT ThreatID, Resources, InitialDetectionTime FROM MSFT_MpThreatDetection",
        );
        let wql = BSTR::from("WQL");
        let Ok(enumerator) = svc.ExecQuery(
            &wql,
            &query,
            WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
            None,
        ) else {
            return alerts;
        };

        loop {
            let mut objs = [None; 1];
            let mut returned = 0u32;
            if enumerator.Next(-1, &mut objs, &mut returned).is_err() || returned == 0 {
                break;
            }
            if let Some(ref obj) = objs[0] {
                let detected_at =
                    get_wmi_string(obj, w!("InitialDetectionTime")).unwrap_or_default();
                let threat_name = get_wmi_string(obj, w!("ThreatID"))
                    .unwrap_or_else(|| "Win32/Quarantined".to_string());
                if let Some(res_str) = get_wmi_string(obj, w!("Resources")) {
                    let clean_path = res_str
                        .strip_prefix("file:_")
                        .or_else(|| res_str.strip_prefix("file:"))
                        .unwrap_or(&res_str);
                    let path_buf = PathBuf::from(clean_path);
                    let matches = filter_prefixes.is_empty()
                        || filter_prefixes.iter().any(|p| {
                            path_buf
                                .to_string_lossy()
                                .to_ascii_lowercase()
                                .starts_with(&p.to_string_lossy().to_ascii_lowercase())
                        });
                    if matches {
                        alerts.push(QuarantineAlert {
                            threat_name,
                            file_path: path_buf,
                            detected_at,
                        });
                    }
                }
            }
        }
    }
    alerts
}

pub fn check_defender_status(_target_path: &Path) -> DefenderStatus {
    let st = query_computer_status();
    DefenderStatus {
        active: st.antivirus_enabled && st.real_time_protection_enabled,
        path_excluded: false,
        detail: if st.real_time_protection_enabled {
            format!("Real-Time Protection Active ({})", st.signature_version)
        } else {
            "Real-Time Protection Off".to_string()
        },
    }
}

pub fn is_process_elevated() -> bool {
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
            Some((&mut elevation as *mut TOKEN_ELEVATION).cast()),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        )
        .is_ok();
        let _ = windows::Win32::Foundation::CloseHandle(token);
        ok && elevation.TokenIsElevated != 0
    }
}

fn wmi_exec_mp_preference(method_name: &str, paths: &[String]) -> Result<(), String> {
    let _com = ComGuard::init()?;
    let svc = connect_defender_wmi()?;
    unsafe {
        let class_name = BSTR::from("MSFT_MpPreference");
        let method = BSTR::from(method_name);
        let mut class_obj = None;
        svc.GetObject(
            &class_name,
            Default::default(),
            None,
            Some(&mut class_obj),
            None,
        )
        .map_err(|e| format!("GetObject MSFT_MpPreference failed: {e}"))?;
        let class_obj = class_obj.ok_or("Missing MSFT_MpPreference class object")?;

        let mut in_params_class = None;
        class_obj
            .GetMethod(&method, 0, &mut in_params_class, std::ptr::null_mut())
            .map_err(|e| format!("GetMethod {method_name} failed: {e}"))?;
        let in_params_class = in_params_class.ok_or("Missing in_params_class")?;
        let in_params = in_params_class
            .SpawnInstance(0)
            .map_err(|e| format!("SpawnInstance failed: {e}"))?;

        let sa = SafeArrayCreateVector(VT_BSTR, 0, paths.len() as u32);
        if sa.is_null() {
            return Err("SafeArrayCreateVector failed".to_string());
        }
        for (idx, p) in paths.iter().enumerate() {
            let b = BSTR::from(p.as_str());
            let i = idx as i32;
            SafeArrayPutElement(sa, &i, b.as_ptr().cast())
                .map_err(|e| format!("SafeArrayPutElement failed: {e}"))?;
        }

        let mut var = VARIANT::default();
        (*var.Anonymous.Anonymous).vt = VT_ARRAY | VT_BSTR;
        (*var.Anonymous.Anonymous).Anonymous.parray = sa;

        in_params
            .Put(w!("ExclusionPath"), 0, &var, 0)
            .map_err(|e| format!("Put ExclusionPath failed: {e}"))?;

        svc.ExecMethod(
            &class_name,
            &method,
            Default::default(),
            None,
            &in_params,
            None,
            None,
        )
        .map_err(|e| format!("ExecMethod {method_name} failed: {e}"))?;
    }
    Ok(())
}

fn find_mpcmdrun() -> Option<PathBuf> {
    let prog_data = std::env::var_os("ProgramData")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    let prog_files = std::env::var_os("ProgramFiles").map(PathBuf::from);
    find_latest_mpcmdrun_in(&prog_data, prog_files.as_deref())
}

fn restore_quarantine_and_exclude(threat_name: &str, original_path: &Path) -> Result<(), String> {
    let mpcmd = find_mpcmdrun().ok_or("MpCmdRun.exe not found")?;
    let status = std::process::Command::new(&mpcmd)
        .args([
            "-Restore",
            "-Name",
            threat_name,
            "-FilePath",
            &original_path.to_string_lossy(),
        ])
        .status()
        .map_err(|e| format!("Failed to run MpCmdRun.exe: {e}"))?;
    if !status.success() {
        return Err(format!("MpCmdRun.exe exited with {status}"));
    }
    if let Some(parent) = original_path.parent() {
        wmi_exec_mp_preference("Add", &[parent.to_string_lossy().to_string()])?;
    }
    Ok(())
}

pub fn execute_elevated_subcommand(args: &[String]) -> ElevatedDefenderResult {
    let action = args.first().map(String::as_str).unwrap_or("");
    let rest: Vec<String> = args
        .iter()
        .skip(1)
        .take_while(|a| a.as_str() != "--status-file")
        .cloned()
        .collect();

    let res = match action {
        "add-paths" => wmi_exec_mp_preference("Add", &rest),
        "remove-paths" => wmi_exec_mp_preference("Remove", &rest),
        "restore-quarantine" if rest.len() >= 2 => {
            restore_quarantine_and_exclude(&rest[0], Path::new(&rest[1]))
        }
        _ => Err(format!("Unknown elevated-defender action: {action}")),
    };

    match res {
        Ok(()) => ElevatedDefenderResult {
            ok: true,
            cancelled: false,
            message: format!("Defender action '{action}' completed."),
        },
        Err(e) => ElevatedDefenderResult {
            ok: false,
            cancelled: false,
            message: e,
        },
    }
}

pub fn invoke_elevated_defender(action: &str, args: &[String]) -> ElevatedDefenderResult {
    if is_process_elevated() {
        let mut full = vec![action.to_string()];
        full.extend(args.iter().cloned());
        return execute_elevated_subcommand(&full);
    }

    let Ok(exe) = std::env::current_exe() else {
        return ElevatedDefenderResult {
            ok: false,
            cancelled: false,
            message: "Unable to determine telekinesis.exe path".to_string(),
        };
    };

    let status_file = std::env::temp_dir().join(format!(
        "tk-defender-{}.json",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ));

    let mut cmd_args = vec!["--elevated-defender".to_string(), action.to_string()];
    for a in args {
        cmd_args.push(format!("\"{}\"", a.replace('"', "")));
    }
    cmd_args.push("--status-file".to_string());
    cmd_args.push(format!("\"{}\"", status_file.display()));

    let exe_w = to_wide_null(exe.as_os_str());
    let params_joined = cmd_args.join(" ");
    let params_w = to_wide_null(OsStr::new(&params_joined));
    let verb_w = to_wide_null(OsStr::new("runas"));

    unsafe {
        let mut sei = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpVerb: PCWSTR(verb_w.as_ptr()),
            lpFile: PCWSTR(exe_w.as_ptr()),
            lpParameters: PCWSTR(params_w.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };

        if ShellExecuteExW(&mut sei).is_err() {
            let err = windows::Win32::Foundation::GetLastError();
            let cancelled = err == ERROR_CANCELLED;
            return ElevatedDefenderResult {
                ok: false,
                cancelled,
                message: if cancelled {
                    "Defender exclusions skipped (UAC declined).".to_string()
                } else {
                    format!("UAC elevation failed: {err:?}")
                },
            };
        }

        if !sei.hProcess.is_invalid() {
            let _ = WaitForSingleObject(sei.hProcess, INFINITE);
            let mut code = 0u32;
            let _ = GetExitCodeProcess(sei.hProcess, &mut code);
            let _ = windows::Win32::Foundation::CloseHandle(sei.hProcess);
        }
    }

    if let Ok(raw) = std::fs::read_to_string(&status_file) {
        let _ = std::fs::remove_file(&status_file);
        if let Ok(parsed) = serde_json::from_str::<ElevatedDefenderResult>(&raw) {
            return parsed;
        }
    }

    ElevatedDefenderResult {
        ok: false,
        cancelled: false,
        message: "Elevated helper did not return status.".to_string(),
    }
}
