//! `El::exit_delay`: a removed element holds full presence, then plays its whole exit.
use crate::el::El;

impl El {
    /// Hold this element's exit `seconds` after the view drops it, then play all of it on its
    /// [`transition`](Self::transition)'s exit spring. Until then it stays whole where it was
    /// drawn: offset, scale, blur, opacity and reveal stay at rest and leave together. It
    /// leaves layout at once, as any exit does, so its siblings close up under it; a
    /// [`Transition::hold_layout`](crate::Transition::hold_layout) slot can't wait for a delay its
    /// siblings don't know about, so it pops as well. Stagger a list's leave with
    /// [`Stagger`](crate::Stagger) from the first row, or from the last with
    /// [`StaggerFrom::Last`](crate::StaggerFrom::Last):
    ///
    /// ```
    /// # use rune::{El, Stagger, Transition, col, el};
    /// # let items = ["Welcome", "Pick a theme", "Sign in"];
    /// let stagger = Stagger::new(0.04);
    /// let rows = items.iter().enumerate().map(|(i, item)| {
    ///     el().key(*item).h(44.0)
    ///         .transition(Transition::offset(0.0, -8.0).combined(Transition::opacity()))
    ///         .exit_delay(stagger.delay(i, items.len()))
    /// });
    /// let list: El = col().children(rows);
    /// ```
    ///
    /// The delay runs on the element's clock, so [`El::time_scale`] and the window's time scale
    /// stretch it with the exit. Under Reduce Motion it is kept: the exit turns into the short
    /// fade, at the same time. It is leaving from the start, so it takes no clicks or hover
    /// while it waits, as no removed element does. The delay is the one it was last built
    /// with, as its transition is. An exit nobody would see ends at once and ignores it: a
    /// [`Tx::instant`](crate::Tx::instant) or [`Tx::settle`](crate::Tx::settle) commit that drops
    /// it (`Runtime::settle_all` also ends one still waiting), an element out of sight, one
    /// inside a parent that leaves too. An element removed while it's still entering ignores it
    /// as well and leaves from where it is. Coming back while it waits cancels the exit, and it
    /// stays as it was.
    pub fn exit_delay(mut self, seconds: f32) -> Self {
        let seconds = if seconds.is_finite() { seconds.max(0.0) } else { 0.0 };
        self.vis.cold_mut().exit_delay = seconds;
        self
    }
}
