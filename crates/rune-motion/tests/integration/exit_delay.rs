//! A delayed exit (`Scene::remove_delayed`) holds the node whole, then plays the same exit a
//! plain removal at the end of the delay would.
use rune_motion::prelude::*;
use rune_motion::Phase;

const HZ: f64 = 120.0;
const RISE: f32 = 12.0;
const WAIT: f32 = 0.25;

fn spec() -> NodeSpec {
    NodeSpec::new(Rect::new(0.0, 0.0, 100.0, 40.0)).transition(Transition::offset(0.0, RISE).combined(Transition::opacity()))
}

/// A scene with `n` nodes present at rest.
fn scene(n: u64) -> Scene {
    let mut s = Scene::new();
    s.set_pixel_scale(8.0);
    s.frame_at(0.0);
    for i in 1..=n {
        s.insert(NodeId(i), spec(), Mount::Initial);
    }
    s.frame_at(0.0);
    s
}

/// (y, opacity) of `id`, or `None` once it has left.
fn look(s: &Scene, id: NodeId) -> Option<(f32, f32)> {
    s.presented(id).map(|p| (p.rect.y, p.opacity))
}

#[test]
fn holds_whole_then_plays_the_exit_a_removal_then_would() {
    let (delayed, plain) = (NodeId(1), NodeId(2));
    let mut s = scene(2);
    s.remove_delayed(delayed, WAIT);
    assert!(matches!(s.phase(delayed), Some(Phase::Exiting { .. })), "it leaves from the start");
    let mut left = None;
    for k in 1..=240 {
        let t = k as f64 / HZ;
        let out = s.frame_at(t);
        if out.exited.contains(&delayed) && left.is_none() {
            left = Some(t);
        }
        if t <= f64::from(WAIT) {
            assert_eq!(look(&s, delayed), Some((0.0, 1.0)), "t={t}: waits whole");
            // The scene's clock is at the end of the wait: a plain removal starts here.
            if (t - f64::from(WAIT)).abs() < 1e-9 {
                s.remove(plain);
            }
        } else if let (Some((y, o)), Some((py, po))) = (look(&s, delayed), look(&s, plain)) {
            assert!((y - py).abs() < 0.05 && (o - po).abs() < 2e-3, "t={t}: ({y}, {o}) plays the plain exit ({py}, {po})");
        }
    }
    let left = left.expect("it leaves");
    assert!(left > f64::from(WAIT) + 0.05, "and only after the wait: {left}");
}

#[test]
fn only_waiting_isnt_running() {
    let mut s = scene(1);
    s.remove_delayed(NodeId(1), 0.3);
    s.frame_at(0.1);
    assert!((s.store().waiting_until().unwrap() - 0.3).abs() < 1e-6);
    s.frame_at(0.31);
    assert_eq!(s.store().waiting_until(), None, "the exit moves");
}

#[test]
fn a_node_clock_stretches_the_delay() {
    let mut s = scene(1);
    let id = NodeId(1);
    s.set_time_scale(id, 0.5);
    s.remove_delayed(id, 0.3);
    s.frame_at(0.1);
    assert!((s.store().waiting_until().unwrap() - 0.6).abs() < 1e-6, "0.3 s at half speed");
    s.frame_at(0.59);
    assert_eq!(look(&s, id), Some((0.0, 1.0)));
    s.frame_at(0.7);
    assert!(look(&s, id).unwrap().1 < 1.0);
}

#[test]
fn coming_back_while_waiting_cancels_the_exit() {
    let mut s = scene(1);
    let id = NodeId(1);
    s.remove_delayed(id, 0.3);
    s.frame_at(0.1);
    s.insert(id, spec(), Mount::Animated);
    for k in 13..=180 {
        let t = k as f64 / HZ;
        let out = s.frame_at(t);
        assert!(!out.exited.contains(&id), "t={t}: it stays");
        assert_eq!(look(&s, id), Some((0.0, 1.0)), "t={t}: as it was");
    }
    assert_eq!(s.phase(id), Some(Phase::Present));
    assert!(!s.frame_at(1.6).animating, "the cancelled exit never runs");
}

#[test]
fn a_node_still_entering_leaves_from_where_it_is() {
    let mut s = scene(0);
    let id = NodeId(1);
    s.insert(id, spec(), Mount::Animated);
    s.frame_at(0.1);
    let (_, shown) = look(&s, id).unwrap();
    assert!(shown > 0.0 && shown < 1.0, "mid-entrance: {shown}");
    s.remove_delayed(id, 0.3);
    s.frame_at(0.15);
    assert!(look(&s, id).unwrap().1 < shown, "it fades at once rather than holding a half-played entrance");
}

#[test]
fn reduce_motion_keeps_the_delay_and_only_fades() {
    let mut s = scene(1);
    s.set_reduced_motion(true);
    let id = NodeId(1);
    s.remove_delayed(id, 0.3);
    let mut left = None;
    for k in 1..=120 {
        let t = k as f64 / HZ;
        if s.frame_at(t).exited.contains(&id) {
            left = Some(t);
            break;
        }
        let (y, opacity) = look(&s, id).unwrap();
        assert_eq!(y, 0.0, "t={t}: nothing travels");
        if t < 0.3 - 1e-9 {
            assert_eq!(opacity, 1.0, "t={t}: the fade waits");
        }
    }
    let left = left.expect("it leaves");
    assert!(left > 0.3 && left < 0.6, "the short fade, after the delay: {left}");
}

#[test]
fn a_staggered_list_of_five_leaves_in_order() {
    let mut s = scene(5);
    let stagger = Stagger::new(0.05);
    for i in 0..5 {
        s.remove_delayed(NodeId(i + 1), stagger.delay(i as usize, 5));
    }
    let mut starts = [None; 5];
    for k in 1..=180 {
        let t = k as f64 / HZ;
        s.frame_at(t);
        for (i, start) in starts.iter_mut().enumerate() {
            if start.is_none() && look(&s, NodeId(i as u64 + 1)).is_none_or(|(_, o)| o < 1.0) {
                *start = Some(t);
            }
        }
    }
    let starts = starts.map(Option::unwrap);
    for (i, w) in starts.windows(2).enumerate() {
        assert!((w[1] - w[0] - 0.05).abs() < 1.5 / HZ, "row {} leaves 50 ms after row {i}: {starts:?}", i + 1);
    }
}
