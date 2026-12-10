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
        core.paint.update_layer_paint_order(tree, None, &[], |_| false, sticky_of, |_| false);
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
