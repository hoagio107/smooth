//! Where the islands of one screen go.
use crate::state::State;
use crate::ui::Ctx;
use crate::views::bar;
use smooth_compose::painter::Shared;
use smooth_core::config::{BarStyle, Edge, Island, MacTopHeight, MacZone, StatsPosition};
use smooth_core::layout::{fit_apps, grow, row, Item, Placed};
use smooth_core::{rect, Rect};
use std::cmp::Ordering;

pub const GAP: f32 = 8.0;
pub const MARGIN: f32 = 8.0;
pub const FLAT_EDGE_MARGIN: f32 = 3.0;
pub const MAC_TOP_MARGIN: f32 = 1.0;
pub const MAC_TOP_H_COMPACT: f32 = 28.0;
pub const MAC_TOP_H_NORMAL: f32 = 34.0;
/// The strip kept free for the bar.
pub const STRIP: f32 = bar::PILL_H + MARGIN * 2.0 - 4.0;

pub fn mac_top_height(st: &State) -> f32 {
    match st.cfg.bar.mac.top_height {
        MacTopHeight::Compact => MAC_TOP_H_COMPACT,
        MacTopHeight::Normal => MAC_TOP_H_NORMAL,
    }
}

pub fn mac_top_margin(st: &State) -> f32 {
    if st.cfg.bar.mac.top_bar_backdrop {
        MAC_TOP_MARGIN
    } else {
        edge_margin(st)
    }
}

/// Height of the Mac-style top menu bar strip.
pub fn mac_top_strip(st: &State) -> f32 {
    mac_top_height(st) + mac_top_margin(st) * 2.0
}

/// Height of the Mac-style bottom dock strip.
pub fn mac_dock_strip(st: &State) -> f32 {
    bar::H + edge_margin(st) * 2.0
}

pub fn is_stat_island(i: Island) -> bool {
    matches!(i, Island::Memory | Island::Cpu | Island::Disk | Island::Network)
}

/// Which screen edge an island belongs to.
pub fn island_edge(st: &State, i: Island) -> Edge {
    if st.cfg.bar.style == BarStyle::Mac {
        if i == Island::Apps {
            Edge::Bottom
        } else {
            Edge::Top
        }
    } else {
        st.cfg.bar.edge
    }
}

/// Which zone on the Mac top menu bar an island belongs to.
pub fn mac_zone(st: &State, i: Island) -> MacZone {
    match i {
        Island::Clock => st.cfg.bar.mac.clock_zone,
        Island::Pill => st.cfg.bar.mac.pill_zone,
        i if is_stat_island(i) => st.cfg.bar.mac.stats_zone,
        Island::Status | Island::Tray => st.cfg.bar.mac.status_zone,
        _ => st.cfg.bar.mac.stats_zone,
    }
}

/// Which screen edge hosts the full-width backdrop strip and reserved AppBar space.
pub fn bar_backdrop_edge(st: &State) -> Edge {
    match st.cfg.bar.style {
        BarStyle::Smooth => st.cfg.bar.edge,
        BarStyle::Mac => Edge::Top,
    }
}

/// Vertical gap between the resting pill and the screen edge; tighter when pill shadows are hidden.
pub fn edge_margin(st: &State) -> f32 {
    if st.cfg.look.pill_shadow {
        MARGIN
    } else {
        FLAT_EDGE_MARGIN
    }
}

/// Height of the bar strip reserved along the screen edge (and drawn by the optional backdrop).
pub fn strip_height(st: &State) -> f32 {
    if st.cfg.bar.style == BarStyle::Mac {
        return mac_top_strip(st);
    }
    if st.cfg.look.pill_shadow {
        STRIP
    } else {
        bar::PILL_H + FLAT_EDGE_MARGIN * 2.0
    }
}

fn place_mac(st: &State, sh: &Shared, ctx: &mut Ctx) -> Vec<(Island, Rect)> {
    let n = st.tasks_on(ctx.monitor).len();
    let dock_room = (ctx.w - MARGIN * 2.0).max(10.0 + bar::SLOT);
    ctx.apps = fit_apps(n, bar::SLOT, 10.0 + bar::SLOT, dock_room);
    let dock_w = bar::size(st, sh, *ctx, Island::Apps).0;
    let dock_x = ((ctx.w - dock_w) / 2.0).round().clamp(MARGIN, (ctx.w - dock_w - MARGIN).max(MARGIN));
    let dock_edge = edge_margin(st);
    let dock_y = ctx.h - dock_edge - bar::H;

    let top_margin = mac_top_margin(st);
    let top_h = mac_top_height(st);
    let top_gap = if st.cfg.bar.mac.top_bar_backdrop { 4.0 } else { GAP };

    let mut top_order: Vec<Island> = st.cfg.bar.order.iter().copied().filter(|i| *i != Island::Apps && *i != Island::Clock).collect();
    if st.cfg.bar.mac.split_clock {
        top_order.push(Island::Clock);
    }
    let mut items: Vec<_> = top_order.iter().map(|i| Item { kind: *i, w: bar::size(st, sh, *ctx, *i).0 }).collect();
    items.retain(|i| i.kind != Island::Tray || i.w > 0.0);

    // Drop optional widgets first if the top menu bar overflows a narrow monitor.
    while items.iter().map(|i| i.w + top_gap).sum::<f32>() - top_gap > ctx.w - MARGIN * 2.0 {
        let Some(out) = items.iter().rev().find(|i| !i.kind.fixed() && i.kind != Island::Clock).map(|i| i.kind) else { break };
        items.retain(|i| i.kind != out);
    }

    let (mut left_items, mut center_items, mut right_items) = (vec![], vec![], vec![]);
    for item in items {
        match mac_zone(st, item.kind) {
            MacZone::Left => left_items.push(item),
            MacZone::Center => center_items.push(item),
            MacZone::Right => right_items.push(item),
        }
    }

    let row_w = |v: &[Item<Island>]| if v.is_empty() { 0.0 } else { v.iter().map(|i| i.w + top_gap).sum::<f32>() - top_gap };
    let left_w = row_w(&left_items);
    let center_w = row_w(&center_items);
    let right_w = row_w(&right_items);

    let mut out = Vec::new();
    let push_top = |out: &mut Vec<(Island, Rect)>, list: &[Item<Island>], start_x: f32| {
        let mut x = start_x.round();
        for i in list {
            let h = if i.kind == Island::Pill { bar::pill_height(st) } else { top_h };
            out.push((i.kind, rect(x, top_margin, i.w, h)));
            x += i.w + top_gap;
        }
    };

    push_top(&mut out, &left_items, MARGIN);
    let right_x = (ctx.w - MARGIN - right_w).max(MARGIN);
    if !center_items.is_empty() {
        let min_x = if left_items.is_empty() { MARGIN } else { MARGIN + left_w + top_gap };
        let max_x = if right_items.is_empty() { ctx.w - MARGIN - center_w } else { right_x - top_gap - center_w };
        let ideal = ((ctx.w - center_w) / 2.0).round();
        let cx = if min_x <= max_x { ideal.clamp(min_x, max_x) } else { min_x };
        push_top(&mut out, &center_items, cx);
    }
    if !right_items.is_empty() {
        let min_rx = out.iter().map(|(_, r)| r.right() + top_gap).fold(MARGIN, f32::max);
        push_top(&mut out, &right_items, right_x.max(min_rx));
    }

    out.push((Island::Apps, rect(dock_x, dock_y, dock_w, bar::H)));
    out
}

/// Places in units of the interface, on a screen of `w`×`h` such units. Fills in `ctx.apps`.
/// `grown`: an island that has turned into a panel of that size; the others make room for it.
pub fn islands(st: &State, sh: &Shared, ctx: &mut Ctx, grown: Option<(Island, (f32, f32))>) -> Vec<(Island, Rect)> {
    if st.cfg.bar.style == BarStyle::Mac {
        return place_mac(st, sh, ctx);
    }
    let order = &st.cfg.bar.order;
    let mid = order.iter().position(|i| *i == Island::Pill).unwrap_or(0);
    let mut items: Vec<_> = order.iter().filter(|i| **i != Island::Clock).map(|i| Item { kind: *i, w: if *i == Island::Apps { 0.0 } else { bar::size(st, sh, *ctx, *i).0 } }).collect();
    // Keep the user's position in the order even when all favourite apps are closed.
    items.retain(|i| i.kind != Island::Tray || i.w > 0.0);
    // The apps take what the others leave.
    let n = st.tasks_on(ctx.monitor).len();
    loop {
        let others: f32 = items.iter().filter(|i| i.kind != Island::Apps).map(|i| i.w + GAP).sum();
        let (least, room) = (10.0 + bar::SLOT, ctx.w - MARGIN * 2.0 - others);
        ctx.apps = fit_apps(n, bar::SLOT, least, room);
        if ctx.apps >= n.min(4) && room >= least {
            break;
        }
        // Too tight: apps matter more than the widgets, and those furthest from the pill go first.
        let far = |i: &Item<Island>| order.iter().position(|o| *o == i.kind).unwrap_or(mid).abs_diff(mid);
        let Some(out) = items.iter().filter(|i| !i.kind.fixed()).max_by_key(|i| far(i)).map(|i| i.kind) else { break };
        items.retain(|i| i.kind != out);
    }
    for i in items.iter_mut().filter(|i| i.kind == Island::Apps) {
        i.w = bar::size(st, sh, *ctx, Island::Apps).0;
    }
    let zone_of = |i: Island| {
        if is_stat_island(i) {
            st.cfg.bar.stats_position
        } else if matches!(i, Island::Status | Island::Tray) {
            st.cfg.bar.status_position
        } else {
            StatsPosition::Inline
        }
    };
    let has_docked = items.iter().any(|i| zone_of(i.kind) != StatsPosition::Inline);
    let placed = if has_docked {
        let (mut left_items, mut center_items, mut right_items) = (vec![], vec![], vec![]);
        for item in items {
            match zone_of(item.kind) {
                StatsPosition::Left => left_items.push(item),
                StatsPosition::Inline => center_items.push(item),
                StatsPosition::Right => right_items.push(item),
            }
        }
        let place_from = |list: &[Item<Island>], start: f32| {
            let mut out = Vec::with_capacity(list.len());
            let mut x = start.round();
            for i in list {
                out.push(Placed { kind: i.kind, x, w: i.w });
                x += i.w + GAP;
            }
            out
        };
        let row_w = |v: &[Item<Island>]| if v.is_empty() { 0.0 } else { v.iter().map(|i| i.w + GAP).sum::<f32>() - GAP };
        let mut left_placed = place_from(&left_items, MARGIN);
        let right_w = row_w(&right_items);
        let right_x = (ctx.w - MARGIN - right_w).max(MARGIN).round();
        let mut right_placed = place_from(&right_items, right_x);
        let mut center_placed = row(&center_items, ctx.w, GAP);
        if let (Some(first), Some(last)) = (center_placed.first(), center_placed.last()) {
            let min_x = left_placed.last().map_or(MARGIN, |p| p.x + p.w + GAP);
            let max_right = right_placed.first().map_or(ctx.w - MARGIN, |p| p.x - GAP);
            let center_w = last.x + last.w - first.x;
            let ideal = first.x;
            let target = if min_x + center_w <= max_right { ideal.clamp(min_x, max_right - center_w) } else { min_x };
            let dx = (target - first.x).round();
            if dx.abs() > 0.0 {
                for p in &mut center_placed {
                    p.x += dx;
                }
            }
        }
        if let Some((i, s)) = grown {
            let overlaps = |a: &Placed<Island>, b: &Placed<Island>| a.x < b.x + b.w + GAP && b.x < a.x + a.w + GAP;
            if left_placed.iter().any(|p| p.kind == i) {
                left_placed = grow(&left_placed, i, s.0, 0.0, ctx.w, GAP, MARGIN);
                center_placed.retain(|c| !left_placed.iter().any(|g| overlaps(g, c)));
                right_placed.retain(|r| !left_placed.iter().any(|g| overlaps(g, r)));
            } else if right_placed.iter().any(|p| p.kind == i) {
                right_placed = grow(&right_placed, i, s.0, 1.0, ctx.w, GAP, MARGIN);
                center_placed.retain(|c| !right_placed.iter().any(|g| overlaps(g, c)));
                left_placed.retain(|l| !right_placed.iter().any(|g| overlaps(g, l)));
            } else {
                let at = center_items.iter().position(|o| o.kind == i).unwrap_or(0);
                let center_mid = center_items.iter().position(|o| o.kind == Island::Pill).unwrap_or(0);
                let hold = match at.cmp(&center_mid) {
                    Ordering::Less => 1.0,
                    Ordering::Equal => 0.5,
                    Ordering::Greater => 0.0,
                };
                center_placed = grow(&center_placed, i, s.0, hold, ctx.w, GAP, MARGIN);
                left_placed.retain(|l| !center_placed.iter().any(|g| overlaps(g, l)));
                right_placed.retain(|r| !center_placed.iter().any(|g| overlaps(g, r)));
            }
        }
        left_placed.extend(center_placed);
        left_placed.extend(right_placed);
        left_placed
    } else {
        // At the end of the row, the button for the desktop goes to the corner, where Windows has its own. The rest stays in the middle.
        let corner = items.pop_if(|i| i.kind == Island::ShowDesktop).map(|i| Placed { kind: i.kind, x: (ctx.w - MARGIN - i.w).floor(), w: i.w });
        let mut placed = row(&items, ctx.w, GAP);
        let corner = corner.filter(|c| {
            let room = placed.last().is_none_or(|p| p.x + p.w + GAP <= c.x);
            if !room {
                items.push(Item { kind: c.kind, w: c.w });
                placed = row(&items, ctx.w, GAP);
            }
            room
        });
        if let Some((i, s)) = grown {
            // A panel stays over its island, and one from the side opens away from the pill.
            let at = order.iter().position(|o| *o == i).unwrap_or(mid);
            let hold = match at.cmp(&mid) {
                Ordering::Less => 1.0,
                Ordering::Equal => 0.5,
                Ordering::Greater => 0.0,
            };
            placed = grow(&placed, i, s.0, hold, ctx.w, GAP, MARGIN);
        }
        // Like everything next to a panel, it leaves when there is no room for both.
        placed.extend(corner.filter(|c| placed.last().is_none_or(|p| p.x + p.w + GAP <= c.x)));
        placed
    };
    let bottom = st.cfg.bar.edge == Edge::Bottom;
    let edge = edge_margin(st);
    let line = if bottom { ctx.h - edge - bar::PILL_H / 2.0 } else { edge + bar::PILL_H / 2.0 };
    let place = |p: Placed<Island>| {
        let rest = if p.kind == Island::Pill { bar::PILL_H } else { bar::H };
        let h = match grown {
            Some((i, s)) if i == p.kind => s.1,
            _ if p.kind == Island::Pill => bar::pill_height(st),
            _ => bar::H,
        };
        // Panels grow away from the edge.
        (p.kind, rect(p.x, if bottom { line + rest / 2.0 - h } else { line - rest / 2.0 }, p.w, h))
    };
    placed.into_iter().map(place).collect()
}

fn from_bottom_edge(st: &State, ctx: Ctx, from: Rect) -> bool {
    if st.cfg.bar.style == BarStyle::Mac {
        from.cy() > ctx.h / 2.0
    } else {
        st.cfg.bar.edge == Edge::Bottom
    }
}

/// Keep the whole row clear, even when a notification makes the pill taller.
pub fn popover(st: &State, ctx: Ctx, from: Rect, size: (f32, f32)) -> Rect {
    let bottom = from_bottom_edge(st, ctx, from);
    let edge = if st.cfg.bar.style == BarStyle::Mac && !bottom { mac_top_margin(st) } else { edge_margin(st) };
    let gap = if st.cfg.bar.style == BarStyle::Mac && !bottom {
        8.0
    } else if st.cfg.bar.magnify {
        16.0
    } else {
        10.0
    };
    let bar_h = if st.cfg.bar.style == BarStyle::Mac {
        if bottom {
            bar::H
        } else {
            bar::pill_height(st).max(mac_top_height(st))
        }
    } else {
        bar::pill_height(st)
    };
    let inset = edge + bar_h + gap;
    let w = size.0.min((ctx.w - 2.0 * MARGIN).max(1.0)).floor();
    let h = size.1.min((ctx.h - inset - MARGIN).max(1.0)).floor();
    let x = (from.cx() - w / 2.0).round().clamp(MARGIN, (ctx.w - w - MARGIN).max(MARGIN));
    let y = if bottom { (ctx.h - inset - h).floor() } else { inset.ceil() };
    rect(x, y, w, h)
}

/// A panel of size `s` that floats next to `from`, away from the edge.
pub fn above(st: &State, ctx: Ctx, from: Rect, s: (f32, f32), gap: f32) -> Rect {
    let is_bottom = from_bottom_edge(st, ctx, from);
    let edge = if st.cfg.bar.style == BarStyle::Mac && !is_bottom { mac_top_margin(st) } else { edge_margin(st) };
    let bar_h = if st.cfg.bar.style == BarStyle::Mac {
        if is_bottom {
            bar::H
        } else {
            mac_top_height(st)
        }
    } else {
        bar::PILL_H
    };
    let x = (from.cx() - s.0 / 2.0).clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN));
    let bottom = ctx.h - edge - bar_h;
    let y = if is_bottom { from.y.min(bottom + 3.0) - gap - s.1 } else { from.bottom().max(edge + bar_h - 3.0) + gap };
    rect(x, y.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
/// A menu at a point: beside the pointer, or next to the bar, never off the screen.
pub fn at(st: &State, ctx: Ctx, x: f32, y: f32, s: (f32, f32)) -> Rect {
    if st.cfg.bar.style == BarStyle::Mac {
        let top_strip = mac_top_strip(st);
        if y < top_strip {
            return above(st, ctx, rect(x, top_strip, 0.0, 0.0), s, 4.0);
        }
        let dock_strip = mac_dock_strip(st);
        if y > ctx.h - dock_strip {
            return above(st, ctx, rect(x, ctx.h - dock_strip, 0.0, 0.0), s, 4.0);
        }
    } else {
        let bottom = st.cfg.bar.edge == Edge::Bottom;
        let strip = strip_height(st);
        if if bottom { y > ctx.h - strip } else { y < strip } {
            return above(st, ctx, rect(x, if bottom { ctx.h - strip } else { strip }, 0.0, 0.0), s, 4.0);
        }
    }
    let top = if y + s.1 > ctx.h - MARGIN { y - s.1 } else { y };
    rect(x.clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN)), top.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
pub fn middle(ctx: Ctx, s: (f32, f32)) -> Rect {
    rect(((ctx.w - s.0) / 2.0).round(), ((ctx.h - s.1) / 2.0 - 12.0).max(MARGIN).round(), s.0, s.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_compose::Gfx;
    fn screen(w: f32, h: f32) -> (Ctx, State) {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        (Ctx { apps: 0, monitor: 0, w, h }, State::new(Default::default(), look))
    }
    fn shared() -> Shared {
        Gfx::fonts().unwrap()
    }
    #[test]
    fn tray_only_takes_space_for_visible_pins() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        let original = islands(&st, &sh, &mut ctx, None);
        st.cfg.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(islands(&st, &sh, &mut ctx, None), original);
        let mut icon = smooth_platform::tray::Icon::default();
        icon.pin_key = "app:chat:1".into();
        icon.image = Some(smooth_platform::image::Pixels { w: 1, h: 1, bgra: vec![255; 4] }.into());
        st.tray.push(icon);
        let shown = islands(&st, &sh, &mut ctx, None);
        assert!(shown.iter().any(|(i, r)| *i == Island::Tray && r.w > 0.0));
        st.tray[0].hidden = true;
        assert_eq!(islands(&st, &sh, &mut ctx, None), original);
        st.tray[0].hidden = false;
        assert_eq!(islands(&st, &sh, &mut ctx, None), shown);
        for i in 2..=30 {
            let mut other = st.tray[0].clone();
            other.pin_key = format!("app:chat:{i}");
            st.cfg.bar.toggle_tray_pin(&other.pin_key);
            st.tray.push(other);
        }
        let width = bar::size(&st, &sh, ctx, Island::Tray).0;
        assert!(width > 42.0 && width <= ctx.w * 0.2);
    }

    #[test]
    fn neighbours_make_room_for_an_open_panel() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (2560.0, 1440.0), (1366.0, 768.0), (1080.0, 1920.0)] {
            for grown in [None, Some((Island::Pill, (456.0, 700.0))), Some((Island::Status, (384.0, 500.0)))] {
                let (mut ctx, st) = screen(w, h);
                let v = islands(&st, &sh, &mut ctx, grown);
                assert!(v.iter().any(|i| i.0 == Island::Pill));
                if let Some((i, s)) = grown {
                    let r = v.iter().find(|x| x.0 == i).unwrap().1;
                    assert_eq!((r.w, r.h), s);
                }
                for (i, r) in &v {
                    assert!(r.x >= 0.0 && r.right() <= w && r.y >= 0.0 && r.bottom() <= h, "{i:?} {r:?} on {w}x{h}");
                }
            }
        }
    }
    #[test]
    fn popovers_clear_the_bar_on_both_edges() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (1366.0, 768.0), (800.0, 600.0), (540.0, 960.0)] {
            let (mut ctx, mut st) = screen(w, h);
            for edge in [Edge::Bottom, Edge::Top] {
                st.cfg.bar.edge = edge;
                let row = islands(&st, &sh, &mut ctx, None);
                for (_, from) in &row {
                    for size in [(640.0, 740.0), (800.0, 478.0), (384.0, 500.0)] {
                        let r = popover(&st, ctx, *from, size);
                        assert!(r.x >= MARGIN && r.right() <= w - MARGIN && r.y >= MARGIN && r.bottom() <= h - MARGIN, "{r:?} on {w}x{h}");
                        for (_, island) in &row {
                            match edge {
                                Edge::Bottom => assert!(r.bottom() + 10.0 <= island.y),
                                Edge::Top => assert!(r.y >= island.bottom() + 10.0),
                            }
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn start_and_search_share_an_anchor() {
        let (ctx, mut st) = screen(1920.0, 1080.0);
        st.cfg.bar.magnify = false;
        let button = rect(902.0, 1033.0, 36.0, 32.0);
        for size in [(640.0, 615.0), (800.0, 478.0)] {
            let r = popover(&st, ctx, button, size);
            assert_eq!((r.w, r.h), size);
            assert_eq!(r.cx(), button.cx());
            assert_eq!(r.bottom(), ctx.h - MARGIN - bar::PILL_H - 10.0);
        }
    }
    #[test]
    fn the_button_for_the_desktop_goes_to_the_corner() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1536.4, 864.0);
        let before = islands(&st, &sh, &mut ctx, None);
        st.cfg.bar.order.push(Island::ShowDesktop);
        let mut after = islands(&st, &sh, &mut ctx, None);
        let (i, r) = after.pop().unwrap();
        assert_eq!((i, r.w, r.h), (Island::ShowDesktop, bar::H, bar::H));
        assert!((ctx.w - MARGIN - 1.0..=ctx.w - MARGIN).contains(&r.right()));
        assert_eq!(after, before, "the others do not make room for it");
        // It gives way to a panel that needs its place.
        for (w, stays) in [(300.0, true), (1500.0, false)] {
            let v = islands(&st, &sh, &mut ctx, Some((Island::Pill, (w, 500.0))));
            assert_eq!(v.iter().any(|(i, _)| *i == Island::ShowDesktop), stays);
        }
        // Anywhere else, and without room to stand apart, it is one of the row.
        st.cfg.bar.order.rotate_right(1);
        let v = islands(&st, &sh, &mut ctx, None);
        assert_eq!((v[0].0, v[0].1.right() + GAP), (Island::ShowDesktop, v[1].1.x));
        st.cfg.bar.order.rotate_left(1);
        let w = before.last().unwrap().1.right() - before[0].1.x + 2.0 * MARGIN + GAP + bar::H;
        let v = islands(&st, &sh, &mut screen(w, 864.0).0, None);
        assert_eq!(v[v.len() - 2].1.right() + GAP, v[v.len() - 1].1.x);
    }
    #[test]
    fn a_full_bar_gives_up_widgets_before_apps() {
        let sh = shared();
        let mut st = screen(0.0, 0.0).1;
        // One that may stand apart from the row has a test of its own.
        st.cfg.bar.order = Island::ALL.iter().copied().filter(|i| *i != Island::ShowDesktop).collect();
        for w in [1920.0, 1366.0, 1080.0, 800.0] {
            let mut ctx = screen(w, 900.0).0;
            let v = islands(&st, &sh, &mut ctx, None);
            for must in [Island::Pill, Island::Status, Island::Apps] {
                assert!(v.iter().any(|i| i.0 == must), "{must:?} on {w}");
            }
            let (first, last) = (v[0].1, v[v.len() - 1].1);
            assert!(first.x >= MARGIN && (first.x - (w - last.right())).abs() <= 1.0, "{first:?} {last:?} on {w}");
        }
    }
    #[test]
    fn panels_and_menus_stay_on_the_screen() {
        let (ctx, st) = screen(1366.0, 768.0);
        for x in [0.0, 700.0, 1366.0] {
            let r = above(&st, ctx, rect(x, 720.0, 40.0, 40.0), (400.0, 600.0), 10.0);
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.y >= MARGIN && r.bottom() < 720.0);
            let r = at(&st, ctx, x, 767.0, (200.0, 300.0));
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.bottom() <= ctx.h);
        }
    }
    #[test]
    fn stats_position_docks_left_and_right_without_overlap() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        st.cfg.bar.compact_stats = true;

        st.cfg.bar.stats_position = StatsPosition::Left;
        let v = islands(&st, &sh, &mut ctx, None);
        let left: Vec<_> = v.iter().filter(|(i, _)| is_stat_island(*i)).collect();
        let main: Vec<_> = v.iter().filter(|(i, _)| !is_stat_island(*i)).collect();
        assert!(!left.is_empty() && !main.is_empty());
        assert!((left.first().unwrap().1.x - MARGIN).abs() <= 1.0);
        assert!(left.last().unwrap().1.right() + GAP <= main.first().unwrap().1.x);

        st.cfg.bar.stats_position = StatsPosition::Right;
        let v = islands(&st, &sh, &mut ctx, None);
        let right: Vec<_> = v.iter().filter(|(i, _)| is_stat_island(*i)).collect();
        let main: Vec<_> = v.iter().filter(|(i, _)| !is_stat_island(*i)).collect();
        assert!((right.last().unwrap().1.right() - (1920.0 - MARGIN)).abs() <= 1.0);
        assert!(main.last().unwrap().1.right() + GAP <= right.first().unwrap().1.x);

        // Stats on left + Status/Clock on right + Pill/Apps centered.
        st.cfg.bar.stats_position = StatsPosition::Left;
        st.cfg.bar.status_position = StatsPosition::Right;
        let v = islands(&st, &sh, &mut ctx, None);
        let disk = v.iter().find(|(i, _)| *i == Island::Disk).unwrap().1;
        let pill = v.iter().find(|(i, _)| *i == Island::Pill).unwrap().1;
        let status = v.iter().find(|(i, _)| *i == Island::Status).unwrap().1;
        assert!((disk.x - MARGIN).abs() <= 1.0);
        assert!((status.right() - (1920.0 - MARGIN)).abs() <= 1.0);
        assert!(disk.right() < pill.x && pill.right() < status.x);
    }
    #[test]
    fn mac_layout_splits_top_bar_zones_and_bottom_dock() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        st.cfg.bar.style = BarStyle::Mac;
        let v = islands(&st, &sh, &mut ctx, None);

        let apps = v.iter().find(|(i, _)| *i == Island::Apps).unwrap().1;
        let clock = v.iter().find(|(i, _)| *i == Island::Clock).unwrap().1;
        let pill = v.iter().find(|(i, _)| *i == Island::Pill).unwrap().1;
        let disk = v.iter().find(|(i, _)| *i == Island::Disk).unwrap().1;

        assert!(apps.y > 900.0, "Apps dock should be at bottom");
        assert_eq!(clock.y, MAC_TOP_MARGIN);
        assert_eq!(clock.h, MAC_TOP_H_COMPACT, "Compact Mac top bar defaults to 28 dip");
        assert_eq!(disk.h, MAC_TOP_H_COMPACT, "Mac top bar stats match compact height");
        assert_eq!(strip_height(&st), MAC_TOP_H_COMPACT + MAC_TOP_MARGIN * 2.0);
        assert!((clock.cx() - 960.0).abs() <= 2.0, "Clock centered by default");
        assert!(disk.x < clock.x, "Stats on left by default");
        assert!(pill.x > clock.right(), "Pill on right by default");

        // Normal Mac top bar height expands cleanly to 34 dip.
        st.cfg.bar.mac.top_height = MacTopHeight::Normal;
        let vn = islands(&st, &sh, &mut ctx, None);
        assert_eq!(vn.iter().find(|(i, _)| *i == Island::Clock).unwrap().1.h, MAC_TOP_H_NORMAL);
        assert_eq!(strip_height(&st), MAC_TOP_H_NORMAL + MAC_TOP_MARGIN * 2.0);
        st.cfg.bar.mac.top_height = MacTopHeight::Compact;

        // Popovers from Top Bar open downward; from Bottom Dock open upward.
        let top_pop = popover(&st, ctx, clock, (400.0, 300.0));
        assert!(top_pop.y >= clock.bottom());
        let dock_pop = popover(&st, ctx, apps, (400.0, 300.0));
        assert!(dock_pop.bottom() <= apps.y);

        // User can freely move Pill to Left and Clock to Right.
        st.cfg.bar.mac.pill_zone = MacZone::Left;
        st.cfg.bar.mac.clock_zone = MacZone::Right;
        let v2 = islands(&st, &sh, &mut ctx, None);
        let clock2 = v2.iter().find(|(i, _)| *i == Island::Clock).unwrap().1;
        let pill2 = v2.iter().find(|(i, _)| *i == Island::Pill).unwrap().1;
        assert!(pill2.x < clock2.x);
    }
    #[test]
    fn hiding_pill_shadow_tightens_bottom_and_top_edge_margin() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        let with_shadow = islands(&st, &sh, &mut ctx, None).into_iter().find(|(i, _)| *i == Island::Pill).unwrap().1;
        assert_eq!(with_shadow.bottom(), 1080.0 - MARGIN);
        assert_eq!(strip_height(&st), STRIP);

        st.cfg.look.pill_shadow = false;
        let flat = islands(&st, &sh, &mut ctx, None).into_iter().find(|(i, _)| *i == Island::Pill).unwrap().1;
        assert_eq!(flat.bottom(), 1080.0 - FLAT_EDGE_MARGIN);
        assert!(strip_height(&st) < STRIP);
    }
}
