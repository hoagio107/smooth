//! Standalone Notifications and Calendar panels so Pill and Date & Clock can bind independently.
use super::home::{apply_pill_height, calendar_height, draw_calendar, draw_notes_body, NOTE_ROW_H};
use crate::state::*;
use crate::ui::*;
use smooth_core::i18n::tr;
use smooth_core::rect;

const W: f32 = 436.0;
const PAD: f32 = 18.0;

pub fn notifications_size(st: &State, ctx: Ctx) -> (f32, f32) {
    let list_h = if st.notes.is_empty() { 180.0 } else { (st.notes.len() as f32 * NOTE_ROW_H + 40.0).clamp(180.0, 380.0) };
    let natural = PAD + 36.0 + 10.0 + list_h + PAD;
    let height = if st.cfg.home.pill_panel == smooth_core::config::PanelKind::Notifications { apply_pill_height(st, ctx, natural) } else { natural.min(ctx.h - 24.0) };
    (W, height)
}

pub fn notifications_draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut head = a.cut_top(36.0);
    ui.icon_button(head.cut_right(32.0).center(30.0, 30.0), g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::Alerts)));
    let n = st.unread();
    let title = if n > 0 { format!("{}  {n}", tr("Notifications")) } else { tr("Notifications").to_string() };
    ui.text(&title, head, 17.0, 600, c.text);
    a.cut_top(10.0);

    if st.notes.is_empty() {
        if st.notes_denied {
            ui.empty(rect(a.x, a.y, a.w, a.h - 40.0), g::BELL, tr("Windows is not sharing notifications"), tr("Allow access in Windows settings"));
            let b = rect(a.cx() - 80.0, a.bottom() - 44.0, 160.0, 32.0);
            ui.button(b, None, tr("Open settings"), Kind::Normal, Act::Url("ms-settings:privacy-notifications".into()));
        } else {
            ui.empty(a, g::BELL, tr("No notifications"), tr("Enjoy the quiet"));
        }
    } else {
        ui.out.body = Some((a, st.notes.len() as f32 * NOTE_ROW_H + 34.0));
    }
}

pub fn notifications_body(ui: &mut Ui) {
    draw_notes_body(ui, ui.p.area());
}

pub fn calendar_size(st: &State, ctx: Ctx) -> (f32, f32) {
    (W, (PAD + calendar_height(st) + PAD).min(ctx.h - 24.0))
}

pub fn calendar_draw(ui: &mut Ui) {
    draw_calendar(ui, ui.p.area().inset(PAD, PAD));
}
