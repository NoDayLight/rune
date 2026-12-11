use super::*;
use crate::el::{Align, Side};
use crate::{Cx, El, Env, Runtime, col, el};

fn reference_order(
    tree: &types::TreeState,
    sticky_of: impl Fn(usize) -> bool,
) -> (Vec<usize>, Vec<usize>) {
    let n = tree.nodes.len();
    let mut first = vec![n; n + 1];
    let mut next = vec![n; n];
    let mut ranks: Vec<((i32, u8), usize)> = (0..n)
        .map(|i| {
            let nd = &tree.nodes[i];
            let place = if !tree.has_sticky {
                0
            } else if nd.above.is_some() || nd.handlers.modal.is_some() {
                2
            } else if sticky_of(i) {
                1
            } else {
                0
            };
            ((i32::from(nd.vis.paint_order), place), i)
        })
        .collect();
    ranks.sort_unstable();
    for &(_, i) in ranks.iter().rev() {
        let parent = tree.nodes[i].parent().map_or(0, |p| p + 1);
        next[i] = first[parent];
        first[parent] = i;
    }
    (first, next)
}

#[test]
fn update_layer_paint_order_matches_full_sort_across_ranks_and_sticky() {
    fn view(_: &(), _: &mut Cx<()>) -> El {
        let group_a = col().key("a").size(100.0, 100.0).children([
            el().key("a-z0").size(10.0, 10.0),
            el().key("a-pos").size(10.0, 10.0).paint_order(5),
            el().key("a-neg-min").size(10.0, 10.0).paint_order(i16::MIN),
            el().key("a-sticky-1").size(10.0, 10.0).sticky_top(0.0),
            el().key("a-z1").size(10.0, 10.0),
            el().key("a-neg-sticky").size(10.0, 10.0).paint_order(-1).sticky_top(0.0),
            el().key("a-neg-tie-1").size(10.0, 10.0).paint_order(-1),
            el().key("a-neg-tie-2").size(10.0, 10.0).paint_order(-1),
            el().key("a-above-neg")
                .size(10.0, 10.0)
                .paint_order(-1)
                .anchored("a-z0", Side::Bottom, Align::Start, 0.0),
            el().key("a-modal").size(10.0, 10.0).modal(false, |_: &mut ()| {}),
            el().key("a-sticky-2").size(10.0, 10.0).sticky_top(4.0),
            el().key("a-pos-max").size(10.0, 10.0).paint_order(i16::MAX),
            el().key("a-pos-tie").size(10.0, 10.0).paint_order(5),
            el().key("a-z2").size(10.0, 10.0),
        ]);
        let group_b = col().key("b").size(100.0, 100.0).children(
            (0..64).map(|k| el().key(format!("b-{k}")).size(4.0, 4.0)),
        );
        col().w_full().h_full().children([group_a, group_b])
    }

    let mut rt = Runtime::new((), view, (300.0, 300.0), Env::new(true, 1.0));
    rt.frame(0.0);

    let check_case = |rt: &mut Runtime<()>, label: &str| {
        let core = rt.core_mut();
        let tree = &core.tree;
        let sticky_of = |i: usize| tree.nodes[i].sticky.as_deref().is_some_and(crate::el::Sticky::has_edge);
        let (exp_first, exp_next) = reference_order(tree, sticky_of);
        core.paint.update_layer_paint_order(tree, None, &[], |_| false, sticky_of, |_| false, false);
        assert_eq!(core.paint.order_first, exp_first, "{label}: order_first mismatch");
        assert_eq!(core.paint.order_next, exp_next, "{label}: order_next mismatch");
    };

    // Mixed negative, zero, positive paint_order + sticky + anchored + modal.
    check_case(&mut rt, "mixed-sticky-and-paint-order");
    let non_zero_count = rt.core().paint.order_ranks.len();
    assert!(
        non_zero_count < 16 && rt.core().tree.nodes.len() > 75,
        "only non-default-rank nodes should enter order_ranks (got {non_zero_count} of {})",
        rt.core().tree.nodes.len(),
    );

    // Same tree with `has_sticky = false` (paint_order only).
    rt.core_mut().tree.has_sticky = false;
    check_case(&mut rt, "paint-order-only");

    // All-zero ranks even when `has_paint_order = true`.
    for n in &mut rt.core_mut().tree.nodes {
        if n.vis.paint_order != 0 {
            n.vis.cold_mut().paint_order = 0;
        }
    }
    rt.core_mut().tree.has_paint_order = true;
    check_case(&mut rt, "all-zero");
    assert!(rt.core().paint.order_ranks.is_empty());

    // All-negative ranks.
    for (i, n) in rt.core_mut().tree.nodes.iter_mut().enumerate() {
        n.vis.cold_mut().paint_order = -((i % 5) as i16 + 1);
    }
    check_case(&mut rt, "all-negative");

    // All-positive ranks.
    for (i, n) in rt.core_mut().tree.nodes.iter_mut().enumerate() {
        n.vis.cold_mut().paint_order = (i % 5) as i16 + 1;
    }
    check_case(&mut rt, "all-positive");

    // Empty tree with both flags enabled.
    rt.core_mut().tree.nodes.clear();
    rt.core_mut().tree.has_paint_order = true;
    rt.core_mut().tree.has_sticky = true;
    rt.core_mut().tree.has_above = false;
    rt.core_mut().tree.has_raise = false;
    check_case(&mut rt, "empty");
    assert_eq!(rt.core().paint.order_first, vec![0]);
    assert!(rt.core().paint.order_next.is_empty());
    assert!(rt.core().paint.layer_paint_order().is_empty());
}

/// Three overlapping panes, white, red and blue in tree order, each fading out when it
/// leaves.
fn panes(gone: &Option<usize>, _: &mut Cx<Option<usize>>) -> El {
    let fills = [crate::Color::WHITE, crate::Color { r: 0.9, g: 0.1, b: 0.1, a: 1.0 }, crate::Color { r: 0.1, g: 0.1, b: 0.9, a: 1.0 }];
    col().size(100.0, 100.0).children((0..3).filter(|k| Some(*k) != *gone).map(|k| {
        el().key(format!("pane-{k}")).absolute(k as f32 * 20.0, k as f32 * 20.0).size(60.0, 60.0).fill(fills[k])
            .transition(crate::Transition::opacity())
    }))
}

/// Where each pane's quad comes in the frame's instances: white, red, blue.
fn pane_quads(rt: &Runtime<Option<usize>>) -> [Option<usize>; 3] {
    let at = |want: fn(&[f32; 4]) -> bool| rt.instances.iter().position(|q| q.params[1] == crate::render::KIND_RECT && want(&q.fill));
    [
        at(|f| f[0] > 0.5 && f[1] > 0.5 && f[2] > 0.5),
        at(|f| f[0] > f[1] + 0.3 && f[0] > f[2] + 0.3),
        at(|f| f[2] > f[0] + 0.3 && f[2] > f[1] + 0.3),
    ]
}

fn leaving(gone: usize) -> Runtime<Option<usize>> {
    let mut rt = Runtime::new(None, panes, (100.0, 100.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.update(move |s, _| *s = Some(gone));
    rt.frame(1.0 / 120.0);
    rt.frame(1.0 / 120.0);
    assert!(rt.core().scene.exiting().len() == 1, "pane {gone} is playing its exit");
    rt
}

/// A leaving element paints where it stood: under the sibling that came after it, not over it.
#[test]
fn a_leaving_element_keeps_its_place_under_the_siblings_after_it() {
    let rt = leaving(1);
    let [white, red, blue] = pane_quads(&rt);
    let (white, red, blue) = (white.expect("white"), red.expect("red, fading"), blue.expect("blue"));
    assert!(white < red && red < blue, "red paints between white and blue while it fades: {white} {red} {blue}");
}

/// The last sibling leaving still paints last.
#[test]
fn a_leaving_last_sibling_still_paints_last() {
    let rt = leaving(2);
    let [white, red, blue] = pane_quads(&rt);
    let (white, red, blue) = (white.expect("white"), red.expect("red"), blue.expect("blue, fading"));
    assert!(white < red && red < blue, "blue still paints over both: {white} {red} {blue}");
}

/// A sibling ranked below the rest by `El::paint_order` stays under a leaving one.
#[test]
fn a_leaving_element_moves_only_among_siblings_of_its_rank() {
    fn ranked(gone: &Option<usize>, _: &mut Cx<Option<usize>>) -> El {
        let fills = [crate::Color::WHITE, crate::Color { r: 0.9, g: 0.1, b: 0.1, a: 1.0 }, crate::Color { r: 0.1, g: 0.1, b: 0.9, a: 1.0 }];
        col().size(100.0, 100.0).children((0..3).filter(|k| Some(*k) != *gone).map(|k| {
            let e = el().key(format!("pane-{k}")).absolute(k as f32 * 20.0, k as f32 * 20.0).size(60.0, 60.0).fill(fills[k])
                .transition(crate::Transition::opacity());
            if k == 2 { e.paint_order(-1) } else { e }
        }))
    }
    let mut rt = Runtime::new(None, ranked, (100.0, 100.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.update(|s, _| *s = Some(1));
    rt.frame(1.0 / 120.0);
    rt.frame(1.0 / 120.0);
    let [white, red, blue] = pane_quads(&rt);
    let (white, red, blue) = (white.expect("white"), red.expect("red, fading"), blue.expect("blue"));
    assert!(blue < white && white < red, "blue stays under both, and red over white: {blue} {white} {red}");
}

const RED: crate::Color = crate::Color { r: 0.9, g: 0.1, b: 0.1, a: 1.0 };
const GREEN: crate::Color = crate::Color { r: 0.1, g: 0.8, b: 0.1, a: 1.0 };
const BLUE: crate::Color = crate::Color { r: 0.1, g: 0.1, b: 0.9, a: 1.0 };
const YELLOW: crate::Color = crate::Color { r: 0.9, g: 0.9, b: 0.1, a: 1.0 };

/// A quad's colour without its alpha: fills are premultiplied, and a fading one's alpha falls.
fn straight(f: &[f32; 4]) -> [f32; 3] {
    let a = f[3].max(1e-4);
    [f[0] / a, f[1] / a, f[2] / a]
}
fn is_white(f: &[f32; 4]) -> bool { let [r, g, b] = straight(f); r > 0.5 && g > 0.5 && b > 0.5 }
fn is_red(f: &[f32; 4]) -> bool { let [r, g, b] = straight(f); r > g + 0.3 && r > b + 0.3 }
fn is_green(f: &[f32; 4]) -> bool { let [r, g, b] = straight(f); g > r + 0.3 && g > b + 0.3 }
fn is_blue(f: &[f32; 4]) -> bool { let [r, g, b] = straight(f); b > r + 0.3 && b > g + 0.3 }
fn is_yellow(f: &[f32; 4]) -> bool { let [r, g, b] = straight(f); r > b + 0.3 && g > b + 0.3 }

/// Where the first rect quad whose fill `hue` picks comes in the frame's instances.
fn quad_of<S: 'static>(rt: &Runtime<S>, hue: fn(&[f32; 4]) -> bool) -> Option<usize> {
    rt.instances.iter().position(|q| q.params[1] == crate::render::KIND_RECT && hue(&q.fill))
}

/// The last child of the first of two overlapping cards, fading out, stays inside its card:
/// it has no sibling after it to stand before, and still paints under the second card.
#[test]
fn a_leaving_last_child_paints_under_its_parents_later_siblings() {
    fn cards(gone: &bool, _: &mut Cx<bool>) -> El {
        let first = el().key("card-0").absolute(0.0, 0.0).size(60.0, 60.0).fill(crate::Color::WHITE)
            .child(el().key("tag").size(10.0, 10.0).fill(GREEN))
            .children((!*gone).then(|| el().key("light").absolute(30.0, 30.0).size(30.0, 30.0).fill(RED).transition(crate::Transition::opacity())));
        col().size(100.0, 100.0).child(first).child(el().key("card-1").absolute(20.0, 20.0).size(60.0, 60.0).fill(BLUE))
    }
    let mut rt = Runtime::new(false, cards, (100.0, 100.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.update(|s, _| *s = true);
    rt.frame(1.0 / 120.0);
    rt.frame(1.0 / 120.0);
    assert_eq!(rt.core().scene.exiting().len(), 1, "the light is playing its exit");
    let (light, second) = (quad_of(&rt, is_red).expect("the light, fading"), quad_of(&rt, is_blue).expect("the second card"));
    assert!(light < second, "the light paints inside the first card, under the second: {light} {second}");
}

#[derive(Default)]
struct Row { gone: [bool; 4], slow_first: bool }

/// Four overlapping children `a, e, s, d` (white, red, green, blue), each fading out when it
/// leaves; `e`'s exit is long when `slow_first` is set.
fn row(s: &Row, _: &mut Cx<Row>) -> El {
    let fills = [crate::Color::WHITE, RED, GREEN, BLUE];
    col().size(100.0, 100.0).children((0..4).filter(|&k| !s.gone[k]).map(|k| {
        let fade = if k == 1 && s.slow_first {
            crate::Transition::opacity().springs(rune_motion::SpringPair { enter: rune_motion::Spring::new(1.2, 0.0), exit: rune_motion::Spring::new(1.2, 0.0) })
        } else {
            crate::Transition::opacity()
        };
        el().key(format!("child-{k}")).absolute(k as f32 * 10.0, k as f32 * 10.0).size(60.0, 60.0).fill(fills[k]).transition(fade)
    }))
}

/// `a, e, s, d`: `e` leaves bound for `s`; `s` then leaves mid-exit bound for `d`.
fn two_leaving(slow_first: bool) -> Runtime<Row> {
    let mut rt = Runtime::new(Row { slow_first, ..Row::default() }, row, (100.0, 100.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.update(|s, _| s.gone[1] = true);
    rt.frame(1.0 / 120.0);
    rt.frame(1.0 / 120.0);
    rt.update(|s, _| s.gone[2] = true);
    rt.frame(1.0 / 120.0);
    rt.frame(1.0 / 120.0);
    assert_eq!(rt.core().scene.exiting().len(), 2, "e and s are both playing their exits");
    rt
}

/// Two leaving neighbours keep their order and their place: `e` stays before `s`, and both
/// before `d`, though `e`'s slot left the tree's order after it.
#[test]
fn two_leaving_neighbours_keep_their_order_before_the_sibling_after_them() {
    let mut rt = two_leaving(false);
    let at = |rt: &Runtime<Row>| [is_white as fn(&[f32; 4]) -> bool, is_red, is_green, is_blue].map(|c| quad_of(rt, c));
    let [a, e, s, d] = at(&rt).map(|q| q.expect("all four draw"));
    assert!(a < e && e < s && s < d, "a, e, s, d while both fade: {a} {e} {s} {d}");
    // `e` left first and finishes first; once it is pruned and the tree re-indexed, `s` keeps
    // its place.
    for _ in 0..240 {
        rt.frame(1.0 / 120.0);
        if rt.core().scene.exiting().len() == 1 { break; }
    }
    assert_eq!(rt.core().scene.exiting().len(), 1, "e has finished its exit");
    rt.frame(1.0 / 120.0);
    let [a, e, s, d] = at(&rt);
    assert_eq!(e, None, "e is gone");
    let (a, s, d) = (a.expect("a"), s.expect("s, fading"), d.expect("d"));
    assert!(a < s && s < d, "s keeps its place after the prune: {a} {s} {d}");
}

/// When the slot a leaving node is bound for finishes its own exit first, the node takes that
/// slot's: `e` (slow) stays before `d` once `s` (fast) is pruned.
#[test]
fn a_leaving_node_takes_its_slots_slot_when_that_one_is_pruned() {
    let mut rt = two_leaving(true);
    for _ in 0..240 {
        rt.frame(1.0 / 120.0);
        if quad_of(&rt, is_green).is_none() && rt.core().scene.exiting().len() == 1 { break; }
    }
    assert_eq!(rt.core().scene.exiting().len(), 1, "s has finished its exit, e still plays its slow one");
    rt.frame(1.0 / 120.0);
    let (a, e, d) = (quad_of(&rt, is_white).expect("a"), quad_of(&rt, is_red).expect("e, fading"), quad_of(&rt, is_blue).expect("d"));
    assert!(a < e && e < d, "e stays between a and d: {a} {e} {d}");
}

/// A sticky header and an anchored overlay over a leaving row still paint above it: the row
/// moves only among the rows of its rank. Scrolled to its end, the list's header sticks over row 1
/// and the overlay hangs over row 3, its last.
#[test]
fn a_sticky_header_and_an_anchored_overlay_stay_over_a_leaving_row() {
    /// The row that leaves, drawn red, and whether it has gone.
    fn list(s: &(usize, bool), _: &mut Cx<(usize, bool)>) -> El {
        let rows = (0..4).filter(|&k| !(s.1 && k == s.0)).map(|k| {
            el().key(format!("row-{k}")).w_full().h(30.0).fill(if k == s.0 { RED } else { crate::Color::WHITE }).transition(crate::Transition::opacity())
        });
        let scroll = col().key("list").size(100.0, 80.0).scroll(crate::ScrollSpec { stick_bottom: false })
            .child(el().key("header").w_full().h(20.0).fill(GREEN).sticky_top(0.0))
            .children(rows);
        col().size(100.0, 100.0).child(scroll)
            .child(el().key("pop").size(40.0, 20.0).fill(YELLOW).anchored("row-2", Side::Bottom, Align::Start, 0.0))
    }
    for row in [1, 3] {
        let mut rt = Runtime::new((row, false), list, (100.0, 100.0), Env::new(true, 1.0));
        rt.frame(0.0);
        rt.update(|_, tx| {
            tx.instant();
            tx.scroll_to("list", 0.0, 60.0);
        });
        rt.frame(1.0 / 120.0);
        rt.update(|s, _| s.1 = true);
        rt.frame(1.0 / 120.0);
        rt.frame(1.0 / 120.0);
        assert_eq!(rt.core().scene.exiting().len(), 1, "row {row} is playing its exit");
        let leaving = rt.instances.iter().enumerate().filter(|(_, q)| q.params[1] == crate::render::KIND_RECT && is_red(&q.fill)).map(|(k, _)| k).collect::<Vec<_>>();
        assert!(!leaving.is_empty(), "row {row} draws as it leaves");
        let (header, pop) = (quad_of(&rt, is_green).expect("header"), quad_of(&rt, is_yellow).expect("overlay"));
        assert!(leaving.iter().all(|&k| k < header && k < pop), "row {row} paints under the header {header} and the overlay {pop}: {leaving:?}");
    }
}
