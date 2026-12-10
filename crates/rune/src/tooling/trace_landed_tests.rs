//! `--trace` marks the cuts an app declares (`El::instant_changes`, `El::motion_intent`) and
//! Rune's own landings of what nobody would see, on the frames they land
//! (`runtime/motion/landed.rs`).
use serde_json::Value;

use super::*;
use crate::MotionIntent;
use rune_motion::Intent as I;

struct TempFile(PathBuf);

impl Drop for TempFile {
    fn drop(&mut self) {
        std::fs::remove_file(&self.0).ok();
    }
}

/// Every line of a trace of `frames` frames of `rt`, with `step` run before each.
fn traced<S: 'static>(rt: &mut Runtime<S>, name: &str, frames: usize, mut step: impl FnMut(&mut Runtime<S>, usize)) -> Vec<Value> {
    let tmp = TempFile(std::env::temp_dir().join(format!("rune-trace-landed-{name}-{}.jsonl", std::process::id())));
    rt.frame.enable_trace_channels(true);
    {
        let mut trace = Trace::open(&tmp.0, rt.viewport, 60.0, 1.0);
        for n in 0..frames {
            step(rt, n);
            rt.frame(1.0 / 60.0);
            trace.frame(rt, n as f64 * 1000.0 / 60.0, 0.0);
        }
    }
    std::fs::read_to_string(&tmp.0).unwrap().lines().skip(1).map(|l| serde_json::from_str(l).unwrap()).collect()
}

/// The trace id of the element keyed `key`.
fn id_of(frames: &[Value], key: &str) -> u64 {
    frames.iter().filter_map(|f| f["m"].as_array()).flatten()
        .find(|m| m["nm"].as_str().is_some_and(|nm| nm.ends_with(key)))
        .and_then(|m| m["id"].as_u64())
        .unwrap_or_else(|| panic!("{key} is traced"))
}

/// Element `id`'s intent bits and y on each frame, carried over the frames it didn't change.
fn intents(frames: &[Value], id: u64) -> Vec<Option<(u32, f64)>> {
    let mut now = None;
    frames.iter().map(|f| {
        for row in f["e"].as_array().into_iter().flatten().filter(|r| r[0].as_u64() == Some(id)) {
            now = Some(((row[7].as_u64().unwrap() >> 8) as u32, row[2].as_f64().unwrap()));
        }
        if f["g"].as_array().is_some_and(|g| g.iter().any(|g| g.as_u64() == Some(id))) {
            now = None;
        }
        now
    }).collect()
}

/// The intent bits of the cut `id` went with on each frame, if it went with one.
fn cuts(frames: &[Value], id: u64) -> Vec<Option<u32>> {
    frames.iter().map(|f| {
        f["ai"].as_array().into_iter().flatten().find(|c| c[0].as_u64() == Some(id)).map(|c| c[5].as_u64().unwrap() as u32)
    }).collect()
}

const FLIP: usize = 5;

#[test]
fn rows_inside_instant_changes_mark_the_frame_they_jump_on_only() {
    fn view(flipped: &bool, _: &mut Cx<bool>) -> El {
        let rows = if *flipped { ["row-b", "row-a"] } else { ["row-a", "row-b"] };
        crate::col().key("list").size(200.0, 200.0).instant_changes()
            .children(rows.map(|k| crate::el().key(k).w(200.0).h(40.0)))
            .child(crate::el().key("dot").animated_changes().absolute(if *flipped { 100.0 } else { 0.0 }, 150.0).size(10.0, 10.0))
    }
    let mut rt = Runtime::new(false, view, (200.0, 200.0), Env { scale: 1.0, system_dark: true });
    let frames = traced(&mut rt, "instant", 30, |rt, n| if n == FLIP { rt.update(|s, tx| { *s = true; tx.animated(); }) });
    let a = intents(&frames, id_of(&frames, "row-a"));
    assert_eq!(a[FLIP - 1], Some((0, 0.0)));
    assert_eq!(a[FLIP], Some((I::POSITION, 40.0)), "the jump is declared on its frame");
    assert_eq!(a[FLIP + 1], Some((0, 40.0)), "and only there");
    let dot = intents(&frames, id_of(&frames, "dot"));
    assert!(dot.iter().all(|d| d.is_some_and(|(bits, _)| bits == 0)), "a spring under animated_changes declares nothing: {dot:?}");
}

#[test]
fn rows_an_instant_changes_list_gains_and_loses_mark_their_cut() {
    fn view(more: &bool, _: &mut Cx<bool>) -> El {
        let row = |k: &'static str| crate::el().key(k).w(200.0).h(40.0);
        let list = crate::col().key("list").size(200.0, 200.0).instant_changes().child(row("stays"));
        if *more { list.child(row("comes")) } else { list.child(row("goes")) }
    }
    let mut rt = Runtime::new(false, view, (200.0, 200.0), Env { scale: 1.0, system_dark: true });
    let frames = traced(&mut rt, "gains", 12, |rt, n| if n == FLIP { rt.update(|s, tx| { *s = true; tx.animated(); }) });
    let comes = intents(&frames, id_of(&frames, "comes"));
    assert_eq!(comes[FLIP].map(|c| c.0), Some(I::TRANSITION | I::OPACITY), "it shows whole at once");
    assert_eq!(comes[FLIP + 1].map(|c| c.0), Some(0));
    let goes = cuts(&frames, id_of(&frames, "goes"));
    assert_eq!(goes[FLIP], Some(I::TRANSITION | I::OPACITY), "it goes at once, a cut at its last place");
}

#[test]
fn motion_intent_steps_and_cuts_hold_while_declared() {
    fn view(_: &(), _: &mut Cx<()>) -> El {
        crate::col().key("root").size(200.0, 200.0)
            .child(crate::el().key("ticker").size(40.0, 20.0).motion_intent(MotionIntent::STEP))
            .child(crate::el().key("swap").size(40.0, 20.0).motion_intent(MotionIntent::CUT | MotionIntent::OVERSHOOT))
            .child(crate::el().key("plain").size(40.0, 20.0))
    }
    let mut rt = Runtime::new((), view, (200.0, 200.0), Env { scale: 1.0, system_dark: true });
    let frames = traced(&mut rt, "intent", 3, |_, _| {});
    let bits = |key| intents(&frames, id_of(&frames, key))[2].unwrap().0;
    assert_eq!(bits("ticker"), I::POSITION | I::SIZE);
    assert_eq!(bits("swap"), I::TRANSITION | I::OPACITY);
    assert_eq!(bits("plain"), 0);
}

#[test]
fn landings_nobody_would_see_mark_their_frame() {
    #[derive(Default)]
    struct S { moved: bool }
    fn view(s: &S, _: &mut Cx<S>) -> El {
        let mut root = crate::col().key("root").size(200.0, 200.0)
            .child(crate::el().key("far").absolute(0.0, if s.moved { 500.0 } else { 400.0 }).size(40.0, 20.0))
            .child(crate::el().key("near").absolute(if s.moved { 100.0 } else { 0.0 }, 20.0).size(40.0, 20.0));
        root = if s.moved {
            root.child(crate::el().key("late").absolute(0.0, 600.0).size(40.0, 20.0))
        } else {
            root.child(crate::el().key("away").absolute(0.0, 450.0).size(40.0, 20.0))
        };
        root
    }
    let mut rt = Runtime::new(S::default(), view, (200.0, 200.0), Env { scale: 1.0, system_dark: true });
    let frames = traced(&mut rt, "unseen", 40, |rt, n| if n == FLIP { rt.update(|s, tx| { s.moved = true; tx.animated(); }) });
    let far = intents(&frames, id_of(&frames, "far"));
    assert_eq!(far[FLIP], Some((I::POSITION, 500.0)), "out of sight, it lands, and says so");
    assert_eq!(far[FLIP + 1], Some((0, 500.0)));
    let late = intents(&frames, id_of(&frames, "late"));
    assert_eq!(late[FLIP].map(|l| l.0), Some(I::TRANSITION | I::OPACITY), "it enters out of sight, whole");
    assert_eq!(cuts(&frames, id_of(&frames, "away"))[FLIP], Some(I::TRANSITION | I::OPACITY), "it leaves where it drew nothing");
    let near = intents(&frames, id_of(&frames, "near"));
    assert!(near.iter().all(|n| n.is_some_and(|(bits, _)| bits == 0)), "a move in sight springs and declares nothing: {near:?}");
}
