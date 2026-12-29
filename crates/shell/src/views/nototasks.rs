//! Dedicated Lunar Calendar + NotoTasks (Tasks, Projects, Habits & Pomodoro) panel.
use crate::nototasks::{HabitItem, NotoTab, NotoTasksStore, TaskDetail, TaskItem, TasksFilter, PROJECT_PICKER_MAX_VISIBLE_ROWS, PROJECT_PICKER_ROW_H};
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_core::color::Color;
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
const NEW_PROJECT_H: f32 = 36.0;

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
        return match st.noto.resolved_project_id() {
            Some(pid) => st.noto.tasks_for_project(&pid, today),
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

/// Computes `(total_block_w, bar_w)` for the right-side project progress indicator,
/// strictly capped at `<= 50%` of the header row width (`row_w`).
fn project_progress_block_width(row_w: f32, ratio_w: f32) -> (f32, f32) {
    let max_w = (row_w * 0.5).floor().max(0.0);
    let ratio_clamped = ratio_w.min(max_w);
    let bar_w = (max_w - ratio_clamped - 8.0).clamp(0.0, 116.0);
    if bar_w >= 24.0 {
        ((bar_w + 8.0 + ratio_clamped).min(max_w), bar_w)
    } else {
        (ratio_clamped, 0.0)
    }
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

    // 5. Single-layer Project selector dropdown + right-side progress bar (<= 1/2 row width).
    if is_projects_mode(st) {
        let max_bottom = a.bottom();
        let hdr_r = a.cut_top(36.0);
        draw_project_header(ui, hdr_r, max_bottom);
        a.cut_top(8.0);
    }

    // 6. Floating (+) FAB + Add/Edit Task composer card & 8 sub-popovers on Tasks/Projects views.
    if matches!(active_tab, NotoTab::Tasks | NotoTab::Projects) {
        super::nototasks_qa::draw_composer(ui, &mut a);
    }

    // 7. Scrollable body or empty state.
    match active_tab {
        NotoTab::Tasks | NotoTab::Projects => {
            if is_projects_mode(st) && st.noto.resolved_project_id().is_none() {
                ui.empty(a, g::FOLDER, tr("Projects"), tr("New project..."));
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

fn draw_project_header(ui: &mut Ui, mut r: Rect, max_bottom: f32) {
    let (st, c) = (ui.st, ui.c);
    let full_r = r;
    let open = st.noto.project_picker_open;
    let active = st.noto.resolved_project_overview();

    // Right side: Project progress bar + ratio badge (strictly <= 1/2 row width).
    if let Some(proj) = &active {
        let total = proj.open + proj.completed;
        let ratio_lbl = format!("{}/{total}", proj.completed);
        let ratio_w = ui.p.measure(&ratio_lbl, 12.0, 600) + 14.0;
        let (block_w, bar_w) = project_progress_block_width(full_r.w, ratio_w);
        let mut prog_r = r.cut_right(block_w);

        let badge_w = ratio_w.min(prog_r.w);
        let badge = prog_r.cut_right(badge_w).center(badge_w, 22.0);
        ui.p.fill(badge, 11.0, if proj.open > 0 { proj.color.alpha(0.18) } else { c.track });
        ui.center(&ratio_lbl, badge, 12.0, 600, if proj.open > 0 { proj.color } else { c.dim });

        if bar_w > 0.0 {
            prog_r.cut_right(8.0);
            let track = prog_r.center(prog_r.w.min(bar_w), 6.0);
            ui.p.fill(track, 3.0, c.track);
            if total > 0 && proj.completed > 0 {
                let pct = (proj.completed as f32 / total as f32).clamp(0.0, 1.0);
                ui.p.fill(rect(track.x, track.y, (track.w * pct).max(6.0), track.h), 3.0, proj.color);
            }
        }
        r.cut_right(10.0);
    }

    // Left side: [color dot] Project name [chevron] dropdown trigger button.
    let (label, dot_col) = match &active {
        Some(p) => (p.name.as_str(), Some(p.color)),
        None => (tr("New project"), None),
    };
    let name_w = ui.p.measure(label, 14.0, 600);
    let left_max = r.w.max(64.0);
    let btn_w = (10.0 + 14.0 + 6.0 + name_w + 6.0 + 16.0 + 8.0).clamp(96.0_f32.min(left_max), left_max);
    let btn_r = r.cut_left(btn_w);
    ui.p.fill(btn_r, 10.0, if open { c.accent.alpha(0.16) } else { c.card });
    ui.p.stroke(btn_r, 10.0, 1.0, if open { c.accent.alpha(0.50) } else { c.line });
    ui.spot(btn_r, label, 10.0, Act::NotoProjectPickerToggle).role = Role::Toggle(open);

    let mut inner = btn_r.inset(10.0, 0.0);
    if let Some(col) = dot_col {
        let dot = inner.cut_left(12.0);
        ui.p.circle(dot.cx(), dot.cy(), 4.5, col);
    } else {
        ui.p.icon(g::FOLDER, inner.cut_left(14.0), 13.5, c.dim);
    }
    inner.cut_left(6.0);
    ui.p.icon(if open { g::UP } else { g::DOWN }, inner.cut_right(16.0), 11.0, if open { c.accent } else { c.dim });
    inner.cut_right(4.0);
    ui.text(label, inner, 14.0, 600, c.text);

    // Queue animated floating dropdown directly below the project selector trigger.
    if open {
        let q = st.draft(Field::NotoNewProject);
        let filtered = st.noto.filtered_project_overviews(q);
        let can_create = st.noto.can_create_project(q).is_some();
        let rows_h = if filtered.is_empty() { 36.0 } else { filtered.len().min(PROJECT_PICKER_MAX_VISIBLE_ROWS) as f32 * PROJECT_PICKER_ROW_H };
        let create_h = if can_create { 43.0 } else { 0.0 };
        let pop_w = (full_r.w * 0.72).clamp(256.0, 324.0).min(full_r.w);
        let pop_y = btn_r.bottom() + 6.0;
        let max_h = (max_bottom - pop_y - 8.0).max(120.0);
        let pop_h = (20.0 + NEW_PROJECT_H + 11.0 + rows_h + create_h).min(max_h);
        let pop_x = btn_r.x.clamp(full_r.x, (full_r.right() - pop_w).max(full_r.x));
        let pop_r = rect(pop_x, pop_y, pop_w, pop_h);
        ui.out.popups.push(PopupSpec { key: "noto-project-picker".into(), kind: PopupKind::ProjectPicker, rect: pop_r, origin: (btn_r.cx(), pop_r.y) });
    }
}

/// Renders the animated searchable & scrollable dropdown list of projects + inline quick create.
pub(super) fn draw_project_picker_popup(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    // Full-panel click-outside dismiss backdrop.
    ui.spot(rect(0.0, 0.0, ui.ctx.w, ui.ctx.h), tr("Close"), 0.0, Act::NotoProjectPickerClose).glow = None;

    // Soft elevation halo + elevated glass card surface matching Quick Add sub-popovers.
    ui.p.fill(r.inset(-2.0, -2.0).offset(0.0, 3.0), 16.0, Color::BLACK.alpha(if c.dark { 0.34 } else { 0.14 }));
    ui.p.fill(r, 14.0, super::nototasks_qa::sub_popover_surface(c));
    ui.p.stroke(r, 14.0, 1.0, c.rim);
    ui.spot(r, "", 14.0, Act::None).glow = None;

    let mut inner = r.inset(10.0, 10.0);
    let q = st.draft(Field::NotoNewProject).to_string();
    let active_id = st.noto.resolved_project_id();
    let filtered = st.noto.filtered_project_overviews(&q);
    let new_project_name = st.noto.can_create_project(&q);

    // 1. Top unified search / quick-create input (`Search or create project...`).
    let mut top_r = inner.cut_top(NEW_PROJECT_H);
    if new_project_name.is_some() {
        let plus_r = top_r.cut_right(30.0).center(28.0, 28.0);
        ui.p.fill(plus_r, 8.0, c.accent.alpha(0.18));
        ui.p.icon(g::ADD, plus_r, 13.5, c.accent);
        ui.spot(plus_r, tr("New project"), 8.0, Act::NotoProjectCreate);
        top_r.cut_right(6.0);
    }
    ui.field(top_r, Field::NotoNewProject, tr("Search or create project..."), Some(g::SEARCH), 13.0);

    inner.cut_top(5.0);
    ui.p.fill(inner.cut_top(1.0), 0.0, c.line);
    inner.cut_top(5.0);

    // 2. Optional pinned "+ Create <name>" row at the bottom when query is a new project name.
    if let Some(new_name) = new_project_name {
        let mut cr = inner.cut_bottom(34.0);
        inner.cut_bottom(4.0);
        ui.p.fill(inner.cut_bottom(1.0), 0.0, c.line);
        inner.cut_bottom(4.0);

        ui.spot(cr, &new_name, 8.0, Act::NotoProjectCreate);
        cr = cr.inset(8.0, 0.0);
        ui.p.icon(g::ADD, cr.cut_left(18.0), 13.0, c.accent);
        cr.cut_left(6.0);
        ui.text(&format!("{} \"{new_name}\"", tr("Create")), cr, 13.0, 600, c.accent);
    }

    // 3. Scrollable & clipped project list viewport (supports unlimited projects).
    let list_vp = inner;
    if filtered.is_empty() {
        ui.center(tr("No project"), rect(list_vp.x, list_vp.y, list_vp.w, 36.0_f32.min(list_vp.h)), 12.5, 400, c.dim);
        return;
    }

    let (scroll, max_scroll) = NotoTasksStore::clamp_project_picker_scroll(st.noto.project_picker_scroll, filtered.len(), list_vp.h, PROJECT_PICKER_ROW_H);
    let has_scrollbar = max_scroll > 0.5;
    let content_w = if has_scrollbar { (list_vp.w - 8.0).max(60.0) } else { list_vp.w };

    ui.p.clip(list_vp);
    for (idx, proj) in filtered.iter().enumerate() {
        let row_y = list_vp.y + idx as f32 * PROJECT_PICKER_ROW_H - scroll;
        if row_y + PROJECT_PICKER_ROW_H < list_vp.y || row_y > list_vp.bottom() {
            continue;
        }
        let full_row = rect(list_vp.x, row_y, content_w, PROJECT_PICKER_ROW_H);
        let selected = active_id.as_deref() == Some(proj.id.as_str());
        let hit = rect(full_row.x, full_row.y + 1.0, full_row.w, full_row.h - 2.0);
        if selected {
            ui.p.fill(hit, 9.0, c.accent.alpha(0.16));
        }

        // Clip interactive hit rect strictly to `list_vp` so partially scrolled rows never capture outside clicks.
        let hit_top = hit.y.max(list_vp.y);
        let hit_bot = hit.bottom().min(list_vp.bottom());
        if hit_bot > hit_top {
            let vis_hit = rect(hit.x, hit_top, hit.w, hit_bot - hit_top);
            ui.spot(vis_hit, &proj.name, 9.0, Act::NotoProjectSelect(proj.id.clone())).role = Role::Radio(selected);
        }

        let mut row = hit.inset(8.0, 0.0);
        let dot = row.cut_left(14.0);
        ui.p.circle(dot.cx(), dot.cy(), 4.5, proj.color);
        row.cut_left(8.0);

        if selected {
            ui.p.icon(g::CHECK, row.cut_right(16.0), 12.5, c.accent);
            row.cut_right(6.0);
        }
        let total = proj.open + proj.completed;
        let count_lbl = format!("{}/{total}", proj.completed);
        let cw = ui.p.measure(&count_lbl, 11.5, 600) + 12.0;
        let badge = row.cut_right(cw).center(cw, 20.0);
        ui.p.fill(badge, 10.0, if proj.open > 0 { proj.color.alpha(0.16) } else { c.track });
        ui.center(&count_lbl, badge, 11.5, 600, if proj.open > 0 { proj.color } else { c.dim });
        row.cut_right(6.0);

        ui.text(&proj.name, row, 13.5, if selected { 600 } else { 400 }, if selected { c.accent } else { c.text });
    }
    ui.p.unclip();

    // Subtle 3px vertical scrollbar thumb when list overflows.
    if has_scrollbar {
        let total_h = filtered.len() as f32 * PROJECT_PICKER_ROW_H;
        let track_h = (list_vp.h - 4.0).max(16.0);
        let thumb_h = ((list_vp.h / total_h) * track_h).clamp(24.0, track_h);
        let thumb_y = list_vp.y + 2.0 + (scroll / max_scroll).clamp(0.0, 1.0) * (track_h - thumb_h);
        let thumb = rect(list_vp.right() - 4.0, thumb_y, 3.0, thumb_h);
        ui.p.fill(thumb, 1.5, c.dim.alpha(0.45));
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

    if !item.attachments.is_empty() && r.w > 110.0 {
        let used_w = draw_row_attachments_trail(ui, r.right(), r.cy(), &item.attachments);
        if used_w > 0.0 {
            r.cut_right(used_w + 8.0);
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

pub(super) fn draw_attachment_thumb_or_badge(ui: &mut Ui, thumb_r: Rect, att: &notoplus_domain::models::AttachmentRecord) {
    use notoplus_domain::attachments::{attachment_badge_spec, vault_storage_filename, AttachmentFileKind};
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::rc::Rc;

    thread_local! {
        static THUMB_CACHE: RefCell<HashMap<PathBuf, Option<Rc<smooth_compose::Bitmap>>>> =
            RefCell::new(HashMap::new());
    }

    let c = ui.c;
    let spec = attachment_badge_spec(&att.name, &att.mime_type);
    let mut drew_img = false;
    if spec.kind == AttachmentFileKind::Image {
        if let (Some(att_dir), Some(fname)) = (ui.st.noto.attachments_dir(), vault_storage_filename(&att.id, &att.name)) {
            let img_path = att_dir.join(fname);
            if img_path.is_file() {
                let bmp = THUMB_CACHE.with(|cache| {
                    let mut map = cache.borrow_mut();
                    if let Some(hit) = map.get(&img_path) {
                        return hit.clone();
                    }
                    if map.len() >= 64 {
                        map.clear();
                    }
                    let loaded = smooth_platform::image::load(&img_path.to_string_lossy(), 64).ok().map(|px| smooth_compose::Bitmap::new(px.w, px.h, px.bgra));
                    map.insert(img_path, loaded.clone());
                    loaded
                });
                if let Some(bmp) = bmp {
                    ui.p.image(&bmp, thumb_r, 5.0, 1.0);
                    ui.p.stroke(thumb_r, 5.0, 1.0, c.line);
                    drew_img = true;
                }
            }
        }
    }
    if !drew_img {
        let accent = smooth_core::color::rgb(spec.accent_rgb);
        ui.p.fill(thumb_r, 5.0, accent.alpha(0.20));
        ui.p.stroke(thumb_r, 5.0, 1.0, accent.alpha(0.55));
        ui.center(&spec.short_label, thumb_r, if thumb_r.w <= 20.0 { 7.0 } else { 8.0 }, 700, accent);
    }
}

fn draw_row_attachments_trail(ui: &mut Ui, right_x: f32, center_y: f32, attachments: &[notoplus_domain::models::AttachmentRecord]) -> f32 {
    use notoplus_domain::attachments::{extra_attachments_badge, primary_preview_attachment};

    let Some(primary) = primary_preview_attachment(attachments) else {
        return 0.0;
    };
    let c = ui.c;
    let thumb_sz = 24.0;
    let extra = extra_attachments_badge(attachments.len());
    let extra_w = extra.as_ref().map_or(0.0, |lbl| if lbl.len() >= 3 { 26.0 } else { 22.0 });
    let gap = if extra.is_some() { 4.0 } else { 0.0 };
    let total_w = thumb_sz + gap + extra_w;
    let thumb_r = rect(right_x - total_w, center_y - thumb_sz * 0.5, thumb_sz, thumb_sz);

    draw_attachment_thumb_or_badge(ui, thumb_r, primary);

    if let Some(badge) = extra {
        let badge_r = rect(thumb_r.right() + gap, center_y - 9.5, extra_w, 19.0);
        ui.p.fill(badge_r, 5.0, c.card);
        ui.p.stroke(badge_r, 5.0, 1.0, c.line);
        ui.center(&badge, badge_r, 10.5, 600, c.dim);
    }
    total_w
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
            let (overdue, active, completed) = active_task_groups(st, today);
            draw_task_groups_body(ui, &mut a, &overdue, &active, &completed, today);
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

    #[test]
    fn project_header_progress_block_never_exceeds_half_row_width() {
        for row_w in [200.0_f32, 320.0, 432.0, 600.0] {
            for ratio_w in [24.0_f32, 48.0, 88.0, 160.0] {
                let (block_w, bar_w) = project_progress_block_width(row_w, ratio_w);
                assert!(block_w <= (row_w * 0.5).floor() + 0.01, "row_w={row_w}, ratio_w={ratio_w} => block_w={block_w} exceeded 50% width");
                assert!(bar_w <= block_w, "bar_w={bar_w} must fit inside block_w={block_w}");
            }
        }
    }
}
