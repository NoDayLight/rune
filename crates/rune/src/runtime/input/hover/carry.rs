//! Hover the pointer brings on a frame the app also builds. The pass before paint
//! (`update_interaction`) hit-tests against the last build, so after a commit that adds or
//! removes elements it has nothing to test until the next build, and the hover tracks the
//! pointer brought started a frame late whenever the app built on the frame the pointer
//! arrived (an `on_hover` that shows a caption). Before a commit, the tracks are decided against
//! the frame the user saw, as that pass would with no commit; the elements the commit keeps take
//! them by identity, and the build's pass refines the rest from the new geometry.
use super::*;

/// Hover tracks decided against the last build before a commit, and the hold decided with them.
pub(in crate::runtime) struct Carried {
    flips: Vec<Flip>,
    held: bool,
}

impl RuntimeCore {
    /// Before a commit: the hover tracks this frame's pointer would change against the last
    /// build, kept for [`Self::land_carried_interaction`]. Nothing when they are already decided.
    pub(in crate::runtime) fn carry_interaction(&mut self) {
        self.pointer.hover_hold.carried = None;
        if !self.tree.has_hover_or_press_visuals || !self.needs_frame_interaction() { return; }
        let top = self.pos_top();
        let (mut candidates, mut shared) = (
            std::mem::take(&mut self.pointer.hover_hold.candidates),
            std::mem::take(&mut self.pointer.hover_hold.shared_hovered),
        );
        let mut flips = Vec::new();
        self.fill_candidates(top, None, &mut candidates);
        self.collect_flips(top, &candidates, &mut flips, &mut shared);
        shared.clear();
        (self.pointer.hover_hold.candidates, self.pointer.hover_hold.shared_hovered) = (candidates, shared);
        flips.retain(|f| f.changed);
        if flips.is_empty() { return; }
        // What drew nothing shows no hover yet, so the build's pass can start it.
        let unseen = self.drew_nothing();
        flips.retain(|f| !unseen.get(f.i).copied().unwrap_or(false));
        if flips.is_empty() { return; }
        let held = self.pass_hold(top, &flips);
        self.pointer.hover_hold.carried = Some(Carried { flips, held });
    }

    /// After a commit that moved the tree's indices: the elements it kept take the tracks decided
    /// before it, so this frame's paint draws the hover the pointer brought. One the commit
    /// removed, sent out or turned inert takes the build's answer instead. A commit that kept the
    /// indices leaves them to the pass before paint, which hit-tests its tree as it is.
    pub(in crate::runtime) fn land_carried_interaction(&mut self) {
        let Some(Carried { flips, held }) = self.pointer.hover_hold.carried.take() else { return };
        if self.tree.built_matches() { return; }
        let mut active = std::mem::take(&mut self.pointer.hover_hold.active_tracks);
        for f in flips {
            if held && !f.now { continue; }
            let Some(&i) = self.tree.node_index.get(&f.id) else { continue };
            if self.subtree_exiting(i) || (f.on && !self.allowed(i)) { continue; }
            if f.on { track_active_id(&mut active, f.id); }
            let (prop, rest) = (f.kind.prop(), f.kind.rest());
            if paint_tracks::ready_from_rest(&mut self.scene, f.id, prop, rest, f.target) {
                self.scene.animate(f.id, prop, f.target, f.anim);
            }
        }
        self.pointer.hover_hold.active_tracks = active;
    }

    /// Whether moving layout holds this pass's hover, with `flips` the tracks it would change
    /// and `top` the topmost hover hit under the pointer.
    pub(super) fn pass_hold(&mut self, top: Option<usize>, flips: &[Flip]) -> bool {
        let mut within = std::mem::take(&mut self.pointer.hover_hold.within);
        let tracked = self.within_tracked();
        if tracked { self.within_next(top, &mut within); }
        let captured = self.hover_captured_path();
        let hovered = (!self.pointer.left()).then_some(self.pointer.pos).flatten()
            .filter(|_| self.pointer.hover_may_hold())
            .and_then(|(x, y)| self.hover_target(top, x, y))
            .filter(|&i| self.capture_allows_hovered(i, captured));
        let held = self.decide_hold(hovered, tracked.then_some(&within), Some(flips), top);
        self.pointer.hover_hold.within = within;
        held
    }
}
