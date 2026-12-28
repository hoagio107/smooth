//! Dedicated Lunar Calendar + NotoTasks (Tasks, Projects, Habits & Pomodoro) panel.
use crate::nototasks::{HabitItem, NotoTab, NotoTasksStore, ProjectOverview, ProjectScope, TaskDetail, TaskItem, TasksFilter};
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_core::config::NotoLayout;
use smooth_core::date::{countdown, Date};
use smooth_core::i18n::{month, tr, weekday_short};
use smooth_core::lunar::solar_to_lunar;
use smooth_core::{rect, Rect};

const W: f32 = 472.0;
const PAD: f32 = 20.0;
const DAY_H: f32 = 52.0;
const TASK_ROW_H: f32 = 54.0;
const SECTION_H: f32 = 30.0;
const HABIT_ROW_H: f32 = 56.0;
const PROJECT_ROW_H: f32 = 50.0;
const SMART_CARDS_H: f32 = 52.0;
const NEW_PROJECT_H: f32 = 40.0;

fn weeks(st: &State) -> usize {
    if !st.noto.month {
        return 1;
    }
    let first = Date::new(st.noto.day.y, st.noto.day.m, 1);
    let start = first.week_start(st.cfg.general.week_starts_monday);
    ((first.days() - start.days()) as usize + first.month_len() as usize).div_ceil(7)
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    // Occupy nearly the entire viewport height (clamped cleanly by `layout::popover` above/below the bar,
    // and leaving clear breathing room above the bottom Dock in Mac layout).
    let reserve = if st.cfg.bar.style == smooth_core::config::BarStyle::Mac { crate::layout::mac_top_strip(st) + crate::layout::mac_dock_strip(st) + 20.0 } else { 24.0 };
    let h = (ctx.h - reserve).floor().clamp(420.0, (ctx.h - 24.0).floor().max(420.0));
    (W, h)
}

fn is_projects_mode(st: &State) -> bool {
    let cfg = &st.cfg.nototasks;
    match st.noto.effective_tab(cfg) {
        NotoTab::Projects => true,
        NotoTab::Tasks if cfg.layout == NotoLayout::Chips => st.noto.filter == TasksFilter::Projects,
        _ => false,
    }
}

fn detail_card_height(sh: &Shared, body_w: f32, detail: &TaskDetail) -> f32 {
    let inner_w = (body_w - 48.0).max(160.0);
    let mut h = 20.0; // vertical padding inside card
    if !detail.description.is_empty() {
        let dh = sh.measure(&detail.description, 12.5, 400, Some(inner_w)).1.min(54.0).ceil();
        h += dh + 8.0;
    }
    if detail.date_label.is_some() || detail.duration_label.is_some() || !detail.tags.is_empty() {
        h += 24.0 + 8.0;
    }
    let sub_n = detail.subtasks.len().min(6);
    if sub_n > 0 {
        h += sub_n as f32 * 28.0 + 4.0;
    }
    h += 30.0 + 8.0; // inline borderless add-subtask input
    h += 30.0; // bottom action strip (Edit / Today / Tomorrow)
    h + 6.0 // outer bottom spacing
}

fn expanded_extra_height(st: &State, sh: &Shared, body_w: f32, item: &TaskItem) -> f32 {
    if !st.cfg.nototasks.inline_detail || st.noto.expanded_task_id.as_deref() != Some(item.id.as_str()) {
        return 0.0;
    }
    st.noto.task_detail(&item.id).map_or(0.0, |d| detail_card_height(sh, body_w, &d))
}

fn task_list_height(st: &State, sh: &Shared, body_w: f32, overdue: &[TaskItem], active: &[TaskItem], completed: &[TaskItem]) -> f32 {
    let mut h = 0.0;
    if !overdue.is_empty() {
        h += SECTION_H;
        for item in overdue {
            h += TASK_ROW_H + expanded_extra_height(st, sh, body_w, item);
        }
    }
    for item in active {
        h += TASK_ROW_H + expanded_extra_height(st, sh, body_w, item);
    }
    if !completed.is_empty() {
        h += SECTION_H;
        if st.noto.show_completed {
            for item in completed {
                h += TASK_ROW_H + expanded_extra_height(st, sh, body_w, item);
            }
        }
    }
    h
}

fn active_task_groups(st: &State, today: Date) -> (Vec<TaskItem>, Vec<TaskItem>, Vec<TaskItem>) {
    let cfg = &st.cfg.nototasks;
    if is_projects_mode(st) {
        return match &st.noto.project_scope {
            Some(ProjectScope::Inbox) => {
                let (active, completed) = st.noto.tasks_for_inbox(today);
                (Vec::new(), active, completed)
            }
            Some(ProjectScope::All) => st.noto.tasks_for_all(today),
            Some(ProjectScope::Project(pid)) => st.noto.tasks_for_project(pid, today),
            None => (Vec::new(), Vec::new(), Vec::new()),
        };
    }
    if cfg.layout == NotoLayout::Chips {
        return match st.noto.filter {
            TasksFilter::Day => st.noto.tasks_for_day(st.noto.day, today),
            TasksFilter::Inbox => {
                let (active, completed) = st.noto.tasks_for_inbox(today);
                (Vec::new(), active, completed)
            }
            TasksFilter::All => st.noto.tasks_for_all(today),
            TasksFilter::Projects => (Vec::new(), Vec::new(), Vec::new()),
        };
    }
    st.noto.tasks_for_day(st.noto.day, today)
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let cfg = &st.cfg.nototasks;
    let today = st.today();
    let day = st.noto.day;
    let monday = st.cfg.general.week_starts_monday;
    let mut a = ui.p.area().inset(PAD, PAD);

    // 1. Header bar (Calendar header OR compact NotoTasks header) + optional Search & Open App icons.
    let mut head = a.cut_top(38.0);
    if cfg.show_open_app {
        let r = head.cut_right(32.0).center(30.0, 30.0);
        ui.icon_button(r, g::WINDOW, tr("Open NotoTasks"), Act::NotoOpenApp).tip = Some(tr("Open NotoTasks").into());
    }
    if cfg.show_search {
        let r = head.cut_right(32.0).center(30.0, 30.0);
        if st.noto.search_open {
            ui.p.fill(r, 9.0, c.accent.alpha(0.20));
            ui.p.icon(g::SEARCH, r, 14.5, c.accent);
            ui.spot(r, tr("Quick search"), 9.0, Act::NotoSearchToggle).role = Role::Toggle(true);
        } else {
            let s = ui.icon_button(r, g::SEARCH, tr("Quick search"), Act::NotoSearchToggle);
            s.tip = Some(tr("Quick search").into());
            s.role = Role::Toggle(false);
        }
    }

    if cfg.show_calendar {
        let step = |n: i64| Act::NotoDay(if st.noto.month { day.add_months(n as i32) } else { day.add(n * 7) });
        ui.icon_button(head.cut_right(32.0).center(30.0, 30.0), g::RIGHT, tr("Later"), step(1));
        ui.icon_button(head.cut_right(32.0).center(30.0, 30.0), g::LEFT, tr("Earlier"), step(-1));
        if day != today {
            ui.button(head.cut_right(70.0).inset(2.0, 3.0), None, tr("Today"), Kind::Normal, Act::NotoDay(today));
        }
        let title = format!("{} {}", month(day.m), day.y);
        let w = (ui.p.measure(&title, 19.0, 600) + 32.0).min(head.w);
        let mut t = head.cut_left(w);
        ui.spot(t.inset(-4.0, 2.0), tr("Whole month"), 10.0, Act::NotoMonth).role = Role::Toggle(st.noto.month);
        ui.p.icon(g::DOWN, t.cut_right(18.0), 11.0, c.dim);
        ui.text(&title, t, 19.0, 600, c.text);

        // Selected day solar + lunar subtitle.
        let sub = format!("{}, {:02}/{:02}/{} · {}", weekday_short(day.weekday()).trim_end_matches('.'), day.d, day.m, day.y, smooth_core::lunar::format_short(day));
        ui.text(&sub, a.cut_top(22.0), 13.0, 400, c.dim);
        a.cut_top(4.0);

        // Weekday names.
        let first = if st.noto.month { Date::new(day.y, day.m, 1) } else { day }.week_start(monday);
        for (i, r) in a.cut_top(22.0).columns(7, 4.0).into_iter().enumerate() {
            ui.center(weekday_short(first.add(i as i64).weekday()).trim_end_matches('.'), r, 12.0, 500, c.faint);
        }

        // Calendar grid with solar day + lunar day + task indicator dot.
        for week in 0..weeks(st) {
            for (i, r) in a.cut_top(DAY_H).inset(0.0, 2.0).columns(7, 4.0).into_iter().enumerate() {
                let d = first.add((week * 7 + i) as i64);
                let selected = d == day;
                let q = r.center(54.0, 48.0);
                if selected {
                    ui.p.fill(q, 12.0, c.accent);
                } else if d == today {
                    ui.p.stroke(q, 12.0, 1.6, c.accent);
                }
                let solar_col = if selected {
                    c.on_accent
                } else if st.noto.month && d.m != day.m {
                    c.faint
                } else {
                    c.text
                };
                let lunar = solar_to_lunar(d);
                let lunar_text = if lunar.day == 1 || lunar.day == 15 { format!("{}/{}", lunar.day, lunar.month) } else { lunar.day.to_string() };
                let lunar_col = if selected {
                    c.on_accent.alpha(0.88)
                } else if lunar.day == 1 || lunar.day == 15 {
                    c.accent
                } else {
                    c.dim
                };
                ui.center(&d.d.to_string(), rect(q.x, q.y + 4.0, q.w, 21.0), 14.0, 600, solar_col);
                ui.center(&lunar_text, rect(q.x, q.y + 25.0, q.w, 16.0), 12.0, 500, lunar_col);
                if st.noto.active_count_on(d) > 0 {
                    ui.p.circle(q.right() - 7.5, q.y + 7.5, 2.5, if selected { c.on_accent } else { c.accent });
                }
                let tip = format!("{:02}/{:02} {}", d.d, d.m, smooth_core::lunar::format_short(d));
                ui.spot(q, &tip, 12.0, Act::NotoDay(d)).role = Role::Radio(selected);
            }
        }
        a.cut_top(10.0);
    } else {
        ui.text("NotoTasks", head, 19.0, 600, c.text);
        let sub = format!("{}, {:02}/{:02}/{} · {}", weekday_short(today.weekday()).trim_end_matches('.'), today.d, today.m, today.y, smooth_core::lunar::format_short(today));
        ui.text(&sub, a.cut_top(20.0), 12.5, 400, c.dim);
        a.cut_top(8.0);
    }

    // 2. Live Search bar (when open).
    if cfg.show_search && st.noto.search_open {
        let mut sr = a.cut_top(36.0);
        let clear_r = sr.cut_right(32.0).center(28.0, 28.0);
        sr.cut_right(4.0);
        ui.field(sr, Field::NotoSearch, tr("Search tasks, projects, #tags..."), Some(g::SEARCH), 13.5);
        ui.icon_button(clear_r, g::CLOSE, tr("Close"), Act::NotoSearchClear);
        a.cut_top(8.0);

        let query = st.draft(Field::NotoSearch).trim();
        if !query.is_empty() {
            let hits = st.noto.search_tasks(query, today);
            if hits.is_empty() {
                ui.empty(a, g::SEARCH, tr("No matching tasks"), tr("Try another keyword, project or #tag"));
            } else {
                let total_h: f32 = SECTION_H + hits.iter().map(|i| TASK_ROW_H + expanded_extra_height(st, ui.p.shared(), a.w, i)).sum::<f32>();
                ui.out.body = Some((a, total_h + 6.0));
            }
            return;
        }
    }

    // 3. Tabs row — adapts dynamically to `NotoLayout::Tabs` (4 tabs) vs `NotoLayout::Chips` (3 tabs + filter chips).
    let active_tab = st.noto.effective_tab(cfg);
    let (day_overdue, day_active, _) = st.noto.tasks_for_day(day, today);
    let habits = st.noto.habits_for_day(day);
    let open_tasks = day_overdue.len() + day_active.len();
    let proj_count = st.noto.active_projects().len();
    let done_habits = habits.iter().filter(|h| h.is_done).count();

    let tasks_label = if open_tasks > 0 { format!("{} {open_tasks}", tr("Tasks")) } else { tr("Tasks").to_string() };
    let projects_label = if proj_count > 0 { format!("{} {proj_count}", tr("Projects")) } else { tr("Projects").to_string() };
    let habits_label = if !habits.is_empty() { format!("{} {done_habits}/{}", tr("Habits"), habits.len()) } else { tr("Habits").to_string() };
    let pomo_label = match &st.timer {
        Some(t) => format!("{} {}", tr("Pomodoro"), countdown(t.left().as_secs_f32().ceil() as i64)),
        None => tr("Pomodoro").to_string(),
    };

    let mut tabs: Vec<(String, bool, Act)> = Vec::with_capacity(4);
    tabs.push((tasks_label, active_tab == NotoTab::Tasks, Act::NotoTab(NotoTab::Tasks)));
    if cfg.layout == NotoLayout::Tabs {
        tabs.push((projects_label, active_tab == NotoTab::Projects, Act::NotoTab(NotoTab::Projects)));
    }
    if cfg.show_habits {
        tabs.push((habits_label, active_tab == NotoTab::Habits, Act::NotoTab(NotoTab::Habits)));
    }
    if cfg.show_pomodoro {
        tabs.push((pomo_label, active_tab == NotoTab::Pomodoro, Act::NotoTab(NotoTab::Pomodoro)));
    }
    if tabs.len() > 1 {
        ui.segments(a.cut_top(38.0), &tabs);
        a.cut_top(8.0);
    }

    // 4. Option 2 (`NotoLayout::Chips`): quick filter chips right under Tasks tab.
    if cfg.layout == NotoLayout::Chips && active_tab == NotoTab::Tasks {
        let inbox_n = st.noto.inbox_count();
        let all_n = st.noto.all_open_count();
        let inbox_lbl = if inbox_n > 0 { format!("{} {inbox_n}", tr("Inbox")) } else { tr("Inbox").to_string() };
        let all_lbl = if all_n > 0 { format!("{} {all_n}", tr("All")) } else { tr("All").to_string() };
        let chips = [
            (tr("Day").to_string(), st.noto.filter == TasksFilter::Day, Act::NotoFilter(TasksFilter::Day)),
            (inbox_lbl, st.noto.filter == TasksFilter::Inbox, Act::NotoFilter(TasksFilter::Inbox)),
            (tr("Projects").to_string(), st.noto.filter == TasksFilter::Projects, Act::NotoFilter(TasksFilter::Projects)),
            (all_lbl, st.noto.filter == TasksFilter::All, Act::NotoFilter(TasksFilter::All)),
        ];
        draw_filter_chips(ui, a.cut_top(30.0), &chips);
        a.cut_top(8.0);
    }

    // 5. Project drilldown back-bar (shared across Option 1 Projects tab & Option 2 Projects chip).
    if is_projects_mode(st) {
        if let Some(scope) = &st.noto.project_scope {
            draw_project_breadcrumb(ui, a.cut_top(34.0), scope);
            a.cut_top(6.0);
        }
    }

    // 6. Floating (+) FAB + Add/Edit Task composer card & 8 sub-popovers on Tasks/Projects views.
    if matches!(active_tab, NotoTab::Tasks | NotoTab::Projects) {
        super::nototasks_qa::draw_composer(ui, &mut a);
    }

    // 7. Scrollable body or empty state.
    match active_tab {
        NotoTab::Tasks | NotoTab::Projects => {
            if is_projects_mode(st) && st.noto.project_scope.is_none() {
                let overviews = st.noto.project_overviews();
                let total_h = SMART_CARDS_H + 10.0 + SECTION_H + NEW_PROJECT_H + 6.0 + (overviews.len() as f32 * PROJECT_ROW_H).max(52.0);
                ui.out.body = Some((a, total_h + 8.0));
            } else {
                let (overdue, active, completed) = active_task_groups(st, today);
                let total_h = task_list_height(st, ui.p.shared(), a.w, &overdue, &active, &completed);
                if total_h <= 0.0 {
                    let sub = if st.noto.is_inbox_context(cfg) {
                        tr("No unscheduled tasks in Inbox")
                    } else if is_projects_mode(st) {
                        tr("Press + to add a task to this list")
                    } else {
                        tr("No NotoTasks scheduled for this day")
                    };
                    ui.empty(a, g::TODO, tr("All clear"), sub);
                } else {
                    ui.out.body = Some((a, total_h + 8.0));
                }
            }
        }
        NotoTab::Habits => {
            if habits.is_empty() {
                ui.empty(a, g::BOLT, tr("No habits today"), tr("Create habits in NotoTasks to check in here"));
            } else {
                ui.out.body = Some((a, habits.len() as f32 * HABIT_ROW_H + 6.0));
            }
        }
        NotoTab::Pomodoro => draw_pomodoro(ui, a),
    }
}

fn draw_filter_chips(ui: &mut Ui, r: Rect, items: &[(String, bool, Act)]) {
    let c = ui.c;
    let cols = r.columns(items.len(), 6.0);
    for ((label, on, act), cell) in items.iter().zip(cols) {
        if *on {
            ui.p.fill(cell, 9.0, c.accent.alpha(0.20));
            ui.p.stroke(cell, 9.0, 1.0, c.accent.alpha(0.50));
        } else {
            ui.p.fill(cell, 9.0, c.card);
        }
        ui.center(label, cell, 12.5, if *on { 600 } else { 500 }, if *on { c.accent } else { c.dim });
        ui.spot(cell, label, 9.0, act.clone()).role = Role::Radio(*on);
    }
}

fn draw_project_breadcrumb(ui: &mut Ui, mut r: Rect, scope: &ProjectScope) {
    let (st, c) = (ui.st, ui.c);
    let back_lbl = tr("Projects");
    let back_w = ui.p.measure(back_lbl, 12.5, 600) + 30.0;
    let mut back_r = r.cut_left(back_w);
    ui.p.fill(back_r, 9.0, c.track);
    ui.spot(back_r, back_lbl, 9.0, Act::NotoProjectOpen(None));
    back_r = back_r.inset(7.0, 0.0);
    ui.p.icon(g::BACK, back_r.cut_left(15.0), 12.5, c.dim);
    back_r.cut_left(4.0);
    ui.text(back_lbl, back_r, 12.5, 600, c.text);

    r.cut_left(10.0);
    match scope {
        ProjectScope::Inbox => {
            ui.p.icon(g::INBOX, r.cut_left(18.0), 14.5, c.accent);
            r.cut_left(6.0);
            ui.text(tr("Inbox"), r, 14.0, 600, c.text);
        }
        ProjectScope::All => {
            ui.p.icon(g::LIST, r.cut_left(18.0), 14.5, c.accent);
            r.cut_left(6.0);
            ui.text(tr("All tasks"), r, 14.0, 600, c.text);
        }
        ProjectScope::Project(pid) => {
            let (name, col) = st.noto.project_name_and_color(pid).unwrap_or_else(|| (tr("Project").into(), c.accent));
            let dot = r.cut_left(14.0);
            ui.p.circle(dot.cx(), dot.cy(), 5.0, col);
            r.cut_left(6.0);
            ui.text(&name, r, 14.0, 600, c.text);
        }
    }
}

fn draw_pomodoro(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let focus_m = st.cfg.home.focus_minutes;
    let today = st.today();

    // 0. Quick Task Selector bar at top of Pomodoro tab.
    let sel_r = a.cut_top(40.0);
    ui.p.fill(sel_r, 11.0, if st.noto.focus_picker_open { c.accent.alpha(0.16) } else { c.card });
    ui.p.stroke(sel_r, 11.0, 1.0, if st.noto.focus_task_id.is_some() { c.accent.alpha(0.45) } else { c.line });

    let mut inner = sel_r.inset(10.0, 0.0);
    let has_task = st.noto.focus_task_id.is_some();
    let chev_r = inner.cut_right(22.0);
    ui.p.icon(if st.noto.focus_picker_open { g::UP } else { g::DOWN }, chev_r, 11.0, c.dim);
    let clear_r = if has_task {
        let cr = inner.cut_right(26.0).center(24.0, 24.0);
        inner.cut_right(4.0);
        Some(cr)
    } else {
        None
    };
    let main_hit = match clear_r {
        Some(cr) => rect(sel_r.x, sel_r.y, cr.x - sel_r.x - 2.0, sel_r.h),
        None => sel_r,
    };
    ui.spot(main_hit, tr("Select a task to focus..."), 11.0, Act::NotoFocusPickerToggle).role = Role::Toggle(st.noto.focus_picker_open);
    if let Some(cr) = clear_r {
        ui.icon_button(cr, g::CLOSE, tr("Clear"), Act::NotoFocusSelect(None));
    }
    if let Some(tid) = st.noto.focus_task_id.as_deref() {
        let logged = st.noto.task_focus_minutes(tid);
        if logged > 0 {
            let lbl = format!("{logged}m");
            let lw = ui.p.measure(&lbl, 12.0, 600) + 12.0;
            let badge = inner.cut_right(lw).center(lw, 22.0);
            ui.p.fill(badge, 11.0, c.accent.alpha(0.18));
            ui.center(&lbl, badge, 12.0, 600, c.accent);
            inner.cut_right(6.0);
        }
    }
    ui.p.icon(g::FOCUS, inner.cut_left(18.0), 15.0, if has_task { c.accent } else { c.dim });
    inner.cut_left(8.0);
    match &st.noto.focus_task_title {
        Some(title) => ui.text(title, inner, 14.0, 600, c.text),
        None => ui.text(tr("Select a task to focus..."), inner, 14.0, 400, c.dim),
    }

    a.cut_top(10.0);

    if st.noto.focus_picker_open {
        let count = st.noto.focus_candidates(today).len() + 1;
        ui.out.body = Some((a, count as f32 * 44.0 + 6.0));
        return;
    }

    let total_h = 406.0;
    let mut box_r = rect(a.x, a.y + ((a.h - total_h) * 0.30).round().max(4.0), a.w, total_h.min(a.h));

    let ring_box = box_r.cut_top(196.0).center(196.0, 196.0);
    let (ratio, time_text, status_text) = match &st.timer {
        Some(t) => {
            let left = t.left().as_secs_f32();
            let r = (left / t.total.max(1) as f32).clamp(0.0, 1.0);
            let sub = if t.paused.is_some() {
                tr("Paused")
            } else if t.focus {
                tr("Focus: alerts are quiet")
            } else {
                tr("Timer")
            };
            (r, countdown(left.ceil() as i64), sub)
        }
        None => (1.0, format!("{focus_m:02}:00"), tr("Ready to focus")),
    };
    ui.p.ring(ring_box.cx(), ring_box.cy(), 84.0, 10.0, ratio, c.accent, c.track);
    ui.center(&time_text, rect(ring_box.x, ring_box.cy() - 28.0, ring_box.w, 42.0), 36.0, 700, c.text);
    ui.center(status_text, rect(ring_box.x, ring_box.cy() + 16.0, ring_box.w, 20.0), 12.0, 500, c.dim);

    box_r.cut_top(10.0);

    let badge_txt = tr("Stay focused for {} min").replace("{}", &focus_m.to_string());
    let bw = ui.p.measure(&badge_txt, 12.0, 500) + 28.0;
    let badge = box_r.cut_top(28.0).center(bw.min(box_r.w), 28.0);
    ui.p.fill(badge, 14.0, c.card);
    ui.center(&badge_txt, badge, 12.0, 500, c.dim);

    box_r.cut_top(16.0);

    if let Some(t) = &st.timer {
        let row = box_r.cut_top(58.0).center(174.0, 58.0);
        let reset_r = rect(row.x, row.cy() - 22.0, 44.0, 44.0);
        let main_r = rect(row.cx() - 28.0, row.cy() - 28.0, 56.0, 56.0);
        let stop_r = rect(row.right() - 44.0, row.cy() - 22.0, 44.0, 44.0);

        ui.p.circle(reset_r.cx(), reset_r.cy(), 22.0, c.track);
        ui.p.icon(g::RESTART, reset_r, 17.0, c.text);
        ui.spot(reset_r, tr("Restart"), 22.0, Act::Focus);

        ui.p.circle(main_r.cx(), main_r.cy(), 28.0, c.accent);
        let (gl, lbl) = if t.paused.is_some() { (g::PLAY, tr("Resume")) } else { (g::PAUSE, tr("Pause")) };
        ui.p.icon(gl, main_r, 20.0, c.on_accent);
        ui.spot(main_r, lbl, 28.0, Act::TimerPause);

        ui.p.circle(stop_r.cx(), stop_r.cy(), 22.0, c.track);
        ui.p.icon(g::STOP, stop_r, 15.0, c.bad);
        ui.spot(stop_r, tr("End"), 22.0, Act::TimerStop);
    } else {
        let play_r = box_r.cut_top(58.0).center(56.0, 56.0);
        ui.p.circle(play_r.cx(), play_r.cy(), 28.0, c.accent);
        ui.p.icon(g::PLAY, play_r, 21.0, c.on_accent);
        ui.spot(play_r, tr("Focus"), 28.0, Act::Focus);

        box_r.cut_top(14.0);
        let presets = box_r.cut_top(34.0).columns(5, 6.0);
        for (mins, cell) in [5i64, 15, 25, 45, 60].into_iter().zip(presets) {
            let act = if mins == focus_m { Act::Focus } else { Act::Timer(mins * 60) };
            let kind = if mins == focus_m { Kind::Primary } else { Kind::Normal };
            ui.button(cell, None, &format!("{mins}m"), kind, act);
        }

        box_r.cut_top(10.0);
        ui.field(box_r.cut_top(38.0), Field::Timer, tr("Timer: 1h 30…"), Some(g::TIMER), 14.0);
    }

    let (sessions_today, mins_today) = st.noto.today_focus_summary(today);
    if sessions_today > 0 {
        box_r.cut_top(12.0);
        let summary = format!("{}: {} {} · {}m", tr("Today's focus"), sessions_today, tr("sessions"), mins_today);
        ui.center(&summary, box_r.cut_top(20.0), 12.0, 500, c.dim);
    }
}

fn draw_task_with_detail(ui: &mut Ui, item: &TaskItem, a: &mut Rect, today: Date) {
    let row_r = a.cut_top(TASK_ROW_H);
    draw_task_row(ui, item, row_r, today);
    let st = ui.st;
    if st.cfg.nototasks.inline_detail && st.noto.expanded_task_id.as_deref() == Some(item.id.as_str()) {
        if let Some(detail) = st.noto.task_detail(&item.id) {
            let h = detail_card_height(ui.p.shared(), a.w, &detail);
            let card_r = a.cut_top(h);
            draw_inline_detail(ui, &detail, card_r, today);
        }
    }
}

fn draw_task_row(ui: &mut Ui, item: &TaskItem, mut r: Rect, today: Date) {
    let (st, c) = (ui.st, ui.c);
    let cfg = &st.cfg.nototasks;
    let expanded = cfg.inline_detail && st.noto.expanded_task_id.as_deref() == Some(item.id.as_str());
    let hit = rect(r.x, r.y + 2.0, r.w, r.h - 4.0);
    if expanded {
        ui.p.fill(hit, 11.0, c.card);
    }

    let row_act = if cfg.inline_detail { Act::NotoTaskExpand(item.id.clone()) } else { Act::NotoTaskToggle(item.id.clone()) };
    let s = ui.spot(hit, &item.title, 11.0, row_act);
    s.role = Role::Toggle(if cfg.inline_detail { expanded } else { item.completed });

    // Independent Checkbox hit target — ALWAYS toggles completion even in inline-detail mode.
    r.cut_left(8.0);
    let chk_hit = r.cut_left(28.0).center(28.0, 28.0);
    let box_r = chk_hit.center(20.0, 20.0);
    let pcol = NotoTasksStore::priority_color(item.priority, c.faint);
    if item.completed {
        ui.p.fill(box_r, 6.0, c.accent);
        ui.p.icon(g::CHECK, box_r, 12.5, c.on_accent);
    } else {
        ui.p.stroke(box_r, 6.0, 1.8, if item.overdue { c.bad } else { pcol });
    }
    ui.spot(chk_hit, tr("Completed"), 8.0, Act::NotoTaskToggle(item.id.clone())).role = Role::Toggle(item.completed);
    r.cut_left(8.0);

    // Right action cluster: Delete, Focus, optional quick Reschedule.
    ui.icon_button(r.cut_right(32.0).center(28.0, 28.0), g::CLOSE, tr("Delete"), Act::NotoTaskDelete(item.id.clone()));
    if !item.completed {
        let fb = r.cut_right(30.0).center(28.0, 28.0);
        let tip = tr("Start Pomodoro");
        ui.icon_button(fb, g::FOCUS, tip, Act::NotoFocusStartTask(item.id.clone())).tip = Some(tip.into());
        if cfg.show_reschedule {
            let rb = r.cut_right(30.0).center(28.0, 28.0);
            let (target, rtip) = if item.overdue { (today, tr("Move to today")) } else { (today.add(1), tr("Postpone to tomorrow")) };
            ui.icon_button(rb, g::CALENDAR, rtip, Act::NotoTaskReschedule(item.id.clone(), target)).tip = Some(rtip.into());
        }
    }

    let mut meta: Vec<String> = Vec::new();
    if let Some(dl) = &item.date_label {
        meta.push(dl.clone());
    }
    if let Some(t) = &item.time_label {
        meta.push(t.clone());
    }
    if let Some(p) = &item.project_name {
        meta.push(p.clone());
    }
    if item.has_repeat {
        meta.push(if item.is_lunar_repeat { "↻ ÂL".into() } else { "↻".into() });
    }
    if item.subtask_total > 0 {
        meta.push(format!("{}/{}", item.subtask_done, item.subtask_total));
    }
    if item.has_notes {
        meta.push(tr("Notes").to_string());
    }

    let title_col = if item.completed { c.faint } else { c.text };
    if meta.is_empty() {
        ui.text(&item.title, r, 14.0, 500, title_col);
    } else {
        ui.text(&item.title, rect(r.x, r.y + 7.0, r.w, 21.0), 14.0, 500, title_col);
        let meta_col = if item.overdue { c.bad } else { c.dim };
        let mut mr = rect(r.x, r.y + 29.0, r.w, 18.0);
        if let Some(pcol) = item.project_color {
            let dot = mr.cut_left(10.0);
            ui.p.circle(dot.x + 3.5, dot.cy(), 3.2, pcol);
            mr.cut_left(2.0);
        }
        ui.text(&meta.join(" · "), mr, 12.0, 400, meta_col);
    }
}

fn draw_inline_detail(ui: &mut Ui, detail: &TaskDetail, outer: Rect, today: Date) {
    let (st, c) = (ui.st, ui.c);
    let card = rect(outer.x + 12.0, outer.y + 2.0, (outer.w - 20.0).max(160.0), (outer.h - 8.0).max(40.0));
    ui.p.fill(card, 12.0, c.card);
    ui.p.stroke(card, 12.0, 1.0, c.line);

    let mut r = card.inset(12.0, 10.0);

    // 1. Description / notes preview.
    if !detail.description.is_empty() {
        let dh = ui.p.shared().measure(&detail.description, 12.5, 400, Some(r.w)).1.min(54.0).ceil();
        ui.para(&detail.description, r.cut_top(dh), 12.5, c.dim);
        r.cut_top(8.0);
    }

    // 2. Schedule, duration & tag chips.
    if detail.date_label.is_some() || detail.duration_label.is_some() || !detail.tags.is_empty() {
        let row = r.cut_top(24.0);
        let mut x = row.x;
        if let Some(dl) = &detail.date_label {
            let w = ui.p.measure(dl, 11.5, 500) + 14.0;
            let pill = rect(x, row.y + 1.0, w.min(row.right() - x), 22.0);
            ui.p.fill(pill, 11.0, c.track);
            ui.center(dl, pill, 11.5, 500, c.dim);
            x += pill.w + 5.0;
        }
        if let Some(dur) = &detail.duration_label {
            let w = ui.p.measure(dur, 11.5, 500) + 14.0;
            if x + w <= row.right() {
                let pill = rect(x, row.y + 1.0, w, 22.0);
                ui.p.fill(pill, 11.0, c.track);
                ui.center(dur, pill, 11.5, 500, c.dim);
                x += w + 5.0;
            }
        }
        for (name, col) in &detail.tags {
            let lbl = format!("#{name}");
            let w = ui.p.measure(&lbl, 11.5, 500) + 14.0;
            if x + w > row.right() {
                break;
            }
            let pill = rect(x, row.y + 1.0, w, 22.0);
            ui.p.fill(pill, 11.0, col.alpha(0.18));
            ui.center(&lbl, pill, 11.5, 500, *col);
            x += w + 5.0;
        }
        r.cut_top(8.0);
    }

    // 3. Interactive Subtasks list.
    for sub in detail.subtasks.iter().take(6) {
        let mut sr = r.cut_top(28.0);
        let chk = sr.cut_left(22.0).center(17.0, 17.0);
        if sub.completed {
            ui.p.fill(chk, 5.0, c.accent);
            ui.p.icon(g::CHECK, chk, 10.5, c.on_accent);
        } else {
            ui.p.stroke(chk, 5.0, 1.5, c.faint);
        }
        ui.spot(chk, &sub.title, 6.0, Act::NotoSubtaskToggle(sub.id.clone())).role = Role::Toggle(sub.completed);
        ui.icon_button(sr.cut_right(24.0).center(22.0, 22.0), g::CLOSE, tr("Delete"), Act::NotoSubtaskDelete(sub.id.clone()));
        sr.cut_left(6.0);
        ui.text(&sub.title, sr, 12.5, 400, if sub.completed { c.faint } else { c.text });
    }
    if !detail.subtasks.is_empty() {
        r.cut_top(4.0);
    }

    // 4. Inline borderless Add Subtask input (matches Desktop & Quick Add design).
    let mut add_r = r.cut_top(30.0);
    let plus = add_r.cut_right(28.0).center(26.0, 26.0);
    ui.p.fill(plus, 7.0, c.track);
    ui.p.icon(g::ADD, plus, 13.0, c.text);
    ui.spot(plus, tr("Add"), 7.0, Act::NotoInlineSubtaskAdd(detail.id.clone()));
    add_r.cut_right(6.0);
    super::nototasks_qa::draw_borderless_field(ui, add_r, Field::NotoInlineSubtask, tr("Add subtask..."), 12.5);
    r.cut_top(8.0);

    // 5. Bottom action strip: Edit (full composer), optional Today / Tomorrow reschedule.
    let mut act_r = r.cut_top(30.0);
    let edit_lbl = tr("Edit");
    let edit_w = ui.p.measure(edit_lbl, 12.5, 600) + 38.0;
    ui.button(act_r.cut_left(edit_w), Some(g::EDIT), edit_lbl, Kind::Primary, Act::NotoTaskEdit(detail.id.clone()));
    if st.cfg.nototasks.show_reschedule {
        act_r.cut_left(6.0);
        let t_lbl = tr("Today");
        let tw = ui.p.measure(t_lbl, 12.0, 500) + 22.0;
        ui.button(act_r.cut_left(tw), None, t_lbl, Kind::Normal, Act::NotoTaskReschedule(detail.id.clone(), today));
        act_r.cut_left(6.0);
        let tm_lbl = tr("Tomorrow");
        let tmw = ui.p.measure(tm_lbl, 12.0, 500) + 22.0;
        ui.button(act_r.cut_left(tmw), None, tm_lbl, Kind::Normal, Act::NotoTaskReschedule(detail.id.clone(), today.add(1)));
    }
}

fn draw_projects_directory(ui: &mut Ui, a: &mut Rect) {
    let (st, c) = (ui.st, ui.c);

    // 1. Smart list cards: Inbox & All tasks side-by-side.
    let cards = a.cut_top(SMART_CARDS_H).columns(2, 8.0);
    let inbox_n = st.noto.inbox_count();
    let all_n = st.noto.all_open_count();
    for ((glyph, label, count, scope), card) in [(g::INBOX, tr("Inbox"), inbox_n, ProjectScope::Inbox), (g::LIST, tr("All tasks"), all_n, ProjectScope::All)].into_iter().zip(cards) {
        ui.p.fill(card, 12.0, c.card);
        ui.p.stroke(card, 12.0, 1.0, c.line);
        ui.spot(card, label, 12.0, Act::NotoProjectOpen(Some(scope)));
        let mut inner = card.inset(12.0, 0.0);
        ui.p.icon(glyph, inner.cut_left(20.0), 16.0, c.accent);
        inner.cut_left(8.0);
        let cnt = count.to_string();
        let cw = ui.p.measure(&cnt, 13.0, 600) + 14.0;
        let badge = inner.cut_right(cw).center(cw, 24.0);
        ui.p.fill(badge, 12.0, c.track);
        ui.center(&cnt, badge, 12.5, 600, c.dim);
        inner.cut_right(4.0);
        ui.text(label, inner, 13.5, 600, c.text);
    }
    a.cut_top(10.0);

    // 2. Projects section header + inline Quick Create Project input.
    let overviews = st.noto.project_overviews();
    ui.text(&format!("{} ({})", tr("Projects"), overviews.len()), a.cut_top(SECTION_H).inset(6.0, 0.0), 12.0, 600, c.dim);

    let mut add_p = a.cut_top(NEW_PROJECT_H).inset(2.0, 3.0);
    let plus_r = add_p.cut_right(32.0).center(30.0, 30.0);
    ui.p.fill(plus_r, 8.0, c.track);
    ui.p.icon(g::ADD, plus_r, 14.0, c.text);
    ui.spot(plus_r, tr("New project"), 8.0, Act::NotoProjectCreate);
    add_p.cut_right(6.0);
    ui.field(add_p, Field::NotoNewProject, tr("New project..."), Some(g::FOLDER), 13.0);
    a.cut_top(6.0);

    // 3. Project rows with colored dot, open count, and completion progress bar.
    if overviews.is_empty() {
        ui.center(tr("No projects yet — type a name above to create one"), a.cut_top(48.0), 12.5, 400, c.dim);
        return;
    }
    for proj in &overviews {
        draw_project_row(ui, proj, a.cut_top(PROJECT_ROW_H));
    }
}

fn draw_project_row(ui: &mut Ui, proj: &ProjectOverview, mut r: Rect) {
    let c = ui.c;
    let card = rect(r.x, r.y + 3.0, r.w, r.h - 6.0);
    ui.p.fill(card, 11.0, c.card);
    ui.spot(card, &proj.name, 11.0, Act::NotoProjectOpen(Some(ProjectScope::Project(proj.id.clone()))));

    r = card.inset(12.0, 0.0);
    let dot = r.cut_left(16.0);
    ui.p.circle(dot.cx(), dot.cy(), 5.0, proj.color);
    r.cut_left(8.0);

    ui.p.icon(g::RIGHT, r.cut_right(16.0), 11.0, c.faint);
    r.cut_right(6.0);

    let total = proj.open + proj.completed;
    let count_lbl = if total > 0 { format!("{}/{total}", proj.completed) } else { "0".into() };
    let cw = ui.p.measure(&count_lbl, 12.0, 600) + 14.0;
    let badge = r.cut_right(cw).center(cw, 22.0);
    ui.p.fill(badge, 11.0, if proj.open > 0 { proj.color.alpha(0.18) } else { c.track });
    ui.center(&count_lbl, badge, 12.0, 600, if proj.open > 0 { proj.color } else { c.dim });
    r.cut_right(10.0);

    if total > 0 {
        ui.text(&proj.name, rect(r.x, r.y + 5.0, r.w, 20.0), 14.0, 500, c.text);
        let bar = rect(r.x, r.y + 30.0, r.w.min(140.0), 4.0);
        ui.p.fill(bar, 2.0, c.track);
        let ratio = (proj.completed as f32 / total as f32).clamp(0.0, 1.0);
        if ratio > 0.0 {
            ui.p.fill(rect(bar.x, bar.y, (bar.w * ratio).max(4.0), bar.h), 2.0, proj.color);
        }
    } else {
        ui.text(&proj.name, r, 14.0, 500, c.text);
    }
}

fn draw_habit_row(ui: &mut Ui, item: &HabitItem, mut r: Rect) {
    let c = ui.c;
    let tint = item.color.unwrap_or(c.accent);
    let hit = rect(r.x, r.y + 2.0, r.w, r.h - 4.0);
    let s = ui.spot(hit, &item.name, 11.0, Act::NotoHabitToggle(item.id.clone()));
    s.role = Role::Toggle(item.is_done);

    r.cut_left(10.0);
    let box_r = r.cut_left(24.0).center(22.0, 22.0);
    if item.is_done {
        ui.p.fill(box_r, 11.0, tint);
        ui.p.icon(g::CHECK, box_r, 12.5, c.on_accent);
    } else if item.is_counter && item.target > 0 {
        let ratio = (item.value as f32 / item.target as f32).clamp(0.0, 1.0);
        ui.p.ring(box_r.cx(), box_r.cy(), 10.0, 2.4, ratio, tint, c.track);
    } else {
        ui.p.stroke(box_r, 11.0, 1.8, tint);
    }
    r.cut_left(12.0);

    if item.is_counter && !item.is_done {
        let plus = r.cut_right(36.0).center(32.0, 32.0);
        ui.icon_button(plus, g::ADD, &format!("+{}", item.step), Act::NotoHabitInc(item.id.clone(), item.step as i32));
    }
    if item.streak > 0 {
        let label = format!("{}d", item.streak);
        let w = ui.p.measure(&label, 12.0, 600) + 14.0;
        let badge = r.cut_right(w).center(w, 24.0);
        ui.p.fill(badge, 12.0, tint.alpha(0.16));
        ui.center(&label, badge, 12.0, 600, tint);
        r.cut_right(8.0);
    }

    let mut sub = Vec::new();
    if item.is_counter {
        let unit = if item.unit.is_empty() { String::new() } else { format!(" {}", item.unit) };
        sub.push(format!("{}/{}{unit}", item.value, item.target));
    }
    if item.is_skipped {
        sub.push(tr("Skipped").to_string());
    }
    let name_col = if item.is_done { c.dim } else { c.text };
    if sub.is_empty() {
        ui.text(&item.name, r, 14.0, 500, name_col);
    } else {
        ui.text(&item.name, rect(r.x, r.y + 8.0, r.w, 21.0), 14.0, 500, name_col);
        ui.text(&sub.join(" · "), rect(r.x, r.y + 30.0, r.w, 18.0), 12.0, 400, c.dim);
    }
}

fn draw_task_groups_body(ui: &mut Ui, a: &mut Rect, overdue: &[TaskItem], active: &[TaskItem], completed: &[TaskItem], today: Date) {
    let (st, c) = (ui.st, ui.c);
    if !overdue.is_empty() {
        let mut hdr = a.cut_top(SECTION_H);
        if st.cfg.nototasks.show_reschedule {
            let lbl = tr("Move to today");
            let bw = ui.p.measure(lbl, 11.5, 600) + 18.0;
            let btn = hdr.cut_right(bw).center(bw, 22.0);
            ui.p.fill(btn, 11.0, c.accent.alpha(0.18));
            ui.center(lbl, btn, 11.5, 600, c.accent);
            ui.spot(btn, lbl, 11.0, Act::NotoMoveOverdueToday);
            hdr.cut_right(6.0);
        }
        ui.text(&format!("{} ({})", tr("Overdue"), overdue.len()), hdr.inset(10.0, 0.0), 12.0, 600, c.bad);
        for item in overdue {
            draw_task_with_detail(ui, item, a, today);
        }
    }
    for item in active {
        draw_task_with_detail(ui, item, a, today);
    }
    if !completed.is_empty() {
        let mut hdr = a.cut_top(SECTION_H);
        let label = format!("{} ({})", tr("Completed"), completed.len());
        ui.spot(hdr, &label, 9.0, Act::NotoToggleCompleted).role = Role::Toggle(st.noto.show_completed);
        hdr.cut_left(10.0);
        ui.p.icon(if st.noto.show_completed { g::DOWN } else { g::RIGHT }, hdr.cut_left(16.0), 11.0, c.dim);
        hdr.cut_left(5.0);
        ui.text(&label, hdr, 12.0, 600, c.dim);
        if st.noto.show_completed {
            for item in completed {
                draw_task_with_detail(ui, item, a, today);
            }
        }
    }
}

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let cfg = &st.cfg.nototasks;
    let today = st.today();
    let day = st.noto.day;
    let mut a = ui.p.area();

    // Live Search results override tab body while search query is active.
    if cfg.show_search && st.noto.search_open {
        let query = st.draft(Field::NotoSearch).trim();
        if !query.is_empty() {
            let hits = st.noto.search_tasks(query, today);
            ui.text(&format!("{} ({})", tr("Results"), hits.len()), a.cut_top(SECTION_H).inset(10.0, 0.0), 12.0, 600, c.dim);
            for item in &hits {
                draw_task_with_detail(ui, item, &mut a, today);
            }
            return;
        }
    }

    match st.noto.effective_tab(cfg) {
        NotoTab::Tasks | NotoTab::Projects => {
            if is_projects_mode(st) && st.noto.project_scope.is_none() {
                draw_projects_directory(ui, &mut a);
            } else {
                let (overdue, active, completed) = active_task_groups(st, today);
                draw_task_groups_body(ui, &mut a, &overdue, &active, &completed, today);
            }
        }
        NotoTab::Habits => {
            let habits = st.noto.habits_for_day(day);
            for item in &habits {
                draw_habit_row(ui, item, a.cut_top(HABIT_ROW_H));
            }
        }
        NotoTab::Pomodoro if st.noto.focus_picker_open => {
            let none_sel = st.noto.focus_task_id.is_none();
            let mut r0 = a.cut_top(44.0);
            let hit0 = rect(r0.x, r0.y + 2.0, r0.w, r0.h - 4.0);
            if none_sel {
                ui.p.fill(hit0, 10.0, c.accent.alpha(0.16));
            }
            ui.spot(hit0, tr("No task (Deep Work)"), 10.0, Act::NotoFocusSelect(None)).role = Role::Radio(none_sel);
            r0 = r0.inset(10.0, 0.0);
            ui.p.icon(g::FOCUS, r0.cut_left(20.0), 14.5, c.dim);
            r0.cut_left(10.0);
            if none_sel {
                ui.p.icon(g::CHECK, r0.cut_right(18.0), 13.0, c.accent);
            }
            ui.text(tr("No task (Deep Work)"), r0, 14.0, if none_sel { 600 } else { 400 }, if none_sel { c.accent } else { c.text });

            for item in st.noto.focus_candidates(today) {
                let selected = st.noto.focus_task_id.as_deref() == Some(item.id.as_str());
                let mut r = a.cut_top(44.0);
                let hit = rect(r.x, r.y + 2.0, r.w, r.h - 4.0);
                if selected {
                    ui.p.fill(hit, 10.0, c.accent.alpha(0.16));
                }
                ui.spot(hit, &item.title, 10.0, Act::NotoFocusSelect(Some(item.id.clone()))).role = Role::Radio(selected);
                r = r.inset(10.0, 0.0);
                let dot = r.cut_left(14.0);
                ui.p.circle(dot.cx(), dot.cy(), 4.0, NotoTasksStore::priority_color(item.priority, c.faint));
                r.cut_left(8.0);
                if selected {
                    ui.p.icon(g::CHECK, r.cut_right(18.0), 13.0, c.accent);
                    r.cut_right(6.0);
                }
                let logged = st.noto.task_focus_minutes(&item.id);
                if logged > 0 {
                    let lbl = format!("{logged}m");
                    let lw = ui.p.measure(&lbl, 12.0, 600) + 12.0;
                    let badge = r.cut_right(lw).center(lw, 22.0);
                    ui.p.fill(badge, 11.0, c.track);
                    ui.center(&lbl, badge, 12.0, 600, c.dim);
                    r.cut_right(6.0);
                }
                ui.text(&item.title, r, 14.0, if selected { 600 } else { 400 }, if selected { c.accent } else { c.text });
            }
        }
        NotoTab::Pomodoro => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nototasks_popover_fills_nearly_full_viewport_height() {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        let ctx = Ctx { apps: 0, monitor: 0, w: 1920.0, h: 1080.0 };

        let (w, h) = size(&st, ctx);
        assert_eq!(w, W);
        assert!(h >= ctx.h * 0.9, "Smooth mode height {h} should fill nearly full viewport height");

        st.cfg.bar.style = smooth_core::config::BarStyle::Mac;
        let (_, h_mac) = size(&st, ctx);
        assert!(h_mac >= ctx.h * 0.85 && h_mac < h, "Mac mode height {h_mac} should fill viewport while clearing bottom dock");

        for scale in [1.0f32, 1.25, 1.5, 2.0] {
            let phys_w = (w * scale).round() as i32;
            assert_eq!(phys_w % 2, 0, "physical width {phys_w} at scale {scale} must stay even for crisp center anchoring");
        }
        let fractional_ctx = Ctx { apps: 0, monitor: 0, w: 1536.0, h: 864.4 };
        let r = crate::layout::popover(&st, fractional_ctx, rect(1400.3, 820.0, 91.5, 36.0), size(&st, fractional_ctx));
        assert_eq!(r.x.fract(), 0.0);
        assert_eq!(r.y.fract(), 0.0);
        assert_eq!(r.w.fract(), 0.0);
        assert_eq!(r.h.fract(), 0.0);
    }

    #[test]
    fn nototasks_layout_modes_and_tab_visibility_resolve_cleanly() {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        assert_eq!(st.cfg.nototasks.layout, NotoLayout::Tabs);

        st.noto.tab = NotoTab::Projects;
        assert_eq!(st.noto.effective_tab(&st.cfg.nototasks), NotoTab::Projects);
        assert!(is_projects_mode(&st));

        // Switching to Chips layout safely falls back from Projects tab to Tasks tab.
        st.cfg.nototasks.layout = NotoLayout::Chips;
        assert_eq!(st.noto.effective_tab(&st.cfg.nototasks), NotoTab::Tasks);
        st.noto.filter = TasksFilter::Projects;
        assert!(is_projects_mode(&st));

        // Hiding Habits/Pomodoro tabs safely falls back to Tasks.
        st.noto.tab = NotoTab::Habits;
        st.cfg.nototasks.show_habits = false;
        assert_eq!(st.noto.effective_tab(&st.cfg.nototasks), NotoTab::Tasks);
        st.noto.tab = NotoTab::Pomodoro;
        st.cfg.nototasks.show_pomodoro = false;
        assert_eq!(st.noto.effective_tab(&st.cfg.nototasks), NotoTab::Tasks);
    }
}
