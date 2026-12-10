use super::*;
use crate::{Color, Key, Mods, ScrollSpec};

#[derive(Default)]
struct Viewer {
    open: bool,
    glide: u32,
}

/// A tile in a list scrolled out of its first rows, or open over it, outside the scroll.
fn view(s: &Viewer, _: &mut Cx<Viewer>) -> El {
    let tile = |size: f32| el().key("tile").matched("tile").size(size, size).fill(Color::WHITE);
    let slot = if s.open { el().key("held").size(40.0, 40.0) } else { tile(40.0) };
    let rows = col().key("rows").w_full().child(el().w_full().h(200.0)).child(slot).child(el().w_full().h(400.0));
    let list = col().key("list").size(300.0, 200.0).scroll(ScrollSpec { stick_bottom: false }).child(rows);
    let root = col().size(300.0, 200.0).child(list);
    if s.open { root.child(tile(160.0).absolute(100.0, 0.0)) } else { root }
}

fn close(s: &mut Viewer, _: &KeyEvent, _: &mut Tx) -> bool {
    s.open = false;
    true
}

#[test]
fn a_flight_home_after_an_earlier_commit_in_its_frame_starts_where_it_was_seen() {
    let mut rt = Runtime::new(Viewer::default(), view, (300.0, 200.0), Env::new(true, 1.0));
    rt.on_key = Some(close);
    rt.frame(0.0);
    rt.wheel(150.0, 100.0, -150.0);
    for _ in 0..30 { rt.frame(1.0 / 60.0); }
    assert_eq!(rt.presented("tile").expect("tile").0, [0.0, 50.0, 40.0, 40.0]);
    rt.update(|s, _| s.open = true);
    for _ in 0..120 { rt.frame(1.0 / 60.0); }
    assert_eq!(rt.presented("tile").expect("tile").0, [100.0, 0.0, 160.0, 160.0]);
    // A glide changes state each frame, so the frame commits it before routing the key that
    // closes the viewer: the flight home starts from the second commit.
    rt.update(|s, _| s.glide += 1);
    rt.key(KeyEvent { key: Key::Escape, mods: Mods::default() });
    rt.frame(1.0 / 120.0);
    let first = rt.presented("tile").expect("tile").0;
    assert!(first[0] > 90.0 && first[1] > -10.0 && first[1] < 10.0, "starts where it showed open: {first:?}");
}

struct SidebarHover {
    hovered: usize,
    scroll_y: Option<f32>,
}

fn sidebar_view(s: &SidebarHover, _: &mut Cx<SidebarHover>) -> El {
    let mut rows = col().key("sidebar-rows").w_full();
    for i in 0..100usize {
        let mut row = el()
            .key(format!("row-{i}"))
            .w_full()
            .h(33.0)
            .on_hover(move |st: &mut SidebarHover| {
                st.hovered = i;
            });
        if s.hovered == i {
            row = row.child(
                el().key(format!("fill-{i}"))
                    .matched("hover")
                    .matched_motion(crate::Spring::new(0.095, 0.0))
                    .w_full()
                    .h_full()
                    .fill(Color::WHITE),
            );
        }
        rows = rows.child(row);
    }
    let list = col()
        .key("sidebar")
        .size(240.0, 800.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .child(rows);
    col().size(240.0, 800.0).child(list)
}

#[test]
fn chained_matched_flight_rematches_between_frames_in_scrolled_view_stay_in_bounds() {
    let scroll_y = 1737.0f32;
    let start_row = 55usize;
    let row_h = 33.0f32;
    let mut rt = Runtime::new(
        SidebarHover { hovered: start_row, scroll_y: Some(scroll_y) },
        sidebar_view,
        (240.0, 800.0),
        Env::new(true, 1.0),
    );
    rt.frame(0.0);
    rt.update(|s, tx| {
        if let Some(y) = s.scroll_y.take() {
            tx.instant();
            tx.scroll_to("sidebar", 0.0, y);
        }
    });
    rt.frame(1.0 / 60.0);
    rt.frame(0.5);

    let start_y = start_row as f32 * row_h - scroll_y;
    let initial = rt.presented(&format!("fill-{start_row}")).expect("initial fill").0;
    assert!((initial[1] - start_y).abs() < 0.5, "initial fill at expected scrolled y: {initial:?} vs {start_y}");

    let mut prev_y = initial[1];
    for step in 1..=15usize {
        let row = start_row + step;
        let target_y = row as f32 * row_h - scroll_y;
        rt.pointer_move(120.0, target_y + row_h * 0.5);
        // Simulate real-window frame timing: catch_up advances scene time before input commits
        // the re-match, then dt finishes the 60 Hz frame.
        rt.frame_split(0.012, 1.0 / 60.0 - 0.012);
        let cur = rt.presented(&format!("fill-{row}")).expect("flying fill").0;
        assert!(
            cur[1] >= start_y - 4.0 && cur[1] <= target_y + 4.0,
            "step {step} (row {row}): matched fill jumped out of [{start_y}, {target_y}]: prev_y={prev_y}, cur={cur:?}"
        );
        assert!(
            (cur[1] - prev_y).abs() < row_h * 2.0,
            "step {step} (row {row}): excessive per-frame jump from {prev_y} to {}",
            cur[1]
        );
        prev_y = cur[1];
    }

    for _ in 0..120 {
        rt.frame(1.0 / 60.0);
    }
    let final_row = start_row + 15;
    let final_y = final_row as f32 * row_h - scroll_y;
    let landed = rt.presented(&format!("fill-{final_row}")).expect("landed fill").0;
    assert!((landed[1] - final_y).abs() < 0.5, "landed cleanly at row {final_row}: {landed:?} vs {final_y}");
}

const PICTURE: Color = Color { r: 0.9, g: 0.2, b: 0.1, a: 1.0 };

#[derive(Default)]
struct Grid { open: bool, soft: bool }

/// A picture in a grid that scrolls below a 60-point head and right of a 60-point sidebar, or
/// open over the whole window, outside the grid.
fn grid_view(s: &Grid, _: &mut Cx<Grid>) -> El {
    let picture = || el().key("picture").matched("picture").fill(PICTURE);
    let slot = if s.open { el().key("slot").size(80.0, 80.0) } else { picture().size(80.0, 80.0) };
    let cells = col().key("cells").w_full().child(el().w_full().h(100.0)).child(slot).child(el().w_full().h(400.0));
    let grid = col().key("grid").absolute(60.0, 60.0).size(340.0, 240.0).scroll(ScrollSpec { stick_bottom: false }).child(cells);
    let grid = if s.soft { grid.clip_fade(16.0, 16.0, 16.0, 16.0) } else { grid };
    let root = col().size(400.0, 300.0).child(grid);
    if s.open { root.child(picture().absolute(0.0, 0.0).size(400.0, 300.0)) } else { root }
}

fn is_picture(q: &crate::render::Instance) -> bool {
    q.params[1] == crate::render::KIND_RECT && q.fill[0] > q.fill[1] + 0.3 && q.fill[0] > q.fill[2] + 0.3
}

/// The picture's quad this frame, and the share of it its clip leaves showing.
fn picture_quad(rt: &Runtime<Grid>) -> ([f32; 4], [f32; 4], f32) {
    let q = rt.instances.iter().find(|q| is_picture(q)).expect("the picture draws");
    let (r, c) = (q.rect, q.clip);
    let w = ((r[0] + r[2]).min(c[2]) - r[0].max(c[0])).max(0.0);
    let h = ((r[1] + r[3]).min(c[3]) - r[1].max(c[1])).max(0.0);
    (r, c, w * h / (r[2] * r[3]).max(1e-3))
}

fn opened() -> Runtime<Grid> { opened_in(Grid::default()) }

fn opened_in(grid: Grid) -> Runtime<Grid> {
    let mut rt = Runtime::new(grid, grid_view, (400.0, 300.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.wheel(200.0, 150.0, -60.0);
    for _ in 0..30 { rt.frame(1.0 / 60.0); }
    rt.update(|s, _| s.open = true);
    for _ in 0..120 { rt.frame(1.0 / 60.0); }
    assert_eq!(picture_quad(&rt).2, 1.0, "open, the picture shows whole");
    rt
}

/// Flying back into the scrolled grid, the picture starts as it was seen, whole over the head
/// and sidebar, and its clip closes on the grid's as it lands: nothing it showed is cut away
/// on the first frame, and the last frame is the resting one.
#[test]
fn a_flight_into_a_clipped_grid_starts_whole_and_lands_in_the_grids_clip() {
    let mut rt = opened();
    rt.update(|s, _| s.open = false);
    rt.frame(1.0 / 120.0);
    let (rect, clip, shown) = picture_quad(&rt);
    assert!(rect[0] < 30.0 && rect[1] < 30.0, "the first frame is still near where it was open: {rect:?}");
    assert!(shown > 0.97, "the first frame shows it whole, not cut by the grid: {shown} of {rect:?} in {clip:?}");
    let mut last = clip;
    for _ in 0..240 {
        if !rt.frame(1.0 / 120.0) { break; }
        let (_, clip, _) = picture_quad(&rt);
        for e in 0..2 { assert!(clip[e] >= last[e] - 0.01, "the clip closes in, never back: {last:?} -> {clip:?}"); }
        for e in 2..4 { assert!(clip[e] <= last[e] + 0.01, "the clip closes in, never back: {last:?} -> {clip:?}"); }
        last = clip;
    }
    let (rect, clip, _) = picture_quad(&rt);
    assert_eq!(rect, [60.0, 100.0, 80.0, 80.0], "landed in its cell");
    let grid = [60.0, 60.0, 400.0, 300.0];
    assert!((0..4).all(|e| (clip[e] - grid[e]).abs() < 0.5), "inside the grid's clip, as a resting picture there: {clip:?}");
}

/// A flight inside one clip keeps it the whole way: the grid's clip is the source's and the
/// destination's, so nothing changes for it.
#[test]
fn a_flight_within_one_clipped_viewport_keeps_its_clip() {
    #[derive(Default)]
    struct Moved { second: bool }
    fn moved_view(s: &Moved, _: &mut Cx<Moved>) -> El {
        let picture = || el().key("picture").matched("picture").size(80.0, 80.0).fill(PICTURE);
        let (a, b) = if s.second { (el().size(80.0, 80.0), picture()) } else { (picture(), el().size(80.0, 80.0)) };
        let cells = col().key("cells").w_full().gap(40.0).child(a).child(b).child(el().w_full().h(400.0));
        let grid = col().key("grid").absolute(60.0, 60.0).size(340.0, 240.0).scroll(ScrollSpec { stick_bottom: false }).child(cells);
        col().size(400.0, 300.0).child(grid)
    }
    let mut rt = Runtime::new(Moved::default(), moved_view, (400.0, 300.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.frame(1.0 / 120.0);
    let rest = rt.instances.iter().find(|q| is_picture(q)).expect("draws").clip;
    rt.update(|s, _| s.second = true);
    let mut frames = 0;
    for _ in 0..240 {
        let going = rt.frame(1.0 / 120.0);
        let q = rt.instances.iter().find(|q| is_picture(q)).expect("draws");
        assert_eq!(q.clip, rest, "frame {frames}: the grid's clip throughout");
        frames += 1;
        if !going { break; }
    }
    assert!(frames > 5, "it flew");
}

/// The picture's soft-edge widths this frame, left, top, right, bottom.
fn picture_fade(rt: &Runtime<Grid>) -> [f32; 4] {
    crate::render::unpack_fade(rt.instances.iter().find(|q| is_picture(q)).expect("the picture draws").fade).0.map(f32::abs)
}

/// Flying back into a grid with soft edges, the picture starts as it was seen, with hard edges
/// at the window's, and the grid's 16-point fade grows in as the clip closes on the grid: no
/// transparent band at the window's edges on the first frame, none riding the closing clip.
#[test]
fn a_flight_into_a_soft_edged_grid_starts_without_its_fade_and_lands_in_it() {
    let mut rt = opened_in(Grid { soft: true, ..Grid::default() });
    assert_eq!(picture_fade(&rt), [0.0; 4], "open over the window, it has no soft edges");
    rt.update(|s, _| s.open = false);
    rt.frame(1.0 / 120.0);
    let first = picture_fade(&rt);
    assert!(first.iter().all(|&w| w < 3.0), "the first frame shows no band of the grid's fade: {first:?}");
    let mut last = first;
    for _ in 0..240 {
        if !rt.frame(1.0 / 120.0) { break; }
        let fade = picture_fade(&rt);
        assert!((0..4).all(|e| fade[e] >= last[e] - 0.05), "the fade only grows in: {last:?} -> {fade:?}");
        last = fade;
    }
    let (rect, _, _) = picture_quad(&rt);
    assert_eq!(rect, [60.0, 100.0, 80.0, 80.0], "landed in its cell");
    let rest = rt.instances.iter().find(|q| is_picture(q)).expect("draws").fade;
    let fresh = {
        let mut r = Runtime::new(Grid { soft: true, ..Grid::default() }, grid_view, (400.0, 300.0), Env::new(true, 1.0));
        r.frame(0.0);
        r.wheel(200.0, 150.0, -60.0);
        for _ in 0..30 { r.frame(1.0 / 60.0); }
        r.instances.iter().find(|q| is_picture(q)).expect("draws").fade
    };
    assert_eq!(rest, fresh, "landed, its soft edges are a resting picture's in the grid");
}

/// Opened again mid-flight, the new flight starts in the clip and soft edges the closing one
/// drew in (`FlightClip::drawn`), so neither the clip nor the fade steps on the re-match.
#[test]
fn a_rematch_mid_flight_continues_from_the_fade_it_drew() {
    let mut rt = opened_in(Grid { soft: true, ..Grid::default() });
    rt.update(|s, _| s.open = false);
    for _ in 0..12 { rt.frame(1.0 / 120.0); }
    let (_, before_clip, _) = picture_quad(&rt);
    let before = picture_fade(&rt);
    assert!(before.iter().all(|&w| w > 1.0 && w < 15.0), "mid-flight, the fade is part grown: {before:?}");
    rt.update(|s, _| s.open = true);
    rt.frame(1.0 / 120.0);
    let (_, clip, _) = picture_quad(&rt);
    let fade = picture_fade(&rt);
    assert!((0..4).all(|e| (fade[e] - before[e]).abs() < 3.0), "the fade carries on from where it was: {before:?} -> {fade:?}");
    assert!((0..4).all(|e| (clip[e] - before_clip[e]).abs() < 12.0), "so does the clip: {before_clip:?} -> {clip:?}");
    for _ in 0..240 { if !rt.frame(1.0 / 120.0) { break; } }
    assert_eq!(picture_fade(&rt), [0.0; 4], "open again, its edges are hard");
    assert_eq!(picture_quad(&rt).2, 1.0, "and it shows whole");
}
