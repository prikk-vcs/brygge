//! Progress reporting (RFC 022 D-5a, refining D-5/D-6): a small, additive, opt-in way for a decoder's
//! own main loop — through [`crate::builder::IrBuilder`] — to report how far an import has gone, and the
//! running counts of what it has recorded as dropped and flagged so far. Nothing here is required: a
//! caller that never calls [`crate::builder::IrBuilder::set_progress`] builds exactly today's artifact,
//! on exactly today's compiled path (`IrBuilder::progress` is then a no-op that does not even construct a
//! [`Tick`]).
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
}

/// One progress update (RFC 022 D-5/D-6), built by [`crate::builder::IrBuilder::progress`] and handed to
/// whatever [`Sink`] a caller set with [`crate::builder::IrBuilder::set_progress`]. `#[non_exhaustive]`:
/// a caller destructures this with `..` or reads only the fields it needs, so a later addition is never a
/// breaking change.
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
    /// How many drops have been recorded so far (`IrBuilder::add_drop` plus anything a prior
    /// `IrBuilder::set_loss` already set) — D-6's "running count of what is recorded so far as dropped".
    pub dropped: u64,
    /// How many flags have been recorded so far (`IrBuilder::add_flag`) — D-6's "running count … as
    /// flagged".
    pub flagged: u64,
}

/// What a caller gives [`crate::builder::IrBuilder::set_progress`] to receive a [`Tick`] on every
/// [`crate::builder::IrBuilder::progress`] call. A bare boxed closure, not a trait with ceremony: the CLI
/// is the only place that ever builds one, and it does its own throttling (RFC 022 D-5a §4) before this is
/// ever called.
pub type Sink = Box<dyn FnMut(&Tick)>;
