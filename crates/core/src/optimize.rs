//! Pure, deterministic optimization rules for RAM trimming, EcoQoS, orphan helper cleanup,
//! and on-demand Windows Service management. All Win32 execution lives in `smooth-platform`.
use crate::config::OptimizeConfig;
use std::collections::HashSet;

/// Processes that must NEVER be terminated, throttled, or have their working set touched.
const PROTECTED_EXES: &[&str] = &[
    "smooth.exe",
    "explorer.exe",
    "dwm.exe",
    "csrss.exe",
    "lsass.exe",
    "winlogon.exe",
    "services.exe",
    "svchost.exe",
    "smss.exe",
    "wininit.exe",
    "fontdrvhost.exe",
    "audiodg.exe",
    "conhost.exe",
    "sihost.exe",
    "shellexperiencehost.exe",
    "startmenuexperiencehost.exe",
    "textinputhost.exe",
    "ctfmon.exe",
    "unikeynt.exe",
    "notoplus-reminder-daemon.exe",
    "nototasks.exe",
    "nototasks-widget.exe",
    "taskmgr.exe",
    "argus.exe",
    "argus-service.exe",
    "argus-taskmgr-launcher.exe",
    "argus-taskmgr-ui.exe",
    "securityhealthservice.exe",
    "msmpeng.exe",
    "applicationframehost.exe",
    "runtimebroker.exe",
    "searchhost.exe",
];

/// Critical Windows services that must NEVER be stopped or added to custom service lists.
const PROTECTED_SERVICES: &[&str] = &[
    "rpcss",
    "dcomlaunch",
    "rpceptmapper",
    "lsm",
    "samss",
    "winmgmt",
    "eventlog",
    "bfe",
    "mpssvc",
    "schedule",
    "dhcp",
    "dnscache",
    "nlasvc",
    "plugplay",
    "power",
    "profsvc",
    "usermanager",
    "windefend",
    "securityhealthservice",
    "audiosrv",
    "audioendpointbuilder",
    "brokerinfrastructure",
    "systemeventsbroker",
    "coremessagingregistrar",
    "staterepository",
    "themes",
];

#[derive(Clone, Copy, Debug)]
pub struct AppHelperRule {
    pub label: &'static str,
    pub main_exes: &'static [&'static str],
    pub helper_exes: &'static [&'static str],
}

/// Safe allowlist of background updaters/helpers linked to specific desktop apps.
pub const APP_HELPER_RULES: &[AppHelperRule] = &[
    AppHelperRule { label: "Chrome", main_exes: &["chrome.exe"], helper_exes: &["googleupdate.exe", "googlecrashhandler.exe", "googlecrashhandler64.exe", "software_reporter_tool.exe"] },
    AppHelperRule { label: "Edge", main_exes: &["msedge.exe"], helper_exes: &["microsoftedgeupdate.exe", "msedgeupdate.exe"] },
    AppHelperRule { label: "Brave", main_exes: &["brave.exe"], helper_exes: &["braveupdate.exe", "bravecrashhandler.exe", "bravecrashhandler64.exe"] },
    AppHelperRule {
        label: "Riot",
        main_exes: &["riotclientux.exe", "leagueclient.exe", "leagueclientux.exe", "league of legends.exe", "valorant.exe"],
        helper_exes: &["riotclientservices.exe", "riotclientcrashhandler.exe"],
    },
    AppHelperRule {
        label: "Adobe",
        main_exes: &["photoshop.exe", "illustrator.exe", "afterfx.exe", "adobe premiere pro.exe", "acrobat.exe"],
        helper_exes: &["ccxprocess.exe", "adobeipcbroker.exe", "adobedesktopservice.exe", "coresync.exe", "cclibrary.exe", "adobenotificationclient.exe"],
    },
    AppHelperRule { label: "Office", main_exes: &["winword.exe", "excel.exe", "powerpnt.exe", "outlook.exe"], helper_exes: &["sdxhelper.exe"] },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceGroup {
    Spooler,
    Updaters,
    Search,
}

#[derive(Clone, Copy, Debug)]
pub struct ManagedService {
    pub name: &'static str,
    pub display: &'static str,
    pub group: ServiceGroup,
    /// When any of these main apps has an open window, do not stop this service.
    pub skip_if_open: &'static [&'static str],
}

pub const MANAGED_SERVICES: &[ManagedService] = &[
    ManagedService { name: "Spooler", display: "Print Spooler", group: ServiceGroup::Spooler, skip_if_open: &[] },
    ManagedService { name: "gupdate", display: "Google Update", group: ServiceGroup::Updaters, skip_if_open: &["chrome.exe"] },
    ManagedService { name: "gupdatem", display: "Google Update (M)", group: ServiceGroup::Updaters, skip_if_open: &["chrome.exe"] },
    ManagedService { name: "edgeupdate", display: "Edge Update", group: ServiceGroup::Updaters, skip_if_open: &["msedge.exe"] },
    ManagedService { name: "edgeupdatem", display: "Edge Update (M)", group: ServiceGroup::Updaters, skip_if_open: &["msedge.exe"] },
    ManagedService { name: "AdobeARMservice", display: "Adobe Update", group: ServiceGroup::Updaters, skip_if_open: &["photoshop.exe", "illustrator.exe", "acrobat.exe"] },
    ManagedService { name: "WSearch", display: "Windows Search", group: ServiceGroup::Search, skip_if_open: &[] },
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceState {
    pub name: String,
    pub display: String,
    pub installed: bool,
    pub running: bool,
    pub custom: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OptimizeReport {
    pub ram_freed_bytes: u64,
    pub helpers_stopped: usize,
    pub eco_throttled: usize,
    pub services_stopped: Vec<String>,
    pub uac_cancelled: bool,
    pub automatic: bool,
}

/// Lowercase file name of an executable path (`C:\...\Chrome.EXE` -> `chrome.exe`).
pub fn exe_name(path_or_name: &str) -> String {
    path_or_name.rsplit(['\\', '/']).next().unwrap_or(path_or_name).trim().to_ascii_lowercase()
}

pub fn is_protected(path_or_name: &str) -> bool {
    let name = exe_name(path_or_name);
    name.is_empty() || PROTECTED_EXES.contains(&name.as_str())
}

/// Resolves the executable to launch for Task Manager actions: Argus directly when `use_argus`
/// is enabled and an Argus executable was detected, falling back cleanly to `taskmgr.exe`.
pub fn task_manager_target(use_argus: bool, argus_path: Option<&str>) -> String {
    if use_argus {
        if let Some(p) = argus_path.map(str::trim).filter(|s| !s.is_empty()) {
            return p.to_string();
        }
    }
    "taskmgr.exe".to_string()
}

pub fn is_protected_service(name: &str) -> bool {
    let low = name.trim().to_ascii_lowercase();
    low.is_empty() || PROTECTED_SERVICES.contains(&low.as_str())
}

fn normalize_exe_token(raw: &str) -> Option<String> {
    let t = raw.trim().to_ascii_lowercase();
    if t.is_empty() || t.len() > 80 {
        return None;
    }
    if !t.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ' ')) {
        return None;
    }
    let with_ext = if t.ends_with(".exe") { t } else { format!("{t}.exe") };
    if with_ext == ".exe" {
        return None;
    }
    Some(with_ext)
}

/// Parses a user custom helper rule: `"app.exe -> helper.exe"` (or `"app:helper"`) or bare `"helper.exe"`.
/// Returns `(optional_main_exe, helper_exe)` or an error message if invalid or protected.
pub fn parse_custom_helper_rule(raw: &str) -> Result<(Option<String>, String), &'static str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Enter an executable name");
    }
    let split = trimmed.split_once("->").or_else(|| trimmed.split_once("=>")).or_else(|| trimmed.split_once(':'));
    let (main, helper) = match split {
        Some((m, h)) => {
            let main_exe = normalize_exe_token(m).ok_or("Invalid executable name")?;
            let helper_exe = normalize_exe_token(h).ok_or("Invalid executable name")?;
            (Some(main_exe), helper_exe)
        }
        None => (None, normalize_exe_token(trimmed).ok_or("Invalid executable name")?),
    };
    if is_protected(&helper) {
        return Err("Protected system process");
    }
    Ok((main, helper))
}

/// Formats a validated custom helper rule canonically for storage & display.
pub fn format_custom_helper_rule(raw: &str) -> Result<String, &'static str> {
    let (main, helper) = parse_custom_helper_rule(raw)?;
    Ok(match main {
        Some(m) => format!("{m} -> {helper}"),
        None => helper,
    })
}

/// Validates a Windows service name strictly (`[A-Za-z0-9._-]`, non-protected) to prevent command injection.
pub fn validate_custom_service(raw: &str) -> Result<String, &'static str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 80 {
        return Err("Invalid service name");
    }
    if !trimmed.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')) {
        return Err("Use letters, numbers, -, _ or . only");
    }
    if is_protected_service(trimmed) {
        return Err("Protected system service");
    }
    Ok(trimmed.to_string())
}

/// Returns all configured services to inspect (`(service_name, display_name, is_custom)`).
pub fn configured_services(cfg: &OptimizeConfig) -> Vec<(String, String, bool)> {
    let mut out = Vec::new();
    for s in MANAGED_SERVICES {
        out.push((s.name.to_string(), s.display.to_string(), false));
    }
    for raw in &cfg.custom_services {
        if let Ok(name) = validate_custom_service(raw) {
            if !out.iter().any(|(n, _, _)| n.eq_ignore_ascii_case(&name)) {
                out.push((name.clone(), name, true));
            }
        }
    }
    out
}

/// Returns whether a built-in or custom service is enabled for display/control under `cfg`.
pub fn is_service_enabled(cfg: &OptimizeConfig, s: &ServiceState) -> bool {
    if s.custom {
        return cfg.custom_services.iter().any(|c| c.eq_ignore_ascii_case(&s.name));
    }
    match MANAGED_SERVICES.iter().find(|m| m.name.eq_ignore_ascii_case(&s.name)).map(|m| m.group) {
        Some(ServiceGroup::Spooler) => cfg.stop_spooler,
        Some(ServiceGroup::Updaters) => cfg.stop_updaters,
        Some(ServiceGroup::Search) => cfg.stop_search,
        None => false,
    }
}

/// Strict allowlist check before invoking any elevated `sc start`/`sc stop` command.
pub fn is_allowed_service_name(cfg: &OptimizeConfig, name: &str) -> bool {
    let Ok(clean) = validate_custom_service(name) else { return false };
    MANAGED_SERVICES.iter().any(|m| m.name.eq_ignore_ascii_case(&clean)) || cfg.custom_services.iter().any(|c| c.eq_ignore_ascii_case(&clean))
}

fn open_set(open_window_exes: &[String]) -> HashSet<String> {
    open_window_exes.iter().map(|s| exe_name(s)).filter(|s| !s.is_empty()).collect()
}

/// Returns background helper executable names whose associated main app has NO open windows
/// (combining built-in allowlist rules and user `cfg.custom_helpers`).
pub fn orphan_helpers_to_stop(cfg: &OptimizeConfig, open_window_exes: &[String]) -> Vec<String> {
    let open = open_set(open_window_exes);
    let mut out = Vec::new();
    let mut push_unique = |h: String| {
        if !is_protected(&h) && !out.iter().any(|x: &String| x == &h) {
            out.push(h);
        }
    };
    for rule in APP_HELPER_RULES {
        if !rule.main_exes.iter().any(|m| open.contains(*m)) {
            for &h in rule.helper_exes {
                push_unique(h.to_string());
            }
        }
    }
    for raw in &cfg.custom_helpers {
        if let Ok((main, helper)) = parse_custom_helper_rule(raw) {
            let main_is_open = main.as_ref().is_some_and(|m| open.contains(m));
            if !main_is_open {
                push_unique(helper);
            }
        }
    }
    out
}

/// Returns managed Windows service names (built-in + custom) enabled in `cfg` whose associated apps are closed.
pub fn services_to_stop(cfg: &OptimizeConfig, open_window_exes: &[String]) -> Vec<String> {
    let open = open_set(open_window_exes);
    let mut out: Vec<String> = MANAGED_SERVICES
        .iter()
        .filter(|s| match s.group {
            ServiceGroup::Spooler => cfg.stop_spooler,
            ServiceGroup::Updaters => cfg.stop_updaters,
            ServiceGroup::Search => cfg.stop_search,
        })
        .filter(|s| !s.skip_if_open.iter().any(|m| open.contains(*m)))
        .map(|s| s.name.to_string())
        .collect();
    for raw in &cfg.custom_services {
        if let Ok(name) = validate_custom_service(raw) {
            if !out.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
                out.push(name);
            }
        }
    }
    out
}

/// Detects watched apps (built-in + custom `"main.exe -> helper.exe"`) that transitioned from open -> closed.
pub fn helpers_for_newly_closed_apps(cfg: &OptimizeConfig, prev_open: &[String], cur_open: &[String]) -> Vec<String> {
    let prev = open_set(prev_open);
    let cur = open_set(cur_open);
    let mut out = Vec::new();
    let mut push_unique = |h: String| {
        if !is_protected(&h) && !out.iter().any(|x: &String| x == &h) {
            out.push(h);
        }
    };
    for rule in APP_HELPER_RULES {
        let was_open = rule.main_exes.iter().any(|m| prev.contains(*m));
        let is_open = rule.main_exes.iter().any(|m| cur.contains(*m));
        if was_open && !is_open {
            for &h in rule.helper_exes {
                push_unique(h.to_string());
            }
        }
    }
    for raw in &cfg.custom_helpers {
        if let Ok((Some(main), helper)) = parse_custom_helper_rule(raw) {
            if prev.contains(&main) && !cur.contains(&main) {
                push_unique(helper);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protected_processes_are_never_targeted() {
        assert!(is_protected(r"C:\Windows\explorer.exe"));
        assert!(is_protected("Smooth.exe"));
        assert!(is_protected("notoplus-reminder-daemon.exe"));
        assert!(is_protected("UniKeyNT.exe"));
        assert!(!is_protected("GoogleUpdate.exe"));
    }

    #[test]
    fn custom_helper_and_service_validation_blocks_protected_and_injection() {
        assert_eq!(format_custom_helper_rule("chrome -> myupdater"), Ok("chrome.exe -> myupdater.exe".into()));
        assert_eq!(format_custom_helper_rule("MyHelper.EXE"), Ok("myhelper.exe".into()));
        assert!(format_custom_helper_rule("explorer.exe").is_err());
        assert!(format_custom_helper_rule("chrome -> smooth.exe").is_err());
        assert!(format_custom_helper_rule("foo & calc.exe").is_err());

        assert_eq!(validate_custom_service("DiagTrack"), Ok("DiagTrack".into()));
        assert_eq!(validate_custom_service("Fax"), Ok("Fax".into()));
        assert!(validate_custom_service("RpcSs").is_err());
        assert!(validate_custom_service("Spooler & calc").is_err());
        assert!(validate_custom_service("bad;cmd").is_err());
    }

    #[test]
    fn orphan_helpers_respect_open_main_apps_and_custom_rules() {
        let cfg = OptimizeConfig { custom_helpers: vec!["figma.exe -> figma_agent.exe".into(), "orphan_helper.exe".into()], ..Default::default() };
        let with_chrome_and_figma = vec![r"C:\Program Files\Google\Chrome\Application\chrome.exe".into(), "figma.exe".into()];
        let list = orphan_helpers_to_stop(&cfg, &with_chrome_and_figma);
        assert!(!list.iter().any(|s| s == "googleupdate.exe"));
        assert!(!list.iter().any(|s| s == "figma_agent.exe"));
        assert!(list.iter().any(|s| s == "orphan_helper.exe"));
        assert!(list.iter().any(|s| s == "microsoftedgeupdate.exe"));

        let list_empty = orphan_helpers_to_stop(&cfg, &[]);
        assert!(list_empty.iter().any(|s| s == "figma_agent.exe"));
        assert!(list_empty.iter().any(|s| s == "googleupdate.exe"));
    }

    #[test]
    fn services_to_stop_respects_config_custom_services_and_open_apps() {
        let mut cfg = OptimizeConfig { stop_spooler: true, stop_updaters: true, stop_search: false, custom_services: vec!["DiagTrack".into(), "RpcSs".into()], ..Default::default() };

        let with_chrome = vec!["chrome.exe".into()];
        let svcs = services_to_stop(&cfg, &with_chrome);
        assert!(svcs.iter().any(|s| s == "Spooler"));
        assert!(!svcs.iter().any(|s| s == "gupdate"));
        assert!(svcs.iter().any(|s| s == "edgeupdate"));
        assert!(!svcs.iter().any(|s| s == "WSearch"));
        assert!(svcs.iter().any(|s| s == "DiagTrack"));
        assert!(!svcs.iter().any(|s| s == "RpcSs"));

        cfg.stop_search = true;
        let svcs2 = services_to_stop(&cfg, &[]);
        assert!(svcs2.iter().any(|s| s == "gupdate"));
        assert!(svcs2.iter().any(|s| s == "WSearch"));
    }

    #[test]
    fn newly_closed_app_triggers_builtin_and_custom_helpers() {
        let cfg = OptimizeConfig { custom_helpers: vec!["figma.exe -> figma_agent.exe".into()], ..Default::default() };
        let prev = vec!["chrome.exe".into(), "figma.exe".into(), "msedge.exe".into()];
        let cur = vec!["msedge.exe".into()];
        let helpers = helpers_for_newly_closed_apps(&cfg, &prev, &cur);
        assert!(helpers.iter().any(|s| s == "googleupdate.exe"));
        assert!(helpers.iter().any(|s| s == "figma_agent.exe"));
        assert!(!helpers.iter().any(|s| s == "microsoftedgeupdate.exe"));
        assert!(helpers_for_newly_closed_apps(&cfg, &cur, &cur).is_empty());
    }

    #[test]
    fn argus_executables_are_protected_and_task_manager_target_falls_back_cleanly() {
        assert!(is_protected(r"C:\Program Files\Argus\argus.exe"));
        assert!(is_protected(r"C:\Program Files\Argus Privileged\argus-service.exe"));
        assert!(is_protected("argus-taskmgr-launcher.exe"));
        assert!(is_protected("argus-taskmgr-ui.exe"));

        assert_eq!(task_manager_target(false, Some(r"C:\Program Files\Argus\argus.exe")), "taskmgr.exe");
        assert_eq!(task_manager_target(true, Some(r"C:\Program Files\Argus\argus.exe")), r"C:\Program Files\Argus\argus.exe");
        assert_eq!(task_manager_target(true, None), "taskmgr.exe");
        assert_eq!(task_manager_target(true, Some("   ")), "taskmgr.exe");
    }
}
