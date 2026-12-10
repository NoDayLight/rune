//! `El::exit_delay`: a removed row holds whole where it was, takes no clicks while it waits,
//! then leaves, and a staggered list leaves in order.
use super::*;
use crate::color::Color;
use crate::{Stagger, Transition};

const DT: f64 = 1.0 / 120.0;
const WAIT: f32 = 0.2;

#[derive(Default)]
struct List {
    rows: usize,
    /// One row left out by index rather than from the end.
    without: Option<usize>,
    stagger: bool,
    hold_layout: bool,
    presses: u32,
}

fn list(s: &List, _: &mut Cx<List>) -> El {
    let stagger = Stagger::new(0.05);
    let rows = (0..s.rows).filter(|&i| s.without != Some(i)).map(|i| {
        let leave = Transition::offset(0.0, -8.0).combined(Transition::opacity());
        el().key(format!("row{i}")).w(200.0).h(40.0).fill(Color::WHITE)
            .transition(if s.hold_layout { leave.hold_layout() } else { leave })
            .exit_delay(if s.stagger { stagger.delay(i, 4) } else { WAIT })
            .on_press(|s: &mut List| s.presses += 1)
    });
    col().key("list").w(200.0).h(300.0).children(rows)
}

fn row(rt: &Runtime<List>, i: usize) -> Option<crate::ElementInfo> {
    let key = format!("row{i}");
    rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key.as_str()))
}

fn runtime(s: List) -> Runtime<List> {
    let mut rt = Runtime::new(s, list, (200.0, 300.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.frame(1.0);
    rt
}

fn drop_rows(rt: &mut Runtime<List>, rows: usize) {
    rt.update(|s, tx| {
        s.rows = rows;
        tx.animated();
    });
    rt.frame(DT);
}

#[test]
fn a_removed_row_holds_whole_where_it_was_and_takes_no_clicks_then_leaves() {
    let mut rt = runtime(List { rows: 2, ..List::default() });
    drop_rows(&mut rt, 1);
    let mut t = DT;
    while t < f64::from(WAIT) - DT {
        let r = row(&rt, 1).expect("still drawn while it waits");
        assert!(r.exiting, "t={t}: it is leaving");
        assert_eq!((r.opacity, r.rect), (1.0, [0.0, 40.0, 200.0, 40.0]), "t={t}: whole, where it was");
        t += DT;
        rt.frame(DT);
    }
    rt.pointer_down(100.0, 60.0);
    rt.pointer_up(100.0, 60.0);
    rt.frame(0.0);
    assert_eq!(rt.state.presses, 0, "a row that is leaving takes no clicks");
    for _ in 0..12 {
        rt.frame(DT);
    }
    assert!(row(&rt, 1).is_some_and(|r| r.opacity < 1.0), "then it plays its exit");
    rt.frame(1.0);
    assert!(row(&rt, 1).is_none(), "and goes");
}

#[test]
fn a_staggered_list_leaves_top_to_bottom() {
    let mut rt = runtime(List { rows: 4, stagger: true, ..List::default() });
    drop_rows(&mut rt, 0);
    let mut starts: [Option<usize>; 4] = [None; 4];
    for k in 1..=120 {
        for (i, start) in starts.iter_mut().enumerate() {
            if start.is_none() && row(&rt, i).is_none_or(|r| r.opacity < 1.0) {
                *start = Some(k);
            }
        }
        rt.frame(DT);
    }
    let starts = starts.map(|s| s.expect("every row leaves"));
    for (i, w) in starts.windows(2).enumerate() {
        assert!((w[1] - w[0]).abs_diff(6) <= 1, "row {} leaves 50 ms (6 frames) after row {i}: {starts:?}", i + 1);
    }
}

#[test]
fn coming_back_while_it_waits_keeps_it_as_it_was() {
    let mut rt = runtime(List { rows: 2, ..List::default() });
    drop_rows(&mut rt, 1);
    rt.frame(0.05);
    drop_rows(&mut rt, 2);
    for _ in 0..60 {
        let r = row(&rt, 1).expect("it stays");
        assert_eq!((r.opacity, r.exiting), (1.0, false));
        rt.frame(DT);
    }
    rt.pointer_down(100.0, 60.0);
    rt.pointer_up(100.0, 60.0);
    rt.frame(0.0);
    assert_eq!(rt.state.presses, 1, "and takes clicks again");
}

#[test]
fn an_exit_nobody_would_see_ignores_the_delay() {
    let mut rt = runtime(List { rows: 2, ..List::default() });
    rt.update(|s, tx| {
        s.rows = 1;
        tx.instant();
    });
    rt.frame(DT);
    assert!(row(&rt, 1).is_none(), "an instant removal ends at once");

    let mut rt = runtime(List { rows: 2, ..List::default() });
    drop_rows(&mut rt, 1);
    rt.settle_all();
    rt.frame(DT);
    assert!(row(&rt, 1).is_none(), "settling ends one still waiting");
}

#[test]
fn a_held_slot_pops_rather_than_squash_a_row_still_whole() {
    let mut rt = runtime(List { rows: 3, hold_layout: true, ..List::default() });
    rt.update(|s, tx| {
        s.without = Some(1);
        tx.animated();
    });
    rt.frame(DT);
    for _ in 0..12 {
        rt.frame(DT);
        let r = row(&rt, 1).expect("still drawn while it waits");
        assert_eq!((r.opacity, r.rect), (1.0, [0.0, 40.0, 200.0, 40.0]), "whole, at its full size");
    }
    assert_eq!(row(&rt, 2).unwrap().target[1], 40.0, "its sibling closes up beneath it");
}
