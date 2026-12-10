//! Hover tracks start on the frame the pointer arrives, whether or not the app builds on it.
use super::*;
use crate::{col, el};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Build {
    /// No `on_hover`: nothing builds on the pointer's frame.
    None,
    /// `on_hover` changes state the view doesn't show: the build keeps every element.
    Same,
    /// `on_hover` shows a caption: the build adds an element to the tile.
    Adds,
}

struct S {
    build: Build,
    hovers: u32,
    caption: bool,
}

fn view(s: &S, _: &mut Cx<S>) -> El {
    let mut tile = col()
        .key("tile")
        .size(100.0, 100.0)
        .fill(Color::WHITE)
        .hover_group()
        .hover_scale(1.1)
        .child(el().key("light").size(20.0, 20.0).fill(Color::BLACK).group_opacity(0.0, 1.0));
    if s.build != Build::None {
        tile = tile.on_hover(|s: &mut S| match s.build {
            Build::Adds => s.caption = true,
            _ => s.hovers += 1,
        });
    }
    if s.caption {
        tile = tile.child(el().key("caption").size(60.0, 10.0).fill(Color::BLACK));
    }
    col().w_full().h_full().padding(20.0).child(tile)
}

/// What the last frame painted: the tile's drawn rect and its light's opacity.
fn painted(rt: &Runtime<S>) -> ([f32; 4], f32) {
    let at = |k: &str| rt.tree.nodes.iter().position(|n| n.named(k)).unwrap_or_else(|| panic!("{k} mounted"));
    (rt.paint.drawn[at("tile")], rt.paint.inh_scratch[at("light")].opacity)
}

fn hover_tile(build: Build) -> (Runtime<S>, u64, Vec<([f32; 4], f32)>) {
    let mut rt = Runtime::new(S { build, hovers: 0, caption: false }, view, (300.0, 300.0), Env::new(true, 1.0));
    rt.set_system_reduced_motion(false);
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);
    let commits = rt.stats.commits;
    rt.pointer_move(70.0, 70.0);
    let frames = (0..8).map(|_| { rt.frame(1.0 / 60.0); painted(&rt) }).collect();
    (rt, commits, frames)
}

#[test]
fn hover_tracks_start_on_the_pointers_frame_when_the_app_builds_on_it() {
    let (_, _, want) = hover_tile(Build::None);
    assert!(want[0].0[2] > 100.5, "with no build the tile starts growing on the pointer's frame: {:?}", want[0]);
    assert!(want[0].1 > 0.99, "and its light shows: {:?}", want[0]);
    for build in [Build::Same, Build::Adds] {
        let (rt, commits, got) = hover_tile(build);
        assert!(rt.stats.commits > commits, "{build:?}: the hover handler built");
        assert_eq!(rt.tree.nodes.iter().any(|n| n.named("caption")), build == Build::Adds);
        assert_eq!(got, want, "{build:?}: the tile's hover starts on the pointer's frame");
    }
}

#[test]
fn a_build_that_turns_the_hovered_element_inert_keeps_it_unlit() {
    struct T {
        inert: bool,
    }
    fn view(s: &T, _: &mut Cx<T>) -> El {
        let tile = col()
            .key("tile")
            .size(100.0, 100.0)
            .fill(Color::WHITE)
            .hover_scale(1.1)
            .on_hover(|s: &mut T| s.inert = true);
        let tile = if s.inert { tile.inert() } else { tile };
        let mut root = col().w_full().h_full().padding(20.0).child(tile);
        if s.inert {
            root = root.child(el().key("note").size(10.0, 10.0).fill(Color::BLACK));
        }
        root
    }
    let mut rt = Runtime::new(T { inert: false }, view, (300.0, 300.0), Env::new(true, 1.0));
    rt.set_system_reduced_motion(false);
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);
    rt.pointer_move(70.0, 70.0);
    for f in 0..4 {
        rt.frame(1.0 / 60.0);
        let at = rt.tree.nodes.iter().position(|n| n.named("tile")).expect("tile");
        assert_eq!(rt.paint.drawn[at][2], 100.0, "frame {f}: an element the build turned inert never grows");
    }
}
