//! Which app buttons the bar shows, and matching windows to apps.

/// The app that is also the desktop.
pub const EXPLORER: &str = "Microsoft.Windows.Explorer";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Task {
    pub id: String,
    pub windows: Vec<isize>,
    pub pinned: bool,
}

/// `order` is the user's arrangement and survives between calls; new apps go to its end.
/// `windows` are `(window, app id)`, front to back.
pub fn arrange(order: &mut Vec<String>, pins: &[String], windows: &[(isize, String)], hidden: &[String]) -> Vec<Task> {
    let mut seen = std::collections::HashSet::new();
    order.retain(|id| (pins.contains(id) || windows.iter().any(|w| w.1 == *id)) && seen.insert(id.clone()));
    for p in pins {
        if !order.contains(p) {
            // After the pin before it, so that pins keep their order when nothing was moved.
            let i = pins.iter().position(|x| x == p).unwrap_or(0);
            let at = pins[..i].iter().rev().find_map(|q| order.iter().position(|o| o == q)).map_or(0, |x| x + 1);
            order.insert(at, p.clone());
        }
    }
    // Older windows are at the back.
    for (_, id) in windows.iter().rev() {
        if !order.contains(id) {
            order.push(id.clone());
        }
    }
    order.iter().filter(|id| !hidden.contains(id)).map(|id| Task { id: id.clone(), windows: windows.iter().filter(|w| w.1 == *id).map(|w| w.0).collect(), pinned: pins.contains(id) }).collect()
}

/// Apps that had no window and have one now.
pub fn opened<'a>(before: &'a [Task], now: &'a [Task]) -> impl Iterator<Item = &'a Task> {
    now.iter().filter(|t| !t.windows.is_empty() && !before.iter().any(|b| b.id == t.id && !b.windows.is_empty()))
}

/// The window of an app to bring forward when one of its messages is clicked: the one in use, or else the
/// one that was used last. `windows` are front to back.
pub fn to_show(windows: &[isize], active: isize) -> Option<isize> {
    windows.iter().find(|w| **w == active).or(windows.first()).copied()
}

/// What is left of `tasks` for a screen that shows only its own windows. `pins`: whether pinned apps stay without one.
pub fn only(tasks: &[Task], pins: bool, here: impl Fn(isize) -> bool) -> Vec<Task> {
    let own = tasks.iter().map(|t| Task { id: t.id.clone(), windows: t.windows.iter().copied().filter(|w| here(*w)).collect(), pinned: t.pinned });
    own.filter(|t| !t.windows.is_empty() || pins && t.pinned).collect()
}

/// Pins first and in their order, then the rest as it was. For when the pins become known after the open windows.
pub fn pins_first(order: &mut [String], pins: &[String]) {
    order.sort_by_key(|id| pins.iter().position(|p| p == id).unwrap_or(pins.len()));
}

/// Whether a Start shortcut already lists a game found in a Steam library.
pub fn same_steam_game(id: &str, name: &str, game_id: &str, game_name: &str) -> bool {
    // The shortcut and the manifest can differ in punctuation or trailing spaces.
    if id.starts_with("steam://rungameid/") {
        id == game_id
    } else {
        name == game_name
    }
}

/// Finds the installed app a window belongs to. `apps` are `(id, program behind the shortcut)`.
pub fn match_app(aumid: &str, exe: &str, apps: &[(&str, &str)]) -> Option<usize> {
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    if !aumid.is_empty() {
        if let Some(i) = apps.iter().position(|a| same(a.0, aumid)) {
            return Some(i);
        }
    }
    if exe.is_empty() {
        return None;
    }
    // Folder windows do not say whose they are.
    if exe.to_lowercase().ends_with("\\explorer.exe") {
        if let Some(i) = apps.iter().position(|a| same(a.0, EXPLORER)) {
            return Some(i);
        }
    }
    if let Some(i) = apps.iter().position(|a| same(a.1, exe)) {
        return Some(i);
    }
    // Launchers that update themselves: `…\Name\Update.exe` or `…\Name\Name.exe` starts `…\Name\app-1.2\Name.exe`.
    let split = |p: &str| p.rfind('\\').map(|i| (p[..=i].to_lowercase(), p[i + 1..].to_lowercase()));
    let (dir, name) = split(exe)?;
    let same_name = apps.iter().position(|a| split(a.1).is_some_and(|(d, n)| (n == "update.exe" || n == name) && dir.starts_with(&d)));
    // Games are below the folder of Steam, but they are not Steam.
    if same_name.is_some() || dir.contains("\\steamapps\\") {
        return same_name;
    }
    // Programs that leave their windows to a helper further down: `…\Steam.exe` to `…\bin\steamwebhelper.exe`,
    // `…\Name.Launcher.exe` to `…\v1.2\Name.Client.exe`.
    apps.iter().position(|a| {
        split(a.1).is_some_and(|(d, n)| {
            let own = n.trim_end_matches(".exe").trim_end_matches("launcher").trim_end_matches(['.', '-', '_', ' ']);
            own.len() > 2 && name.starts_with(own) && dir.len() > d.len() && dir.starts_with(&d)
        })
    })
}

/// Which task owns a media session? Each window supplies (task, app id, executable).
/// Some players publish only a file name. Two browser profiles can share that file.
pub fn media_owner<'a>(source: &str, windows: impl Iterator<Item = (&'a str, &'a str, &'a str)> + Clone) -> Option<&'a str> {
    if source.is_empty() {
        return None;
    }
    let same = |s: &str| source.eq_ignore_ascii_case(s);
    let mut exact = windows.clone().filter_map(|(task, app, _)| (same(app) || same(task)).then_some(task));
    if let Some(first) = exact.next() {
        return exact.all(|id| id == first).then_some(first);
    }
    let file = source.rsplit_once('.').is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("exe"));
    let mut by_exe = windows.filter_map(|(task, _, exe)| (same(exe) || file && exe.rsplit('\\').next().is_some_and(same)).then_some(task));
    let first = by_exe.next()?;
    by_exe.all(|id| id == first).then_some(first)
}

/// Something pinned to the Windows taskbar.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shortcut {
    pub id: String,
    /// What it starts, if that is all it does. With arguments it can be anything the program does, such as a web
    /// page in a window of its own or one profile of a browser.
    pub program: String,
    /// The file of the shortcut.
    pub file: String,
    /// Last modification timestamp of the `.lnk` shortcut file (Unix seconds, 0 if unknown).
    pub modified_unix_s: i64,
}

/// The pins, with those that cannot be started exchanged for the app they stand for. That is a helper pinned
/// from its window, or a name that only the shortcut on the taskbar uses. If the program is in no list of apps, it
/// goes by its path, and if there is more to it than the program, by the shortcut. A pin that nobody recognises
/// stays as it is.
pub fn mend(pins: &[String], shortcuts: &[Shortcut], apps: &[(&str, &str)]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for p in pins {
        let known = apps.iter().any(|a| a.0 == p);
        let shortcut = shortcuts.iter().find(|s| s.id == *p);
        let exe = if p.contains(":\\") { p } else { shortcut.map_or("", |s| &s.program) };
        let app = if known { None } else { match_app("", exe, apps) };
        let id = match app {
            Some(i) => apps[i].0,
            None if known || apps.is_empty() => p,
            None if exe.is_empty() => shortcut.map_or(p, |s| &s.file),
            None => exe,
        };
        let id = id.to_string();
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

/// A window that names itself like a shortcut on the taskbar belongs to that one: it is how the profiles of a browser
/// stay apart. Apps in the list keep their own names.
pub fn own_shortcut<'a>(aumid: &str, shortcuts: &'a [Shortcut], apps: &[(&str, &str)]) -> Option<&'a str> {
    let s = shortcuts.iter().find(|s| !aumid.is_empty() && s.id.eq_ignore_ascii_case(aumid))?;
    (s.program.is_empty() && !s.file.is_empty() && !apps.iter().any(|a| a.0.eq_ignore_ascii_case(aumid))).then_some(&s.file)
}

/// Applies additions and removals made in Windows' own taskbar pins onto a customised Smooth pin list,
/// preserving Smooth's custom icon ordering and Smooth-only pins.
/// Returns `true` when `current_pins` or `hidden_apps` changed.
pub fn sync_windows_pin_delta(current_pins: &mut Vec<String>, hidden_apps: &mut Vec<String>, prev_windows: &[String], next_windows: &[String]) -> bool {
    let mut changed = false;
    for id in next_windows {
        if !prev_windows.iter().any(|p| p.eq_ignore_ascii_case(id)) {
            if !current_pins.iter().any(|p| p.eq_ignore_ascii_case(id)) {
                current_pins.push(id.clone());
                changed = true;
            }
            let before = hidden_apps.len();
            hidden_apps.retain(|h| !h.eq_ignore_ascii_case(id));
            if hidden_apps.len() != before {
                changed = true;
            }
        }
    }
    for id in prev_windows {
        if !next_windows.iter().any(|n| n.eq_ignore_ascii_case(id)) {
            let before = current_pins.len();
            current_pins.retain(|p| !p.eq_ignore_ascii_case(id));
            if current_pins.len() != before {
                changed = true;
            }
        }
    }
    changed
}

/// On first upgrade from an older config that had custom `pins` but no `synced_windows_pins` baseline,
/// adopts any Windows taskbar shortcut modified strictly after `config_mtime_s` (meaning it was pinned
/// from Windows after the user last edited Smooth's config) while keeping previously unpinned older items out.
pub fn bootstrap_windows_pins_since(current_pins: &mut Vec<String>, hidden_apps: &mut Vec<String>, windows_pins: &[(String, i64)], config_mtime_s: i64) -> bool {
    if config_mtime_s <= 0 {
        return false;
    }
    let mut changed = false;
    for (id, mtime) in windows_pins {
        if *mtime > config_mtime_s {
            if !current_pins.iter().any(|p| p.eq_ignore_ascii_case(id)) {
                current_pins.push(id.clone());
                changed = true;
            }
            let before = hidden_apps.len();
            hidden_apps.retain(|h| !h.eq_ignore_ascii_case(id));
            if hidden_apps.len() != before {
                changed = true;
            }
        }
    }
    changed
}

/// Explicitly pulls all current Windows taskbar pins into `current_pins` without overwriting existing order.
pub fn merge_windows_pins_all(current_pins: &mut Vec<String>, hidden_apps: &mut Vec<String>, windows_pins: &[String]) -> bool {
    let mut changed = false;
    for id in windows_pins {
        if !current_pins.iter().any(|p| p.eq_ignore_ascii_case(id)) {
            current_pins.push(id.clone());
            changed = true;
        }
        let before = hidden_apps.len();
        hidden_apps.retain(|h| !h.eq_ignore_ascii_case(id));
        if hidden_apps.len() != before {
            changed = true;
        }
    }
    changed
}

/// Extracts normalized lookup tokens (exe stems, base AUMIDs, path tails, and common aliases)
/// from a Windows notification's `aumid` (`PrimaryId` in `wpndatabase.db`) and display `app_name`.
pub fn notification_sender_tokens(aumid: &str, app_name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut push = |raw: &str| {
        let s = raw.trim().to_lowercase();
        if s.len() >= 2 && !out.contains(&s) {
            out.push(s);
        }
    };
    let clean_stem = |path: &str| -> Option<String> {
        let tail = path.rsplit(['\\', '/']).next().unwrap_or(path).trim();
        let stem = tail.strip_suffix(".exe").or_else(|| tail.strip_suffix(".EXE")).unwrap_or(tail);
        (!stem.is_empty()).then(|| stem.to_lowercase())
    };

    let id = aumid.trim();
    if !id.is_empty() {
        push(id);
        if let Some((pkg, _)) = id.split_once('!') {
            push(pkg);
            if let Some((base, _)) = pkg.split_once('_') {
                push(base);
                if let Some(last) = base.rsplit('.').next() {
                    push(last);
                }
            }
        }
        // Known-folder GUID path e.g. `{6D809377-...}\Zalo\Zalo.exe` or full exe path.
        if id.contains('\\') || id.contains('/') {
            if let Some(stem) = clean_stem(id) {
                push(&stem);
            }
        }
        // Squirrel / Electron AUMID e.g. `com.squirrel.Zalo.Zalo` or `com.squirrel.Discord.Discord`.
        if let Some(rest) = id.to_lowercase().strip_prefix("com.squirrel.") {
            for seg in rest.split('.') {
                push(seg);
            }
        }
        // Dotted profile AUMID e.g. `Chrome.ABC123`, `MSEdge._crx_...`, `Brave.XYZ`.
        if let Some((first, _)) = id.split_once('.') {
            if !matches!(first.to_lowercase().as_str(), "com" | "org" | "net" | "io" | "app" | "microsoft" | "windows") {
                push(first);
            }
        }
    }

    let name = app_name.trim();
    if !name.is_empty() {
        push(name);
        let low = name.to_lowercase();
        for (alias_name, exe_stem) in [
            ("google chrome", "chrome"),
            ("microsoft edge", "msedge"),
            ("visual studio code", "code"),
            ("telegram desktop", "telegram"),
            ("microsoft teams", "ms-teams"),
            ("microsoft teams", "teams"),
            ("brave", "brave"),
            ("mozilla firefox", "firefox"),
            ("discord", "discord"),
            ("zalo", "zalo"),
            ("whatsapp", "whatsapp"),
            ("slack", "slack"),
            ("messenger", "messenger"),
            ("nototasks", "nototasks-d2d"),
            ("nototasks", "notoplus-tasks"),
        ] {
            if low == alias_name || low.contains(alias_name) {
                push(exe_stem);
            }
        }
    }
    out
}

fn path_tail_after_guid(aumid: &str) -> Option<String> {
    let trimmed = aumid.trim();
    if trimmed.starts_with('{') {
        if let Some((_, rest)) = trimmed.split_once("}\\") {
            if !rest.is_empty() {
                return Some(format!("\\{}", rest.to_lowercase()));
            }
        }
    }
    None
}

fn exe_stem_lower(path: &str) -> String {
    let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
    file.strip_suffix(".exe").or_else(|| file.strip_suffix(".EXE")).unwrap_or(file).to_lowercase()
}

fn aumid_prefix_match(a: &str, b: &str) -> bool {
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let (al, bl) = (a.to_lowercase(), b.to_lowercase());
    al == bl || al.strip_prefix(&bl).is_some_and(|r| r.starts_with('.') || r.starts_with('!')) || bl.strip_prefix(&al).is_some_and(|r| r.starts_with('.') || r.starts_with('!'))
}

/// Finds the best open window for a notification given `(hwnd, owner_id, win_aumid, win_exe, owner_name)`.
pub fn match_notification_window(aumid: &str, app_name: &str, windows: &[(isize, &str, &str, &str, &str)], active: isize) -> Option<isize> {
    let id = aumid.trim();
    let name = app_name.trim();
    if id.is_empty() && name.is_empty() {
        return None;
    }
    // 1. Exact case-insensitive owner or window AUMID match.
    if !id.is_empty() {
        let exact: Vec<isize> = windows.iter().filter(|w| w.1.eq_ignore_ascii_case(id) || w.2.eq_ignore_ascii_case(id)).map(|w| w.0).collect();
        if let Some(h) = to_show(&exact, active) {
            return Some(h);
        }
        // 2. Dotted/bang prefix match in either direction (e.g. `Chrome.Profile1` <-> `Chrome`).
        let pref: Vec<isize> = windows.iter().filter(|w| aumid_prefix_match(id, w.1) || aumid_prefix_match(id, w.2)).map(|w| w.0).collect();
        if let Some(h) = to_show(&pref, active) {
            return Some(h);
        }
        // 3. Known-folder GUID path suffix match against window executable path.
        if let Some(tail) = path_tail_after_guid(id) {
            let by_path: Vec<isize> = windows.iter().filter(|w| !w.3.is_empty() && w.3.to_lowercase().ends_with(&tail)).map(|w| w.0).collect();
            if let Some(h) = to_show(&by_path, active) {
                return Some(h);
            }
        }
    }
    // 4. Normalized exe-stem / Squirrel / browser token match.
    let tokens = notification_sender_tokens(id, name);
    let by_exe: Vec<isize> = windows
        .iter()
        .filter(|w| {
            if w.3.is_empty() {
                return false;
            }
            let stem = exe_stem_lower(w.3);
            !stem.is_empty() && tokens.contains(&stem)
        })
        .map(|w| w.0)
        .collect();
    if let Some(h) = to_show(&by_exe, active) {
        return Some(h);
    }
    // 5. Case-insensitive display name match.
    if !name.is_empty() {
        let low = name.to_lowercase();
        let by_name: Vec<isize> = windows.iter().filter(|w| !w.4.is_empty() && w.4.to_lowercase() == low).map(|w| w.0).collect();
        if let Some(h) = to_show(&by_name, active) {
            return Some(h);
        }
    }
    None
}

/// Finds the installed app ID matching a notification given `(app_id, app_name, target_exe)`.
pub fn match_notification_app<'a>(aumid: &str, app_name: &str, apps: &[(&'a str, &'a str, &'a str)]) -> Option<&'a str> {
    let id = aumid.trim();
    let name = app_name.trim();
    if id.is_empty() && name.is_empty() {
        return None;
    }
    if !id.is_empty() {
        if let Some(a) = apps.iter().find(|a| a.0.eq_ignore_ascii_case(id)) {
            return Some(a.0);
        }
        if let Some(a) = apps.iter().filter(|a| aumid_prefix_match(id, a.0)).max_by_key(|a| a.0.len()) {
            return Some(a.0);
        }
        if let Some(tail) = path_tail_after_guid(id) {
            if let Some(a) = apps.iter().find(|a| !a.2.is_empty() && a.2.to_lowercase().ends_with(&tail)) {
                return Some(a.0);
            }
        }
    }
    if !name.is_empty() {
        let low = name.to_lowercase();
        if let Some(a) = apps.iter().find(|a| !a.1.is_empty() && a.1.to_lowercase() == low) {
            return Some(a.0);
        }
    }
    let tokens = notification_sender_tokens(id, name);
    if let Some(a) = apps.iter().find(|a| {
        if a.2.is_empty() {
            return false;
        }
        let stem = exe_stem_lower(a.2);
        !stem.is_empty() && tokens.contains(&stem)
    }) {
        return Some(a.0);
    }
    if !name.is_empty() {
        let low = name.to_lowercase();
        if let Some(a) = apps.iter().find(|a| !a.1.is_empty() && (a.1.to_lowercase().contains(&low) || low.contains(&a.1.to_lowercase()))) {
            return Some(a.0);
        }
    }
    None
}

/// Finds a matching System Tray icon index given `(owner_exe, tooltip)` so notifications from
/// tray-minimized apps (e.g. Zalo, Telegram, Discord) can wake their app cleanly.
pub fn match_notification_tray(aumid: &str, app_name: &str, trays: &[(&str, &str)]) -> Option<usize> {
    let tokens = notification_sender_tokens(aumid, app_name);
    if tokens.is_empty() {
        return None;
    }
    if let Some(tail) = path_tail_after_guid(aumid) {
        if let Some(i) = trays.iter().position(|(exe, _)| !exe.is_empty() && exe.to_lowercase().ends_with(&tail)) {
            return Some(i);
        }
    }
    if let Some(i) = trays.iter().position(|(exe, _)| {
        if exe.is_empty() {
            return false;
        }
        let stem = exe_stem_lower(exe);
        !stem.is_empty() && tokens.contains(&stem)
    }) {
        return Some(i);
    }
    let low_name = app_name.trim().to_lowercase();
    if !low_name.is_empty() {
        if let Some(i) = trays.iter().position(|(_, tip)| !tip.is_empty() && tip.to_lowercase().contains(&low_name)) {
            return Some(i);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }
    fn ids(t: &[Task]) -> String {
        t.iter().map(|t| t.id.as_str()).collect()
    }
    #[test]
    fn steam_shortcuts_can_have_different_titles() {
        let id = "steam://rungameid/10";
        assert!(same_steam_game(id, "Game", id, "Game "));
        assert!(same_steam_game(id, "Game Edition", id, "Game: Edition"));
    }
    #[test]
    fn steam_games_can_share_a_title() {
        assert!(!same_steam_game("steam://rungameid/10", "Game", "steam://rungameid/20", "Game"));
    }
    #[test]
    fn shortcuts_without_a_steam_id_still_match_by_name() {
        let id = "steam://rungameid/10";
        assert!(same_steam_game("Shortcut", "Game", id, "Game"));
        assert!(!same_steam_game("Shortcut", "Other", id, "Game"));
    }
    #[test]
    fn a_message_shows_the_window_in_use() {
        assert_eq!(to_show(&[], 7), None);
        assert_eq!(to_show(&[1, 2], 7), Some(1));
        // Already in front: that one stays, instead of the next one coming or it being put away.
        assert_eq!(to_show(&[1], 1), Some(1));
        assert_eq!(to_show(&[1, 2], 2), Some(2));
    }
    #[test]
    fn apps_that_were_opened() {
        let t = |id: &str, windows: &[isize]| Task { id: id.into(), windows: windows.to_vec(), pinned: false };
        let before = [t("a", &[]), t("b", &[1]), t("c", &[2])];
        let now = [t("a", &[3]), t("b", &[1, 4]), t("c", &[]), t("d", &[5]), t("e", &[])];
        assert_eq!(opened(&before, &now).map(|t| t.id.as_str()).collect::<String>(), "ad");
        assert_eq!(opened(&now, &now).count(), 0);
    }
    #[test]
    fn pins_first_then_open_ones() {
        let mut o = vec![];
        let w = [(1, "x".to_string()), (2, "b".into()), (3, "y".into()), (4, "x".into())];
        let t = arrange(&mut o, &s(&["a", "b"]), &w, &[]);
        assert_eq!(ids(&t), "abxy");
        assert_eq!((t[2].windows.as_slice(), t[2].pinned, t[0].windows.len()), (&[1, 4][..], false, 0));
        // Moved by the user: the arrangement holds, a closed app leaves, a new pin finds its place.
        o = s(&["x", "a", "b", "y"]);
        let t = arrange(&mut o, &s(&["a", "c", "b"]), &w[..2], &[]);
        assert_eq!(ids(&t), "xacb");
        assert_eq!(ids(&arrange(&mut o, &s(&["a"]), &w, &s(&["x"]))), "aby");
    }
    #[test]
    fn a_screen_with_only_its_own_windows() {
        let w = [(1, "x".to_string()), (2, "b".into()), (3, "y".into()), (4, "x".into())];
        let all = arrange(&mut vec![], &s(&["a", "b"]), &w, &[]);
        let there = only(&all, false, |h| h == 3 || h == 4);
        assert_eq!(ids(&there), "xy");
        assert_eq!(there[0].windows, [4], "not the one on the other screen");
        let main = only(&all, true, |h| h == 1);
        assert_eq!((ids(&main).as_str(), main[1].windows.len()), ("abx", 0), "pins stay, without a mark");
    }
    #[test]
    fn a_helper_belongs_to_its_app() {
        let apps = [("Steam", r"C:\Steam\steam.exe"), ("Vpn", r"C:\P\Vpn\Vpn.Launcher.exe"), ("Go", r"C:\P\go.exe")];
        assert_eq!(match_app("", r"C:\Steam\bin\cef\steamwebhelper.exe", &apps), Some(0));
        assert_eq!(match_app("", r"C:\P\Vpn\v5.1\Vpn.Client.exe", &apps), Some(1));
        assert_eq!(match_app("", r"C:\Steam\steamapps\common\World\steamworld.exe", &apps), None, "a game is not Steam");
        assert_eq!(match_app("", r"C:\Steam\steamreport.exe", &apps), None, "next to the app, not below it");
        assert_eq!(match_app("", r"C:\P\Other\gopher.exe", &apps), None, "too short a name to go by");
    }
    #[test]
    fn pins_that_cannot_be_started_are_exchanged() {
        let apps = [("Edge", r"C:\Edge\msedge.exe"), ("Steam", r"C:\Steam\steam.exe"), ("Vpn", r"C:\P\Vpn\Vpn.Launcher.exe")];
        let shortcuts = [("Vpn.Taskbar", r"C:\P\Vpn\Vpn.Launcher.exe"), ("Only.Pinned", r"D:\only.exe"), ("Edge", r"C:\old.exe")];
        let shortcuts = shortcuts.map(|(id, exe)| Shortcut { id: id.into(), program: exe.into(), file: format!(r"C:\Pins\{id}.lnk"), ..Default::default() });
        let pins = s(&["Edge", r"C:\Steam\bin\cef\steamwebhelper.exe", "Vpn.Taskbar", "Gone", r"C:\other.exe", "Steam", "Only.Pinned"]);
        let good = mend(&pins, &shortcuts, &apps);
        assert_eq!(good, s(&["Edge", "Steam", "Vpn", "Gone", r"C:\other.exe", r"D:\only.exe"]));
        assert_eq!(mend(&good, &shortcuts, &apps), good);
        assert_eq!(mend(&pins, &shortcuts, &[]), pins, "before the apps are known");
    }
    #[test]
    fn profiles_of_a_browser_stay_apart() {
        let apps = [("Browser", r"C:\B\browser.exe")];
        let own = |n: u8| Shortcut { id: format!("Browser.UserData.Profile{n}"), program: String::new(), file: format!(r"C:\Pins\{n}\Browser.lnk"), ..Default::default() };
        let shortcuts = [own(1), own(2), Shortcut { id: "Browser".into(), program: String::new(), file: r"C:\Pins\Browser.lnk".into(), ..Default::default() }];
        let pins = s(&["Browser.UserData.Profile1", "Browser", "Browser.UserData.Profile2"]);
        assert_eq!(mend(&pins, &shortcuts, &apps), s(&[r"C:\Pins\1\Browser.lnk", "Browser", r"C:\Pins\2\Browser.lnk"]));
        assert_eq!(own_shortcut("Browser.UserData.Profile2", &shortcuts, &apps), Some(r"C:\Pins\2\Browser.lnk"));
        assert_eq!(own_shortcut("Browser", &shortcuts, &apps), None, "an app of its own");
        assert_eq!(own_shortcut("", &shortcuts, &apps), None);
        assert_eq!(own_shortcut("Browser.UserData.Profile3", &shortcuts, &apps), None);
    }
    #[test]
    fn pins_that_come_late_still_lead() {
        let w = [(1, "c".to_string()), (2, "x".into()), (3, "a".into())];
        let mut o = vec![];
        arrange(&mut o, &[], &w, &[]);
        let pins = s(&["a", "b", "c"]);
        pins_first(&mut o, &pins);
        assert_eq!(ids(&arrange(&mut o, &pins, &w, &[])), "abcx");
    }
    #[test]
    fn media_owner_needs_one_task_even_with_several_windows() {
        let work = ("work.lnk", "Browser.Work", r"C:\Apps\Browser.exe");
        let home = ("home.lnk", "Browser.Home", work.2);
        let windows = [work, home, work];
        assert_eq!(media_owner("browser.WORK", windows.into_iter()), Some("work.lnk"));
        assert_eq!(media_owner("browser.exe", windows.into_iter()), None);
        assert_eq!(media_owner(work.2, windows.into_iter()), None);
        assert_eq!(media_owner("BROWSER.exe", [work, work].into_iter()), Some("work.lnk"));
        assert_eq!(media_owner("", [("task", "", "")].into_iter()), None);
    }

    #[test]
    fn whose_window() {
        let apps = [
            ("Brave", r"C:\Brave\brave.exe"),
            ("Discord.Discord", r"C:\L\Discord\Update.exe"),
            ("Edge", r"C:\Edge\msedge.exe"),
            ("Kit", r"C:\Windows\explorer.exe"),
            ("Microsoft.Windows.Explorer", ""),
        ];
        assert_eq!(match_app("", r"C:\Windows\Explorer.EXE", &apps), Some(4));
        assert_eq!(match_app("brave", r"C:\other.exe", &apps), Some(0));
        assert_eq!(match_app("", r"c:\edge\MSEDGE.exe", &apps), Some(2));
        assert_eq!(match_app("", r"C:\L\Discord\app-1.0\Discord.exe", &apps), Some(1));
        let apps = [("Discord.Discord", r"C:\L\Discord\Discord.exe")];
        assert_eq!(match_app("", r"C:\L\discord\app-1.0\Discord.exe", &apps), Some(0));
        assert_eq!(match_app("", r"C:\L\Discord\app-1.0\Tool.exe", &apps), None);
        assert_eq!(match_app("Unknown", r"C:\L\tool.exe", &apps), None);
        assert_eq!(match_app("", "", &[("a", "")]), None);
    }

    #[test]
    fn windows_pin_delta_merges_additions_and_removals_preserving_custom_order() {
        let mut custom = s(&["smooth-only", "edge", "explorer"]);
        let mut hidden = s(&["notepad"]);
        let prev = s(&["explorer", "edge"]);
        let next = s(&["explorer", "notepad"]);
        assert!(sync_windows_pin_delta(&mut custom, &mut hidden, &prev, &next));
        assert_eq!(custom, s(&["smooth-only", "explorer", "notepad"]));
        assert!(hidden.is_empty());
        // No-op when Windows pins did not change.
        assert!(!sync_windows_pin_delta(&mut custom, &mut hidden, &next, &next));
    }

    #[test]
    fn bootstrap_adopts_only_windows_pins_newer_than_config_and_manual_merge_adds_all() {
        let mut custom = s(&["smooth-only", "explorer"]);
        let mut hidden = s(&["newly-pinned"]);
        let win_pins = vec![("explorer".to_string(), 100), ("old-unpinned".to_string(), 150), ("newly-pinned".to_string(), 300)];
        assert!(bootstrap_windows_pins_since(&mut custom, &mut hidden, &win_pins, 200));
        assert_eq!(custom, s(&["smooth-only", "explorer", "newly-pinned"]));
        assert!(hidden.is_empty());

        assert!(merge_windows_pins_all(&mut custom, &mut hidden, &s(&["explorer", "old-unpinned", "newly-pinned"])));
        assert_eq!(custom, s(&["smooth-only", "explorer", "newly-pinned", "old-unpinned"]));
    }

    #[test]
    fn notification_routing_matches_browsers_squirrel_guid_paths_uwp_and_tray_apps() {
        let windows = [
            (101, "Chrome", "Chrome", r"C:\Program Files\Google\Chrome\Application\chrome.exe", "Google Chrome"),
            (102, "MSEdge", "MSEdge", r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe", "Microsoft Edge"),
            (103, "ZaloApp", "", r"C:\Users\Admin\AppData\Local\Programs\Zalo\Zalo.exe", "Zalo"),
            (104, "Microsoft.Teams_8wekyb3d8bbwe!Teams", "Microsoft.Teams_8wekyb3d8bbwe!Teams", r"C:\Program Files\WindowsApps\Teams\ms-teams.exe", "Microsoft Teams"),
        ];
        // Profile-suffixed Chrome & Edge AUMIDs resolve to their live browser windows.
        assert_eq!(match_notification_window("Chrome.7219A0B1", "Google Chrome", &windows, 0), Some(101));
        assert_eq!(match_notification_window("MSEdge._crx_abcd", "Microsoft Edge", &windows, 0), Some(102));
        // Known-folder GUID path and Squirrel AUMID resolve to Zalo's live window.
        assert_eq!(match_notification_window(r"{6D809377-6EBF-4595-8BE9-D57E484D3717}\Zalo\Zalo.exe", "Zalo", &windows, 0), Some(103));
        assert_eq!(match_notification_window("com.squirrel.Zalo.Zalo", "", &windows, 0), Some(103));
        // Case-insensitive UWP match & display-name-only fallback (when Windows omits AUMID).
        assert_eq!(match_notification_window("microsoft.teams_8wekyb3d8bbwe!teams", "Microsoft Teams", &windows, 0), Some(104));
        assert_eq!(match_notification_window("", "Google Chrome", &windows, 0), Some(101));
        assert_eq!(match_notification_window("", "", &windows, 0), None);

        // Installed app resolution for closed or tray-minimized apps.
        let apps = [
            ("Chrome", "Google Chrome", r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
            ("Zalo.App", "Zalo", r"C:\Users\Admin\AppData\Local\Programs\Zalo\Zalo.exe"),
            ("Telegram.TelegramDesktop", "Telegram Desktop", r"C:\Users\Admin\AppData\Roaming\Telegram Desktop\Telegram.exe"),
        ];
        assert_eq!(match_notification_app("Chrome.UserData.Profile1", "Google Chrome", &apps), Some("Chrome"));
        assert_eq!(match_notification_app("com.squirrel.Zalo.Zalo", "Zalo", &apps), Some("Zalo.App"));
        assert_eq!(match_notification_app("", "Telegram Desktop", &apps), Some("Telegram.TelegramDesktop"));

        // Tray-only fallback matches by exe stem or tooltip.
        let trays = [(r"C:\Users\Admin\AppData\Local\Discord\app-1.0\Discord.exe", "Discord"), (r"C:\Users\Admin\AppData\Local\Programs\Zalo\Zalo.exe", "Zalo PC")];
        assert_eq!(match_notification_tray("com.squirrel.Discord.Discord", "Discord", &trays), Some(0));
        assert_eq!(match_notification_tray(r"{6D809377-6EBF-4595-8BE9-D57E484D3717}\Zalo\Zalo.exe", "Zalo", &trays), Some(1));
        assert_eq!(match_notification_tray("Unknown.App", "Unrelated", &trays), None);
    }
}
