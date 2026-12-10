use super::*;
use crate::runtime::scroll_nudge::{HAND_HOLD, NUDGE_HOLD};

/// Forty 20-point rows in a 200-point viewport, each revealing an action on hover.
fn view(_: &(), _: &mut Cx<()>) -> El {
    let rows = col().key("rows").w_full().children((0..40).map(|k| crate::row().key(format!("r{k}")).w_full().h(20.0).hover_group()
        .child(el().key(format!("a{k}")).size(10.0, 10.0).fill(Color::WHITE).group_opacity(0.0, 1.0))));
    col().size(200.0, 200.0).child(col().key("scroll").size(200.0, 200.0).scroll(crate::ScrollSpec { stick_bottom: false }).child(rows))
}

/// The rows whose action shows at all this frame.
fn shown(rt: &Runtime<()>) -> Vec<String> {
    rt.elements().into_iter().filter(|e| e.key.as_ref().is_some_and(|k| k.starts_with('a')) && e.opacity > 0.0)
        .filter_map(|e| e.key).collect()
}

fn hovering() -> Runtime<()> {
    let mut rt = Runtime::new((), view, (200.0, 200.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.pointer_move(100.0, 110.0);
    rt.frame(1.0 / 120.0);
    assert_eq!(shown(&rt), ["a5"]);
    rt
}

#[test]
fn a_glide_holds_a_still_pointers_hover_until_it_stops() {
    let mut rt = hovering();
    rt.update(|_, tx| tx.scroll_to("scroll", 0.0, 400.0));
    let mut frames = 0;
    for f in 0..600 {
        rt.frame(1.0 / 120.0);
        if rt.scroll.scrolls.values().all(|s| s.glide().is_none()) { break; }
        frames += 1;
        assert_eq!(shown(&rt), ["a5"], "frame {f}: no row passing under the pointer takes its hover");
    }
    assert!(frames > 5, "it glided");
    for _ in 0..30 { rt.frame(1.0 / 120.0); }
    assert_eq!(shown(&rt), ["a25"], "once it stops, the row under the pointer has it");
}

#[test]
fn moving_the_pointer_during_a_glide_hovers_again() {
    let mut rt = hovering();
    rt.update(|_, tx| tx.scroll_to_bottom("scroll"));
    for _ in 0..4 { rt.frame(1.0 / 120.0); }
    assert_eq!(shown(&rt), ["a5"]);
    rt.pointer_move(100.0, 111.0);
    rt.frame(1.0 / 120.0);
    rt.frame(1.0 / 120.0);
    // Hover paints a frame behind the moving rows, as with a wheel scroll.
    let offset = rt.scroll.scrolls.values().next().unwrap().offset as f32;
    let under = ((offset + 111.0) / 20.0) as usize;
    let rows: Vec<usize> = shown(&rt).iter().map(|k| k[1..].parse().unwrap()).collect();
    assert!(rows.iter().any(|&k| k != 5 && k + 2 >= under && k <= under), "the moved pointer hovers near row {under}: {rows:?}");
}

/// A wheel scroll under a still pointer lights nothing it brings under the pointer: the row the
/// pointer went to lets go on its own exit curve as it's carried off, and hover resolves once at
/// the pointer when the scroll has settled for `HAND_HOLD`, as a browser re-hovers once a
/// scroll pauses.
#[test]
fn a_wheel_scroll_lights_nothing_it_brings_under_a_still_pointer_until_it_settles() {
    let mut rt = hovering();
    let r5 = rt.tree.nodes.iter().find(|n| n.named("r5")).unwrap().id;
    let start = rt.clock;
    rt.wheel(100.0, 110.0, -40.0);
    rt.frame(1.0 / 120.0);
    assert_eq!(rt.scroll.scrolls.values().next().unwrap().offset, 40.0);
    assert_eq!(rt.scene.store().target(r5, P_HOVER), Some(0.0), "the row carried off the pointer lets go");
    assert!(rt.scene.store().is_animating(r5, P_HOVER), "on its own exit curve, not at once");
    let mut resolved = None;
    for f in 0..60 {
        let shown = shown(&rt);
        if shown.contains(&"a7".to_string()) { resolved = Some(rt.clock - start); break; }
        assert!(shown.iter().all(|k| k == "a5"), "frame {f}: no row the wheel brings under the pointer lights: {shown:?}");
        rt.frame(1.0 / 120.0);
    }
    let held = resolved.expect("hover resolves at the pointer once the scroll settles");
    assert!(held >= HAND_HOLD - 1e-6 && held <= HAND_HOLD + 2.0 / 120.0 + 1e-6, "it waits one hold past the last delta: {held}");
    assert!(!rt.pointer.hover_hold().held() && !rt.pointer.hover_hold().released());
}

/// The hold ends on the clock: a wheel's jump too small to carry the row off the pointer sets
/// nothing moving, so the frame draws nothing more until the wake the hand's hold armed brings
/// the one frame that ends it.
#[test]
fn a_held_hand_scroll_wakes_for_the_frame_that_ends_it() {
    let mut rt = Runtime::new(Heard::default(), heard_rows, (200.0, 200.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.pointer_move(100.0, 110.0);
    rt.frame(1.0 / 120.0);
    rt.frame(1.0 / 120.0);
    // The hand's hold, not `HoverHold::held`: that one holds only a hover that would change.
    let hand = |rt: &Runtime<Heard>| rt.scroll.scrolls.values().any(|s| s.hand_at(rt.clock));
    let at = rt.clock;
    rt.wheel(100.0, 110.0, -5.0);
    rt.frame(1.0 / 120.0);
    assert_eq!(rt.scroll.scrolls.values().next().unwrap().offset, 5.0);
    assert!(hand(&rt), "the wheel holds hover");
    assert!(!rt.animating, "the jump asks for no next frame");
    let due = rt.wake_deadline().expect("the hold wakes a frame");
    assert!((due - at - HAND_HOLD).abs() < 1e-6, "due one hold after the wheel: {due}, wheeled at {at}");
    rt.frame(due - rt.clock);
    assert!(!hand(&rt), "the wake's frame ends the hold");
    assert_eq!(rt.state.changes, [(5, true)], "and r5, still under the pointer, stays hovered throughout");
}

/// A fling's coast carries rows as its deltas did: nothing lights until it has stopped and
/// `HAND_HOLD` more has passed.
#[test]
fn a_fling_holds_entries_until_its_coast_is_done_and_a_moment_more() {
    let mut rt = hovering();
    rt.fling(100.0, 110.0, -1500.0);
    let (mut last_move, mut offset, mut frames) = (rt.clock, 0.0, 0);
    let resolved = loop {
        rt.frame(1.0 / 120.0);
        frames += 1;
        assert!(frames < 600, "the fling settles");
        let now = rt.scroll.scrolls.values().next().unwrap().offset;
        if now != offset { (offset, last_move) = (now, rt.clock); }
        let under = format!("a{}", ((offset as f32 + 110.0) / 20.0) as usize);
        let shown = shown(&rt);
        if shown == [under.clone()] && under != "a5" { break rt.clock; }
        assert!(shown.iter().all(|k| k == "a5"), "frame {frames}: no row the coast brings under the pointer lights: {shown:?}");
    };
    assert!(frames > 10, "it coasted");
    assert!(resolved - last_move >= HAND_HOLD - 1e-6, "hover waits a hold past the coast's last step: {}", resolved - last_move);
}

/// Each row hears its hover once: the row the pointer went to leaves as the wheel carries it off,
/// and the row under the pointer enters once the scroll settles.
#[test]
fn a_wheel_scroll_runs_each_rows_hover_handler_once() {
    let mut rt = Runtime::new(Heard::default(), heard_rows, (200.0, 200.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.pointer_move(100.0, 110.0);
    rt.frame(1.0 / 120.0);
    rt.frame(1.0 / 120.0);
    for _ in 0..10 {
        rt.wheel(100.0, 110.0, -10.0);
        rt.frame(1.0 / 120.0);
    }
    assert_eq!(rt.state.changes, [(5, true), (5, false)], "carried off, the row leaves; nothing enters mid-scroll");
    assert_eq!(rt.state.enters, [5]);
    for _ in 0..30 { rt.frame(1.0 / 120.0); }
    assert_eq!(rt.state.changes, [(5, true), (5, false), (10, true)], "once it settles, hover resolves once at the pointer");
    assert_eq!(rt.state.enters, [5, 10]);
}

/// Moving the pointer ends the hold on that frame: hover follows the pointer until the hand
/// scrolls again.
#[test]
fn moving_the_pointer_during_a_wheel_scroll_hovers_at_once() {
    let mut rt = hovering();
    rt.wheel(100.0, 110.0, -40.0);
    rt.frame(1.0 / 120.0);
    assert!(shown(&rt).iter().all(|k| k == "a5"));
    rt.pointer_move(100.0, 111.0);
    rt.frame(1.0 / 120.0);
    rt.frame(1.0 / 120.0);
    assert!(rt.clock < 1.0 / 120.0 * 4.0 + HAND_HOLD, "well inside the hold");
    assert!(shown(&rt).contains(&"a7".to_string()), "the moved pointer hovers the row under it: {:?}", shown(&rt));
    assert!(rt.pointer.hover_hold().released());
}

/// A pointer nudge mid-scroll hovers the row under it on its frame, and the hand's next step
/// holds hover again, as browsers suppress hover again on the next scroll step: the nudged-to
/// row leaves as it's carried off, and nothing else lights until the scroll settles.
#[test]
fn the_hands_next_step_after_a_pointer_nudge_holds_hover_again() {
    let mut rt = hovering();
    rt.wheel(100.0, 110.0, -40.0);
    rt.frame(1.0 / 120.0);
    rt.pointer_move(100.0, 111.0);
    rt.frame(1.0 / 120.0);
    assert!(shown(&rt).contains(&"a7".to_string()), "the nudge hovers the row under it on its frame: {:?}", shown(&rt));
    assert!(rt.pointer.hover_hold().released());
    let r7 = rt.tree.nodes.iter().find(|n| n.named("r7")).unwrap().id;
    let start = rt.clock;
    rt.wheel(100.0, 111.0, -40.0);
    rt.frame(1.0 / 120.0);
    assert_eq!(rt.scroll.scrolls.values().next().unwrap().offset, 80.0);
    assert!(!rt.pointer.hover_hold().released(), "the next step holds hover again");
    assert_eq!(rt.scene.store().target(r7, P_HOVER), Some(0.0), "the nudged-to row lets go as it's carried off");
    let mut resolved = None;
    for f in 0..60 {
        let shown = shown(&rt);
        if shown.contains(&"a9".to_string()) { resolved = Some(rt.clock - start); break; }
        assert!(shown.iter().all(|k| k == "a5" || k == "a7"), "frame {f}: no row the wheel brings under the pointer lights: {shown:?}");
        rt.frame(1.0 / 120.0);
    }
    let held = resolved.expect("hover resolves at the pointer once the scroll settles");
    assert!(held >= HAND_HOLD - 1e-6, "it waits a hold past the step: {held}");
}

/// Rows lit on hover, each with a `hover_alone` strip along its lower half.
fn alone_rows(_: &(), _: &mut Cx<()>) -> El {
    let rows = col().key("rows").w_full().children((0..20).map(|k| el().key(format!("r{k}")).w_full().h(40.0).hover(Color::WHITE)
        .child(el().key(format!("s{k}")).absolute(0.0, 20.0).w_full().h(20.0).hover(Color::WHITE).hover_alone())));
    col().size(200.0, 200.0).child(col().key("scroll").size(200.0, 200.0).scroll(crate::ScrollSpec { stick_bottom: false }).child(rows))
}

/// A hand's scroll that brings a row's `hover_alone` strip under the pointer, while the pointer
/// stays on the row, keeps the row lit through the hold: the strip's entry waits, and so does
/// the row's leave it would cause. Once the scroll settles, the strip takes hover from its row.
#[test]
fn a_hover_alone_child_carried_under_the_pointer_keeps_its_row_lit_until_the_scroll_settles() {
    let mut rt = Runtime::new((), alone_rows, (200.0, 200.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.pointer_move(100.0, 85.0);
    rt.frame(1.0 / 120.0);
    let id = |rt: &Runtime<()>, k: &str| rt.tree.nodes.iter().find(|n| n.named(k)).unwrap().id;
    let (r2, s2) = (id(&rt, "r2"), id(&rt, "s2"));
    assert_eq!(rt.scene.store().target(r2, P_HOVER), Some(1.0), "the pointer rests on row 2's upper half");
    rt.wheel(100.0, 85.0, -20.0);
    rt.frame(1.0 / 120.0);
    assert_eq!(rt.scroll.scrolls.values().next().unwrap().offset, 20.0);
    for f in 0..6 {
        assert_eq!(rt.scene.store().target(r2, P_HOVER), Some(1.0), "frame {f}: row 2, still under the pointer, stays lit");
        assert_ne!(rt.scene.store().target(s2, P_HOVER), Some(1.0), "frame {f}: its strip waits for the scroll to settle");
        rt.frame(1.0 / 120.0);
    }
    for _ in 0..30 { rt.frame(1.0 / 120.0); }
    assert_eq!(rt.scene.store().target(s2, P_HOVER), Some(1.0), "settled, the strip under the pointer is hovered");
    assert_eq!(rt.scene.store().target(r2, P_HOVER), Some(0.0), "and its row shows no hover of its own");
}

#[test]
fn a_hover_a_glide_carried_out_of_view_lets_go_at_once() {
    let mut rt = hovering();
    let id = rt.tree.nodes.iter().find(|n| n.named("r5")).unwrap().id;
    rt.update(|_, tx| tx.scroll_to("scroll", 0.0, 400.0));
    for f in 0..600 {
        rt.frame(1.0 / 120.0);
        if rt.scene.store().target(id, P_HOVER) == Some(0.0) {
            assert!(rt.scroll.scrolls.values().all(|s| s.glide().is_none()), "frame {f}: the hold kept r5's hover through the glide");
            assert!(!rt.scene.store().is_animating(id, P_HOVER), "r5, out of view, lands its leave instead of fading it unseen");
            return;
        }
    }
    panic!("r5 never let go of its hover");
}

/// Forty rows, each darkening while pressed and gliding twenty rows on when pressed.
fn pressing(_: &(), _: &mut Cx<()>) -> El {
    let rows = col().key("rows").w_full().children((0..40).map(|k| crate::row().key(format!("r{k}")).w_full().h(20.0)
        .press(Color::WHITE).press_scale(0.9).on_press(|_: &mut (), tx: &mut Tx| tx.scroll_to("scroll", 0.0, 400.0))));
    col().size(200.0, 200.0).child(col().key("scroll").size(200.0, 200.0).scroll(crate::ScrollSpec { stick_bottom: false }).child(rows))
}

#[test]
fn a_press_that_starts_a_glide_still_lets_go() {
    let mut rt = Runtime::new((), pressing, (200.0, 200.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.pointer_move(100.0, 110.0);
    rt.frame(1.0 / 120.0);
    rt.pointer_down(100.0, 110.0);
    rt.frame(1.0 / 120.0);
    let id = rt.tree.nodes.iter().find(|n| n.named("r5")).unwrap().id;
    assert_eq!(rt.scene.store().target(id, P_PRESS), Some(1.0));
    assert_eq!(rt.scene.store().target(id, P_PRESS_SCALE), Some(0.9));
    rt.pointer_up(100.0, 110.0);
    rt.frame(1.0 / 120.0);
    rt.frame(1.0 / 120.0);
    assert!(rt.pointer.hover_hold().held(), "the press's glide holds hover");
    assert_eq!(rt.scene.store().target(id, P_PRESS), Some(0.0), "the press lets go mid-glide");
    assert_eq!(rt.scene.store().target(id, P_PRESS_SCALE), Some(1.0), "the press scale springs back mid-glide");
}

#[test]
fn the_hold_ends_with_its_glide() {
    let mut rt = hovering();
    rt.update(|_, tx| tx.scroll_to("scroll", 0.0, 400.0));
    let mut held = false;
    for _ in 0..600 {
        rt.frame(1.0 / 120.0);
        held |= rt.pointer.hover_hold().held();
        if rt.scroll.scrolls.values().all(|s| s.glide().is_none()) { break; }
    }
    assert!(held, "the glide held hover");
    assert!(!rt.pointer.hover_hold().held() && !rt.pointer.hover_hold().released(), "no stale hold is left for a later glide");
}

/// Two viewports side by side, and a modal over both while `open`.
fn pair(open: &bool, _: &mut Cx<bool>) -> El {
    let side = |key: &str| col().key(key).size(100.0, 200.0).scroll(crate::ScrollSpec { stick_bottom: false })
        .child(col().w_full().children((0..40).map(|k| crate::row().key(format!("{key}{k}")).w_full().h(20.0).hover_group()
            .child(el().key(format!("a{key}{k}")).size(10.0, 10.0).fill(Color::WHITE).group_opacity(0.0, 1.0)))));
    let root = crate::row().size(200.0, 200.0).child(side("l")).child(side("r"));
    if *open { root.child(col().key("sheet").absolute(150.0, 150.0).size(40.0, 40.0).modal(true, |s: &mut bool| *s = false)) } else { root }
}

fn gliding_pair() -> Runtime<bool> {
    let mut rt = Runtime::new(false, pair, (200.0, 200.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.pointer_move(50.0, 110.0);
    rt.frame(1.0 / 120.0);
    rt.update(|_, tx| { tx.scroll_to("l", 0.0, 400.0); tx.scroll_to("r", 0.0, 400.0); });
    // Until a row other than the hovered one glides under the pointer.
    for _ in 0..30 {
        rt.frame(1.0 / 120.0);
        if rt.pointer.hover_hold().held() { return rt; }
    }
    panic!("the glides held hover");
}

/// A wheel over another viewport is a hand's scroll too: it lets no hover through, and the
/// glide carrying the pointer's row keeps holding it whole.
#[test]
fn a_hand_scroll_elsewhere_keeps_the_hold() {
    let mut rt = gliding_pair();
    rt.wheel(150.0, 110.0, -10.0);
    rt.frame(1.0 / 120.0);
    assert!(rt.scroll.scrolls.values().any(|s| s.glide().is_some()), "the viewport under the pointer still glides");
    assert!(rt.pointer.hover_hold().held() && !rt.pointer.hover_hold().released(), "the wheel keeps hover held");
    let l5 = rt.tree.nodes.iter().find(|n| n.named("l5")).unwrap().id;
    assert_eq!(rt.scene.store().target(l5, P_HOVER), Some(1.0), "the glide's row stays lit: no hand carries it");
}

#[test]
fn a_viewport_under_a_modal_holds_no_hover() {
    let mut rt = gliding_pair();
    rt.update(|s, _| *s = true);
    rt.frame(1.0 / 120.0);
    assert!(rt.scroll.scrolls.values().any(|s| s.glide().is_some()));
    assert!(!rt.pointer.hover_hold().held(), "a modal makes the gliding viewport inert");
}

/// Two hundred virtual rows, each recording its `on_hover_change`.
fn hover_rows(_: &Vec<(usize, bool)>, _: &mut Cx<Vec<(usize, bool)>>) -> El {
    let rows = col().key("rows").w_full().growth(crate::el::GrowthSpec::default()).virtualize(20.0).children((0..200).map(|k| crate::row().key(format!("r{k}")).w_full().h(20.0)
        .on_hover_change(move |s: &mut Vec<(usize, bool)>, inside, _| s.push((k, inside)))));
    col().size(200.0, 200.0).child(col().key("scroll").size(200.0, 200.0).scroll(crate::ScrollSpec { stick_bottom: false }).child(rows))
}

#[test]
fn a_row_leaving_the_tree_under_a_held_glide_hears_the_pointer_leave() {
    let mut rt = Runtime::new(Vec::new(), hover_rows, (200.0, 200.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.pointer_move(100.0, 110.0);
    rt.frame(1.0 / 120.0);
    rt.frame(1.0 / 120.0);
    assert_eq!(rt.state, [(5, true)]);
    rt.update(|_, tx| tx.scroll_to("scroll", 0.0, 3000.0));
    rt.frame(1.0 / 120.0);
    assert!(rt.pointer.hover_hold().held());
    assert!(!rt.tree.nodes.iter().any(|n| n.named("r5") && !rt.is_exiting(n.id)), "the glide's cut unmounts the row");
    for _ in 0..120 {
        rt.frame(1.0 / 120.0);
        if rt.state.contains(&(5, false)) { break; }
    }
    assert!(rt.state.contains(&(5, false)), "the row heard the leave before it was pruned: {:?}", rt.state);
    assert!(rt.pointer.hover_hold().held(), "while the glide still holds hover");
}

/// An instant scroll holds hover for the same time whether frames come at 30 or 240 a second:
/// dev counted two frames, so a slow display held twice as long as a fast one.
#[test]
fn an_instant_scroll_holds_hover_for_a_time_not_a_frame_count() {
    for rate in [30.0, 60.0, 120.0, 240.0] {
        let mut rt = hovering();
        let start = rt.clock;
        rt.update(|_, tx| tx.scroll_to_instant("scroll", 0.0, 400.0));
        let mut freed = None;
        for _ in 0..60 {
            rt.frame(1.0 / rate);
            if rt.scroll.scrolls.values().all(|s| !s.hold_at(rt.clock)) { freed = Some(rt.clock - start); break; }
        }
        let held = freed.unwrap_or_else(|| panic!("{rate} fps: the hold ends"));
        assert!(held >= NUDGE_HOLD && held <= NUDGE_HOLD + 2.0 / rate, "{rate} fps: held {held} seconds");
    }
}

/// A held nudge draws nothing while it waits: the frame the jump lands in holds hover and asks
/// for no next frame, and the wake it armed brings the one frame that resolves hover.
#[test]
fn a_held_nudge_draws_no_frames_until_its_wake() {
    let mut rt = hovering();
    rt.update(|_, tx| tx.scroll_to_instant("scroll", 0.0, 400.0));
    rt.frame(1.0 / 120.0);
    assert!(!rt.animating, "the landing frame asks for no next frame");
    assert_eq!(shown(&rt), ["a5"], "and hover holds under it");
    let due = rt.wake_deadline().expect("the hold wakes a frame");
    assert!((due - rt.clock - NUDGE_HOLD).abs() < 1e-6, "due one hold after the land: {due} at {}", rt.clock);
    rt.frame(0.0);
    assert!(!rt.animating, "a frame while it waits still asks for none");
    assert_eq!(shown(&rt), ["a5"]);
    assert_eq!(rt.wake_deadline(), Some(due), "and the wake still stands");
    rt.frame(due - rt.clock);
    assert_eq!(shown(&rt), ["a25"], "the wake's frame resolves hover once, at the pointer");
    assert!(!rt.pointer.hover_hold().held());
}

/// A second instant scroll before the hold's due moves the wake to its own due: nothing is
/// left holding hover past it waiting for some other frame to come.
#[test]
fn a_scroll_again_before_the_hold_ends_still_wakes_at_its_own_due() {
    let mut rt = hovering();
    rt.update(|_, tx| tx.scroll_to_instant("scroll", 0.0, 200.0));
    rt.frame(1.0 / 120.0);
    rt.update(|_, tx| tx.scroll_to_instant("scroll", 0.0, 400.0));
    rt.frame(1.0 / 120.0);
    assert_eq!(shown(&rt), ["a5"], "both holds keep hover where it was");
    let due = rt.wake_deadline().expect("the second hold wakes a frame");
    assert!((due - rt.clock - NUDGE_HOLD).abs() < 1e-6, "due one hold after the second scroll, not the first: {due} at {}", rt.clock);
    rt.frame(due - rt.clock);
    assert_eq!(shown(&rt), ["a25"], "its frame resolves hover once, at the pointer");
}

/// Forty 20-point rows, each revealing an action on hover and recording its `on_hover_change`.
fn logged_rows(_: &Vec<(usize, bool)>, _: &mut Cx<Vec<(usize, bool)>>) -> El {
    let rows = col().key("rows").w_full().children((0..40).map(|k| crate::row().key(format!("r{k}")).w_full().h(20.0).hover_group()
        .on_hover_change(move |s: &mut Vec<(usize, bool)>, inside, _| s.push((k, inside)))
        .child(el().key(format!("a{k}")).size(10.0, 10.0).fill(Color::WHITE).group_opacity(0.0, 1.0))));
    col().size(200.0, 200.0).child(col().key("scroll").size(200.0, 200.0).scroll(crate::ScrollSpec { stick_bottom: false }).child(rows))
}

#[test]
fn an_app_stepping_its_own_glide_holds_a_still_pointers_hover_until_it_stops() {
    let mut rt = Runtime::new(Vec::new(), logged_rows, (200.0, 200.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.pointer_move(100.0, 110.0);
    rt.frame(1.0 / 120.0);
    rt.frame(1.0 / 120.0);
    assert_eq!(rt.state, [(5, true)]);
    // The app glides 400 points itself, an instant scroll each frame.
    let mut flashes = 0;
    for f in 1..=100 {
        rt.update(move |_, tx| tx.scroll_to_instant("scroll", 0.0, 4.0 * f as f32));
        rt.frame(1.0 / 120.0);
        let shown: Vec<String> = rt.elements().into_iter().filter(|e| e.key.as_ref().is_some_and(|k| k.starts_with('a')) && e.opacity > 0.0)
            .filter_map(|e| e.key).collect();
        flashes += usize::from(shown != ["a5"]);
    }
    let commits = rt.state.len() - 1;
    assert_eq!((commits, flashes), (0, 0), "no hover commits or chrome under the still pointer mid-scroll: {:?}", rt.state);
    for _ in 0..30 { rt.frame(1.0 / 120.0); }
    assert_eq!(rt.state, [(5, true), (5, false), (25, true)], "once it stops, hover resolves once at the pointer");
    assert!(!rt.pointer.hover_hold().held(), "and lets go");
}

/// What forty rows' hover handlers heard: `on_hover_change` and `on_hover`.
#[derive(Default)]
struct Heard {
    changes: Vec<(usize, bool)>,
    enters: Vec<usize>,
}

fn heard_rows(_: &Heard, _: &mut Cx<Heard>) -> El {
    let rows = col().key("rows").w_full().children((0..40).map(|k| crate::row().key(format!("r{k}")).w_full().h(20.0)
        .on_hover_change(move |s: &mut Heard, inside, _| s.changes.push((k, inside)))
        .on_hover(move |s: &mut Heard| s.enters.push(k))));
    col().size(200.0, 200.0).child(col().key("scroll").size(200.0, 200.0).scroll(crate::ScrollSpec { stick_bottom: false }).child(rows))
}

#[test]
fn a_glide_to_an_offset_runs_no_hover_handler_under_a_still_pointer_until_it_lands() {
    for spring in [None, Some(crate::Spring::new(0.18, 0.0))] {
        let mut rt = Runtime::new(Heard::default(), heard_rows, (200.0, 200.0), Env::new(true, 1.0));
        rt.frame(0.0);
        rt.pointer_move(100.0, 110.0);
        rt.frame(1.0 / 120.0);
        rt.frame(1.0 / 120.0);
        assert_eq!((&rt.state.changes[..], &rt.state.enters[..]), (&[(5, true)][..], &[5][..]));
        rt.update_if(move |_, tx| {
            match spring {
                Some(spring) => tx.scroll_to_with("scroll", 0.0, 400.0, spring),
                None => tx.scroll_to("scroll", 0.0, 400.0),
            }
            false
        });
        let commits = rt.stats.commits;
        let mut frames = 0;
        for _ in 0..600 {
            rt.frame(1.0 / 120.0);
            if rt.scroll.scrolls.values().all(|s| s.glide().is_none()) { break; }
            frames += 1;
        }
        assert!(frames > 5, "{spring:?}: it glided");
        assert_eq!(rt.stats.commits, commits, "{spring:?}: no hover handler ran mid-glide: {:?}", rt.state.changes);
        for _ in 0..30 { rt.frame(1.0 / 120.0); }
        assert_eq!(rt.state.changes, [(5, true), (5, false), (25, true)], "{spring:?}: once it lands, hover resolves once at the pointer");
        assert_eq!(rt.state.enters, [5, 25], "{spring:?}");
        assert!(!rt.pointer.hover_hold().held());
    }
}
