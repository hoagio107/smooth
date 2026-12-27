//! Windows system optimization: safe RAM working-set trim, Windows 11 Efficiency Mode (EcoQoS),
//! orphan user-mode helper cleanup (built-in + custom rules), and on-demand single-UAC Windows Service stop/start.
use smooth_core::config::OptimizeConfig;
use smooth_core::optimize::{configured_services, exe_name, is_allowed_service_name, is_protected, orphan_helpers_to_stop, services_to_stop, OptimizeReport, ServiceState};
use std::collections::HashSet;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, HANDLE};
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
use windows::Win32::System::ProcessStatus::EmptyWorkingSet;
use windows::Win32::System::Services::{
    CloseServiceHandle, OpenSCManagerW, OpenServiceW, QueryServiceStatus, SC_MANAGER_CONNECT, SERVICE_QUERY_STATUS, SERVICE_RUNNING, SERVICE_START_PENDING, SERVICE_STATUS,
};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, ProcessPowerThrottling, QueryFullProcessImageNameW, SetProcessInformation, TerminateProcess, WaitForSingleObject, PROCESS_NAME_WIN32,
    PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION, PROCESS_SET_QUOTA,
    PROCESS_TERMINATE,
};
use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

fn avail_memory() -> u64 {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe {
        let _ = GlobalMemoryStatusEx(&mut m);
    }
    m.ullAvailPhys
}

/// Read-only status check of all built-in + custom managed services. Requires NO Administrator privileges.
pub fn query_services(cfg: &OptimizeConfig) -> Vec<ServiceState> {
    let list = configured_services(cfg);
    let Ok(scm) = (unsafe { OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT) }) else {
        return list.into_iter().map(|(name, display, custom)| ServiceState { name, display, installed: false, running: false, custom }).collect();
    };
    let mut out = Vec::with_capacity(list.len());
    for (name, display, custom) in list {
        let w = wide(&name);
        let (installed, running) = unsafe {
            match OpenServiceW(scm, PCWSTR(w.as_ptr()), SERVICE_QUERY_STATUS) {
                Ok(svc) => {
                    let mut st = SERVICE_STATUS::default();
                    let ok = QueryServiceStatus(svc, &mut st).is_ok();
                    let _ = CloseServiceHandle(svc);
                    let run = ok && matches!(st.dwCurrentState, SERVICE_RUNNING | SERVICE_START_PENDING);
                    (true, run)
                }
                Err(_) => (false, false),
            }
        };
        out.push(ServiceState { name, display, installed, running, custom });
    }
    unsafe {
        let _ = CloseServiceHandle(scm);
    }
    out
}

fn process_name(pid: u32, fallback: &[u16]) -> String {
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            let mut buf = [0u16; 512];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
            let _ = CloseHandle(h);
            if ok && len > 0 {
                return exe_name(&String::from_utf16_lossy(&buf[..len as usize]));
            }
        }
    }
    let end = fallback.iter().position(|&c| c == 0).unwrap_or(fallback.len());
    exe_name(&String::from_utf16_lossy(&fallback[..end]))
}

/// Terminates user-accessible orphan helper processes matching `helper_exes` (zero UAC).
pub fn clean_helpers_only(helper_exes: &[String]) -> usize {
    if helper_exes.is_empty() {
        return 0;
    }
    let targets: HashSet<&str> = helper_exes.iter().map(String::as_str).collect();
    let self_pid = unsafe { GetCurrentProcessId() };
    let mut stopped = 0usize;

    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return 0 };
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snap, &mut entry).is_ok();
        while more {
            let pid = entry.th32ProcessID;
            if pid > 4 && pid != self_pid {
                let name = process_name(pid, &entry.szExeFile);
                if !is_protected(&name) && targets.contains(name.as_str()) {
                    if let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                        if TerminateProcess(h, 0).is_ok() {
                            stopped += 1;
                        }
                        let _ = CloseHandle(h);
                    }
                }
            }
            more = Process32NextW(snap, &mut entry).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    stopped
}

fn apply_efficiency_mode(h: HANDLE) -> bool {
    let state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
    };
    unsafe { SetProcessInformation(h, ProcessPowerThrottling, &state as *const _ as *const _, size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32).is_ok() }
}

/// Runs a single batched UAC command (`sc stop` or `sc start`) strictly for validated allowlist/custom services.
/// Returns `Ok(())` on completion, or `Err(true)` if the user cancelled UAC (`ERROR_CANCELLED`).
fn run_elevated_services(cfg: &OptimizeConfig, names: &[String], start: bool) -> Result<(), bool> {
    if names.is_empty() {
        return Ok(());
    }
    let verb_cmd = if start { "start" } else { "stop" };
    // Strictly validate every name against allowlist + [A-Za-z0-9._-] (zero command injection).
    let cmd_parts: Vec<String> = names.iter().filter(|n| is_allowed_service_name(cfg, n)).map(|n| format!("sc {verb_cmd} {n}")).collect();
    if cmd_parts.is_empty() {
        return Ok(());
    }
    let params = format!("/C \"{}\"", cmd_parts.join(" & "));
    let verb_w = wide("runas");
    let file_w = wide("cmd.exe");
    let params_w = wide(&params);

    let mut sei = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: PCWSTR(verb_w.as_ptr()),
        lpFile: PCWSTR(file_w.as_ptr()),
        lpParameters: PCWSTR(params_w.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };

    unsafe {
        if let Err(err) = ShellExecuteExW(&mut sei) {
            let cancelled = err.code().0 as u32 == ERROR_CANCELLED.0 || (err.code().0 as u32 & 0xFFFF) == ERROR_CANCELLED.0;
            return Err(cancelled);
        }
        if !sei.hProcess.is_invalid() {
            let _ = WaitForSingleObject(sei.hProcess, 15_000);
            let _ = CloseHandle(sei.hProcess);
        }
    }
    Ok(())
}

/// Starts or stops one or more validated managed services in a single UAC prompt.
pub fn set_services_running(cfg: &OptimizeConfig, names: &[String], start: bool) -> (Vec<ServiceState>, bool) {
    let cancelled = match run_elevated_services(cfg, names, start) {
        Ok(()) => false,
        Err(c) => c,
    };
    (query_services(cfg), cancelled)
}

/// Full 1-click Optimize routine (designed to run on a worker thread).
pub fn run_optimize(cfg: &OptimizeConfig, open_window_exes: &[String]) -> (OptimizeReport, Vec<ServiceState>) {
    let before_avail = avail_memory();
    let mut report = OptimizeReport::default();

    // 1. Clean user-level orphan helpers when their parent app is closed (built-in + custom).
    if cfg.clean_helpers {
        let helpers = orphan_helpers_to_stop(cfg, open_window_exes);
        report.helpers_stopped = clean_helpers_only(&helpers);
    }

    // 2. Trim working-set RAM and/or apply Windows 11 Efficiency Mode (EcoQoS) to background user apps.
    if cfg.trim_ram || cfg.efficiency_mode {
        let open: HashSet<String> = open_window_exes.iter().map(|s| exe_name(s)).collect();
        let self_pid = unsafe { GetCurrentProcessId() };
        unsafe {
            if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
                let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
                let mut more = Process32FirstW(snap, &mut entry).is_ok();
                while more {
                    let pid = entry.th32ProcessID;
                    if pid > 4 && pid != self_pid {
                        let name = process_name(pid, &entry.szExeFile);
                        if !is_protected(&name) {
                            if cfg.trim_ram {
                                if let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA, false, pid) {
                                    let _ = EmptyWorkingSet(h);
                                    let _ = CloseHandle(h);
                                }
                            }
                            if cfg.efficiency_mode && !open.contains(&name) {
                                if let Ok(h) = OpenProcess(PROCESS_SET_INFORMATION, false, pid) {
                                    if apply_efficiency_mode(h) {
                                        report.eco_throttled += 1;
                                    }
                                    let _ = CloseHandle(h);
                                }
                            }
                        }
                    }
                    more = Process32NextW(snap, &mut entry).is_ok();
                }
                let _ = CloseHandle(snap);
            }
        }
    }

    // 3. Stop enabled managed Windows services ONLY if at least one is actually running (single UAC).
    let before_svcs = query_services(cfg);
    let wanted = services_to_stop(cfg, open_window_exes);
    let running_wanted: Vec<String> = before_svcs.iter().filter(|s| s.installed && s.running && wanted.iter().any(|w| w.eq_ignore_ascii_case(&s.name))).map(|s| s.name.clone()).collect();

    let after_svcs = if !running_wanted.is_empty() {
        match run_elevated_services(cfg, &running_wanted, false) {
            Ok(()) => {
                let post = query_services(cfg);
                for name in &running_wanted {
                    if post.iter().any(|s| s.name.eq_ignore_ascii_case(name) && !s.running) {
                        report.services_stopped.push(name.clone());
                    }
                }
                post
            }
            Err(cancelled) => {
                report.uac_cancelled = cancelled;
                before_svcs
            }
        }
    } else {
        before_svcs
    };

    let after_avail = avail_memory();
    report.ram_freed_bytes = after_avail.saturating_sub(before_avail);
    (report, after_svcs)
}

const TASKMGR_IFEO_KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\taskmgr.exe";

/// Detects an installed Argus executable on this machine (read-only, zero UAC).
pub fn detect_argus_exe() -> Option<String> {
    let mut candidates: Vec<std::path::PathBuf> =
        vec![std::path::PathBuf::from(r"C:\Program Files\Argus\argus.exe"), std::path::PathBuf::from(r"C:\Program Files\Argus Privileged\argus-taskmgr-launcher.exe")];
    if let Ok(pf) = std::env::var("ProgramFiles") {
        candidates.push(std::path::PathBuf::from(&pf).join("Argus").join("argus.exe"));
        candidates.push(std::path::PathBuf::from(&pf).join("Argus Privileged").join("argus-taskmgr-launcher.exe"));
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        candidates.push(std::path::PathBuf::from(&local).join("Programs").join("Argus").join("argus.exe"));
    }
    for path in candidates {
        if path.is_file() {
            return Some(path.to_string_lossy().into_owned());
        }
    }
    None
}

/// Returns `true` if Windows IFEO currently redirects `taskmgr.exe` to Argus (read-only check).
pub fn is_argus_taskmgr_default() -> bool {
    crate::util::reg_text(windows::Win32::System::Registry::HKEY_LOCAL_MACHINE, TASKMGR_IFEO_KEY, "Debugger").is_some_and(|dbg| dbg.to_ascii_lowercase().contains("argus"))
}
