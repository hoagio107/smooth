//! Live two-way bridge to NotoTasks (`notoplus-domain` + `notoplus-storage`).
use crate::jobs::{Link, Msg};
use chrono::{Datelike, Local, NaiveDate, NaiveTime, TimeZone};
use notoplus_domain::filters::{active_projects, find_tag_color_hex};
use notoplus_domain::habits_ops::{increment_habit_log_in_snapshot, list_habits_for_date, toggle_habit_checkin_in_snapshot};
use notoplus_domain::models::{FocusSessionRecord, HabitGoalType, Priority, ProjectRecord, ReminderMode, ReminderRecord, RepeatConfig, RepeatUnit, TaskRecord, TasksFileSnapshot};
use notoplus_domain::nlp_parser::{parse_natural_task_command, KnownProjectRef, ParsedNaturalTask};
use notoplus_domain::recurrence::{
    compute_reminder_timestamp, delete_task_with_cascade, has_explicit_time, local_hh_mm, local_ms_to_naive_date, naive_date_to_local_midnight_ms, toggle_task_completion,
};
use notoplus_domain::tasks_ops::{add_subtask_in_snapshot, create_project_in_snapshot, create_tag_in_snapshot, create_task_in_snapshot, NewTaskInput};
use notoplus_storage::{load_desktop_prefs, load_tasks_snapshot, resolve_default_workspace, save_tasks_snapshot, update_desktop_prefs_locked, ResolvedWorkspace, WatchSignal, WorkspaceWatcher};
use smooth_core::color::{rgb, Color};
use smooth_core::date::Date;
use smooth_core::i18n::tr;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NotoTab {
    #[default]
    Tasks,
    Habits,
    Pomodoro,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QaSub {
    #[default]
    None,
    Schedule,
    Time,
    Duration,
    Priority,
    Reminder,
    Tags,
    Repeat,
    Project,
}

#[derive(Clone, Debug, PartialEq)]
pub enum QaAct {
    ToggleOpen,
    Close,
    ToggleSub(QaSub),
    CloseSub,
    ApplyTokenHint { is_project: bool, id: String, value: String },
    DateShortcut(u8),
    CalShiftMonth(i32),
    CalToggleLunar,
    SelectDate(Date),
    ToggleMultiDay,
    ClearDate,
    TimeSelectMinutes(bool),
    TimeSetPm(bool),
    TimePickGrid(u8),
    ClearTime,
    SetDuration(Option<i64>),
    SetPriority(Priority),
    ToggleReminderOffset(i64),
    SetReminderAlarm(bool),
    ToggleReminderConstant,
    ClearReminders,
    ToggleTag(String),
    CreateTag,
    SelectRepeatPreset(u8),
    AdjustRepeatInterval(i32),
    SetRepeatLunar(bool),
    ToggleSubtasksArea,
    AddSubtask,
    ToggleSubtask(String),
    RemoveSubtask(String),
    ToggleNlp,
    SelectProject(Option<String>),
    PickNewProjectColor(String),
    CreateProject,
    ClearAll,
    Submit,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QaSubtaskDraft {
    pub id: String,
    pub title: String,
    pub completed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QaTokenHint {
    pub is_project: bool,
    pub id: String,
    pub value: String,
    pub display: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QaPreviewChip {
    pub label: String,
    pub tone: u8, // 0=accent, 1=warn, 2=danger, 3=muted
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QaReminderOption {
    pub label: &'static str,
    pub offset_minutes: i64,
    pub selected: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct QaTagOption {
    pub name: String,
    pub color: Color,
    pub selected: bool,
}

#[derive(Clone, Debug)]
pub struct QuickAddDraft {
    pub open: bool,
    pub active_sub: QaSub,
    pub date: Option<Date>,
    pub end_date: Option<Date>,
    pub multi_day: bool,
    pub cal_anchor: Date,
    pub cal_show_lunar: bool,
    pub time_hhmm: Option<(u8, u8)>,
    pub time_selecting_minutes: bool,
    pub duration_mins: Option<i64>,
    pub priority: Priority,
    pub reminder_offsets: Vec<i64>,
    pub reminder_is_alarm: bool,
    pub reminder_constant: bool,
    pub tags: Vec<String>,
    pub repeat_unit: Option<RepeatUnit>,
    pub repeat_weekdays_only: bool,
    pub repeat_interval: u32,
    pub repeat_lunar: bool,
    pub show_subtasks: bool,
    pub subtasks: Vec<QaSubtaskDraft>,
    pub nlp_enabled: bool,
    pub project_id: Option<String>,
    pub new_project_color: String,
}

impl QuickAddDraft {
    pub fn new(today: Date) -> Self {
        Self {
            open: false,
            active_sub: QaSub::None,
            date: Some(today),
            end_date: None,
            multi_day: false,
            cal_anchor: Date::new(today.y, today.m, 1),
            cal_show_lunar: true,
            time_hhmm: None,
            time_selecting_minutes: false,
            duration_mins: None,
            priority: Priority::None,
            reminder_offsets: Vec::new(),
            reminder_is_alarm: false,
            reminder_constant: false,
            tags: Vec::new(),
            repeat_unit: None,
            repeat_weekdays_only: false,
            repeat_interval: 1,
            repeat_lunar: false,
            show_subtasks: false,
            subtasks: Vec::new(),
            nlp_enabled: true,
            project_id: None,
            new_project_color: "#4772FA".into(),
        }
    }

    pub fn clear_all(&mut self, anchor_day: Date) {
        let open = self.open;
        let nlp = self.nlp_enabled;
        *self = Self::new(anchor_day);
        self.open = open;
        self.nlp_enabled = nlp;
    }

    pub fn date_label(&self) -> Option<String> {
        let d = self.date?;
        if self.multi_day {
            if let Some(e) = self.end_date {
                if e.days() > d.days() {
                    return Some(format!("{:02}/{:02}–{:02}/{:02}", d.d, d.m, e.d, e.m));
                }
            }
        }
        Some(format!("{:02}/{:02}", d.d, d.m))
    }

    pub fn time_label(&self) -> Option<String> {
        let (h, m) = self.time_hhmm?;
        Some(format!("{h:02}:{m:02}"))
    }

    pub fn duration_label(&self) -> Option<String> {
        let mins = self.duration_mins.filter(|&m| m > 0)?;
        if mins >= 1_440 && mins % 1_440 == 0 {
            Some(format!("{}d", mins / 1_440))
        } else if mins >= 60 {
            let h = mins / 60;
            let rem = mins % 60;
            if rem == 0 {
                Some(format!("{h}h"))
            } else {
                Some(format!("{h}h{rem}m"))
            }
        } else {
            Some(format!("{mins}m"))
        }
    }

    pub fn priority_label(&self) -> Option<&'static str> {
        match self.priority {
            Priority::None => None,
            Priority::Low => Some(tr("Low")),
            Priority::Medium => Some(tr("Medium")),
            Priority::High => Some(tr("High")),
            Priority::Urgent => Some(tr("Urgent")),
        }
    }

    pub fn repeat_preset_idx(&self) -> u8 {
        match (self.repeat_unit, self.repeat_weekdays_only) {
            (None, _) => 0,
            (Some(RepeatUnit::Day), false) => 1,
            (Some(RepeatUnit::Day), true) => 2,
            (Some(RepeatUnit::Week), _) => 3,
            (Some(RepeatUnit::Month), _) => 4,
            (Some(RepeatUnit::Year), _) => 5,
        }
    }

    pub fn apply_repeat_preset(&mut self, idx: u8) {
        self.repeat_weekdays_only = false;
        self.repeat_interval = 1;
        self.repeat_unit = match idx {
            1 => Some(RepeatUnit::Day),
            2 => {
                self.repeat_weekdays_only = true;
                Some(RepeatUnit::Day)
            }
            3 => Some(RepeatUnit::Week),
            4 => Some(RepeatUnit::Month),
            5 => Some(RepeatUnit::Year),
            _ => None,
        };
    }

    pub fn reminder_options(&self) -> Vec<QaReminderOption> {
        let presets: &[(&'static str, i64)] = if self.time_hhmm.is_some() {
            &[("On time", 0), ("5 minutes early", -5), ("15 minutes early", -15), ("30 minutes early", -30), ("1 hour early", -60), ("1 day early", -1440)]
        } else {
            &[("On the day (09:00)", 540), ("1 day early (09:00)", -900), ("2 days early (09:00)", -2340), ("1 week early (09:00)", -9540)]
        };
        presets.iter().map(|&(label, off)| QaReminderOption { label, offset_minutes: off, selected: self.reminder_offsets.contains(&off) }).collect()
    }

    pub fn toggle_reminder_offset(&mut self, off: i64) {
        if let Some(pos) = self.reminder_offsets.iter().position(|&v| v == off) {
            self.reminder_offsets.remove(pos);
        } else {
            self.reminder_offsets.push(off);
        }
    }

    pub fn set_time_grid_val(&mut self, val: u8) {
        let (cur_h, cur_m) = self.time_hhmm.unwrap_or((9, 0));
        if self.time_selecting_minutes {
            self.time_hhmm = Some((cur_h, val.min(59)));
        } else {
            let is_pm = cur_h >= 12;
            let h12 = val.clamp(1, 12);
            let h24 = match (is_pm, h12) {
                (false, 12) => 0,
                (false, h) => h,
                (true, 12) => 12,
                (true, h) => h + 12,
            };
            self.time_hhmm = Some((h24, cur_m));
            self.time_selecting_minutes = true;
        }
    }

    pub fn set_time_pm(&mut self, pm: bool) {
        let (cur_h, cur_m) = self.time_hhmm.unwrap_or((9, 0));
        let next_h = if pm && cur_h < 12 {
            cur_h + 12
        } else if !pm && cur_h >= 12 {
            cur_h - 12
        } else {
            cur_h
        };
        self.time_hhmm = Some((next_h, cur_m));
    }

    pub fn time_display(&self) -> (String, String, bool) {
        let (h24, m) = self.time_hhmm.unwrap_or((9, 0));
        let is_pm = h24 >= 12;
        let h12 = match h24 % 12 {
            0 => 12,
            h => h,
        };
        (format!("{h12:02}"), format!("{m:02}"), is_pm)
    }

    pub fn select_date(&mut self, d: Date) {
        if self.multi_day {
            match (self.date, self.end_date) {
                (Some(s), None) if d.days() >= s.days() => self.end_date = Some(d),
                _ => {
                    self.date = Some(d);
                    self.end_date = None;
                }
            }
        } else {
            self.date = Some(d);
            self.end_date = None;
        }
        self.cal_anchor = Date::new(d.y, d.m, 1);
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TaskItem {
    pub id: String,
    pub title: String,
    pub completed: bool,
    pub overdue: bool,
    pub time_label: Option<String>,
    pub project_name: Option<String>,
    pub priority: Priority,
    pub has_repeat: bool,
    pub is_lunar_repeat: bool,
    pub subtask_done: usize,
    pub subtask_total: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HabitItem {
    pub id: String,
    pub name: String,
    pub is_done: bool,
    pub is_skipped: bool,
    pub is_counter: bool,
    pub value: u32,
    pub target: u32,
    pub step: u32,
    pub unit: String,
    pub streak: u32,
    pub color: Option<Color>,
    pub scheduled_today: bool,
}

pub struct NotoTasksStore {
    workspace: Option<ResolvedWorkspace>,
    prefs_path: Option<PathBuf>,
    pub snapshot: TasksFileSnapshot,
    pub focus_sessions: Vec<FocusSessionRecord>,
    watcher: Option<WorkspaceWatcher>,
    prefs_watcher: Option<WorkspaceWatcher>,
    corrupt_guard: bool,
    pub day: Date,
    pub month: bool,
    pub tab: NotoTab,
    pub show_completed: bool,
    pub qa: QuickAddDraft,
    pub focus_task_id: Option<String>,
    pub focus_task_title: Option<String>,
    pub focus_started_ms: Option<i64>,
    pub focus_picker_open: bool,
}

impl NotoTasksStore {
    pub fn empty(today: Date) -> Self {
        Self {
            workspace: None,
            prefs_path: None,
            snapshot: TasksFileSnapshot::default(),
            focus_sessions: Vec::new(),
            watcher: None,
            prefs_watcher: None,
            corrupt_guard: false,
            day: today,
            month: false,
            tab: NotoTab::Tasks,
            show_completed: false,
            qa: QuickAddDraft::new(today),
            focus_task_id: None,
            focus_task_title: None,
            focus_started_ms: None,
            focus_picker_open: false,
        }
    }

    pub fn load_default(today: Date) -> Self {
        let mut store = Self::empty(today);
        if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
            let p = PathBuf::from(local_app).join("NotoTasks").join("tasks_desktop_prefs.json");
            if let Ok(prefs) = load_desktop_prefs(&p) {
                store.focus_sessions = prefs.focus_sessions;
            }
            store.prefs_path = Some(p);
        }
        if let Ok(ws) = resolve_default_workspace() {
            match load_tasks_snapshot(&ws.tasks_path) {
                Ok(snap) => {
                    store.snapshot = snap;
                    store.corrupt_guard = false;
                }
                Err(_) => {
                    store.corrupt_guard = true;
                }
            }
            store.workspace = Some(ws);
        }
        store.merge_focus_sessions_with_snapshot();
        store
    }

    pub fn start_watcher(&mut self, link: &Link) {
        if let Some(ws) = &self.workspace {
            let link_tasks = link.clone();
            if let Ok(w) = WorkspaceWatcher::start(&ws.base_local_data_dir, &ws.tasks_path, move |sig| {
                link_tasks.send(Msg::NotoTasksChanged(sig == WatchSignal::ManifestChanged));
            }) {
                self.watcher = Some(w);
            }
        }
        if let Some(p) = &self.prefs_path {
            let link_prefs = link.clone();
            if let Ok(w) = WorkspaceWatcher::watch_file(p, move || {
                link_prefs.send(Msg::NotoTasksChanged(false));
            }) {
                self.prefs_watcher = Some(w);
            }
        }
    }

    pub fn reload(&mut self, manifest_changed: bool, link: &Link) {
        if manifest_changed || self.workspace.is_none() {
            if let Ok(ws) = resolve_default_workspace() {
                self.workspace = Some(ws);
                self.watcher = None;
                self.start_watcher(link);
            }
        }
        let Some(ws) = &self.workspace else { return };
        if let Ok(snap) = load_tasks_snapshot(&ws.tasks_path) {
            self.snapshot = snap;
            self.corrupt_guard = false;
        }
        if let Some(p) = &self.prefs_path {
            if let Ok(prefs) = load_desktop_prefs(p) {
                self.focus_sessions = prefs.focus_sessions;
            }
        }
        self.merge_focus_sessions_with_snapshot();
    }

    fn merge_focus_sessions_with_snapshot(&mut self) {
        if let Some(tomb) = self.snapshot.tombstones.as_ref() {
            self.focus_sessions.retain(|s| !tomb.focus_sessions.contains_key(&s.id));
        }
        for rec in &self.snapshot.focus_sessions {
            if !self.focus_sessions.iter().any(|s| s.id == rec.id) {
                self.focus_sessions.push(rec.clone());
            }
        }
        self.focus_sessions.sort_by_key(|s| s.ended_at_ms);
    }

    fn save(&mut self) {
        if self.corrupt_guard {
            return;
        }
        let Some(ws) = &self.workspace else { return };
        if let Some(w) = &self.watcher {
            w.mark_self_write();
        }
        let _ = save_tasks_snapshot(&ws.tasks_path, &self.snapshot);
    }

    fn now_ms() -> i64 {
        Local::now().timestamp_millis()
    }

    pub fn to_naive(d: Date) -> NaiveDate {
        NaiveDate::from_ymd_opt(d.y, u32::from(d.m), u32::from(d.d)).unwrap_or_else(|| Local::now().date_naive())
    }

    fn task_date(t: &TaskRecord) -> Option<NaiveDate> {
        t.scheduled_date.or(t.due_date).map(local_ms_to_naive_date)
    }

    fn task_timestamp(t: &TaskRecord) -> Option<i64> {
        t.scheduled_date.or(t.due_date)
    }

    /// Active (incomplete) task count on `d` (used for calendar day indicators).
    pub fn active_count_on(&self, d: Date) -> usize {
        let target = Self::to_naive(d);
        self.snapshot.tasks.iter().filter(|t| !t.completed && !t.is_trashed() && !t.is_cancelled() && t.parent_id.is_none() && Self::task_date(t) == Some(target)).count()
    }

    /// Returns `(overdue, active_on_day, completed_on_day)`.
    pub fn tasks_for_day(&self, d: Date, today: Date) -> (Vec<TaskItem>, Vec<TaskItem>, Vec<TaskItem>) {
        let target = Self::to_naive(d);
        let today_nd = Self::to_naive(today);
        let viewing_today = target == today_nd;

        let projects: HashMap<&str, &str> = self.snapshot.projects.iter().map(|p| (p.id.as_str(), p.name.as_str())).collect();
        let mut subtasks: HashMap<&str, (usize, usize)> = HashMap::new();
        for t in &self.snapshot.tasks {
            if let Some(pid) = t.parent_id.as_deref() {
                if !t.is_trashed() && !t.is_cancelled() {
                    let entry = subtasks.entry(pid).or_insert((0, 0));
                    entry.1 += 1;
                    if t.completed {
                        entry.0 += 1;
                    }
                }
            }
        }

        let to_item = |t: &TaskRecord, overdue: bool| {
            let ts = Self::task_timestamp(t);
            let time_label = ts.filter(|ms| t.has_time.unwrap_or_else(|| has_explicit_time(*ms))).map(|ms| {
                let (h, m) = local_hh_mm(ms);
                format!("{h:02}:{m:02}")
            });
            let (sd, st) = subtasks.get(t.id.as_str()).copied().unwrap_or((0, 0));
            let is_lunar = t.repeat_config.as_ref().and_then(|r| r.calendar_type.as_deref()).is_some_and(|c| c.eq_ignore_ascii_case("lunar"));
            TaskItem {
                id: t.id.clone(),
                title: t.title.clone(),
                completed: t.completed,
                overdue,
                time_label,
                project_name: t.project_id.as_deref().and_then(|id| projects.get(id).copied()).map(str::to_string),
                priority: t.priority.unwrap_or(Priority::None),
                has_repeat: t.repeat_config.is_some(),
                is_lunar_repeat: is_lunar,
                subtask_done: sd,
                subtask_total: st,
            }
        };

        let mut overdue = Vec::new();
        let mut active = Vec::new();
        let mut completed = Vec::new();

        for t in &self.snapshot.tasks {
            if t.is_trashed() || t.is_cancelled() || t.parent_id.is_some() {
                continue;
            }
            let td = Self::task_date(t);
            if t.completed {
                let comp_day = t.completed_at.map(local_ms_to_naive_date).or(td);
                if comp_day == Some(target) {
                    completed.push(to_item(t, false));
                }
            } else if viewing_today && td.is_some_and(|dt| dt < today_nd) {
                overdue.push(to_item(t, true));
            } else if td == Some(target) {
                active.push(to_item(t, false));
            }
        }

        let cmp_task = |a: &TaskItem, b: &TaskItem| {
            b.priority
                .weight()
                .cmp(&a.priority.weight())
                .then_with(|| a.time_label.is_none().cmp(&b.time_label.is_none()))
                .then_with(|| a.time_label.cmp(&b.time_label))
                .then_with(|| a.title.cmp(&b.title))
        };
        overdue.sort_by(cmp_task);
        active.sort_by(cmp_task);
        completed.sort_by(|a, b| a.title.cmp(&b.title));

        (overdue, active, completed)
    }

    pub fn habits_for_day(&self, d: Date) -> Vec<HabitItem> {
        let target = Self::to_naive(d);
        let mut rows: Vec<HabitItem> = list_habits_for_date(&self.snapshot, target, false)
            .into_iter()
            .filter(|r| r.scheduled_today || r.value > 0 || r.is_done)
            .map(|r| HabitItem {
                id: r.habit.id,
                name: r.habit.name,
                is_done: r.is_done,
                is_skipped: r.is_skipped,
                is_counter: r.habit.goal_type == HabitGoalType::Count,
                value: r.value,
                target: r.target,
                step: r.habit.step_value.max(1),
                unit: r.habit.unit,
                streak: r.stats.current_streak,
                color: Color::parse(&r.habit.color),
                scheduled_today: r.scheduled_today,
            })
            .collect();
        rows.sort_by(|a, b| a.is_done.cmp(&b.is_done).then_with(|| a.name.cmp(&b.name)));
        rows
    }

    pub fn toggle_task(&mut self, id: &str) {
        self.toggle_task_at(id, Self::now_ms());
    }

    pub fn toggle_task_at(&mut self, id: &str, now_ms: i64) {
        if toggle_task_completion(&mut self.snapshot, id, now_ms).is_ok() {
            self.save();
        }
    }

    pub fn delete_task(&mut self, id: &str) {
        if delete_task_with_cascade(&mut self.snapshot, id, false, Self::now_ms()).is_ok() {
            self.save();
        }
    }

    pub fn toggle_habit(&mut self, id: &str) {
        let target = Self::to_naive(self.day);
        if toggle_habit_checkin_in_snapshot(&mut self.snapshot, id, target, Self::now_ms()).is_ok() {
            self.save();
        }
    }

    pub fn increment_habit(&mut self, id: &str, delta: i32) {
        let target = Self::to_naive(self.day);
        if increment_habit_log_in_snapshot(&mut self.snapshot, id, target, delta, Self::now_ms()).is_ok() {
            self.save();
        }
    }

    pub fn active_projects(&self) -> Vec<ProjectRecord> {
        active_projects(&self.snapshot)
    }

    pub fn filtered_projects(&self, query: &str) -> Vec<ProjectRecord> {
        let q = query.trim().to_lowercase();
        self.active_projects().into_iter().filter(|p| q.is_empty() || p.name.to_lowercase().contains(&q)).collect()
    }

    pub fn can_create_project(&self, query: &str) -> Option<String> {
        let cleaned = query.trim();
        if cleaned.is_empty() {
            return None;
        }
        let exists = self.active_projects().iter().any(|p| p.name.eq_ignore_ascii_case(cleaned));
        (!exists).then(|| cleaned.to_string())
    }

    pub fn create_project_from_qa(&mut self, query: &str) -> bool {
        let Some(name) = self.can_create_project(query) else { return false };
        let color = if self.qa.new_project_color.trim().is_empty() { "#4772FA" } else { self.qa.new_project_color.as_str() };
        let Ok(pid) = create_project_in_snapshot(&mut self.snapshot, &name, color, Self::now_ms()) else {
            return false;
        };
        self.qa.project_id = Some(pid);
        self.qa.active_sub = QaSub::None;
        self.save();
        true
    }

    pub fn filtered_tags(&self, query: &str) -> Vec<QaTagOption> {
        let q = query.trim().trim_start_matches('#').to_lowercase();
        let mut names: Vec<String> = self.snapshot.tags.iter().map(|t| t.name.clone()).collect();
        for t in &self.qa.tags {
            if !names.iter().any(|x| x.eq_ignore_ascii_case(t)) {
                names.push(t.clone());
            }
        }
        names.sort_by_key(|n| n.to_lowercase());
        names
            .into_iter()
            .filter(|n| q.is_empty() || n.to_lowercase().contains(&q))
            .map(|name| {
                let hex = find_tag_color_hex(&self.snapshot, &name).unwrap_or_else(|| deterministic_tag_hex(&name));
                let color = Color::parse(hex).unwrap_or(rgb(0x3b82f6));
                let selected = self.qa.tags.iter().any(|t| t.eq_ignore_ascii_case(&name));
                QaTagOption { name, color, selected }
            })
            .collect()
    }

    pub fn can_create_tag(&self, query: &str) -> Option<String> {
        let cleaned = query.trim().trim_start_matches('#');
        if cleaned.is_empty() {
            return None;
        }
        let exists = self.snapshot.tags.iter().any(|t| t.name.eq_ignore_ascii_case(cleaned)) || self.qa.tags.iter().any(|t| t.eq_ignore_ascii_case(cleaned));
        (!exists).then(|| cleaned.to_string())
    }

    pub fn create_tag_from_qa(&mut self, query: &str) -> bool {
        let Some(name) = self.can_create_tag(query) else { return false };
        let hex = deterministic_tag_hex(&name);
        if create_tag_in_snapshot(&mut self.snapshot, &name, hex, Self::now_ms()).is_err() {
            return false;
        }
        self.qa.tags.push(name);
        self.save();
        true
    }

    pub fn toggle_qa_tag(&mut self, name: &str) {
        if let Some(pos) = self.qa.tags.iter().position(|t| t.eq_ignore_ascii_case(name)) {
            self.qa.tags.remove(pos);
        } else {
            self.qa.tags.push(name.to_string());
        }
    }

    pub fn token_hints(&self, title: &str) -> Vec<QaTokenHint> {
        let last = title.split_whitespace().last().unwrap_or("");
        if let Some(th) = last.strip_prefix('#').map(str::to_lowercase) {
            return self
                .snapshot
                .tags
                .iter()
                .filter(|t| th.is_empty() || t.name.to_lowercase().contains(&th))
                .take(4)
                .map(|t| QaTokenHint { is_project: false, id: t.id.clone(), value: t.name.clone(), display: format!("#{}", t.name) })
                .collect();
        }
        if let Some(ph) = last.strip_prefix('@').map(str::to_lowercase) {
            return self
                .active_projects()
                .into_iter()
                .filter(|p| ph.is_empty() || p.name.to_lowercase().contains(&ph))
                .take(4)
                .map(|p| QaTokenHint { is_project: true, id: p.id, value: p.name.clone(), display: format!("@{}", p.name) })
                .collect();
        }
        Vec::new()
    }

    pub fn nlp_preview_chips(&self, title: &str) -> Vec<QaPreviewChip> {
        if !self.qa.nlp_enabled || title.trim().is_empty() {
            return Vec::new();
        }
        let known = self.known_projects();
        let parsed = parse_natural_task_command(title, Self::now_ms(), &known);
        let mut chips = Vec::new();
        if let Some(ms) = parsed.scheduled_date {
            let d = local_ms_to_naive_date(ms);
            let label = if parsed.has_time {
                let (h, m) = local_hh_mm(ms);
                format!("{:02}/{:02} {h:02}:{m:02}", d.day(), d.month())
            } else {
                format!("{:02}/{:02}", d.day(), d.month())
            };
            chips.push(QaPreviewChip { label, tone: 0 });
        }
        if parsed.priority != Priority::None {
            let lbl = match parsed.priority {
                Priority::Urgent => tr("Urgent"),
                Priority::High => tr("High"),
                Priority::Medium => tr("Medium"),
                Priority::Low => tr("Low"),
                Priority::None => "",
            };
            let tone = if matches!(parsed.priority, Priority::Urgent | Priority::High) { 2 } else { 1 };
            chips.push(QaPreviewChip { label: lbl.into(), tone });
        }
        if let Some(pname) = &parsed.project_name {
            chips.push(QaPreviewChip { label: if parsed.is_new_project { format!("+{pname}") } else { format!("@{pname}") }, tone: 0 });
        }
        if parsed.repeat_config.is_some() {
            chips.push(QaPreviewChip { label: tr("Repeat").into(), tone: 0 });
        }
        if !parsed.reminders.is_empty() {
            chips.push(QaPreviewChip { label: format!("{} ({})", tr("Reminder"), parsed.reminders.len()), tone: 1 });
        }
        for tag in &parsed.tags {
            chips.push(QaPreviewChip { label: format!("#{tag}"), tone: 3 });
        }
        chips
    }

    fn known_projects(&self) -> Vec<KnownProjectRef> {
        self.active_projects().into_iter().map(|p| KnownProjectRef { id: p.id, name: p.name }).collect()
    }

    pub fn submit_qa(&mut self, raw_title: &str, raw_desc: &str) -> bool {
        let trimmed = raw_title.trim();
        if trimmed.is_empty() {
            return false;
        }
        let now_ms = Self::now_ms();
        let parsed = self.qa.nlp_enabled.then(|| {
            let known = self.known_projects();
            parse_natural_task_command(trimmed, now_ms, &known)
        });

        let final_title = parsed.as_ref().map(|p| p.title.trim()).filter(|s| !s.is_empty()).unwrap_or(trimmed).to_string();

        // Schedule resolution: if NLP explicitly parsed a date/time while user hasn't picked a time
        // and only has default date, prefer NLP time/date; if user picked explicit time/date, preserve it.
        let (scheduled_ms, due_ms, has_time) = self.resolve_qa_schedule(parsed.as_ref());

        let priority = if self.qa.priority != Priority::None { self.qa.priority } else { parsed.as_ref().map_or(Priority::None, |p| p.priority) };

        let project_id = if self.qa.project_id.is_some() {
            self.qa.project_id.clone()
        } else if let Some(p) = parsed.as_ref() {
            if let Some(pid) = &p.project_id {
                Some(pid.clone())
            } else if let Some(pname) = p.project_name.as_deref().filter(|_| p.is_new_project) {
                create_project_in_snapshot(&mut self.snapshot, pname, "#4772FA", now_ms).ok()
            } else {
                None
            }
        } else {
            None
        };

        let mut tags = self.qa.tags.clone();
        if let Some(p) = parsed.as_ref() {
            for t in &p.tags {
                if !tags.iter().any(|e| e.eq_ignore_ascii_case(t)) {
                    if !self.snapshot.tags.iter().any(|s| s.name.eq_ignore_ascii_case(t)) {
                        let _ = create_tag_in_snapshot(&mut self.snapshot, t, deterministic_tag_hex(t), now_ms);
                    }
                    tags.push(t.clone());
                }
            }
        }

        let repeat_config = self.build_qa_repeat_config(scheduled_ms, parsed.as_ref());
        let reminders = self.build_qa_reminders(scheduled_ms, has_time, repeat_config.is_some(), parsed.as_ref());
        let desc = raw_desc.trim();

        let input = NewTaskInput {
            title: final_title,
            description: (!desc.is_empty()).then(|| desc.to_string()),
            scheduled_date: scheduled_ms,
            due_date: due_ms,
            has_time,
            duration: self.qa.duration_mins,
            priority,
            project_id,
            section_id: None,
            tags,
            repeat_config,
            reminders,
        };

        let Ok(task_id) = create_task_in_snapshot(&mut self.snapshot, input, now_ms) else {
            return false;
        };

        for sub in &self.qa.subtasks {
            if let Ok(sub_id) = add_subtask_in_snapshot(&mut self.snapshot, &task_id, &sub.title, now_ms) {
                if sub.completed {
                    if let Some(rec) = self.snapshot.tasks.iter_mut().find(|t| t.id == sub_id) {
                        rec.completed = true;
                        rec.completed_at = Some(now_ms);
                    }
                }
            }
        }

        self.qa.clear_all(self.day);
        self.qa.open = false;
        self.save();
        true
    }

    fn resolve_qa_schedule(&self, parsed: Option<&ParsedNaturalTask>) -> (Option<i64>, Option<i64>, bool) {
        if let Some(p) = parsed {
            if let Some(ms) = p.scheduled_date {
                if self.qa.time_hhmm.is_none() && !self.qa.multi_day && (self.qa.date.is_none() || self.qa.date == Some(self.day)) {
                    return (Some(ms), p.due_date.or(Some(ms)), p.has_time);
                }
            }
        }
        if let Some(start) = self.qa.date {
            let start_nd = Self::to_naive(start);
            let (sched_ms, has_time) = match self.qa.time_hhmm {
                Some((h, m)) => (local_date_time_ms(start_nd, u32::from(h), u32::from(m)), true),
                None => (naive_date_to_local_midnight_ms(start_nd), false),
            };
            let due_ms = if self.qa.multi_day {
                if let Some(end) = self.qa.end_date.filter(|e| e.days() >= start.days()) {
                    let end_nd = Self::to_naive(end);
                    match self.qa.time_hhmm {
                        Some((h, m)) => Some(local_date_time_ms(end_nd, u32::from(h), u32::from(m))),
                        None => Some(naive_date_to_local_midnight_ms(end_nd)),
                    }
                } else {
                    Some(sched_ms)
                }
            } else {
                Some(sched_ms)
            };
            return (Some(sched_ms), due_ms, has_time);
        }
        (None, None, false)
    }

    fn build_qa_repeat_config(&self, scheduled_ms: Option<i64>, parsed: Option<&ParsedNaturalTask>) -> Option<RepeatConfig> {
        let Some(unit) = self.qa.repeat_unit else {
            return parsed.and_then(|p| p.repeat_config.clone());
        };
        let anchor = scheduled_ms.unwrap_or_else(|| naive_date_to_local_midnight_ms(Self::to_naive(self.day)));
        let anchor_date = local_ms_to_naive_date(anchor);
        let cal_type = if self.qa.repeat_lunar { "lunar" } else { "solar" };
        let selected_week_days = (unit == RepeatUnit::Week).then(|| vec![i32::try_from(anchor_date.weekday().num_days_from_sunday()).unwrap_or(1)]);
        let selected_month_days = (unit == RepeatUnit::Month).then(|| vec![i32::try_from(anchor_date.day()).unwrap_or(1)]);
        Some(RepeatConfig {
            repeat_unit: unit,
            repeat_interval: self.qa.repeat_interval.max(1),
            start_date: Some(anchor),
            selected_week_days,
            selected_month_days,
            skip_weekends: self.qa.repeat_weekdays_only.then_some(true),
            calendar_type: Some(cal_type.to_string()),
            end_mode: Some("never".to_string()),
            end_date: None,
            end_occurrences: None,
            month_repeat_mode: (unit == RepeatUnit::Month).then(|| "each".to_string()),
            month_on_the_rows: None,
            year_repeat_mode: None,
            year_each_rows: None,
            year_on_the_rows: None,
            missing_day_strategy: Some("clamp".to_string()),
            excluded_dates: None,
            extra: BTreeMap::new(),
        })
    }

    fn build_qa_reminders(&self, scheduled_ms: Option<i64>, has_time: bool, is_recurring: bool, parsed: Option<&ParsedNaturalTask>) -> Option<Vec<ReminderRecord>> {
        if self.qa.reminder_offsets.is_empty() {
            return parsed.filter(|p| !p.reminders.is_empty()).map(|p| p.reminders.clone());
        }
        let base_ms = scheduled_ms.unwrap_or_else(|| naive_date_to_local_midnight_ms(Self::to_naive(self.day)));
        let kind = if is_recurring { "recurring" } else { "once" };
        let items = self
            .qa
            .reminder_offsets
            .iter()
            .map(|&off| ReminderRecord {
                id: uuid::Uuid::new_v4().to_string(),
                r#type: kind.to_string(),
                time: compute_reminder_timestamp(base_ms, off, has_time),
                reminder_mode: Some(ReminderMode::Relative),
                offset_minutes: Some(off),
                constant: Some(self.qa.reminder_constant),
                is_alarm: Some(self.qa.reminder_is_alarm),
                snooze_minutes: self.qa.reminder_constant.then_some(5),
                snoozed_until: None,
                ringtone_path: None,
                status: None,
                extra: BTreeMap::new(),
            })
            .collect();
        Some(items)
    }

    pub fn draft_project(&self) -> Option<(String, Color)> {
        let id = self.qa.project_id.as_deref()?;
        let p = self.snapshot.projects.iter().find(|p| p.id == id)?;
        let col = p.color.as_deref().and_then(Color::parse).unwrap_or(rgb(0x4772FA));
        Some((p.name.clone(), col))
    }

    pub fn priority_color(p: Priority, fallback: Color) -> Color {
        match p {
            Priority::Urgent => rgb(0xef4444),
            Priority::High => rgb(0xf97316),
            Priority::Medium => rgb(0xf59e0b),
            Priority::Low => rgb(0x3b82f6),
            Priority::None => fallback,
        }
    }

    pub fn select_focus_task(&mut self, id: Option<String>) {
        match id {
            Some(tid) => {
                if let Some(t) = self.snapshot.tasks.iter().find(|t| t.id == tid && !t.is_trashed() && !t.is_cancelled()) {
                    self.focus_task_id = Some(tid);
                    self.focus_task_title = Some(t.title.clone());
                }
            }
            None => {
                self.focus_task_id = None;
                self.focus_task_title = None;
            }
        }
        self.focus_picker_open = false;
    }

    /// Incomplete tasks eligible for quick Pomodoro attachment (selected day + overdue first, then remaining).
    pub fn focus_candidates(&self, today: Date) -> Vec<TaskItem> {
        let (overdue, active, _) = self.tasks_for_day(self.day, today);
        let mut out = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for item in overdue.into_iter().chain(active) {
            if seen.insert(item.id.clone()) {
                out.push(item);
            }
        }
        let projects: HashMap<&str, &str> = self.snapshot.projects.iter().map(|p| (p.id.as_str(), p.name.as_str())).collect();
        let mut rest: Vec<TaskItem> = self
            .snapshot
            .tasks
            .iter()
            .filter(|t| !t.completed && !t.is_trashed() && !t.is_cancelled() && t.parent_id.is_none() && !seen.contains(&t.id))
            .map(|t| TaskItem {
                id: t.id.clone(),
                title: t.title.clone(),
                completed: false,
                overdue: false,
                time_label: None,
                project_name: t.project_id.as_deref().and_then(|id| projects.get(id).copied()).map(str::to_string),
                priority: t.priority.unwrap_or(Priority::None),
                has_repeat: t.repeat_config.is_some(),
                is_lunar_repeat: false,
                subtask_done: 0,
                subtask_total: 0,
            })
            .collect();
        rest.sort_by(|a, b| b.priority.weight().cmp(&a.priority.weight()).then_with(|| a.title.cmp(&b.title)));
        out.extend(rest.into_iter().take(12usize.saturating_sub(out.len())));
        out
    }

    pub fn task_focus_minutes(&self, task_id: &str) -> u32 {
        self.focus_sessions.iter().filter(|s| s.task_id.as_deref() == Some(task_id)).map(|s| s.duration_minutes).sum()
    }

    pub fn today_focus_summary(&self, today: Date) -> (usize, u32) {
        let today_nd = Self::to_naive(today);
        let mut count = 0usize;
        let mut mins = 0u32;
        for s in &self.focus_sessions {
            if local_ms_to_naive_date(s.ended_at_ms) == today_nd {
                count += 1;
                mins = mins.saturating_add(s.duration_minutes);
            }
        }
        (count, mins)
    }

    /// Persists a completed/stopped Pomodoro session (>= 1 minute) into `tasks_desktop_prefs.json`
    /// using read-modify-write so it syncs seamlessly with NotoTasks desktop's Focus History.
    pub fn record_focus_session(&mut self, elapsed_secs: u64) -> Option<FocusSessionRecord> {
        let mins = (elapsed_secs / 60) as u32;
        let started_ms = self.focus_started_ms.take();
        if mins < 1 {
            return None;
        }
        let now_ms = Self::now_ms();
        let started = started_ms.unwrap_or_else(|| now_ms.saturating_sub((elapsed_secs as i64) * 1000));
        let label = self.focus_task_title.clone().unwrap_or_else(|| "Deep Work".into());
        let rec = FocusSessionRecord {
            id: uuid::Uuid::new_v4().to_string(),
            task_id: self.focus_task_id.clone(),
            label,
            started_at_ms: started,
            ended_at_ms: now_ms,
            duration_minutes: mins,
            is_stopwatch: false,
        };
        let mut persisted_prefs = false;
        if let Some(p) = &self.prefs_path {
            if let Some(w) = &self.prefs_watcher {
                w.mark_self_write();
            }
            let rec_clone = rec.clone();
            if let Ok(saved) = update_desktop_prefs_locked(p, |prefs| {
                prefs.focus_sessions.push(rec_clone);
            }) {
                if let Some(w) = &self.prefs_watcher {
                    w.mark_self_write();
                }
                self.focus_sessions = saved.focus_sessions;
                persisted_prefs = true;
            }
        }
        if !persisted_prefs {
            self.focus_sessions.push(rec.clone());
        }
        if let Some(tomb) = self.snapshot.tombstones.as_mut() {
            tomb.focus_sessions.remove(&rec.id);
        }
        if !self.snapshot.focus_sessions.iter().any(|s| s.id == rec.id) {
            self.snapshot.focus_sessions.push(rec.clone());
        }
        self.snapshot.focus_sessions.sort_by_key(|s| std::cmp::Reverse(s.ended_at_ms));
        self.snapshot.focus_sessions.truncate(500);
        self.save();
        self.merge_focus_sessions_with_snapshot();
        Some(rec)
    }
}

fn local_date_time_ms(date: NaiveDate, hour: u32, min: u32) -> i64 {
    let Some(t) = NaiveTime::from_hms_opt(hour.min(23), min.min(59), 0) else {
        return naive_date_to_local_midnight_ms(date);
    };
    let dt = date.and_time(t);
    match Local.from_local_datetime(&dt) {
        chrono::LocalResult::Single(l) | chrono::LocalResult::Ambiguous(l, _) => l.timestamp_millis(),
        chrono::LocalResult::None => dt.and_utc().timestamp_millis(),
    }
}

fn deterministic_tag_hex(name: &str) -> &'static str {
    const PALETTE: &[&str] = &["#3b82f6", "#10b981", "#f59e0b", "#ec4899", "#8b5cf6", "#06b6d4", "#ef4444"];
    let hash = name.bytes().fold(0usize, |acc, b| acc.wrapping_mul(31).wrapping_add(usize::from(b)));
    PALETTE[hash % PALETTE.len()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use notoplus_domain::habits_ops::{create_habit_in_snapshot, HabitUpsertInput};
    use notoplus_domain::models::{HabitFrequency, HabitTimeOfDay};

    fn hhmm_ms(d: Date, hour: u32, min: u32) -> i64 {
        let nd = NotoTasksStore::to_naive(d);
        local_date_time_ms(nd, hour, min)
    }

    #[test]
    fn tasks_add_filter_toggle_and_delete_work_cleanly() {
        let today = Date::new(2026, 12, 26);
        let yesterday = Date::new(2026, 12, 25);
        let mut st = NotoTasksStore::empty(today);

        let y_ms = hhmm_ms(yesterday, 9, 0);
        st.snapshot.tasks.push(TaskRecord {
            id: "old-1".into(),
            title: "Overdue task".into(),
            scheduled_date: Some(y_ms),
            due_date: Some(y_ms),
            has_time: Some(true),
            priority: Some(Priority::Urgent),
            ..TaskRecord::default()
        });

        st.qa.priority = Priority::High;
        st.qa.time_hhmm = Some((14, 30));
        assert!(st.submit_qa("Prepare report", "Q4 summary"));
        assert_eq!(st.active_count_on(today), 1);

        let (overdue, active, completed) = st.tasks_for_day(today, today);
        assert_eq!(overdue.len(), 1);
        assert_eq!(overdue[0].title, "Overdue task");
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].title, "Prepare report");
        assert_eq!(active[0].time_label.as_deref(), Some("14:30"));
        assert_eq!(active[0].priority, Priority::High);
        assert!(completed.is_empty());

        let id = active[0].id.clone();
        st.toggle_task_at(&id, hhmm_ms(today, 15, 0));
        let (_, active2, completed2) = st.tasks_for_day(today, today);
        assert!(active2.is_empty());
        assert_eq!(completed2.len(), 1);

        st.delete_task(&id);
        let (_, active3, completed3) = st.tasks_for_day(today, today);
        assert!(active3.is_empty() && completed3.is_empty());
    }

    #[test]
    fn rich_quick_add_persists_all_properties_subtasks_and_inline_creations() {
        let today = Date::new(2026, 12, 26);
        let mut st = NotoTasksStore::empty(today);

        assert!(st.create_project_from_qa("Cong viec"));
        assert!(st.qa.project_id.is_some());
        assert!(st.create_tag_from_qa("urgent"));
        assert!(st.qa.tags.iter().any(|t| t == "urgent"));

        st.qa.date = Some(today);
        st.qa.time_hhmm = Some((9, 30));
        st.qa.duration_mins = Some(45);
        st.qa.priority = Priority::Urgent;
        st.qa.toggle_reminder_offset(-15);
        st.qa.reminder_is_alarm = true;
        st.qa.reminder_constant = true;
        st.qa.apply_repeat_preset(4);
        st.qa.repeat_lunar = true;
        st.qa.subtasks.push(QaSubtaskDraft { id: "s1".into(), title: "Step 1".into(), completed: false });
        st.qa.subtasks.push(QaSubtaskDraft { id: "s2".into(), title: "Step 2".into(), completed: true });

        assert!(st.submit_qa("Nhap phieu gia cong", "Chi tiet phieu"));
        assert!(!st.qa.open);
        assert_eq!(st.qa.priority, Priority::None);
        assert!(st.qa.subtasks.is_empty());

        let parent = st.snapshot.tasks.iter().find(|t| t.parent_id.is_none()).expect("parent task");
        assert_eq!(parent.title, "Nhap phieu gia cong");
        assert_eq!(parent.description.as_deref(), Some("Chi tiet phieu"));
        assert_eq!(parent.duration, Some(45));
        assert_eq!(parent.priority, Some(Priority::Urgent));
        assert_eq!(parent.tags.as_deref(), Some(&["urgent".to_string()][..]));
        assert!(parent.repeat_config.as_ref().and_then(|r| r.calendar_type.as_deref()) == Some("lunar"));
        let rems = parent.reminders.as_ref().expect("reminders");
        assert_eq!(rems.len(), 1);
        assert_eq!(rems[0].offset_minutes, Some(-15));
        assert_eq!(rems[0].is_alarm, Some(true));
        assert_eq!(rems[0].constant, Some(true));

        let (_, active, _) = st.tasks_for_day(today, today);
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].subtask_done, 1);
        assert_eq!(active[0].subtask_total, 2);
        assert!(active[0].is_lunar_repeat);
    }

    #[test]
    fn closing_sub_popover_preserves_all_selected_properties_for_main_composer() {
        let today = Date::new(2026, 12, 26);
        let tomorrow = today.add(1);
        let mut st = NotoTasksStore::empty(today);

        st.qa.open = true;
        st.qa.active_sub = QaSub::Schedule;
        st.qa.select_date(tomorrow);
        st.qa.active_sub = QaSub::None;
        assert_eq!(st.qa.date, Some(tomorrow));

        st.qa.active_sub = QaSub::Time;
        st.qa.set_time_pm(true);
        st.qa.set_time_grid_val(3); // 15:00
        st.qa.set_time_grid_val(45); // 15:45
        st.qa.active_sub = QaSub::None;
        assert_eq!(st.qa.time_hhmm, Some((15, 45)));

        st.qa.active_sub = QaSub::Reminder;
        st.qa.toggle_reminder_offset(-15);
        st.qa.reminder_is_alarm = true;
        st.qa.reminder_constant = true;
        st.qa.active_sub = QaSub::None;
        assert_eq!(st.qa.reminder_offsets, vec![-15]);
        assert!(st.qa.reminder_is_alarm);
        assert!(st.qa.reminder_constant);

        assert!(st.submit_qa("Checkup", ""));
        let saved = st.snapshot.tasks.first().expect("saved task");
        assert_eq!(saved.title, "Checkup");
        let rems = saved.reminders.as_ref().expect("saved reminders");
        assert_eq!(rems.len(), 1);
        assert_eq!(rems[0].is_alarm, Some(true));
        assert_eq!(rems[0].constant, Some(true));
    }

    #[test]
    fn habits_projection_checkin_and_counter_increment_work() {
        let today = Date::new(2026, 12, 26);
        let mut st = NotoTasksStore::empty(today);
        let now_ms = hhmm_ms(today, 10, 0);
        let h1 = create_habit_in_snapshot(
            &mut st.snapshot,
            HabitUpsertInput {
                name: "Drink water".into(),
                description: None,
                icon: "droplet".into(),
                color: "#3b82f6".into(),
                goal_type: HabitGoalType::Count,
                target_value: 8,
                step_value: 2,
                unit: "cups".into(),
                frequency: HabitFrequency::Daily,
                time_of_day: HabitTimeOfDay::Anytime,
                reminder: None,
            },
            now_ms,
        )
        .unwrap();

        let rows = st.habits_for_day(today);
        assert_eq!(rows.len(), 1);
        assert!(!rows[0].is_done && rows[0].is_counter && rows[0].value == 0);

        st.increment_habit(&h1, 2);
        let rows2 = st.habits_for_day(today);
        assert_eq!(rows2[0].value, 2);
        assert!(!rows2[0].is_done);

        st.toggle_habit(&h1);
        let rows3 = st.habits_for_day(today);
        assert!(rows3[0].is_done);
        assert_eq!(rows3[0].value, 8);
    }

    #[test]
    fn focus_task_selection_and_session_recording_persist_to_desktop_prefs() {
        let today = Date::new(2026, 12, 26);
        let mut st = NotoTasksStore::empty(today);
        let tmp = std::env::temp_dir().join(format!("smooth-focus-test-{}.json", uuid::Uuid::new_v4()));
        st.prefs_path = Some(tmp.clone());

        st.snapshot.tasks.push(TaskRecord { id: "t-focus".into(), title: "Write spec".into(), ..TaskRecord::default() });
        st.select_focus_task(Some("t-focus".into()));
        assert_eq!(st.focus_task_id.as_deref(), Some("t-focus"));
        assert_eq!(st.focus_task_title.as_deref(), Some("Write spec"));

        // Sessions shorter than 60s are not logged.
        assert!(st.record_focus_session(45).is_none());
        assert_eq!(st.task_focus_minutes("t-focus"), 0);

        // Sessions >= 60s are persisted to tasks_desktop_prefs.json.
        let rec = st.record_focus_session(25 * 60).expect("logged session");
        assert_eq!(rec.task_id.as_deref(), Some("t-focus"));
        assert_eq!(rec.label, "Write spec");
        assert_eq!(rec.duration_minutes, 25);
        assert_eq!(st.task_focus_minutes("t-focus"), 25);

        let reloaded = load_desktop_prefs(&tmp).expect("reload prefs");
        assert_eq!(reloaded.focus_sessions.len(), 1);
        assert_eq!(reloaded.focus_sessions[0].task_id.as_deref(), Some("t-focus"));
        assert_eq!(st.snapshot.focus_sessions.len(), 1);
        assert_eq!(st.snapshot.focus_sessions[0].id, rec.id);

        // Sessions arriving via tasks.json (e.g. from Android/pCloud) merge into Smooth's view.
        st.snapshot.focus_sessions.push(FocusSessionRecord {
            id: "from-mobile".into(),
            task_id: Some("t-focus".into()),
            label: "Mobile focus".into(),
            started_at_ms: 1_767_000_000_000,
            ended_at_ms: 1_767_000_900_000,
            duration_minutes: 15,
            is_stopwatch: false,
        });
        st.merge_focus_sessions_with_snapshot();
        assert_eq!(st.task_focus_minutes("t-focus"), 40);

        let _ = std::fs::remove_file(&tmp);
        if let Some(name) = tmp.file_name().and_then(|n| n.to_str()) {
            let _ = std::fs::remove_file(tmp.with_file_name(format!("{name}.lock")));
        }
    }
}
