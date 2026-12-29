//! Add New Task floating composer card, bottom-right FAB, and 8 sub-popovers
//! matching NotoTasks' native desktop & widget design.
use crate::nototasks::{NotoTasksStore, QaAct, QaSub};
use crate::state::*;
use crate::ui::*;
use notoplus_domain::models::Priority;
use smooth_core::color::{rgb, Color};
use smooth_core::date::Date;
use smooth_core::i18n::{month, tr, weekday_short};
use smooth_core::lunar::solar_to_lunar;
use smooth_core::{rect, Rect};

const PROJ_COLORS: [&str; 6] = ["#4772FA", "#10B981", "#F59E0B", "#EC4899", "#8B5CF6", "#EF4444"];

/// Draws the bottom-right circular FAB (`+` / `×`), computes exact rects for the floating
/// Add New Task card and any active sub-popover, and queues them as animated GPU popup layers.
pub fn draw_composer(ui: &mut Ui, a: &mut Rect) {
    let qa = &ui.st.noto.qa;
    let c = ui.c;

    // 1. Bottom-right circular FAB (`46×46`).
    let mut fab_row = a.cut_bottom(50.0);
    let fab = fab_row.cut_right(46.0).center(46.0, 46.0);
    ui.p.circle(fab.cx(), fab.cy(), 23.0, c.accent);
    ui.p.icon(if qa.open { g::CLOSE } else { g::ADD }, fab, 19.0, c.on_accent);
    let fab_tip = if qa.open { tr("Close") } else { tr("Add new task") };
    ui.spot(fab, fab_tip, 23.0, Act::NotoQa(QaAct::ToggleOpen)).tip = Some(fab_tip.into());

    if !qa.open {
        return;
    }
    a.cut_bottom(6.0);

    // 2. Compute exact Add New Task card rect and queue its animated GPU popup layer.
    let title_text = ui.st.draft(Field::NotoTask);
    let hints = ui.st.noto.token_hints(title_text);
    let chips = ui.st.noto.nlp_preview_chips(title_text);
    let card_inner_w = (a.w - 28.0).max(200.0);
    let prop_rows = measure_prop_rows(ui, card_inner_w);
    let card_h = compute_card_height(ui.st, !hints.is_empty(), !chips.is_empty(), prop_rows);

    let card_r = a.cut_bottom(card_h);
    ui.out.popups.push(PopupSpec { key: "noto-qa-card".into(), kind: PopupKind::QaCard, rect: card_r, origin: (fab.cx(), card_r.bottom()) });

    // 3. If a sub-popover is open, float it DIRECTLY above its exact trigger button `(x, y)` on its own animated GPU layer.
    if qa.active_sub != QaSub::None {
        let anchors = compute_prop_anchors(ui, card_r, !hints.is_empty(), !chips.is_empty());
        let (sub_w, sub_h) = sub_popover_size(ui.st, qa.active_sub);
        let sub_w = sub_w.min(a.w);
        let (ax, ay) = anchors.pos_for(qa.active_sub, (card_r.x, card_r.y));
        let max_bottom = (ay - 6.0).max(a.y + 80.0);
        let clamped_h = sub_h.min((max_bottom - a.y).max(100.0));
        let pop_y = (max_bottom - clamped_h).max(a.y);
        let pop_x = ax.clamp(card_r.x, (card_r.right() - sub_w).max(card_r.x));
        let pop_r = rect(pop_x, pop_y, sub_w, clamped_h);
        ui.out.popups.push(PopupSpec {
            key: format!("noto-qa-sub-{:?}", qa.active_sub),
            kind: PopupKind::QaSub(qa.active_sub),
            rect: pop_r,
            origin: ((ax + 16.0).clamp(pop_r.x, pop_r.right()), pop_r.bottom()),
        });

        let top_limit = pop_r.y.min(card_r.y) - 8.0;
        a.h = (top_limit - a.y).max(0.0);
    } else {
        a.cut_bottom(8.0);
    }
}

/// Paints an individual animated popup layer in page coordinates and collects its interactive spots/edits.
pub fn draw_popup(ui: &mut Ui, kind: PopupKind, r: Rect) {
    match kind {
        PopupKind::QaCard => {
            let title_text = ui.st.draft(Field::NotoTask);
            let hints = ui.st.noto.token_hints(title_text);
            let chips = ui.st.noto.nlp_preview_chips(title_text);
            let _ = draw_card(ui, r, &hints, &chips);
        }
        PopupKind::QaSub(sub) => {
            // Full-panel dismiss backdrop sits strictly between the card spots and this sub-popover's spots.
            ui.spot(rect(0.0, 0.0, ui.ctx.w, ui.ctx.h), tr("Close"), 0.0, Act::NotoQa(QaAct::CloseSub)).glow = None;
            draw_sub_popover(ui, r, sub);
        }
        PopupKind::ProjectPicker => {
            super::nototasks::draw_project_picker_popup(ui, r);
        }
    }
}

fn compute_prop_anchors(ui: &Ui, card_r: Rect, has_hints: bool, has_chips: bool) -> PropAnchors {
    let mut anchors = PropAnchors::default();
    let mut r = card_r.inset(14.0, 14.0);
    r.cut_top(32.0 + 4.0);
    if has_hints {
        r.cut_top(26.0 + 6.0);
    }
    if has_chips {
        r.cut_top(24.0 + 6.0);
    }
    r.cut_top(28.0 + 8.0);
    let qa = &ui.st.noto.qa;
    let has_sub_list = !qa.subtasks.is_empty();
    let show_sub_input = qa.show_subtasks || !ui.st.draft(Field::NotoSubtask).trim().is_empty();
    if has_sub_list || show_sub_input {
        let list_h = qa.subtasks.len().min(4) as f32 * 26.0;
        let in_h = if show_sub_input {
            if has_sub_list {
                32.0
            } else {
                30.0
            }
        } else {
            0.0
        };
        r.cut_top(1.0 + 4.0 + list_h + in_h + 6.0);
    }
    if !qa.attachments.is_empty() {
        r.cut_top(26.0 + 6.0);
    }
    let specs = build_prop_specs(ui.st);
    let mut row_r = r.cut_top(32.0);
    let mut x = row_r.x;
    for s in specs {
        let w = prop_btn_width(ui, &s);
        if x > row_r.x && x + w > row_r.right() {
            r.cut_top(5.0);
            row_r = r.cut_top(32.0);
            x = row_r.x;
        }
        match s.sub_kind {
            QaSub::Schedule => anchors.schedule = (x, row_r.y),
            QaSub::Time => anchors.time = (x, row_r.y),
            QaSub::Duration => anchors.duration = (x, row_r.y),
            QaSub::Priority => anchors.priority = (x, row_r.y),
            QaSub::Reminder => anchors.reminder = (x, row_r.y),
            QaSub::Tags => anchors.tags = (x, row_r.y),
            QaSub::Repeat => anchors.repeat = (x, row_r.y),
            _ => {}
        }
        x += w + 4.0;
    }
    r.cut_top(10.0 + 1.0 + 10.0);
    let foot = r.cut_top(36.0);
    anchors.project = (foot.x, foot.y);
    anchors
}

#[derive(Default)]
struct PropAnchors {
    schedule: (f32, f32),
    time: (f32, f32),
    duration: (f32, f32),
    priority: (f32, f32),
    reminder: (f32, f32),
    tags: (f32, f32),
    repeat: (f32, f32),
    project: (f32, f32),
}

impl PropAnchors {
    fn pos_for(&self, sub: QaSub, fallback: (f32, f32)) -> (f32, f32) {
        let p = match sub {
            QaSub::Schedule => self.schedule,
            QaSub::Time => self.time,
            QaSub::Duration => self.duration,
            QaSub::Priority => self.priority,
            QaSub::Reminder => self.reminder,
            QaSub::Tags => self.tags,
            QaSub::Repeat => self.repeat,
            QaSub::Project => self.project,
            QaSub::None => fallback,
        };
        if p.1 > 0.0 {
            p
        } else {
            fallback
        }
    }
}

struct PropSpec {
    glyph: char,
    label: Option<String>,
    tip: &'static str,
    is_open: bool,
    is_filled: bool,
    is_soft: bool,
    fill_override: Option<Color>,
    clear_act: Option<QaAct>,
    act: QaAct,
    sub_kind: QaSub,
}

fn build_prop_specs(st: &State) -> Vec<PropSpec> {
    let qa = &st.noto.qa;
    let mut specs = Vec::with_capacity(9);

    let date_lbl = qa.date_label();
    specs.push(PropSpec {
        glyph: g::CALENDAR,
        label: date_lbl.clone(),
        tip: tr("Schedule"),
        is_open: qa.active_sub == QaSub::Schedule,
        is_filled: date_lbl.is_some(),
        is_soft: false,
        fill_override: None,
        clear_act: date_lbl.as_ref().map(|_| QaAct::ClearDate),
        act: QaAct::ToggleSub(QaSub::Schedule),
        sub_kind: QaSub::Schedule,
    });

    if date_lbl.is_some() {
        let time_lbl = qa.time_label();
        specs.push(PropSpec {
            glyph: g::CLOCK,
            label: time_lbl.clone(),
            tip: tr("Time"),
            is_open: qa.active_sub == QaSub::Time,
            is_filled: time_lbl.is_some(),
            is_soft: false,
            fill_override: None,
            clear_act: time_lbl.as_ref().map(|_| QaAct::ClearTime),
            act: QaAct::ToggleSub(QaSub::Time),
            sub_kind: QaSub::Time,
        });
    }

    let dur_lbl = qa.duration_label();
    specs.push(PropSpec {
        glyph: g::TIMER,
        label: dur_lbl.clone(),
        tip: tr("Duration"),
        is_open: qa.active_sub == QaSub::Duration,
        is_filled: dur_lbl.is_some(),
        is_soft: false,
        fill_override: None,
        clear_act: None,
        act: QaAct::ToggleSub(QaSub::Duration),
        sub_kind: QaSub::Duration,
    });

    let pri_lbl = qa.priority_label().map(str::to_string);
    specs.push(PropSpec {
        glyph: g::FLAG,
        label: pri_lbl.clone(),
        tip: tr("Priority"),
        is_open: qa.active_sub == QaSub::Priority,
        is_filled: pri_lbl.is_some(),
        is_soft: false,
        fill_override: (qa.priority != Priority::None).then(|| NotoTasksStore::priority_color(qa.priority, st.pal.accent)),
        clear_act: None,
        act: QaAct::ToggleSub(QaSub::Priority),
        sub_kind: QaSub::Priority,
    });

    let rem_lbl = (!qa.reminder_offsets.is_empty()).then(|| qa.reminder_offsets.len().to_string());
    specs.push(PropSpec {
        glyph: if qa.reminder_is_alarm { g::ALARM } else { g::BELL },
        label: rem_lbl.clone(),
        tip: if qa.reminder_is_alarm { tr("Alarm") } else { tr("Reminder") },
        is_open: qa.active_sub == QaSub::Reminder,
        is_filled: rem_lbl.is_some(),
        is_soft: qa.reminder_is_alarm && rem_lbl.is_none(),
        fill_override: None,
        clear_act: None,
        act: QaAct::ToggleSub(QaSub::Reminder),
        sub_kind: QaSub::Reminder,
    });

    let tag_lbl = (!qa.tags.is_empty()).then(|| qa.tags.len().to_string());
    specs.push(PropSpec {
        glyph: g::TAG,
        label: tag_lbl.clone(),
        tip: tr("Tags"),
        is_open: qa.active_sub == QaSub::Tags,
        is_filled: tag_lbl.is_some(),
        is_soft: false,
        fill_override: None,
        clear_act: None,
        act: QaAct::ToggleSub(QaSub::Tags),
        sub_kind: QaSub::Tags,
    });

    specs.push(PropSpec {
        glyph: g::REPEAT,
        label: None,
        tip: tr("Repeat"),
        is_open: qa.active_sub == QaSub::Repeat,
        is_filled: qa.repeat_unit.is_some(),
        is_soft: false,
        fill_override: None,
        clear_act: None,
        act: QaAct::ToggleSub(QaSub::Repeat),
        sub_kind: QaSub::Repeat,
    });

    let sub_lbl = (!qa.subtasks.is_empty()).then(|| qa.subtasks.len().to_string());
    specs.push(PropSpec {
        glyph: g::LIST,
        label: sub_lbl.clone(),
        tip: tr("Subtasks"),
        is_open: qa.show_subtasks,
        is_filled: sub_lbl.is_some(),
        is_soft: false,
        fill_override: None,
        clear_act: None,
        act: QaAct::ToggleSubtasksArea,
        sub_kind: QaSub::None,
    });

    let att_lbl = (!qa.attachments.is_empty()).then(|| qa.attachments.len().to_string());
    specs.push(PropSpec {
        glyph: g::ATTACH,
        label: att_lbl.clone(),
        tip: tr("Attach"),
        is_open: false,
        is_filled: att_lbl.is_some(),
        is_soft: false,
        fill_override: None,
        clear_act: None,
        act: QaAct::PickAttachments,
        sub_kind: QaSub::None,
    });

    specs.push(PropSpec {
        glyph: g::BOLT,
        label: None,
        tip: tr("Smart parsing"),
        is_open: false,
        is_filled: false,
        is_soft: qa.nlp_enabled,
        fill_override: None,
        clear_act: None,
        act: QaAct::ToggleNlp,
        sub_kind: QaSub::None,
    });

    specs
}

fn prop_btn_width(ui: &Ui, s: &PropSpec) -> f32 {
    match &s.label {
        Some(lbl) => {
            let tw = ui.p.measure(lbl, 12.0, 500).ceil();
            // inset(8*2) + icon(15) + gap(4) + text(tw) + optional clear(16+4) + safety(6)
            let clear_w = if s.clear_act.is_some() { 20.0 } else { 0.0 };
            (16.0 + 15.0 + 4.0 + tw + clear_w + 6.0).max(32.0)
        }
        None => 32.0,
    }
}

fn measure_prop_rows(ui: &Ui, max_w: f32) -> usize {
    let specs = build_prop_specs(ui.st);
    let mut rows = 1usize;
    let mut x = 0.0f32;
    for s in &specs {
        let w = prop_btn_width(ui, s);
        if x > 0.0 && x + w > max_w {
            rows += 1;
            x = w + 4.0;
        } else {
            x += w + 4.0;
        }
    }
    rows
}

fn compute_card_height(st: &State, has_hints: bool, has_chips: bool, prop_rows: usize) -> f32 {
    let qa = &st.noto.qa;
    let mut h = 28.0; // top+bottom padding (14*2)
    h += 32.0 + 4.0; // title + gap
    if has_hints {
        h += 26.0 + 6.0;
    }
    if has_chips {
        h += 24.0 + 6.0;
    }
    h += 28.0 + 8.0; // description + gap
    let has_sub_list = !qa.subtasks.is_empty();
    let show_sub_input = qa.show_subtasks || !st.draft(Field::NotoSubtask).trim().is_empty();
    if has_sub_list || show_sub_input {
        h += 1.0 + 4.0;
        h += qa.subtasks.len().min(4) as f32 * 26.0;
        if show_sub_input {
            h += if has_sub_list { 32.0 } else { 30.0 };
        }
        h += 6.0;
    }
    if !qa.attachments.is_empty() {
        h += 26.0 + 6.0;
    }
    h += prop_rows as f32 * 32.0 + (prop_rows.saturating_sub(1) as f32) * 5.0;
    h += 10.0 + 1.0 + 10.0; // divider spacing
    h += 36.0; // footer
    h
}

fn popover_surface(c: smooth_core::color::Palette) -> Color {
    if c.dark {
        c.solid.mix(Color::WHITE, 0.07).alpha(1.0)
    } else {
        c.solid.mix(Color::WHITE, 0.5).alpha(1.0)
    }
}

pub(super) fn sub_popover_surface(c: smooth_core::color::Palette) -> Color {
    if c.dark {
        c.solid.mix(Color::WHITE, 0.11).alpha(1.0)
    } else {
        Color::WHITE
    }
}

/// Shared borderless text input used consistently across Quick Add, Inline Subtasks, and Quick Create.
pub(super) fn draw_borderless_field(ui: &mut Ui, r: Rect, field: Field, placeholder: &str, size: f32) {
    let spot = ui.spot(r, placeholder, 8.0, Act::Field(field));
    spot.role = Role::Field;
    spot.glow = None;
    ui.edit(r.inset(2.0, 0.0), field, placeholder, size);
    if ui.st.field == Some(field) {
        ui.p.fill(rect(r.x, r.bottom() - 1.5, r.w, 1.5), 0.75, ui.c.accent.alpha(0.65));
    }
}

fn draw_card(ui: &mut Ui, card_r: Rect, hints: &[crate::nototasks::QaTokenHint], chips: &[crate::nototasks::QaPreviewChip]) -> PropAnchors {
    let c = ui.c;
    let mut anchors = PropAnchors::default();

    // Elevated card shell matching NotoTasks dark/light floating composer.
    ui.p.fill(card_r, 14.0, popover_surface(c));
    ui.p.stroke(card_r, 14.0, 1.0, c.rim);

    let mut r = card_r.inset(14.0, 14.0);

    // 1. Borderless prominent Title Input.
    let title_r = r.cut_top(32.0);
    let title_ph = if ui.st.noto.qa.editing_task_id.is_some() { tr("Edit task...") } else { tr("Add new task...") };
    let title_spot = ui.spot(title_r, title_ph, 8.0, Act::Field(Field::NotoTask));
    title_spot.role = Role::Field;
    title_spot.glow = None;
    ui.edit(title_r.inset(2.0, 0.0), Field::NotoTask, title_ph, 15.0);
    r.cut_top(4.0);

    // 1b. Inline #tag / @project autocomplete hints.
    if !hints.is_empty() {
        let row = r.cut_top(26.0);
        let mut x = row.x;
        for h in hints {
            let w = ui.p.measure(&h.display, 12.0, 500) + 16.0;
            if x + w > row.right() {
                break;
            }
            let pill = rect(x, row.y + 1.0, w, 24.0);
            ui.p.fill(pill, 12.0, c.track);
            ui.center(&h.display, pill, 12.0, 500, c.text);
            ui.spot(pill, &h.display, 12.0, Act::NotoQa(QaAct::ApplyTokenHint { is_project: h.is_project, id: h.id.clone(), value: h.value.clone() }));
            x += w + 5.0;
        }
        r.cut_top(6.0);
    }

    // 2. Live NLP Preview Chips.
    if !chips.is_empty() {
        let row = r.cut_top(24.0);
        let mut x = row.x;
        for chip in chips {
            let w = ui.p.measure(&chip.label, 12.0, 500) + 14.0;
            if x + w > row.right() {
                break;
            }
            let (bg, fg) = match chip.tone {
                2 => (c.bad.alpha(0.18), c.bad),
                1 => (c.warn.alpha(0.18), c.warn),
                3 => (c.track, c.dim),
                _ => (c.accent.alpha(0.18), c.accent),
            };
            let pill = rect(x, row.y + 1.0, w, 22.0);
            ui.p.fill(pill, 11.0, bg);
            ui.center(&chip.label, pill, 12.0, 500, fg);
            x += w + 5.0;
        }
        r.cut_top(6.0);
    }

    // 3. Borderless Description Input.
    let desc_r = r.cut_top(28.0);
    draw_borderless_field(ui, desc_r, Field::NotoDesc, tr("Add description..."), 13.0);
    r.cut_top(8.0);

    // 4. Collapsible Subtasks Draft Area.
    let has_sub_list = !ui.st.noto.qa.subtasks.is_empty();
    let show_sub_input = ui.st.noto.qa.show_subtasks || !ui.st.draft(Field::NotoSubtask).trim().is_empty();
    if has_sub_list || show_sub_input {
        ui.p.fill(r.cut_top(1.0), 0.0, c.line);
        r.cut_top(4.0);
        let subs: Vec<_> = ui.st.noto.qa.subtasks.iter().take(4).cloned().collect();
        for sub in subs {
            let mut sr = r.cut_top(26.0);
            let chk = sr.cut_left(22.0).center(17.0, 17.0);
            if sub.completed {
                ui.p.fill(chk, 8.5, c.accent);
                ui.p.icon(g::CHECK, chk, 10.5, c.on_accent);
            } else {
                ui.p.stroke(chk, 8.5, 1.5, c.faint);
            }
            ui.spot(chk, &sub.title, 8.5, Act::NotoQa(QaAct::ToggleSubtask(sub.id.clone()))).role = Role::Toggle(sub.completed);
            sr.cut_left(6.0);
            ui.icon_button(sr.cut_right(24.0).center(22.0, 22.0), g::CLOSE, tr("Delete"), Act::NotoQa(QaAct::RemoveSubtask(sub.id.clone())));
            ui.text(&sub.title, sr, 13.0, 400, if sub.completed { c.faint } else { c.text });
        }
        if show_sub_input {
            if has_sub_list {
                r.cut_top(2.0);
            }
            let mut add_sub_r = r.cut_top(30.0);
            let add_btn = add_sub_r.cut_right(32.0).center(30.0, 30.0);
            ui.p.fill(add_btn, 8.0, c.track);
            ui.p.icon(g::ADD, add_btn, 14.0, c.text);
            ui.spot(add_btn, tr("Add"), 8.0, Act::NotoQa(QaAct::AddSubtask));
            add_sub_r.cut_right(6.0);
            draw_borderless_field(ui, add_sub_r, Field::NotoSubtask, tr("Add subtask..."), 13.0);
        }
        r.cut_top(6.0);
    }

    // 4b. Draft Attachments Strip (thumbnails / file badges + remove).
    if !ui.st.noto.qa.attachments.is_empty() {
        let att_row = r.cut_top(26.0);
        let atts: Vec<_> = ui.st.noto.qa.attachments.clone();
        let mut ax = att_row.x;
        for att in &atts {
            let name_w = ui.p.measure(&att.name, 11.5, 500).min(108.0);
            let chip_w = (20.0 + 6.0 + name_w + 20.0).min(att_row.right() - ax);
            if chip_w < 54.0 {
                break;
            }
            let chip_r = rect(ax, att_row.y, chip_w, 26.0);
            ui.p.fill(chip_r, 7.0, c.card);
            ui.p.stroke(chip_r, 7.0, 1.0, c.line);
            let mut ci = chip_r.inset(4.0, 3.0);
            let thumb_r = ci.cut_left(20.0).center(20.0, 20.0);
            super::nototasks::draw_attachment_thumb_or_badge(ui, thumb_r, att);
            ci.cut_left(5.0);
            let rm_r = ci.cut_right(16.0);
            ui.p.icon(g::CLOSE, rm_r, 9.0, c.dim);
            ui.spot(rm_r, tr("Delete"), 4.0, Act::NotoQa(QaAct::RemoveAttachment(att.id.clone())));
            ui.text(&att.name, ci, 11.5, 500, c.text);
            ax += chip_w + 5.0;
        }
        r.cut_top(6.0);
    }

    // 5. Properties Bar (single row, wraps cleanly if multiple active pills expand).
    let specs = build_prop_specs(ui.st);
    let mut row_r = r.cut_top(32.0);
    let mut x = row_r.x;
    for s in specs {
        let w = prop_btn_width(ui, &s);
        if x > row_r.x && x + w > row_r.right() {
            r.cut_top(5.0);
            row_r = r.cut_top(32.0);
            x = row_r.x;
        }
        let btn_r = rect(x, row_r.y, w, 32.0);
        match s.sub_kind {
            QaSub::Schedule => anchors.schedule = (btn_r.x, btn_r.y),
            QaSub::Time => anchors.time = (btn_r.x, btn_r.y),
            QaSub::Duration => anchors.duration = (btn_r.x, btn_r.y),
            QaSub::Priority => anchors.priority = (btn_r.x, btn_r.y),
            QaSub::Reminder => anchors.reminder = (btn_r.x, btn_r.y),
            QaSub::Tags => anchors.tags = (btn_r.x, btn_r.y),
            QaSub::Repeat => anchors.repeat = (btn_r.x, btn_r.y),
            _ => {}
        }
        draw_prop_btn(ui, btn_r, &s);
        x += w + 4.0;
    }

    // 6. Divider + Footer row.
    r.cut_top(10.0);
    ui.p.fill(r.cut_top(1.0), 0.0, c.line);
    r.cut_top(10.0);

    let mut foot = r.cut_top(36.0);
    let can_submit = !ui.st.draft(Field::NotoTask).trim().is_empty();

    // Right: [✓ Add] or [✓ Save]
    let editing = ui.st.noto.qa.editing_task_id.is_some();
    let add_lbl = if editing { tr("Save") } else { tr("Add") };
    let add_w = ui.p.measure(add_lbl, 13.0, 600).ceil() + 48.0;
    let add_r = foot.cut_right(add_w);
    let add_bg = if can_submit { c.accent } else { c.accent.alpha(0.45) };
    let add_fg = if can_submit { c.on_accent } else { c.on_accent.alpha(0.75) };
    ui.p.fill(add_r, 9.0, add_bg);
    let mut add_inner = add_r.inset(10.0, 0.0);
    ui.p.icon(g::CHECK, add_inner.cut_left(16.0), 14.0, add_fg);
    add_inner.cut_left(5.0);
    ui.text(add_lbl, add_inner, 13.0, 600, add_fg);
    ui.spot(add_r, add_lbl, 9.0, Act::NotoQa(QaAct::Submit));
    foot.cut_right(6.0);

    // Cancel (icon-only secondary button)
    let cancel_r = foot.cut_right(36.0);
    ui.p.fill(cancel_r, 9.0, c.track);
    ui.p.icon(g::CLOSE, cancel_r, 15.0, c.text);
    ui.spot(cancel_r, tr("Cancel"), 9.0, Act::NotoQa(QaAct::Close)).tip = Some(tr("Cancel").into());
    foot.cut_right(6.0);

    // Clear all (only when creating a new task so editing never wipes an existing task by accident)
    if !editing {
        let clear_r = foot.cut_right(36.0);
        ui.p.fill(clear_r, 9.0, c.track);
        ui.p.icon(g::DELETE, clear_r, 15.0, c.bad);
        ui.spot(clear_r, tr("Clear all"), 9.0, Act::NotoQa(QaAct::ClearAll)).tip = Some(tr("Clear all").into());
        foot.cut_right(8.0);
    } else {
        foot.cut_right(2.0);
    }

    // Left (flex-1): Project selector pill
    anchors.project = (foot.x, foot.y);
    let proj_open = ui.st.noto.qa.active_sub == QaSub::Project;
    let proj_bg = if proj_open { c.accent.alpha(0.20) } else { c.track };
    ui.p.fill(foot, 9.0, proj_bg);
    let mut pi = foot.inset(10.0, 0.0);
    let (proj_glyph, proj_col, proj_name) = match ui.st.noto.draft_project() {
        Some((name, col)) => (g::FOLDER, col, name),
        None => (g::INBOX, c.dim, tr("No project").into()),
    };
    ui.p.icon(proj_glyph, pi.cut_left(18.0), 15.0, proj_col);
    pi.cut_left(7.0);
    ui.text(&proj_name, pi, 13.0, 500, c.text);
    ui.spot(foot, &proj_name, 9.0, Act::NotoQa(QaAct::ToggleSub(QaSub::Project)));

    anchors
}

fn draw_prop_btn(ui: &mut Ui, r: Rect, s: &PropSpec) {
    let c = ui.c;
    let bg = if s.is_filled {
        s.fill_override.unwrap_or(c.accent)
    } else if s.is_open || s.is_soft {
        c.accent.alpha(0.22)
    } else {
        c.track
    };
    let fg = if s.is_filled {
        c.on_accent
    } else if s.is_open || s.is_soft {
        c.accent
    } else {
        c.text
    };

    ui.p.fill(r, 9.0, bg);

    if let Some(lbl) = &s.label {
        let mut inner = r.inset(8.0, 0.0);
        if let Some(clear_act) = &s.clear_act {
            let clr = inner.cut_right(16.0).center(16.0, 16.0);
            let main_hit = rect(r.x, r.y, clr.x - r.x - 2.0, r.h);
            ui.spot(main_hit, s.tip, 9.0, Act::NotoQa(s.act.clone())).tip = Some(s.tip.into());

            ui.p.circle(clr.cx(), clr.cy(), 8.0, c.on_accent.alpha(0.22));
            ui.p.icon(g::CLOSE, clr, 9.0, fg);
            ui.spot(clr, tr("Clear"), 8.0, Act::NotoQa(clear_act.clone()));
            inner.cut_right(4.0);
        } else {
            ui.spot(r, s.tip, 9.0, Act::NotoQa(s.act.clone())).tip = Some(s.tip.into());
        }
        ui.p.icon(s.glyph, inner.cut_left(15.0), 14.0, fg);
        inner.cut_left(4.0);
        ui.text(lbl, inner, 12.0, 500, fg);
    } else {
        ui.p.icon(s.glyph, r, 15.0, fg);
        ui.spot(r, s.tip, 9.0, Act::NotoQa(s.act.clone())).tip = Some(s.tip.into());
    }
}

fn sub_popover_size(st: &State, sub: QaSub) -> (f32, f32) {
    let qa = &st.noto.qa;
    match sub {
        QaSub::Schedule => {
            let first = Date::new(qa.cal_anchor.y, qa.cal_anchor.m, 1);
            let start = first.week_start(st.cfg.general.week_starts_monday);
            let weeks = ((first.days() - start.days()) as usize + first.month_len() as usize).div_ceil(7);
            let row_h = 36.0;
            (318.0, 20.0 + 40.0 + 9.0 + 30.0 + 20.0 + weeks as f32 * row_h + 34.0 + 9.0 + 34.0 + 18.0)
        }
        QaSub::Time => (292.0, if qa.time_keyboard_mode { 216.0 } else { 378.0 }),
        QaSub::Duration => (276.0, 174.0),
        QaSub::Priority => (208.0, 194.0),
        QaSub::Reminder => {
            let n = qa.reminder_options().len();
            let clear = if qa.reminder_offsets.is_empty() { 0.0 } else { 42.0 };
            (288.0, 20.0 + n as f32 * 34.0 + 11.0 + 42.0 + 34.0 + clear)
        }
        QaSub::Tags => {
            let q = st.draft(Field::NotoTagSearch);
            let n = st.noto.filtered_tags(q).len().min(6);
            let create = if st.noto.can_create_tag(q).is_some() { 34.0 } else { 0.0 };
            (264.0, 20.0 + 34.0 + 11.0 + (n as f32 * 34.0).max(34.0) + create)
        }
        QaSub::Repeat => {
            let extra = if qa.repeat_unit.is_some() { 78.0 } else { 0.0 };
            (264.0, 20.0 + 6.0 * 34.0 + extra)
        }
        QaSub::Project => {
            let q = st.draft(Field::NotoProjSearch);
            let n = st.noto.filtered_projects(q).len().min(5);
            let inbox = if q.trim().is_empty() { 34.0 } else { 0.0 };
            let create = if st.noto.can_create_project(q).is_some() { 64.0 } else { 0.0 };
            (276.0, 20.0 + 34.0 + 11.0 + inbox + n as f32 * 34.0 + create)
        }
        QaSub::None => (0.0, 0.0),
    }
}

fn draw_sub_popover(ui: &mut Ui, r: Rect, sub: QaSub) {
    let c = ui.c;
    // Soft elevation halo behind floating sub-popover so it separates clearly from the card underneath.
    ui.p.fill(r.inset(-2.0, -2.0).offset(0.0, 3.0), 16.0, Color::BLACK.alpha(if c.dark { 0.34 } else { 0.14 }));
    ui.p.fill(r, 14.0, sub_popover_surface(c));
    ui.p.stroke(r, 14.0, 1.0, c.rim);
    // Block pointer hit-through to card fields underneath this floating sub-popover.
    ui.spot(r, "", 14.0, Act::None).glow = None;
    let inner = r.inset(10.0, 10.0);

    match sub {
        QaSub::Schedule => draw_schedule_sub(ui, inner),
        QaSub::Time => draw_time_sub(ui, inner),
        QaSub::Duration => draw_duration_sub(ui, inner),
        QaSub::Priority => draw_priority_sub(ui, inner),
        QaSub::Reminder => draw_reminder_sub(ui, inner),
        QaSub::Tags => draw_tags_sub(ui, inner),
        QaSub::Repeat => draw_repeat_sub(ui, inner),
        QaSub::Project => draw_project_sub(ui, inner),
        QaSub::None => {}
    }
}

fn select_row(ui: &mut Ui, mut r: Rect, label: &str, selected: bool, glyph: Option<(char, Color)>, swatch: Option<Color>, act: QaAct) {
    let c = ui.c;
    let hit = rect(r.x, r.y + 1.0, r.w, r.h - 2.0);
    if selected {
        ui.p.fill(hit, 8.0, c.accent.alpha(0.16));
    }
    ui.spot(hit, label, 8.0, Act::NotoQa(act)).role = Role::Radio(selected);
    r = r.inset(8.0, 0.0);
    if let Some((gl, col)) = glyph {
        ui.p.icon(gl, r.cut_left(18.0), 14.0, col);
        r.cut_left(8.0);
    }
    if let Some(col) = swatch {
        let sw = r.cut_left(12.0).center(11.0, 11.0);
        ui.p.fill(sw, 3.0, col);
        r.cut_left(8.0);
    }
    if selected {
        ui.p.icon(g::CHECK, r.cut_right(18.0), 13.0, c.accent);
    }
    ui.text(label, r, 13.0, if selected { 600 } else { 400 }, if selected { c.accent } else { c.text });
}

fn draw_schedule_sub(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let qa = &st.noto.qa;
    let today = st.today();

    // 4 TickTick-style circular icon shortcuts: Today / Tomorrow / Next Week / Next Month
    let sc_cols = a.cut_top(40.0).columns(4, 6.0);
    let shortcuts =
        [(g::SUN, tr("Today"), 0u8, today), (g::CALENDAR_DAY, tr("Tomorrow"), 1, today.add(1)), (g::CALENDAR, tr("Next week"), 2, today.add(7)), (g::MOON, tr("Next month"), 3, today.add_months(1))];
    for ((gl, tip, idx, target_d), col_r) in shortcuts.into_iter().zip(sc_cols) {
        let b = col_r.center(36.0, 36.0);
        let active = qa.date == Some(target_d) && !qa.multi_day;
        ui.p.fill(b, 18.0, if active { c.accent.alpha(0.22) } else { c.track });
        ui.p.icon(gl, b, 16.0, if active { c.accent } else { c.text });
        ui.spot(b, tip, 18.0, Act::NotoQa(QaAct::DateShortcut(idx))).tip = Some(tip.into());
    }
    a.cut_top(4.0);
    ui.p.fill(a.cut_top(1.0), 0.0, c.line);
    a.cut_top(4.0);

    // Month header: < Month Year > (lunar calendar is always enabled by default)
    let mut head = a.cut_top(30.0);
    ui.icon_button(head.cut_left(28.0).center(26.0, 26.0), g::LEFT, tr("Earlier"), Act::NotoQa(QaAct::CalShiftMonth(-1)));
    ui.icon_button(head.cut_right(28.0).center(26.0, 26.0), g::RIGHT, tr("Later"), Act::NotoQa(QaAct::CalShiftMonth(1)));
    let m_title = format!("{} {}", month(qa.cal_anchor.m), qa.cal_anchor.y);
    ui.center(&m_title, head, 13.0, 600, c.text);

    // Weekday row
    let first = Date::new(qa.cal_anchor.y, qa.cal_anchor.m, 1);
    let start = first.week_start(st.cfg.general.week_starts_monday);
    for (i, col_r) in a.cut_top(20.0).columns(7, 2.0).into_iter().enumerate() {
        ui.center(weekday_short(start.add(i as i64).weekday()).trim_end_matches('.'), col_r, 11.0, 500, c.faint);
    }

    // Calendar days (solar + lunar always enabled)
    let weeks = ((first.days() - start.days()) as usize + first.month_len() as usize).div_ceil(7);
    let row_h = 36.0;
    for w in 0..weeks {
        for (i, cell) in a.cut_top(row_h).columns(7, 2.0).into_iter().enumerate() {
            let d = start.add((w * 7 + i) as i64);
            let is_sel = qa.date == Some(d) || (qa.multi_day && qa.end_date == Some(d));
            let in_range = match (qa.multi_day, qa.date, qa.end_date) {
                (true, Some(s), Some(e)) if e.days() > s.days() => d.days() > s.days() && d.days() < e.days(),
                _ => false,
            };
            let q = cell.inset(1.0, 1.0);
            if is_sel {
                ui.p.fill(q, 8.0, c.accent);
            } else if in_range {
                ui.p.fill(q, 8.0, c.accent.alpha(0.16));
            } else if d == today {
                ui.p.stroke(q, 8.0, 1.4, c.accent);
            }
            let fg = if is_sel {
                c.on_accent
            } else if d.m != qa.cal_anchor.m {
                c.faint
            } else {
                c.text
            };
            let lunar = solar_to_lunar(d);
            let lt = if lunar.day == 1 || lunar.day == 15 { format!("{}/{}", lunar.day, lunar.month) } else { lunar.day.to_string() };
            let lcol = if is_sel {
                c.on_accent.alpha(0.85)
            } else if lunar.day == 1 || lunar.day == 15 {
                c.accent
            } else {
                c.dim
            };
            ui.center(&d.d.to_string(), rect(q.x, q.y + 2.0, q.w, 17.0), 12.0, 600, fg);
            ui.center(&lt, rect(q.x, q.y + 18.0, q.w, 13.0), 10.0, 400, lcol);
            ui.spot(q, &format!("{:02}/{:02}", d.d, d.m), 8.0, Act::NotoQa(QaAct::SelectDate(d)));
        }
    }

    // Multi-day toggle
    a.cut_top(4.0);
    let md_r = a.cut_top(30.0);
    ui.text(tr("Multi-day"), md_r.inset(6.0, 0.0), 13.0, 400, c.text);
    ui.toggle(md_r, 4.0, 8.0, qa.multi_day, tr("Multi-day"), Act::NotoQa(QaAct::ToggleMultiDay));

    // Clear / Done footer
    a.cut_top(4.0);
    ui.p.fill(a.cut_top(1.0), 0.0, c.line);
    a.cut_top(6.0);
    let cols = a.cut_top(32.0).columns(2, 8.0);
    ui.button(cols[0], None, tr("Clear"), Kind::Normal, Act::NotoQa(QaAct::ClearDate));
    ui.button(cols[1], None, tr("Done"), Kind::Primary, Act::NotoQa(QaAct::CloseSub));
}

fn draw_time_sub(ui: &mut Ui, mut a: Rect) {
    let c = ui.c;
    let qa = &ui.st.noto.qa;
    let (h_str, m_str, is_pm) = qa.time_display();
    let (h24, min) = qa.time_hhmm.unwrap_or((9, 0));
    let h12: u8 = match h24 % 12 {
        0 => 12,
        n => n,
    };
    let picking_min = qa.time_selecting_minutes;
    let kb_mode = qa.time_keyboard_mode;
    let compact = a.h < 310.0;

    // 1. Header ("Time" / "Chọn giờ")
    ui.text(tr("Time"), a.cut_top(if compact { 20.0 } else { 24.0 }).inset(2.0, 0.0), if compact { 13.5 } else { 15.0 }, 600, c.text);
    a.cut_top(if compact { 6.0 } else { 10.0 });

    // 2. Reserve footer at the bottom (Left: Keyboard <-> Clock toggle; Right: Clear + OK)
    let mut foot = a.cut_bottom(32.0);
    a.cut_bottom(if compact { 6.0 } else { 10.0 });

    // 3. Top digital HH : MM + unified stacked AM/PM box
    let top_h = if compact { 54.0 } else { 62.0 };
    let top_r = a.cut_top(top_h);
    let ampm_w = 50.0;
    let gap_ampm = 10.0;
    let colon_w = 16.0;
    let box_w = ((top_r.w - ampm_w - gap_ampm - colon_w) * 0.5).clamp(58.0, 86.0);
    let total_w = box_w * 2.0 + colon_w + gap_ampm + ampm_w;
    let mut row = top_r.center(total_w, top_h);
    let h_box = row.cut_left(box_w);
    let colon = row.cut_left(colon_w);
    let m_box = row.cut_left(box_w);
    row.cut_left(gap_ampm);
    let ampm_r = row.cut_left(ampm_w);

    if kb_mode {
        let in_h = 36.0;
        ui.field(rect(h_box.x, h_box.y, h_box.w, in_h), Field::NotoTimeHh, "09", None, 16.0);
        ui.field(rect(m_box.x, m_box.y, m_box.w, in_h), Field::NotoTimeMm, "00", None, 16.0);
        ui.center(tr("Hour"), rect(h_box.x, h_box.y + in_h + 2.0, h_box.w, 16.0), 11.0, 500, c.dim);
        ui.center(tr("Minute"), rect(m_box.x, m_box.y + in_h + 2.0, m_box.w, 16.0), 11.0, 500, c.dim);
    } else {
        let inactive_bg = if c.dark { c.track } else { c.accent.alpha(0.12) };
        let inactive_fg = if c.dark { c.text } else { c.accent };
        for (br, val, active, to_min, lbl) in [(h_box, &h_str, !picking_min, false, tr("Hour")), (m_box, &m_str, picking_min, true, tr("Minute"))] {
            ui.p.fill(br, 10.0, if active { c.accent } else { inactive_bg });
            if !active {
                ui.p.stroke(br, 10.0, 1.0, c.line);
            }
            ui.center(val, br, if compact { 26.0 } else { 30.0 }, 700, if active { c.on_accent } else { inactive_fg });
            ui.spot(br, lbl, 10.0, Act::NotoQa(QaAct::TimeSelectMinutes(to_min)));
        }
    }
    ui.center(":", colon, 28.0, 700, c.text);

    // Unified stacked AM / PM container
    let ampm_border = if c.dark { c.line } else { c.accent.alpha(0.55) };
    if c.dark {
        ui.p.fill(ampm_r, 10.0, c.track);
    }
    ui.p.stroke(ampm_r, 10.0, 1.2, ampm_border);
    let ai = ampm_r.inset(2.0, 2.0);
    let half_h = ai.h * 0.5;
    let am_r = rect(ai.x, ai.y, ai.w, half_h);
    let pm_r = rect(ai.x, ai.y + half_h, ai.w, half_h);
    ui.p.line(ampm_r.x + 1.0, ai.y + half_h, ampm_r.right() - 1.0, ai.y + half_h, 1.0, ampm_border);
    let ampm_inactive_fg = if c.dark { c.text } else { c.accent };
    for (sr, lbl, active, want_pm) in [(am_r, "AM", !is_pm, false), (pm_r, "PM", is_pm, true)] {
        if active {
            ui.p.fill(sr, 7.0, c.accent);
        }
        ui.center(lbl, sr, 12.0, 600, if active { c.on_accent } else { ampm_inactive_fg });
        ui.spot(sr, lbl, 7.0, Act::NotoQa(QaAct::TimeSetPm(want_pm)));
    }

    a.cut_top(if compact { 8.0 } else { 12.0 });

    // 4. Analog Radial Clock Face (in Dial mode)
    if !kb_mode {
        let diam = a.w.min(a.h).clamp(152.0, 214.0);
        let dial_r = diam * 0.5;
        let cx = a.cx();
        let cy = a.cy();
        let knob_r = (dial_r * 0.185).clamp(14.0, 18.0);
        let ring_r = (dial_r - knob_r - 5.0).max(40.0);
        let dial_bg = if c.dark { c.track } else { c.accent.alpha(0.12) };
        ui.p.circle(cx, cy, dial_r, dial_bg);

        let sel_val = if picking_min { min } else { h12 };
        let (kx, ky) = crate::nototasks::QuickAddDraft::dial_point(cx, cy, ring_r, sel_val, picking_min);
        ui.p.line(cx, cy, kx, ky, 2.0, c.accent);
        ui.p.circle(cx, cy, 4.0, c.accent);
        ui.p.circle(kx, ky, knob_r, c.accent);
        if picking_min && min % 5 != 0 {
            ui.p.circle(kx, ky, 3.0, c.on_accent);
        }

        let num_sz = if diam < 176.0 { 12.0 } else { 13.5 };
        for slot in 0..12u8 {
            let (sx, sy) = crate::nototasks::QuickAddDraft::dial_point(cx, cy, ring_r, slot, false);
            let hit = rect(sx - knob_r, sy - knob_r, knob_r * 2.0, knob_r * 2.0);
            let (val, lbl, active) = if picking_min {
                let mm = slot * 5;
                (mm, format!("{mm:02}"), min == mm)
            } else {
                let hh = if slot == 0 { 12 } else { slot };
                (hh, hh.to_string(), h12 == hh)
            };
            ui.center(&lbl, hit, num_sz, if active { 600 } else { 500 }, if active { c.on_accent } else { c.text });
            ui.spot(hit, &lbl, knob_r, Act::NotoQa(QaAct::TimePickGrid(val)));
        }
    }

    // 5. Footer: Left Keyboard <-> Clock icon; Right Clear + OK
    let kb_btn = foot.cut_left(32.0).center(30.0, 30.0);
    if kb_mode {
        ui.p.fill(kb_btn, 8.0, c.accent.alpha(0.20));
    }
    ui.p.icon(if kb_mode { g::CLOCK } else { g::KEYBOARD }, kb_btn, 15.0, if kb_mode { c.accent } else { c.dim });
    let kb_tip = if kb_mode { tr("Clock") } else { tr("Keyboard") };
    ui.spot(kb_btn, kb_tip, 8.0, Act::NotoQa(QaAct::TimeToggleKeyboard)).tip = Some(kb_tip.into());

    let ok_r = foot.cut_right(62.0);
    ui.button(ok_r, None, "OK", Kind::Primary, Act::NotoQa(QaAct::TimeConfirm));
    foot.cut_right(6.0);
    let clr_r = foot.cut_right(76.0);
    ui.button(clr_r, None, tr("Clear"), Kind::Normal, Act::NotoQa(QaAct::ClearTime));
}

fn draw_duration_sub(ui: &mut Ui, mut a: Rect) {
    let c = ui.c;
    let cur = ui.st.noto.qa.duration_mins;

    let mut head = a.cut_top(28.0);
    ui.icon_button(head.cut_right(26.0).center(24.0, 24.0), g::CLOSE, tr("Close"), Act::NotoQa(QaAct::CloseSub));
    ui.text(tr("Duration"), head.inset(4.0, 0.0), 13.0, 600, c.text);
    a.cut_top(6.0);

    let r1 = a.cut_top(34.0).columns(4, 5.0);
    for ((lbl, m), cell) in [("5m", 5), ("10m", 10), ("15m", 15), ("30m", 30)].into_iter().zip(r1) {
        ui.button(cell, None, lbl, if cur == Some(m) { Kind::Primary } else { Kind::Normal }, Act::NotoQa(QaAct::SetDuration(Some(m))));
    }
    a.cut_top(6.0);
    let r2 = a.cut_top(34.0).columns(4, 5.0);
    for ((lbl, m), cell) in [("45m", 45), ("1h", 60), ("2h", 120), ("4h", 240)].into_iter().zip(r2) {
        ui.button(cell, None, lbl, if cur == Some(m) { Kind::Primary } else { Kind::Normal }, Act::NotoQa(QaAct::SetDuration(Some(m))));
    }
    a.cut_top(8.0);
    ui.p.fill(a.cut_top(1.0), 0.0, c.line);
    a.cut_top(8.0);
    let cols = a.cut_top(32.0).columns(2, 8.0);
    ui.button(cols[0], None, tr("Clear"), Kind::Normal, Act::NotoQa(QaAct::SetDuration(None)));
    ui.button(cols[1], None, tr("Done"), Kind::Primary, Act::NotoQa(QaAct::CloseSub));
}

fn draw_priority_sub(ui: &mut Ui, mut a: Rect) {
    let c = ui.c;
    let cur = ui.st.noto.qa.priority;
    let items = [(Priority::Urgent, tr("Urgent")), (Priority::High, tr("High")), (Priority::Medium, tr("Medium")), (Priority::Low, tr("Low")), (Priority::None, tr("No priority"))];
    for (p, lbl) in items {
        let col = NotoTasksStore::priority_color(p, c.dim);
        select_row(ui, a.cut_top(34.0), lbl, cur == p, Some((g::FLAG, col)), None, QaAct::SetPriority(p));
    }
}

fn draw_reminder_sub(ui: &mut Ui, mut a: Rect) {
    let c = ui.c;
    let qa = &ui.st.noto.qa;
    let opts = qa.reminder_options();
    for opt in opts {
        select_row(ui, a.cut_top(34.0), tr(opt.label), opt.selected, None, None, QaAct::ToggleReminderOffset(opt.offset_minutes));
    }
    a.cut_top(5.0);
    ui.p.fill(a.cut_top(1.0), 0.0, c.line);
    a.cut_top(6.0);

    // Mode: Notification vs Alarm (mirrors desktop `render_qa_reminder_mode_row`)
    let mode_tabs = [
        (tr("Notification").to_string(), !qa.reminder_is_alarm, Act::NotoQa(QaAct::SetReminderAlarm(false))),
        (tr("Alarm").to_string(), qa.reminder_is_alarm, Act::NotoQa(QaAct::SetReminderAlarm(true))),
    ];
    ui.segments(a.cut_top(34.0), &mode_tabs);
    a.cut_top(6.0);

    let cr = a.cut_top(34.0);
    ui.text(tr("Constant reminder"), cr.inset(8.0, 0.0), 13.0, 400, c.text);
    ui.toggle(cr, 6.0, 8.0, qa.reminder_constant, tr("Constant reminder"), Act::NotoQa(QaAct::ToggleReminderConstant));

    if !qa.reminder_offsets.is_empty() {
        a.cut_top(5.0);
        ui.p.fill(a.cut_top(1.0), 0.0, c.line);
        a.cut_top(6.0);
        let btn = a.cut_top(30.0);
        ui.p.fill(btn, 8.0, c.bad.alpha(0.14));
        ui.center(tr("Clear reminders"), btn, 13.0, 600, c.bad);
        ui.spot(btn, tr("Clear reminders"), 8.0, Act::NotoQa(QaAct::ClearReminders));
    }
}

fn draw_tags_sub(ui: &mut Ui, mut a: Rect) {
    let c = ui.c;
    let q = ui.st.draft(Field::NotoTagSearch).to_string();
    ui.field(a.cut_top(34.0), Field::NotoTagSearch, tr("Search or create tag..."), Some(g::SEARCH), 13.0);
    a.cut_top(5.0);
    ui.p.fill(a.cut_top(1.0), 0.0, c.line);
    a.cut_top(5.0);

    let tags = ui.st.noto.filtered_tags(&q);
    for t in tags.into_iter().take(6) {
        let name = t.name.clone();
        select_row(ui, a.cut_top(34.0), &name, t.selected, None, Some(t.color), QaAct::ToggleTag(t.name));
    }
    if let Some(new_name) = ui.st.noto.can_create_tag(&q) {
        let mut cr = a.cut_top(34.0);
        ui.spot(cr, &new_name, 8.0, Act::NotoQa(QaAct::CreateTag));
        cr = cr.inset(8.0, 0.0);
        ui.p.icon(g::ADD, cr.cut_left(18.0), 13.0, c.accent);
        cr.cut_left(6.0);
        ui.text(&format!("{} \"#{new_name}\"", tr("Create")), cr, 13.0, 600, c.accent);
    }
}

fn draw_repeat_sub(ui: &mut Ui, mut a: Rect) {
    let c = ui.c;
    let qa = &ui.st.noto.qa;
    let idx = qa.repeat_preset_idx();
    let presets = [(0u8, tr("No repeat")), (1, tr("Daily")), (2, tr("Weekdays (Mon–Fri)")), (3, tr("Weekly")), (4, tr("Monthly")), (5, tr("Yearly"))];
    for (p_idx, lbl) in presets {
        select_row(ui, a.cut_top(34.0), lbl, idx == p_idx, None, None, QaAct::SelectRepeatPreset(p_idx));
    }

    if qa.repeat_unit.is_some() {
        a.cut_top(4.0);
        ui.p.fill(a.cut_top(1.0), 0.0, c.line);
        a.cut_top(6.0);

        let mut iv = a.cut_top(30.0);
        ui.button(iv.cut_right(30.0), None, "+", Kind::Normal, Act::NotoQa(QaAct::AdjustRepeatInterval(1)));
        ui.center(&qa.repeat_interval.to_string(), iv.cut_right(28.0), 13.0, 600, c.text);
        ui.button(iv.cut_right(30.0), None, "-", Kind::Normal, Act::NotoQa(QaAct::AdjustRepeatInterval(-1)));
        ui.text(tr("Every"), iv.inset(8.0, 0.0), 13.0, 400, c.dim);

        a.cut_top(6.0);
        let cols = a.cut_top(30.0).columns(2, 6.0);
        ui.button(cols[0], None, tr("Solar"), if !qa.repeat_lunar { Kind::Primary } else { Kind::Normal }, Act::NotoQa(QaAct::SetRepeatLunar(false)));
        ui.button(cols[1], None, tr("Lunar"), if qa.repeat_lunar { Kind::Primary } else { Kind::Normal }, Act::NotoQa(QaAct::SetRepeatLunar(true)));
    }
}

fn draw_project_sub(ui: &mut Ui, mut a: Rect) {
    let c = ui.c;
    let q = ui.st.draft(Field::NotoProjSearch).to_string();
    ui.field(a.cut_top(34.0), Field::NotoProjSearch, tr("Search or create project..."), Some(g::SEARCH), 13.0);
    a.cut_top(5.0);
    ui.p.fill(a.cut_top(1.0), 0.0, c.line);
    a.cut_top(5.0);

    let sel_id = ui.st.noto.qa.project_id.clone();
    if q.trim().is_empty() {
        select_row(ui, a.cut_top(34.0), tr("No project"), sel_id.is_none(), Some((g::INBOX, c.dim)), None, QaAct::SelectProject(None));
    }

    let projs = ui.st.noto.filtered_projects(&q);
    for p in projs.into_iter().take(5) {
        let col = p.color.as_deref().and_then(Color::parse).unwrap_or(rgb(0x4772FA));
        let selected = sel_id.as_deref() == Some(p.id.as_str());
        select_row(ui, a.cut_top(34.0), &p.name, selected, Some((g::FOLDER, col)), None, QaAct::SelectProject(Some(p.id)));
    }

    if let Some(new_name) = ui.st.noto.can_create_project(&q) {
        a.cut_top(4.0);
        let sw_row = a.cut_top(26.0);
        let mut sx = sw_row.x + 8.0;
        let cur_hex = ui.st.noto.qa.new_project_color.clone();
        for hex in PROJ_COLORS {
            let dot = rect(sx, sw_row.y + 3.0, 20.0, 20.0);
            let col = Color::parse(hex).unwrap_or(c.accent);
            ui.p.circle(dot.cx(), dot.cy(), 9.0, col);
            if cur_hex.eq_ignore_ascii_case(hex) {
                ui.p.stroke(dot, 10.0, 2.0, c.text);
            }
            ui.spot(dot, hex, 10.0, Act::NotoQa(QaAct::PickNewProjectColor(hex.into())));
            sx += 26.0;
        }
        let mut cr = a.cut_top(34.0);
        ui.spot(cr, &new_name, 8.0, Act::NotoQa(QaAct::CreateProject));
        cr = cr.inset(8.0, 0.0);
        ui.p.icon(g::ADD, cr.cut_left(18.0), 13.0, c.accent);
        cr.cut_left(6.0);
        ui.text(&format!("{} \"{new_name}\"", tr("Create")), cr, 13.0, 600, c.accent);
    }
}
