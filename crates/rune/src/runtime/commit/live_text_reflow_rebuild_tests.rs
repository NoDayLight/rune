//! A rebuild around an `El::live_text_reflow` label keeps the commit's own layout springs: the
//! label's first read after a build is a re-attach, not a `LiveText::set_instant`.

use crate::color::Color;
use crate::el::{col, el, row, text};
use rune_motion::{NodeId, prop};
use crate::{Cx, El, Env, LiveText, Runtime, TextStyle};

const BAR: Color = Color { r: 0.2, g: 0.24, b: 0.3, a: 1.0 };
const INK: Color = Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
const DOT: Color = Color { r: 0.35, g: 0.65, b: 0.95, a: 1.0 };
const DT: f64 = 1.0 / 60.0;
const NARROW: f32 = 120.0;
const WIDE: f32 = 588.0;

struct S {
    words: LiveText,
    reflow: bool,
    wide: bool,
}

fn view(s: &S, _: &mut Cx<S>) -> El {
    let label = text("Ready").key("lbl").font(TextStyle::new(13.0, 400.0)).color(INK);
    let label = if s.reflow { label.live_text_reflow(&s.words) } else { label.live_text(&s.words) };
    col().w(640.0).h(80.0).child(
        row()
            .key("bar")
            .w(if s.wide { WIDE } else { NARROW })
            .h(32.0)
            .px(10.0)
            .gap(6.0)
            .fill(BAR)
            .child(label)
            .child(el().key("dot").size(16.0, 16.0).fill(DOT)),
    )
}

fn rect_of(rt: &Runtime<S>, key: &str) -> [f32; 4] {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("missing element {key:?}"))
        .rect
}

fn id_of(rt: &Runtime<S>, key: &str) -> NodeId {
    rt.core()
        .tree
        .nodes
        .iter()
        .find(|n| n.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("missing node {key:?}"))
        .id
}

fn runtime(reflow: bool) -> (Runtime<S>, LiveText) {
    let words = LiveText::new("Ready");
    let mut rt = Runtime::new(
        S { words: words.clone(), reflow, wide: false },
        view,
        (640.0, 80.0),
        Env::new(true, 1.0),
    );
    rt.set_system_reduced_motion(false);
    rt.frame(0.0);
    (rt, words)
}

/// Rebuilds the bar wide and records the bar's and the dot's rects frame by frame until rest.
fn widen(rt: &mut Runtime<S>) -> Vec<[[f32; 4]; 2]> {
    rt.update(|s, tx| {
        s.wide = true;
        tx.animated();
    });
    let mut frames = Vec::new();
    for _ in 0..240 {
        let moving = rt.frame(DT);
        frames.push([rect_of(rt, "bar"), rect_of(rt, "dot")]);
        if !moving {
            break;
        }
    }
    frames
}

#[test]
fn rebuild_around_reflowing_label_keeps_commit_springs() {
    let (mut plain, _) = runtime(false);
    let (mut live, _) = runtime(true);
    assert_eq!(rect_of(&live, "bar")[2], NARROW);

    let want = widen(&mut plain);
    assert!(want.len() > 2, "the plain bar must grow on its layout spring: {want:?}");
    live.update(|s, tx| {
        s.wide = true;
        tx.animated();
    });
    live.frame(DT);
    let first = rect_of(&live, "bar");
    assert!(
        first[2] > NARROW + 1.0 && first[2] < WIDE - 1.0,
        "the bar must still be growing on the commit's first frame, got width {}",
        first[2]
    );
    let bar = id_of(&live, "bar");
    assert!(live.core().scene.store().is_animating(bar, prop::FRAME), "the bar's spring must keep running");

    // The rest of the sequence matches the same tree with the label on plain `live_text`.
    let (mut live, _) = runtime(true);
    let got = widen(&mut live);
    assert_eq!(got, want, "a reflowing label must not change how the rebuild animates");
    assert_eq!(rect_of(&live, "bar")[2], WIDE);
}

#[test]
fn set_instant_after_a_rebuild_still_lands_in_one_frame() {
    let (mut rt, words) = runtime(true);
    widen(&mut rt);
    let w0 = rect_of(&rt, "lbl")[2];
    let dot0 = rect_of(&rt, "dot")[0];

    // The rebuild's re-attach read the source, so a later `set_instant` is heard as one.
    assert!(words.set_instant("Agent inspecting"));
    assert!(!rt.frame(DT), "set_instant must land the label's reflow in one frame");
    let w1 = rect_of(&rt, "lbl")[2];
    assert!(w1 > w0 + 20.0, "the label must take its new width: {w0} -> {w1}");
    assert!((rect_of(&rt, "dot")[0] - (dot0 + (w1 - w0))).abs() < 0.5, "the dot must land beside it");

    // A `set` mid-rebuild still moves on springs, and a `set_instant` of the same words snaps them.
    rt.update(|s, tx| {
        s.wide = false;
        tx.animated();
    });
    rt.frame(DT);
    assert!(words.set("Idle"));
    assert!(rt.frame(DT), "set must start the label's spring");
    assert!(words.set_instant("Idle"), "set_instant after set must wake to snap");
    rt.frame(DT);
    let bar = id_of(&rt, "bar");
    let lbl = id_of(&rt, "lbl");
    assert!(!rt.core().scene.store().is_animating(lbl, prop::FRAME), "the label's spring must land");
    assert!(!rt.core().scene.store().is_animating(bar, prop::FRAME), "its chain lands with it");
}
