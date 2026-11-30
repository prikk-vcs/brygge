//! Progress reporting (RFC 022 D-5a/D-6a): a small, additive, opt-in way for a decoder's own main loop —
//! through [`crate::builder::IrBuilder`] — to report how far an import has gone, and to note a kind of
//! loss the first time it decides one. Nothing here is required: a caller that never calls
//! [`crate::builder::IrBuilder::set_progress`] builds exactly today's artifact, on exactly today's
//! compiled path (`IrBuilder::progress` and `IrBuilder::note_loss` are then no-ops that do not even
//! construct an [`Event`]).
//!
//! This is its own small module, not a field on [`crate::content::Storage`] or a decoder's `Options`
//! (review 076's boundary, reaffirmed by review 098/215): progress is not provenance, and it must never
//! become part of what an artifact records.

/// Which phase a decoder's own main loop is counting against — in the source's own word for what that
/// loop counts (RFC 022 D-5a: "each decoder states only its own loop's position, in its source's own
/// word"). `#[non_exhaustive]`: a caller matches this with a wildcard arm, so a later addition is never a
/// breaking change.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Git's commits.
    Commits,
    /// CVS's reconstructed changesets.
    Changesets,
    /// Mercurial's and Subversion's revisions.
    Revisions,
    /// CVS's per-file reconstruction pass.
    Files,
    /// A pass over IR atoms (review 218, RFC 022 D-5a batch P, P-1) — `transform`'s own check, and
    /// `encode_git/`'s internal import/check, both walk `Ir::atoms` rather than a source's own loop.
    /// Users read "atoms", as `transform`'s own report already says.
    Atoms,
}

/// One progress update (RFC 022 D-5/D-6), built by [`crate::builder::IrBuilder::progress`] and carried
/// inside an [`Event::Progress`]. `#[non_exhaustive]`: a caller destructures this with `..` or reads only
/// the fields it needs, so a later addition is never a breaking change.
#[non_exhaustive]
#[derive(Debug, Clone)]
pub struct Tick {
    /// Which phase this tick is for.
    pub phase: Phase,
    /// How many units of `phase` are done so far.
    pub done: u64,
    /// The phase's total, when it is known before the loop starts; `None` otherwise (D-5: "where there
    /// is no total, the count alone").
    pub total: Option<u64>,
}

impl Tick {
    /// Builds a [`Tick`] from its three fields (RFC 022 D-6a: `dropped` and `flagged` are gone — a loss
    /// is now its own [`Event::Loss`], decided and sent at the point the decoder notices it, not carried
    /// as a running count on every tick).
    #[must_use]
    pub fn new(phase: Phase, done: u64, total: Option<u64>) -> Self {
        Self { phase, done, total }
    }
}

/// One thing a [`Sink`] is handed (RFC 022 D-6a): either an ordinary progress [`Tick`], or a loss label —
/// a code constant naming a kind of loss the current decoder just decided, inside the same loop that
/// reports its progress. `#[non_exhaustive]`: a caller matches this with a wildcard arm, so a later
/// addition is never a breaking change.
#[non_exhaustive]
#[derive(Debug, Clone)]
pub enum Event {
    /// An ordinary progress update.
    Progress(Tick),
    /// A loss label (RFC 022 D-6a §3): a `&'static str` code constant, never repository data. Sent at
    /// most once per label per [`crate::builder::IrBuilder`] run, by
    /// [`crate::builder::IrBuilder::note_loss`].
    Loss(&'static str),
}

/// What a caller gives [`crate::builder::IrBuilder::set_progress`] to receive an [`Event`] on every
/// [`crate::builder::IrBuilder::progress`] or [`crate::builder::IrBuilder::note_loss`] call. A bare boxed
/// closure, not a trait with ceremony: the CLI is the only place that ever builds one, and it does its
/// own throttling (RFC 022 D-5a §4) before this is ever called.
pub type Sink = Box<dyn FnMut(&Event)>;

#[cfg(test)]
mod tests;
