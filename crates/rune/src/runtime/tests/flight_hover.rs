//! A matched flight that brings an element to a still pointer lets hover follow it in flight,
//! so the element lands at the size its hover gives it; one that only passes the pointer holds
//! hover as other moving layout does.
use super::*;
use crate::Color;
use crate::runtime::motion::props::P_HOVER_SCALE;

const DT: f64 = 1.0 / 120.0;

struct Viewer {
    open: bool,
    /// Where the open picture sits: `[x, y, w, h]`.
    from: [f32; 4],
}

/// A grid tile at (40, 40), 100 × 80, that grows by 5% under the pointer, matched with a
/// picture open elsewhere.
fn view(s: &Viewer, _: &mut Cx<Viewer>) -> El {
    let mut root = el().key("root").size(400.0, 300.0);
    root = if s.open {
        let [x, y, w, h] = s.from;
        root.child(el().key("open").matched("pic").absolute(x, y).size(w, h).fill(Color::WHITE))
    } else {
        root.child(el().key("tile").matched("pic").absolute(40.0, 40.0).size(100.0, 80.0).fill(Color::WHITE).hover_scale(1.05))
    };
    root
}

fn close_under(from: [f32; 4], pointer: (f32, f32)) -> Runtime<Viewer> {
    let mut rt = Runtime::new(Viewer { open: true, from }, view, (400.0, 300.0), Env::new(true, 1.0));
    rt.set_system_reduced_motion(false);
    rt.frame(0.0);
    rt.pointer_move(pointer.0, pointer.1);
    for _ in 0..10 {
        rt.frame(DT);
    }
    rt.update(|s, tx| {
        s.open = false;
        tx.animated();
    });
    rt
}

fn tile(rt: &Runtime<Viewer>) -> (NodeId, [f32; 4]) {
    let i = rt.tree.nodes.iter().position(|n| n.named("tile")).expect("tile mounted");
    (rt.tree.nodes[i].id, rt.paint.drawn[i])
}

#[test]
fn a_picture_closing_into_the_tile_under_the_pointer_lands_grown() {
    // Full-window picture back into the tile the pointer rests on.
    let mut rt = close_under([0.0, 0.0, 400.0, 300.0], (90.0, 80.0));
    let mut flight_frames = 0;
    let mut grown_in_flight = false;
    let mut last_w: Option<f32> = None;
    for f in 0..240 {
        rt.frame(DT);
        let (id, [_, _, w, _]) = tile(&rt);
        let flying = !rt.motion.flying.is_empty();
        if flying {
            flight_frames += 1;
            grown_in_flight |= rt.scene.store().target(id, P_HOVER_SCALE) == Some(1.05);
            if f < 3 {
                assert_eq!(rt.scene.store().target(id, P_HOVER_SCALE), Some(1.05), "frame {f}: hover follows the flight from its start");
            }
        } else {
            // The frames after landing only settle: no growth starts where it lands.
            if let Some(lw) = last_w {
                assert!((w - lw).abs() < 0.5, "frame {f}: the tile jumps from {lw} to {w} after landing");
            }
            last_w = Some(w);
        }
    }
    assert!(flight_frames > 10, "the picture flew: {flight_frames} frames");
    assert!(grown_in_flight);
    let (_, [_, _, w, h]) = tile(&rt);
    assert!((w - 105.0).abs() < 0.5 && (h - 84.0).abs() < 0.5, "it rests grown: {w} x {h}");
}

#[test]
fn a_flight_passing_a_still_pointer_still_holds_hover() {
    // From the bottom right to the tile, across the pointer, which the tile does not land on.
    let mut rt = close_under([250.0, 180.0, 150.0, 120.0], (180.0, 130.0));
    let mut crossed = false;
    for f in 0..240 {
        rt.frame(DT);
        let (id, [x, y, w, h]) = tile(&rt);
        crossed |= (x..x + w).contains(&180.0) && (y..y + h).contains(&130.0);
        assert_ne!(rt.scene.store().target(id, P_HOVER_SCALE), Some(1.05), "frame {f}: a passing flight doesn't light");
    }
    assert!(crossed, "the flight crossed the pointer");
}
