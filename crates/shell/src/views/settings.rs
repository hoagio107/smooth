//! Settings. Each page is a list of rows; every change applies at once.
use super::bar::{limit, utc};
use super::welcome::mark;
use crate::state::*;
use crate::ui::*;
use smooth_core::config::*;
use smooth_core::date::minutes;
use smooth_core::i18n::{plural, tr};
use smooth_core::release::Version;
use smooth_core::usage::seats;
use smooth_core::{rect, Rect};
use std::rc::Rc;

pub const W: f32 = 880.0;
pub const H: f32 = 620.0;
const NAV: f32 = 216.0;
const ROW_PAD: f32 = 16.0;
const ROW_RADIUS: f32 = 14.0;

fn page(p: Page) -> (char, &'static str) {
    match p {
        Page::General => (g::SETTINGS, tr("General")),
        Page::Look => (g::BRUSH, tr("Appearance")),
        Page::Bar => (g::APPS, tr("Bar")),
        Page::Home => (g::HOME, tr("Home panel")),
        Page::NotoTasks => (g::TODO, "NotoTasks"),
        Page::Search => (g::SEARCH, tr("Start and search")),
        Page::Alerts => (g::BELL, tr("Notifications")),
        Page::Keys => (g::KEYBOARD, tr("Shortcuts")),
        Page::Ai => (g::BOLT, tr("AI limits")),
        Page::Feeds => (g::GLOBE, tr("Weather and accounts")),
        Page::Privacy => (g::SHIELD, tr("Privacy")),
        Page::About => (g::INFO, tr("About")),
    }
}

pub fn draw(ui: &mut Ui, p: Page) {
    let c = ui.c;
    let mut a = ui.p.area();
    let mut nav = a.cut_left(NAV).inset(12.0, 14.0);
    let mut top = nav.cut_top(46.0);
    top.cut_left(8.0);
    mark(ui, top.cut_left(22.0).center(20.0, 20.0));
    top.cut_left(10.0);
    ui.text(smooth_core::APP, top, 15.0, 600, c.text);
    nav.cut_top(6.0);
    for x in Page::ALL {
        let r = nav.cut_top(40.0).inset(0.0, 1.5);
        let on = x == p;
        let (gl, name) = page(x);
        if on {
            ui.out.ring = Some((r, 12.0));
        }
        ui.spot(r, name, 12.0, Act::Open(What::Settings(x))).role = Role::Radio(on);
        let mut q = r.inset(11.0, 0.0);
        ui.p.icon(gl, q.cut_left(18.0), 15.0, if on { c.accent } else { c.dim });
        q.cut_left(11.0);
        ui.text(name, q, 13.0, if on { 600 } else { 400 }, c.text);
        if x == Page::About && ui.st.update.newer().is_some() {
            ui.p.circle(r.right() - 14.0, r.cy(), 3.5, c.accent);
        }
    }
    ui.p.fill(rect(a.x, a.y + 16.0, 1.0, a.h - 32.0), 0.0, c.line);
    let mut a = a.inset(26.0, 16.0);
    let mut head = a.cut_top(42.0);
    ui.icon_button(head.cut_right(34.0).center(32.0, 32.0), g::CLOSE, tr("Close"), Act::Close);
    ui.text(page(p).1, head, 20.0, 600, c.text);
    a.cut_top(8.0);
    // Measure the page by laying it out without painting.
    let h = {
        let mut l = List { ui, a: rect(0.0, 0.0, a.w, 1e5), dry: true };
        rows(&mut l, p);
        1e5 - l.a.h
    };
    ui.out.body = Some((a, h + 12.0));
}

pub fn body(ui: &mut Ui, p: Page) {
    let a = ui.p.area();
    rows(&mut List { ui, a, dry: false }, p);
}

struct List<'u, 'a, 'p> {
    ui: &'u mut Ui<'a, 'p>,
    a: Rect,
    dry: bool,
}

type Pick<'x> = (&'x str, bool, Change);

impl List<'_, '_, '_> {
    fn section(&mut self, s: &str) {
        self.a.cut_top(8.0);
        let r = self.a.cut_top(28.0);
        if !self.dry {
            self.ui.text(s, r.inset(4.0, 0.0), 12.5, 600, self.ui.c.dim);
        }
    }
    /// Inline controls use the padded content area. A switch uses the entire card.
    fn row(&mut self, title: &str, sub: &str, ctl: f32) -> Option<Rect> {
        self.card(title, sub, ctl).map(|r| r.inset(ROW_PAD, 0.0))
    }
    fn card(&mut self, title: &str, sub: &str, ctl: f32) -> Option<Rect> {
        let r = self.a.cut_top(if sub.is_empty() { 50.0 } else { 62.0 }).inset(0.0, 3.0);
        if self.dry {
            return None;
        }
        let c = self.ui.c;
        self.ui.p.fill(r, ROW_RADIUS, c.card);
        let q = r.inset(ROW_PAD, 0.0);
        let w = q.w - ctl - 14.0;
        if sub.is_empty() {
            self.ui.text(title, rect(q.x, q.y, w, q.h), 13.5, 400, c.text);
        } else {
            self.ui.text(title, rect(q.x, q.y + 9.0, w, 20.0), 13.5, 400, c.text);
            self.ui.text(sub, rect(q.x, q.y + 29.0, w, 18.0), 12.0, 400, c.faint);
        }
        Some(r)
    }
    fn toggle(&mut self, title: &str, sub: &str, on: bool, f: fn(&mut Config)) {
        self.switch(title, sub, on, Act::Set(Rc::new(f)));
    }
    fn switch(&mut self, title: &str, sub: &str, on: bool, act: Act) {
        if let Some(r) = self.card(title, sub, 44.0) {
            self.ui.toggle(r, ROW_PAD, ROW_RADIUS, on, title, act);
        }
    }
    fn pick(&mut self, title: &str, sub: &str, items: &[Pick]) {
        self.choose(title, sub, &items.iter().map(|(l, on, f)| (l.to_string(), *on, Act::Set(f.clone()))).collect::<Vec<_>>());
    }
    fn choose(&mut self, title: &str, sub: &str, items: &[(String, bool, Act)]) {
        let w = items.iter().map(|i| self.ui.p.measure(&i.0, 12.5, 600)).fold(0.0, f32::max) + 26.0;
        let w = (w * items.len() as f32).min((self.a.w - 2.0 * ROW_PAD) * 0.62);
        let Some(q) = self.row(title, sub, w) else { return };
        let r = rect(q.right() - w, q.cy() - 17.0, w, 34.0);
        let from = self.ui.out.spots.len();
        self.ui.segments(r, items);
        // Whoever cannot see the row hears which one it is.
        self.ui.out.spots[from..].iter_mut().for_each(|s| s.detail = title.into());
    }
    /// A choice among many, which opens as a menu under the pointer.
    fn select(&mut self, title: &str, sub: &str, label: &str, widest: f32, menu: Menu) {
        let w = (widest + 52.0).min((self.a.w - 2.0 * ROW_PAD) * 0.5);
        let Some(q) = self.row(title, sub, w) else { return };
        let r = rect(q.right() - w, q.cy() - 16.0, w, 32.0);
        self.ui.p.icon(g::DOWN, rect(r.right() - 30.0, r.y, 20.0, r.h), 12.0, self.ui.c.dim);
        self.ui.button(r.inset(0.0, 0.0), None, label, Kind::Normal, Act::Open(What::Menu(menu))).detail = title.into();
    }
    fn button(&mut self, title: &str, sub: &str, label: &str, act: Act) {
        let w = self.ui.p.measure(label, 13.0, 600) + 32.0;
        if let Some(q) = self.row(title, sub, w) {
            self.ui.button(rect(q.right() - w, q.cy() - 16.0, w, 32.0), None, label, Kind::Normal, act).detail =
                [title, sub].iter().filter(|s| !s.is_empty()).map(|s| s.to_string()).collect::<Vec<_>>().join(", ");
        }
    }
    fn field(&mut self, title: &str, sub: &str, f: Field, hint: &str) {
        let w = (self.a.w - 2.0 * ROW_PAD) * 0.36;
        if let Some(q) = self.row(title, sub, w) {
            self.ui.field(rect(q.right() - w, q.cy() - 17.0, w, 34.0), f, hint, None, 13.0);
            if let Some(s) = self.ui.out.spots.last_mut() {
                s.detail = title.into();
            }
        }
    }
    fn note(&mut self, s: &str) {
        let w = self.a.w - 8.0;
        let h = self.ui.p.shared().measure(s, 12.5, 400, Some(w)).1;
        let r = self.a.cut_top(h + 12.0);
        if !self.dry {
            self.ui.para(s, rect(r.x + 4.0, r.y + 4.0, w, h), 12.5, self.ui.c.dim);
        }
    }
}

macro_rules! picks {
    ($cur:expr, $a:ident . $b:ident; $($label:expr => $val:expr),+ $(,)?) => {
        &[$(($label, $cur == $val, Rc::new(|c: &mut Config| c.$a.$b = $val) as Change)),+]
    };
}

pub fn island_name(i: Island) -> &'static str {
    match i {
        Island::Status => tr("Clock and status"),
        Island::Clock => tr("Date and clock"),
        Island::Tray => tr("Tray icons"),
        Island::Pill => tr("Pill"),
        Island::Apps => tr("Apps"),
        Island::Memory => tr("Memory"),
        Island::Cpu => tr("Processor"),
        Island::Disk => tr("Disks"),
        Island::Network => tr("Network"),
        Island::Ai => tr("AI limits"),
        Island::Github => "GitHub",
        Island::ScreenTime => tr("Screen time"),
        Island::Wallpaper => tr("Wallpaper"),
        Island::ShowDesktop => tr("Show desktop"),
    }
}

fn rows(l: &mut List, p: Page) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    match p {
        Page::General => {
            l.section(tr("Basics"));
            let all = smooth_core::i18n::locales();
            let label = smooth_core::i18n::find(&cfg.general.language).map_or(tr("Auto"), |l| l.name());
            let widest = all.iter().map(|l| l.name()).chain([tr("Auto")]).map(|n| l.ui.p.measure(n, 13.0, 600)).fold(0.0, f32::max);
            l.select(tr("Language"), "", label, widest, Menu::Language);
            l.field(tr("What to call you"), "", Field::Name, st.user.split(' ').next().unwrap_or(""));
            l.pick(tr("Size"), "", picks!(cfg.general.size, general.size; tr("Small") => Size::Small, tr("Normal") => Size::Normal, tr("Large") => Size::Large, tr("Larger") => Size::Larger));
            l.pick(tr("Clock"), "", picks!(cfg.general.clock, general.clock; tr("Automatic") => Clock::Auto, tr("24 h") => Clock::H24, tr("12 h") => Clock::H12));
            l.toggle(tr("Lunar clock"), tr("Show large time beside date and Vietnamese lunar date"), cfg.general.lunar_clock, |c| c.general.lunar_clock ^= true);
            l.toggle(tr("Week starts on Monday"), "", cfg.general.week_starts_monday, |c| c.general.week_starts_monday ^= true);
            l.section("Windows");
            l.switch(tr("Start with Windows"), "", st.autostart, Act::Autostart(!st.autostart));
            l.toggle(tr("Replace the taskbar"), tr("The Windows taskbar hides while this runs"), cfg.general.replace_taskbar, |c| c.general.replace_taskbar ^= true);
            l.toggle(tr("Step aside for games"), tr("Hides the bar in full-screen games. Win and Alt+Tab follow your shortcut settings"), cfg.games.step_aside, |c| c.games.step_aside ^= true);
        }
        Page::Look => {
            l.section(tr("Glass"));
            l.pick(tr("Theme"), "", picks!(cfg.look.theme, look.theme; tr("Dark") => Theme::Dark, tr("Light") => Theme::Light, tr("Like Windows") => Theme::Auto));
            l.pick(
                tr("Background"),
                tr("Live blurs what is behind; wallpaper costs less"),
                picks!(cfg.look.glass, look.glass; tr("Live") => Glass::Live, tr("Wallpaper") => Glass::Wallpaper, tr("Solid") => Glass::Solid),
            );
            if let Some(q) = l.row(tr("Tint"), tr("How strongly the glass is coloured"), 230.0) {
                let r = rect(q.right() - 220.0, q.cy() - 15.0, 220.0, 30.0);
                l.ui.slider(r, (cfg.look.tint - 0.3) / 0.65, None, tr("Tint"), Slide::Tint);
            }
            accent(l);
            l.toggle(tr("Pill shadows"), tr("Show drop shadows behind bar islands"), cfg.look.pill_shadow, |c| c.look.pill_shadow ^= true);
            l.toggle(tr("Pill borders"), tr("Show rim outlines around bar islands"), cfg.look.pill_border, |c| c.look.pill_border ^= true);
            l.field(tr("Typeface"), tr("Name of an installed font; empty for the system one"), Field::Font, "Segoe UI");
            l.section(tr("Motion"));
            l.pick(tr("Character"), "", picks!(cfg.look.style, look.style; tr("Springy") => MotionStyle::Springy, tr("Calm") => MotionStyle::Calm));
            l.pick(tr("Speed"), "", picks!(cfg.look.speed, look.speed; tr("Relaxed") => MotionSpeed::Relaxed, tr("Normal") => MotionSpeed::Normal, tr("Snappy") => MotionSpeed::Snappy));
            l.toggle(tr("Scroll long titles"), "", cfg.look.marquee, |c| c.look.marquee ^= true);
            l.toggle(tr("Colour from the album cover"), "", cfg.look.album_colour, |c| c.look.album_colour ^= true);
            if !st.look.animations {
                l.note(tr("Animation effects are switched off in Windows, so everything appears at once here too."));
            }
        }
        Page::Bar => {
            l.section(tr("Position"));
            l.pick(
                tr("Layout"),
                tr("Smooth keeps one floating bar; Mac adds a top menu bar and a bottom dock"),
                picks!(cfg.bar.style, bar.style; "Smooth" => BarStyle::Smooth, "Mac" => BarStyle::Mac),
            );
            if cfg.bar.style == BarStyle::Smooth {
                l.pick(tr("Place on the screen"), "", picks!(cfg.bar.edge, bar.edge; tr("Bottom") => Edge::Bottom, tr("Top") => Edge::Top));
            }
            l.toggle(tr("On every screen"), "", cfg.bar.all_screens, |c| c.bar.all_screens ^= true);
            if cfg.bar.all_screens {
                l.pick(
                    tr("Open apps"),
                    tr("On the bar of each screen"),
                    picks!(cfg.bar.apps_on, bar.apps_on; tr("All") => AppsOn::Everywhere, tr("All on main") => AppsOn::MainAndOwn, tr("Only its own") => AppsOn::Own),
                );
            }
            if cfg.bar.style == BarStyle::Smooth {
                l.toggle(tr("Floating panels"), tr("Open panels without moving the icons on the bar"), cfg.bar.floating_panels, |c| c.bar.floating_panels ^= true);
                l.toggle(tr("Bar background"), tr("Keep a solid strip behind the bar over full-screen windows"), cfg.bar.backdrop, |c| c.bar.backdrop ^= true);
                l.pick(
                    tr("Hide by itself"),
                    tr("Touch the screen edge to bring it back"),
                    picks!(cfg.bar.hide, bar.hide; tr("Never") => Hide::Never, tr("When in the way") => Hide::Covered, tr("Always") => Hide::Always),
                );
                match cfg.bar.hide {
                    Hide::Never => l.toggle(tr("Keep space for the bar"), tr("Maximised windows end above it"), cfg.bar.reserve_space, |c| c.bar.reserve_space ^= true),
                    Hide::Covered => l.note(tr("The bar leaves while a window reaches it. The pill still comes out for notifications, codes and the volume.")),
                    Hide::Always => l.note(tr("The pill still comes out for notifications, codes and the volume.")),
                }
            } else {
                l.section(tr("Mac top bar"));
                l.pick(
                    tr("Top bar height"),
                    "",
                    &[
                        (tr("Compact"), cfg.bar.mac.top_height == MacTopHeight::Compact, Rc::new(|c: &mut Config| c.bar.mac.top_height = MacTopHeight::Compact) as Change),
                        (tr("Normal"), cfg.bar.mac.top_height == MacTopHeight::Normal, Rc::new(|c: &mut Config| c.bar.mac.top_height = MacTopHeight::Normal) as Change),
                    ],
                );
                l.toggle(tr("Top bar background"), tr("Unified frosted glass bar across the top of the screen"), cfg.bar.mac.top_bar_backdrop, |c| c.bar.mac.top_bar_backdrop ^= true);
                l.pick(
                    tr("Top bar visibility"),
                    tr("Touch the screen edge to bring it back"),
                    &[
                        (tr("Never"), cfg.bar.mac.top_hide == Hide::Never, Rc::new(|c: &mut Config| c.bar.mac.top_hide = Hide::Never) as Change),
                        (tr("When in the way"), cfg.bar.mac.top_hide == Hide::Covered, Rc::new(|c: &mut Config| c.bar.mac.top_hide = Hide::Covered) as Change),
                        (tr("Always"), cfg.bar.mac.top_hide == Hide::Always, Rc::new(|c: &mut Config| c.bar.mac.top_hide = Hide::Always) as Change),
                    ],
                );
                if cfg.bar.mac.top_hide == Hide::Never {
                    l.toggle(tr("Keep space for the top bar"), tr("Maximised windows end below the top bar"), cfg.bar.mac.top_reserve_space, |c| c.bar.mac.top_reserve_space ^= true);
                }
                l.toggle(tr("Separate date and clock"), tr("Place the date and clock independently from status icons"), cfg.bar.mac.split_clock, |c| c.bar.mac.split_clock ^= true);
                if cfg.bar.mac.split_clock {
                    l.pick(
                        tr("Date and clock"),
                        "",
                        &[
                            (tr("Left"), cfg.bar.mac.clock_zone == MacZone::Left, Rc::new(|c: &mut Config| c.bar.mac.clock_zone = MacZone::Left) as Change),
                            (tr("Center"), cfg.bar.mac.clock_zone == MacZone::Center, Rc::new(|c: &mut Config| c.bar.mac.clock_zone = MacZone::Center) as Change),
                            (tr("Right"), cfg.bar.mac.clock_zone == MacZone::Right, Rc::new(|c: &mut Config| c.bar.mac.clock_zone = MacZone::Right) as Change),
                        ],
                    );
                }
                l.pick(
                    tr("Pill"),
                    "",
                    &[
                        (tr("Left"), cfg.bar.mac.pill_zone == MacZone::Left, Rc::new(|c: &mut Config| c.bar.mac.pill_zone = MacZone::Left) as Change),
                        (tr("Center"), cfg.bar.mac.pill_zone == MacZone::Center, Rc::new(|c: &mut Config| c.bar.mac.pill_zone = MacZone::Center) as Change),
                        (tr("Right"), cfg.bar.mac.pill_zone == MacZone::Right, Rc::new(|c: &mut Config| c.bar.mac.pill_zone = MacZone::Right) as Change),
                    ],
                );
                l.pick(
                    tr("Stats"),
                    "",
                    &[
                        (tr("Left"), cfg.bar.mac.stats_zone == MacZone::Left, Rc::new(|c: &mut Config| c.bar.mac.stats_zone = MacZone::Left) as Change),
                        (tr("Center"), cfg.bar.mac.stats_zone == MacZone::Center, Rc::new(|c: &mut Config| c.bar.mac.stats_zone = MacZone::Center) as Change),
                        (tr("Right"), cfg.bar.mac.stats_zone == MacZone::Right, Rc::new(|c: &mut Config| c.bar.mac.stats_zone = MacZone::Right) as Change),
                    ],
                );
                l.pick(
                    tr("Status and tray"),
                    "",
                    &[
                        (tr("Left"), cfg.bar.mac.status_zone == MacZone::Left, Rc::new(|c: &mut Config| c.bar.mac.status_zone = MacZone::Left) as Change),
                        (tr("Center"), cfg.bar.mac.status_zone == MacZone::Center, Rc::new(|c: &mut Config| c.bar.mac.status_zone = MacZone::Center) as Change),
                        (tr("Right"), cfg.bar.mac.status_zone == MacZone::Right, Rc::new(|c: &mut Config| c.bar.mac.status_zone = MacZone::Right) as Change),
                    ],
                );
                l.section(tr("Mac bottom dock"));
                l.pick(
                    tr("Bottom dock visibility"),
                    tr("Touch the screen edge to bring it back"),
                    &[
                        (tr("Never"), cfg.bar.mac.dock_hide == Hide::Never, Rc::new(|c: &mut Config| c.bar.mac.dock_hide = Hide::Never) as Change),
                        (tr("When in the way"), cfg.bar.mac.dock_hide == Hide::Covered, Rc::new(|c: &mut Config| c.bar.mac.dock_hide = Hide::Covered) as Change),
                        (tr("Always"), cfg.bar.mac.dock_hide == Hide::Always, Rc::new(|c: &mut Config| c.bar.mac.dock_hide = Hide::Always) as Change),
                    ],
                );
                if cfg.bar.mac.dock_hide == Hide::Never {
                    l.toggle(tr("Keep space for the dock"), tr("Maximised windows end above the dock"), cfg.bar.mac.dock_reserve_space, |c| c.bar.mac.dock_reserve_space ^= true);
                }
            }
            l.section(tr("Islands"));
            l.note(tr("Drag islands along the bar to arrange them."));
            l.button(tr("Tray icons"), "", tr("Choose"), Act::Open(What::Quick(Quick::Tray)));
            l.button(tr("Windows taskbar pins"), tr("Pull apps pinned from Windows into Smooth Bar"), tr("Sync now"), Act::SyncWindowsPins);
            for i in Island::ALL.iter().copied().filter(|i| !i.fixed() && *i != Island::Tray && *i != Island::Clock) {
                let on = cfg.bar.order.contains(&i);
                l.switch(island_name(i), "", on, Act::Set(Rc::new(move |c| if on { c.bar.order.retain(|x| *x != i) } else { c.bar.order.push(i) })));
            }
            if cfg.bar.order.contains(&Island::Disk) {
                l.pick(tr("On the disk island"), "", picks!(cfg.bar.disk, bar.disk; tr("Free space") => DiskShows::Free, tr("Activity") => DiskShows::Activity));
            }
            if cfg.bar.style == BarStyle::Smooth && cfg.bar.order.iter().any(|i| matches!(i, Island::Memory | Island::Cpu | Island::Disk)) {
                l.toggle(tr("Compact stats"), tr("Show Disk, Memory and Processor as icons with circular gauges"), cfg.bar.compact_stats, |c| c.bar.compact_stats ^= true);
            }
            if cfg.bar.style == BarStyle::Smooth && cfg.bar.order.iter().any(|i| crate::layout::is_stat_island(*i)) {
                l.pick(
                    tr("Stats position"),
                    tr("Keep Disk, Memory, Processor and Network inline or dock to an edge"),
                    picks!(cfg.bar.stats_position, bar.stats_position; tr("Inline") => StatsPosition::Inline, tr("Left") => StatsPosition::Left, tr("Right") => StatsPosition::Right),
                );
            }
            if cfg.bar.style == BarStyle::Smooth {
                l.pick(
                    tr("Status and clock position"),
                    tr("Keep clock, Wi-Fi, volume and tray inline or dock to an edge"),
                    picks!(cfg.bar.status_position, bar.status_position; tr("Inline") => StatsPosition::Inline, tr("Left") => StatsPosition::Left, tr("Right") => StatsPosition::Right),
                );
            }
            l.section(tr("Optimize"));
            let argus_sub = if st.argus_exe.is_some() {
                if st.argus_replaces_taskmgr {
                    tr("Argus found · replaces Windows Task Manager")
                } else {
                    tr("Argus installed on this PC")
                }
            } else {
                tr("Argus is not installed (falls back to Task Manager)")
            };
            l.toggle(tr("Use Argus as Task Manager"), argus_sub, cfg.optimize.use_argus, |c| c.optimize.use_argus ^= true);
            l.toggle(tr("Show End task in Memory and Processor"), tr("Add a one-click End task button beside non-system processes"), cfg.optimize.stats_end_task, |c| {
                c.optimize.stats_end_task ^= true
            });
            if st.argus_exe.is_some() {
                l.button("Argus", argus_sub, tr("Open Argus"), Act::OpenTaskManager);
            }
            l.toggle(tr("Show Optimize in Memory and Processor"), tr("Adds a one-click Optimize button and service restore controls to stats popovers"), cfg.optimize.show_in_stats, |c| {
                c.optimize.show_in_stats ^= true
            });
            if cfg.optimize.show_in_stats {
                l.toggle(tr("Trim idle RAM"), tr("Release unused working-set memory from background apps"), cfg.optimize.trim_ram, |c| c.optimize.trim_ram ^= true);
                l.toggle(tr("Efficiency mode for background apps"), tr("Throttle unfocused background processes with Windows 11 EcoQoS"), cfg.optimize.efficiency_mode, |c| {
                    c.optimize.efficiency_mode ^= true
                });
                l.toggle(tr("Clean closed-app helpers"), tr("Stop orphan updaters and helpers for Chrome, Edge, Brave, Riot, Adobe and Office"), cfg.optimize.clean_helpers, |c| {
                    c.optimize.clean_helpers ^= true
                });
                l.toggle(tr("Auto-clean when apps close"), tr("Automatically stop user-level helpers 8 seconds after their main app closes"), cfg.optimize.auto_clean_on_close, |c| {
                    c.optimize.auto_clean_on_close ^= true
                });
                l.toggle(tr("Stop Print Spooler on Optimize"), tr("Asks for admin once if running; restore with one click before printing"), cfg.optimize.stop_spooler, |c| {
                    c.optimize.stop_spooler ^= true
                });
                l.toggle(tr("Stop updater services on Optimize"), tr("Stop Google Update, Edge Update and Adobe Update services when their app is closed"), cfg.optimize.stop_updaters, |c| {
                    c.optimize.stop_updaters ^= true
                });
                l.toggle(tr("Stop Windows Search on Optimize"), tr("Pause background search indexing until restarted"), cfg.optimize.stop_search, |c| c.optimize.stop_search ^= true);
                let managed_svcs: Vec<(String, String, bool)> =
                    st.services.iter().filter(|s| s.installed && smooth_core::optimize::is_service_enabled(&cfg.optimize, s)).map(|s| (s.name.clone(), s.display.clone(), s.running)).collect();
                let stopped_svcs: Vec<String> = managed_svcs.iter().filter(|(_, _, r)| !*r).map(|(n, _, _)| n.clone()).collect();
                if !stopped_svcs.is_empty() {
                    let count_sub = format!("{} {}", stopped_svcs.len(), tr("services"));
                    l.button(tr("Restore services"), &count_sub, tr("Start"), Act::RestoreServices(stopped_svcs));
                }
                for (name, display, running) in managed_svcs {
                    let status = if running { tr("Running") } else { tr("Off") };
                    let action_lbl = if running { tr("Stop") } else { tr("Start") };
                    l.button(&display, status, action_lbl, Act::ToggleService(name, !running));
                }
                for rule in &cfg.optimize.custom_helpers {
                    let gone = rule.clone();
                    l.button(rule, tr("Custom helper rule"), tr("Remove"), Act::Set(Rc::new(move |c| c.optimize.custom_helpers.retain(|x| x != &gone))));
                }
                l.field(tr("Add helper rule"), tr("Type app.exe -> helper.exe or helper.exe, then press Enter"), Field::OptimizeHelper, "chrome.exe -> updater.exe");
                for svc in &cfg.optimize.custom_services {
                    let gone = svc.clone();
                    l.button(svc, tr("Custom Windows service"), tr("Remove"), Act::Set(Rc::new(move |c| c.optimize.custom_services.retain(|x| x != &gone))));
                }
                l.field(tr("Add Windows service"), tr("Service name (e.g. Fax, DiagTrack, SysMain), then press Enter"), Field::OptimizeService, "DiagTrack");
            }
            l.section(tr("Apps"));
            l.toggle(tr("Middle-click to close an app"), tr("Closes all its windows instead of opening a new one"), cfg.bar.middle_click_closes, |c| c.bar.middle_click_closes ^= true);
            if let Some(q) = l.row(tr("App icon size"), "", 250.0) {
                let size = cfg.bar.icon_size;
                let slider = rect(q.right() - 198.0, q.cy() - 14.0, 132.0, 28.0);
                let range = Bar::ICON_SIZE_MAX - Bar::ICON_SIZE_MIN;
                l.ui.slider(slider, (size - Bar::ICON_SIZE_MIN) / range, None, tr("App icon size"), Slide::IconSize);
                let color = l.ui.c.text;
                l.ui.right(&format!("{} px", size as u32), rect(q.right() - 58.0, q.y, 58.0, q.h), 12.5, 400, color);
            }
            l.toggle(tr("Magnify icons"), "", cfg.bar.magnify, |c| c.bar.magnify ^= true);
            l.toggle(tr("Show names while pointing"), "", cfg.bar.labels, |c| c.bar.labels ^= true);
            for id in &cfg.bar.hidden_apps {
                let k = id.clone();
                l.button(&st.app_name(id), tr("Hidden from the bar"), tr("Show again"), Act::Set(Rc::new(move |c| c.bar.hidden_apps.retain(|x| *x != k))));
            }
        }
        Page::Home => {
            l.section(tr("Panels"));
            l.pick(
                tr("Pill opens"),
                "",
                picks!(cfg.home.pill_panel, home.pill_panel; tr("Home") => PanelKind::Home, "NotoTasks" => PanelKind::NotoTasks, tr("Notifications") => PanelKind::Notifications, tr("Calendar") => PanelKind::Calendar),
            );
            l.pick(
                tr("Date and clock opens"),
                "",
                picks!(cfg.home.clock_panel, home.clock_panel; tr("Home") => PanelKind::Home, "NotoTasks" => PanelKind::NotoTasks, tr("Notifications") => PanelKind::Notifications, tr("Calendar") => PanelKind::Calendar),
            );
            l.pick(
                tr("Pill popover height"),
                tr("Keep automatic height or expand to 50%, 80%, or 100% of screen height"),
                picks!(cfg.home.pill_height, home.pill_height; tr("Auto") => PanelHeight::Auto, "50%" => PanelHeight::Half, "80%" => PanelHeight::Tall, "100%" => PanelHeight::Full),
            );
            l.section(tr("Inside Home panel"));
            l.toggle(tr("Music"), "", cfg.home.media, |c| c.home.media ^= true);
            l.toggle(tr("Timer and focus"), "", cfg.home.timer, |c| c.home.timer ^= true);
            l.toggle(tr("Stash"), tr("Remembers what you copied"), cfg.home.stash, |c| c.home.stash ^= true);
            l.toggle(tr("To do"), "", cfg.home.todo, |c| c.home.todo ^= true);
            l.toggle(tr("Notifications"), "", cfg.home.notifications, |c| c.home.notifications ^= true);
            l.toggle(tr("Calendar"), "", cfg.home.calendar, |c| c.home.calendar ^= true);
            l.section(tr("Focus"));
            l.pick(tr("Length"), "", picks!(cfg.home.focus_minutes, home.focus_minutes; "15" => 15, "25" => 25, "45" => 45, "60" => 60, "90" => 90));
        }
        Page::NotoTasks => {
            l.section(tr("Layout"));
            l.pick(
                tr("Projects view mode"),
                tr("Choose between a dedicated Projects tab or filter chips inside Tasks"),
                picks!(cfg.nototasks.layout, nototasks.layout; tr("4 tabs (Projects tab)") => NotoLayout::Tabs, tr("3 tabs + filter chips") => NotoLayout::Chips),
            );
            l.toggle(tr("Show lunar calendar"), tr("Display the solar and Vietnamese lunar calendar strip at the top"), cfg.nototasks.show_calendar, |c| c.nototasks.show_calendar ^= true);
            l.toggle(tr("Show Habits tab"), tr("Check in daily habits and track streaks inside the popover"), cfg.nototasks.show_habits, |c| c.nototasks.show_habits ^= true);
            l.toggle(tr("Show Pomodoro tab"), tr("Focus timer with task attachment synced to NotoTasks"), cfg.nototasks.show_pomodoro, |c| c.nototasks.show_pomodoro ^= true);
            l.section(tr("Tasks and actions"));
            l.toggle(tr("Quick search"), tr("Search tasks by title, description, project or tag inside the popover"), cfg.nototasks.show_search, |c| c.nototasks.show_search ^= true);
            l.toggle(tr("Inline task details"), tr("Click a task title to expand notes, subtasks and edit; checkbox completes"), cfg.nototasks.inline_detail, |c| c.nototasks.inline_detail ^= true);
            l.toggle(tr("Quick reschedule buttons"), tr("Show Move to today for overdue items and quick postpone actions"), cfg.nototasks.show_reschedule, |c| c.nototasks.show_reschedule ^= true);
            l.toggle(tr("Open desktop app button"), tr("Add a shortcut in the popover header to launch NotoTasks Desktop"), cfg.nototasks.show_open_app, |c| c.nototasks.show_open_app ^= true);
            l.toggle(tr("Expand completed by default"), tr("Keep the completed tasks group open when starting Smooth"), cfg.nototasks.show_completed_default, |c| {
                c.nototasks.show_completed_default ^= true
            });
            l.section(tr("Panels and focus"));
            l.pick(
                tr("Date and clock opens"),
                "",
                picks!(cfg.home.clock_panel, home.clock_panel; tr("Home") => PanelKind::Home, "NotoTasks" => PanelKind::NotoTasks, tr("Notifications") => PanelKind::Notifications, tr("Calendar") => PanelKind::Calendar),
            );
            l.pick(
                tr("Pill opens"),
                "",
                picks!(cfg.home.pill_panel, home.pill_panel; tr("Home") => PanelKind::Home, "NotoTasks" => PanelKind::NotoTasks, tr("Notifications") => PanelKind::Notifications, tr("Calendar") => PanelKind::Calendar),
            );
            if cfg.nototasks.show_pomodoro {
                l.pick(tr("Focus length"), "", picks!(cfg.home.focus_minutes, home.focus_minutes; "15" => 15, "25" => 25, "45" => 45, "60" => 60, "90" => 90));
            }
            l.button("NotoTasks Desktop", tr("Launch the full desktop app for Kanban, Matrix, Gantt and Statistics"), tr("Open app"), Act::NotoOpenApp);
        }
        Page::Search => {
            l.section(tr("Search"));
            l.pick(
                tr("Search the web with"),
                "",
                picks!(cfg.search.engine, search.engine; "Google" => Engine::Google, "DuckDuckGo" => Engine::DuckDuckGo, "Bing" => Engine::Bing, "Brave" => Engine::Brave),
            );
            l.toggle(tr("Find files"), tr("Uses the index Windows already keeps"), cfg.search.files, |c| c.search.files ^= true);
            l.section(tr("Start"));
            l.toggle(tr("Show recent files"), "", cfg.search.recent, |c| c.search.recent ^= true);
            l.toggle(tr("Show all apps"), tr("Without them only the pinned ones; search still finds everything"), cfg.search.all_apps, |c| c.search.all_apps ^= true);
            l.section(tr("Good to know"));
            l.note(tr("Type a sum to calculate it, “timer 10” to start a timer, “yt”, “gh”, “wiki” or “maps” and a few words to search there."));
        }
        Page::Alerts => {
            l.section(tr("Notifications"));
            l.toggle(tr("Do not disturb"), tr("New ones wait quietly in the home panel"), cfg.alerts.do_not_disturb, |c| c.alerts.do_not_disturb ^= true);
            l.toggle(tr("Show in the pill"), "", cfg.alerts.in_pill, |c| c.alerts.in_pill ^= true);
            l.pick(tr("For how long"), "", picks!(cfg.alerts.seconds, alerts.seconds; tr("4 s") => 4, tr("6 s") => 6, tr("10 s") => 10, tr("20 s") => 20));
            l.toggle(tr("Offer login codes"), tr("A code from a message is one click from the clipboard"), cfg.alerts.codes, |c| c.alerts.codes ^= true);
            l.toggle(tr("Screenshots"), tr("They wait in the pill for a moment, to be dragged where you need them"), cfg.alerts.shots, |c| c.alerts.shots ^= true);
            l.section("T3 Code");
            l.pick(
                tr("Agents"),
                if st.found.t3.is_some() { tr("The pill tells, a click opens the thread") } else { tr("T3 Code is not on this computer") },
                picks!(cfg.alerts.agents, alerts.agents; tr("Off") => Agents::Off, tr("When needed") => Agents::Needed, tr("Also when done") => Agents::All),
            );
            l.section(tr("From other programs"));
            for id in &cfg.alerts.muted {
                let k = id.clone();
                l.button(&st.app_name(id), tr("Muted"), tr("Unmute"), Act::Set(Rc::new(move |c| c.alerts.muted.retain(|x| *x != k))));
            }
            if st.notes_denied {
                l.button(tr("Windows is not sharing notifications"), tr("Allow access in Windows settings"), tr("Open settings"), Act::Url("ms-settings:privacy-notifications".into()));
            }
            l.button(tr("Windows shows its own banners too"), tr("You can switch them off there"), tr("Open settings"), Act::Url("ms-settings:notifications".into()));
        }
        Page::Keys => {
            l.section(tr("Taken over from Windows"));
            l.toggle(tr("Windows key"), tr("Start, Win+1–9, Win+A, Win+N, Win+B, Win+S"), cfg.general.win_key, |c| c.general.win_key ^= true);
            l.toggle("Alt+Tab", tr("Live window switcher; type to filter, Del closes"), cfg.general.alt_tab, |c| c.general.alt_tab ^= true);
            l.toggle(tr("Volume keys"), tr("The pill shows the volume instead of the Windows bubble"), cfg.general.media_keys, |c| c.general.media_keys ^= true);
            l.toggle(
                "Win+V",
                if cfg.feeds.clipboard { tr("What you copied, with pictures and a search") } else { tr("Needs “Remember what I copy”, under Privacy") },
                cfg.general.clips_key,
                |c| c.general.clips_key ^= true,
            );
            l.section(tr("All shortcuts"));
            for (k, t) in [
                ("Win", tr("Start and search")),
                ("Win + 1…9", tr("Open or switch to an app on the bar")),
                ("Win + Shift + 1…9", tr("New window of that app")),
                ("Win + A", tr("Quick settings")),
                ("Win + N", tr("Notifications")),
                ("Win + B", tr("Apps in the background")),
                ("Win + V", tr("What you copied")),
                ("Win + Ctrl + V", tr("Sound")),
                ("Alt + Tab", tr("Switch windows")),
                ("Ctrl + ↵", tr("Open a result as administrator")),
                ("Esc", tr("Close")),
            ] {
                if let Some(q) = l.row(t, "", 190.0) {
                    let w = l.ui.p.measure(k, 12.5, 600) + 20.0;
                    let r = rect(q.right() - w, q.cy() - 13.0, w, 26.0);
                    l.ui.p.fill(r, 8.0, l.ui.c.track);
                    l.ui.center(k, r, 12.5, 600, l.ui.c.dim);
                }
            }
            l.note(tr("While a window that runs as administrator is in front, Windows keeps these keys to itself."));
        }
        Page::Ai => {
            l.section(tr("Where the numbers come from"));
            match st.found.t3 {
                Some(n) => {
                    let sub = format!("{} {}", tr("Found:"), plural(n as u64, "account with limits", "accounts with limits"));
                    l.toggle("T3 Code", &sub, cfg.ai.t3, |c| c.ai.t3 ^= true)
                }
                None => {
                    l.row("T3 Code", tr("Not on this PC. It knows the limits of all accounts you use in it"), 0.0);
                }
            }
            let (now, sub) = match (cfg.ai.claude, st.claude_ready, st.found.claude) {
                (true, true, _) => (Claude::Code, tr("Connected: limits update while you use it")),
                (true, _, true) => (Claude::App, tr("Claude Code also tells when limits start over")),
                (false, _, true) => (Claude::Off, tr("Nothing is read")),
                _ => (Claude::Off, tr("Reads your limits from Claude Code, never your account")),
            };
            let mut ways = vec![(tr("Off"), Claude::Off), (tr("App"), Claude::App), ("Claude Code", Claude::Code)];
            ways.retain(|w| w.1 != Claude::App || st.found.claude);
            l.choose("Claude", sub, &ways.into_iter().map(|(n, c)| (n.to_string(), now == c, Act::Claude(c))).collect::<Vec<_>>());
            l.toggle("Codex", tr("Reads what it writes down on this PC"), cfg.ai.codex, |c| c.ai.codex ^= true);
            for (i, s) in cfg.ai.sources.iter().enumerate() {
                let name = if s.starts_with("https://") { short_url(s) } else { smooth_platform::util::file_stem(s) };
                let sub = match st.found.own.get(i) {
                    Some(0) => tr("No limits in there").to_string(),
                    Some(n) => plural(*n as u64, "account with limits", "accounts with limits"),
                    None => String::new(),
                };
                let gone = s.clone();
                l.button(&name, &sub, tr("Remove"), Act::Set(Rc::new(move |c| c.ai.sources.retain(|x| *x != gone))));
            }
            l.field(tr("Something else"), tr("A JSON file or an https:// address"), Field::Limits, "C:\\…\\limits.json");
            l.button(tr("Example of such a file"), tr("Any program or script can write one"), tr("Copy"), Act::Copy(EXAMPLE.into()));
            if !st.accounts.is_empty() {
                l.section(tr("Accounts"));
                for (p, seat) in st.accounts.iter().zip(seats(&cfg.ai, &st.accounts)) {
                    let used = p.main(cfg.ai.number, utc(st)).map_or(String::new(), |w| limit(&cfg.ai, w.used));
                    let sub = if p.maker == p.name { used } else { format!("{}, {used}", p.maker) };
                    let to = |s: Seat| -> Change {
                        let id = p.id.clone();
                        Rc::new(move |c: &mut Config| {
                            c.ai.accounts.insert(id.clone(), s);
                        })
                    };
                    l.pick(&p.name, &sub, &[(tr("On the bar"), Seat::Bar), (tr("In the panel"), Seat::Panel), (tr("Hidden"), Seat::Hidden)].map(|(n, s)| (n, seat == s, to(s))));
                }
            }
            l.section(tr("On the bar"));
            l.pick(
                tr("How much to show"),
                tr("A click always shows everything"),
                picks!(cfg.ai.detail, ai.detail; tr("Only rings") => Detail::Rings, tr("Numbers") => Detail::Numbers, tr("Names too") => Detail::Names),
            );
            l.pick(tr("Numbers and rings show"), "", picks!(cfg.ai.count, ai.count; tr("What is left") => Count::Left, tr("What is used") => Count::Used));
            l.pick(tr("Which limit"), "", picks!(cfg.ai.number, ai.number; tr("The most used") => Number::Fullest, tr("Session") => Number::Session, tr("Week") => Number::Week));
            let on = cfg.bar.order.contains(&Island::Ai);
            l.switch(tr("Show this island"), "", on, Act::Set(Rc::new(move |c| if on { c.bar.order.retain(|x| *x != Island::Ai) } else { c.bar.order.push(Island::Ai) })));
            l.section(tr("Notifications"));
            l.toggle(tr("Tell me about my limits"), tr("When one is nearly used up, and when it is back"), cfg.ai.warn, |c| c.ai.warn ^= true);
        }
        Page::Feeds => {
            l.section(tr("Weather"));
            match &cfg.weather.town {
                Some(t) => l.button(&t.name, &t.region, tr("Remove"), Act::Set(Rc::new(|c| c.weather.town = None))),
                None => {
                    l.field(tr("Town"), tr("Weather comes from Open-Meteo once you choose one"), Field::Town, tr("Search for a town"));
                    for t in st.towns.iter().take(6) {
                        l.button(&t.name, &t.region, tr("Choose"), Act::Town(t.clone()));
                    }
                }
            }
            l.pick(tr("Units"), "", picks!(cfg.weather.units, weather.units; "°C" => Units::Celsius, "°F" => Units::Fahrenheit));
            l.section(tr("Calendars"));
            for (i, u) in cfg.feeds.calendars.iter().enumerate() {
                l.button(
                    &short_url(u),
                    tr("Refreshes every half hour"),
                    tr("Remove"),
                    Act::Set(Rc::new(move |c| {
                        if i < c.feeds.calendars.len() {
                            c.feeds.calendars.remove(i);
                        }
                    })),
                );
            }
            l.field(tr("Add a calendar"), tr("Private .ics address from Google, Outlook or Apple"), Field::Calendar, "https://…");
            l.section(tr("Accounts"));
            l.field("GitHub", tr("Shows public contributions of this user"), Field::Github, tr("User name"));
        }
        Page::Privacy => {
            l.section(tr("What stays here"));
            l.note(tr("There is no account and no tracking. Notes, clipboard and screen time live in one folder on this PC and are never sent anywhere."));
            l.note(tr("Login codes are forgotten when Smooth closes, unless you pin one. Notifications are only read while the home panel, the pill or login codes need them."));
            l.toggle(tr("Remember what I copy"), tr("Passwords from password managers are always skipped"), cfg.feeds.clipboard, |c| c.feeds.clipboard ^= true);
            l.section(tr("What goes online"));
            l.note(tr("GitHub is asked for new versions, unless you switch that off. The rest only if you switch it on: weather (Open-Meteo), calendars at the addresses you add, public contributions from GitHub. Web searches open in your browser."));
            l.button(tr("Your data"), "", tr("Open folder"), Act::Url(smooth_platform::util::data_dir().to_string_lossy().into_owned()));
        }
        Page::About => {
            l.section(smooth_core::APP);
            let u = &st.update;
            let title = format!("{} {}", tr("Version"), Version::own());
            let last = || u.looked.map_or(String::new(), |t| tr("looked at {}").replace("{}", &st.clock(minutes(t))));
            match (&u.stage, u.newer()) {
                (Stage::Fetching(_) | Stage::Ready, _) => drop(l.row(&title, tr("Fetching the new version"), 0.0)),
                (_, Some(r)) => l.button(&title, &tr("Smooth {} is here").replace("{}", &r.version.to_string()), tr("See what is new"), Act::Open(What::Update)),
                (Stage::Looking, _) => drop(l.row(&title, tr("Looking for a new version…"), 0.0)),
                (Stage::Failed(e), _) => l.button(&title, e, tr("Look again"), Act::LookForUpdate),
                (Stage::Rest, None) if u.looked.is_some() => l.button(&title, &format!("{} · {}", tr("This is the newest version"), last()), tr("Look again"), Act::LookForUpdate),
                (Stage::Rest, None) => l.button(&title, "", tr("Look for a new one"), Act::LookForUpdate),
            }
            l.toggle(tr("Look for new versions"), tr("Asks GitHub a few times a day; nothing is installed by itself"), cfg.general.updates, |c| c.general.updates ^= true);
            l.note(tr("Free software under the GPL 3.0 licence. An independent project, not connected with Microsoft."));
            l.button(tr("Quit"), tr("The Windows taskbar comes back at once"), tr("Quit"), Act::Quit);
        }
    }
}

/// Limits from anywhere, in the format of `usage::own`.
const EXAMPLE: &str = r#"{"name": "Budget", "windows": [{"label": "Tokens", "used": 40, "of": 200, "resets_at": "2027-02-01", "minutes": 43200}]}"#;

fn accent(l: &mut List) {
    let st = l.ui.st;
    let cur = st.cfg.look.accent.clone();
    let Some(q) = l.row(tr("Accent"), tr("Automatic follows the wallpaper"), 321.0) else { return };
    let c = l.ui.c;
    let choices = ["", "windows", "#7aa2f7", "#a78bfa", "#f472b6", "#fb7185", "#fb923c", "#facc15", "#4ade80", "#2dd4bf"];
    let mut x = q.right();
    for hex in choices.iter().rev() {
        let r = rect(x - 28.0, q.cy() - 13.0, 26.0, 26.0);
        x -= 31.0;
        let letter = match *hex {
            "" => "A",
            "windows" => "W",
            _ => "",
        };
        let own = st.look.accent.filter(|_| *hex == "windows").map(|c| smooth_core::color::readable(smooth_core::color::rgb(c)));
        let col = own.or(smooth_core::color::Color::parse(hex)).unwrap_or(st.accent);
        l.ui.p.circle(r.cx(), r.cy(), 10.0, col);
        if !letter.is_empty() {
            l.ui.center(letter, r, 11.0, 600, smooth_core::color::rgb(0x101014));
        }
        if *hex == cur {
            l.ui.p.ring(r.cx(), r.cy(), 12.6, 1.8, 1.0, c.text, c.text);
        }
        let v = hex.to_string();
        let name = match *hex {
            "" => tr("Automatic"),
            "windows" => tr("As in Windows"),
            _ => hex,
        };
        l.ui.spot(r, name, 13.0, Act::Set(Rc::new(move |c| c.look.accent = v.clone()))).role = Role::Radio(*hex == cur);
    }
}

fn short_url(u: &str) -> String {
    let host = u.split("//").nth(1).unwrap_or(u).split('/').next().unwrap_or(u);
    format!("{host}/…")
}
