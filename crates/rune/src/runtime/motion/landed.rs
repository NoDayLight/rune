//! What a frame lands at once on purpose, for `--trace`: changes inside `El::instant_changes`,
//! and Rune's own landings of what nobody would see (`unseen_presence.rs`): layout and opacity
//! out of sight, entrances out of sight, exits that drew nothing. The trace marks them as it
//! marks a settle, on the frames they land, so a checker never has to guess a declared cut from
//! an opacity threshold or an element's path. Recorded only while tracing.
use super::*;
use crate::el::motion::MotionIntent;
use rune_motion::Intent as I;

#[derive(Default)]
pub(crate) struct Landed {
    /// Nodes of the tree, with the intent bits of what they landed.
    nodes: HashMap<NodeId, u32>,
    /// Paths of nodes that went at once, with theirs.
    gone: HashMap<String, u32>,
}

impl Landed {
    pub(crate) fn clear(&mut self) {
        if !self.nodes.is_empty() { self.nodes.clear(); }
        if !self.gone.is_empty() { self.gone.clear(); }
    }

    /// What node `id` landed this frame.
    pub(crate) fn of(&self, id: NodeId) -> u32 {
        if self.nodes.is_empty() { 0 } else { self.nodes.get(&id).copied().unwrap_or(0) }
    }

    /// What the node at `path` landed by going at once this frame.
    pub(crate) fn gone(&self, path: &str) -> u32 {
        if self.gone.is_empty() { 0 } else { self.gone.get(path).copied().unwrap_or(0) }
    }

    pub(crate) fn any_gone(&self) -> bool {
        !self.gone.is_empty()
    }
}

/// The cuts `El::motion_intent` declares, as `rune::motion_gate` reads them: a `STEP` jumps
/// in place and size, a `CUT` appears and goes without a transition. They hold for as long as
/// the element declares them, like a live binding's.
pub(in crate::runtime) fn declared_cuts(intent: MotionIntent) -> u32 {
    let bits = intent.bits();
    (if bits & MotionIntent::STEP.bits() != 0 { I::POSITION | I::SIZE } else { 0 })
        | if bits & MotionIntent::CUT.bits() != 0 { I::TRANSITION | I::OPACITY } else { 0 }
}

impl RuntimeCore {
    /// While tracing, node `id` lands its frame at `to` on `anim` this frame: marked where that
    /// moves or resizes what was drawn at once.
    pub(in crate::runtime) fn note_landed_frame(&mut self, id: NodeId, to: MRect, anim: LayoutAnim) {
        if !self.tracing() { return; }
        let Some(from) = self.scene.get(id, prop::FRAME) else { return };
        let moves = (anim.x == Anim::INSTANT && (from.x != to.x || from.w != to.w)) || (anim.y == Anim::INSTANT && (from.y != to.y || from.h != to.h));
        if moves {
            let bits = (if from.x != to.x || from.y != to.y { I::POSITION } else { 0 }) | if from.w != to.w || from.h != to.h { I::SIZE } else { 0 };
            *self.landed.nodes.entry(id).or_default() |= bits;
        }
    }

    /// While tracing, node `id`'s opacity lands on `to` this frame.
    pub(in crate::runtime) fn note_landed_opacity(&mut self, id: NodeId, to: f32) {
        if self.tracing() && self.scene.get(id, prop::OPACITY).is_some_and(|from| from != to) {
            *self.landed.nodes.entry(id).or_default() |= I::OPACITY;
        }
    }

    /// While tracing, node `id` shows whole at once this frame: an entrance nobody would see.
    pub(in crate::runtime) fn note_landed_entrance(&mut self, id: NodeId) {
        if self.tracing() { *self.landed.nodes.entry(id).or_default() |= I::TRANSITION | I::OPACITY; }
    }

    /// While tracing, the nodes of the last build `old` that a commit drops and that go at once
    /// for what they are: they drew nothing last frame (`drew_nothing`, by the same index), or
    /// sat inside `El::instant_changes` (whose own element keeps its exit).
    pub(in crate::runtime) fn note_cut_gone(&mut self, old: &[Node], drew_nothing: &[bool]) {
        if !self.tracing() { return; }
        for (oi, n) in old.iter().enumerate() {
            let inside = n.instant_changes() && n.parent().and_then(|p| old.get(p)).is_some_and(Node::instant_changes);
            if (drew_nothing.get(oi).copied().unwrap_or(false) || inside) && !n.is_moved_stub() && !self.tree.node_index.contains_key(&n.id) {
                *self.landed.gone.entry(n.path.to_string()).or_default() |= I::TRANSITION | I::OPACITY;
            }
        }
    }

    /// While tracing, node `i` of the tree goes at once with all it holds: an exit nobody would
    /// see. What it holds follows it in the tree.
    pub(in crate::runtime) fn note_gone_subtree(&mut self, i: usize) {
        if !self.tracing() { return; }
        let nodes = &self.tree.nodes;
        let end = (i + 1..nodes.len()).find(|&j| nodes[j].parent().is_none_or(|p| p < i)).unwrap_or(nodes.len());
        for n in &nodes[i..end] {
            *self.landed.gone.entry(n.path.to_string()).or_default() |= I::TRANSITION | I::OPACITY;
        }
    }
}
