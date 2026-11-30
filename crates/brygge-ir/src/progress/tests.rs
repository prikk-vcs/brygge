//! Level-1 tests for `brygge_ir::progress` (review 218, RFC 022 D-5a batch P, P-1): minimal, since this
//! module is otherwise just a `Tick::new`/`Phase::Atoms`-free [`Tick`] carried past the one caller that
//! builds one — construction and field values only.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use super::*;

#[test]
fn tick_new_fills_the_given_fields_and_zeroes_dropped_and_flagged() {
    let tick = Tick::new(Phase::Atoms, 3, Some(10));
    assert_eq!(tick.phase, Phase::Atoms);
    assert_eq!(tick.done, 3);
    assert_eq!(tick.total, Some(10));
    assert_eq!(tick.dropped, 0);
    assert_eq!(tick.flagged, 0);
}

#[test]
fn tick_new_accepts_no_total() {
    let tick = Tick::new(Phase::Commits, 7, None);
    assert_eq!(tick.total, None);
    assert_eq!(tick.dropped, 0);
    assert_eq!(tick.flagged, 0);
}
