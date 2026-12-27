//! Dedicated Lunar Calendar + NotoTasks (Tasks & Habits) panel opened from the Date & Clock button.
use crate::nototasks::{HabitItem, NotoTab, NotoTasksStore, TaskItem};
use crate::state::*;
use crate::ui::*;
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

fn task_body_height(overdue: &[TaskItem], active: &[TaskItem], completed: &[TaskItem], show_completed: bool) -> f32 {
    let mut h = 0.0;
    if !overdue.is_empty() {
        h += SECTION_H + overdue.len() as f32 * TASK_ROW_H;
    }
    h += active.len() as f32 * TASK_ROW_H;
    if !completed.is_empty() {
        h += SECTION_H;
        if show_completed {
            h += completed.len() as f32 * TASK_ROW_H;
        }
    }
    h
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let today = st.today();
    let day = st.noto.day;
    let monday = st.cfg.general.week_starts_monday;
    let mut a = ui.p.area().inset(PAD, PAD);

    // Calendar header: month/year toggle + navigation.
    let mut head = a.cut_top(38.0);
    let step = |n: i64| Act::NotoDay(if st.noto.month { day.add_months(n as i32) } else { day.add(n * 7) });
    ui.icon_button(head.cut_right(34.0).center(32.0, 32.0), g::RIGHT, tr("Later"), step(1));
    ui.icon_button(head.cut_right(34.0).center(32.0, 32.0), g::LEFT, tr("Earlier"), step(-1));
    if day != today {
        ui.button(head.cut_right(74.0).inset(2.0, 3.0), None, tr("Today"), Kind::Normal, Act::NotoDay(today));
    }
    let title = format!("{} {}", month(day.m), day.y);
    let w = ui.p.measure(&title, 19.0, 600) + 34.0;
    let mut t = head.cut_left(w);
    ui.spot(t.inset(-4.0, 2.0), tr("Whole month"), 10.0, Act::NotoMonth).role = Role::Toggle(st.noto.month);
    ui.p.icon(g::DOWN, t.cut_right(20.0), 11.0, c.dim);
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
    a.cut_top(12.0);

    // Tabs: Tasks | Habits | Pomodoro.
    let (overdue, active, completed) = st.noto.tasks_for_day(day, today);
    let habits = st.noto.habits_for_day(day);
    let open_tasks = overdue.len() + active.len();
    let done_habits = habits.iter().filter(|h| h.is_done).count();
    let tasks_label = if open_tasks > 0 { format!("{}  {open_tasks}", tr("Tasks")) } else { tr("Tasks").to_string() };
    let habits_label = if !habits.is_empty() { format!("{}  {done_habits}/{}", tr("Habits"), habits.len()) } else { tr("Habits").to_string() };
    let pomo_label = match &st.timer {
        Some(t) => format!("{}  {}", tr("Pomodoro"), countdown(t.left().as_secs_f32().ceil() as i64)),
        None => tr("Pomodoro").to_string(),
    };
    let tabs = [
        (tasks_label, st.noto.tab == NotoTab::Tasks, Act::NotoTab(NotoTab::Tasks)),
        (habits_label, st.noto.tab == NotoTab::Habits, Act::NotoTab(NotoTab::Habits)),
        (pomo_label, st.noto.tab == NotoTab::Pomodoro, Act::NotoTab(NotoTab::Pomodoro)),
    ];
    ui.segments(a.cut_top(38.0), &tabs);
    a.cut_top(10.0);

    // Floating (+) FAB + Add New Task composer card & sub-popovers on Tasks tab.
    if st.noto.tab == NotoTab::Tasks {
        super::nototasks_qa::draw_composer(ui, &mut a);
    }

    // List body, Pomodoro view, or empty state.
    match st.noto.tab {
        NotoTab::Tasks => {
            let total_h = task_body_height(&overdue, &active, &completed, st.noto.show_completed);
            if total_h <= 0.0 {
                ui.empty(a, g::TODO, tr("All clear"), tr("No NotoTasks scheduled for this day"));
            } else {
                ui.out.body = Some((a, total_h + 6.0));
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

    // If quick task picker is open, render scrollable task list inside `body`.
    if st.noto.focus_picker_open {
        let count = st.noto.focus_candidates(today).len() + 1;
        ui.out.body = Some((a, count as f32 * 44.0 + 6.0));
        return;
    }

    let total_h = 406.0;
    let mut box_r = rect(a.x, a.y + ((a.h - total_h) * 0.30).round().max(4.0), a.w, total_h.min(a.h));

    // 1. Centered circular progress ring + big countdown.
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

    // 2. Focus duration pill badge.
    let badge_txt = tr("Stay focused for {} min").replace("{}", &focus_m.to_string());
    let bw = ui.p.measure(&badge_txt, 12.0, 500) + 28.0;
    let badge = box_r.cut_top(28.0).center(bw.min(box_r.w), 28.0);
    ui.p.fill(badge, 14.0, c.card);
    ui.center(&badge_txt, badge, 12.0, 500, c.dim);

    box_r.cut_top(16.0);

    // 3. Circular transport controls.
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

    // 4. Today's logged focus summary synced with NotoTasks desktop history.
    let (sessions_today, mins_today) = st.noto.today_focus_summary(today);
    if sessions_today > 0 {
        box_r.cut_top(12.0);
        let summary = format!("{}: {} {} · {}m", tr("Today's focus"), sessions_today, tr("sessions"), mins_today);
        ui.center(&summary, box_r.cut_top(20.0), 12.0, 500, c.dim);
    }
}

fn draw_task_row(ui: &mut Ui, item: &TaskItem, mut r: Rect) {
    let c = ui.c;
    let hit = rect(r.x, r.y + 2.0, r.w, r.h - 4.0);
    let s = ui.spot(hit, &item.title, 11.0, Act::NotoTaskToggle(item.id.clone()));
    s.role = Role::Toggle(item.completed);

    r.cut_left(10.0);
    let box_r = r.cut_left(22.0).center(20.0, 20.0);
    let pcol = NotoTasksStore::priority_color(item.priority, c.faint);
    if item.completed {
        ui.p.fill(box_r, 6.0, c.accent);
        ui.p.icon(g::CHECK, box_r, 12.5, c.on_accent);
    } else {
        ui.p.stroke(box_r, 6.0, 1.8, if item.overdue { c.bad } else { pcol });
    }
    r.cut_left(12.0);

    ui.icon_button(r.cut_right(34.0).center(30.0, 30.0), g::CLOSE, tr("Delete"), Act::NotoTaskDelete(item.id.clone()));
    if !item.completed {
        let fb = r.cut_right(32.0).center(28.0, 28.0);
        let tip = tr("Start Pomodoro");
        ui.icon_button(fb, g::FOCUS, tip, Act::NotoFocusStartTask(item.id.clone())).tip = Some(tip.into());
    }

    let mut meta: Vec<String> = Vec::new();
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

    let title_col = if item.completed { c.faint } else { c.text };
    if meta.is_empty() {
        ui.text(&item.title, r, 14.0, 500, title_col);
    } else {
        ui.text(&item.title, rect(r.x, r.y + 7.0, r.w, 21.0), 14.0, 500, title_col);
        let meta_col = if item.overdue { c.bad } else { c.dim };
        ui.text(&meta.join(" · "), rect(r.x, r.y + 29.0, r.w, 18.0), 12.0, 400, meta_col);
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

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let today = st.today();
    let day = st.noto.day;
    let mut a = ui.p.area();

    match st.noto.tab {
        NotoTab::Tasks => {
            let (overdue, active, completed) = st.noto.tasks_for_day(day, today);
            if !overdue.is_empty() {
                ui.text(&format!("{} ({})", tr("Overdue"), overdue.len()), a.cut_top(SECTION_H).inset(10.0, 0.0), 12.0, 600, c.bad);
                for item in &overdue {
                    draw_task_row(ui, item, a.cut_top(TASK_ROW_H));
                }
            }
            for item in &active {
                draw_task_row(ui, item, a.cut_top(TASK_ROW_H));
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
                    for item in &completed {
                        draw_task_row(ui, item, a.cut_top(TASK_ROW_H));
                    }
                }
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
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, polish: false, accent: None };
        let mut st = State::new(Default::default(), look);
        let ctx = Ctx { apps: 0, monitor: 0, w: 1920.0, h: 1080.0 };

        let (w, h) = size(&st, ctx);
        assert_eq!(w, W);
        assert!(h >= ctx.h * 0.9, "Smooth mode height {h} should fill nearly full viewport height");

        st.cfg.bar.style = smooth_core::config::BarStyle::Mac;
        let (_, h_mac) = size(&st, ctx);
        assert!(h_mac >= ctx.h * 0.85 && h_mac < h, "Mac mode height {h_mac} should fill viewport while clearing bottom dock");

        // Width is even in physical pixels across standard DPI scales and popover rect stays integer-aligned.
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
}
