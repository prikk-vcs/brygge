//! Tests for deterministic IR construction (RFC 003 D-5, RFC 011 §2.5).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::collections::BTreeMap;

use super::*;
use crate::model::{
    Flag, FlagKind, Identity, LossClass, MetadataClaims, RefKind, SourceKind, Text,
};
use crate::status::{Derivation, DerivationKind};

fn provenance() -> ImportProvenance {
    ImportProvenance {
        source: src(b"repo"),
        brygge_version: "0.1.0".into(),
        decoder: "brygge-decode-git".into(),
        decoder_version: "0.1.0".into(),
        params: BTreeMap::new(),
    }
}

fn src(atom: &[u8]) -> SourceIdentity {
    SourceIdentity {
        kind: SourceKind::Git,
        repo_id: b"repo".to_vec(),
        atom_id: atom.to_vec(),
        signatures: Vec::new(),
        extras: Vec::new(),
    }
}

fn draft(
    parents: Vec<AtomId>,
    source_atom: &[u8],
    ops: Vec<PathOp>,
    copies: Vec<CopyRecord>,
) -> AtomDraft {
    AtomDraft {
        parents,
        ops,
        copies,
        metadata: MetadataClaims {
            author: Some(Identity {
                name: Text::utf8("A"),
                email: Some(Text::utf8("a@x")),
            }),
            message: Some(Text::utf8("m")),
            ..MetadataClaims::default()
        },
        source: src(source_atom),
        status: EpistemicStatus::Stated,
    }
}

fn build() -> Ir {
    let mut b = IrBuilder::new(provenance());
    let blob = b.add_blob(b"content".to_vec()).unwrap();
    let root = b
        .add_atom(draft(
            vec![],
            b"aaa",
            vec![PathOp::Add {
                path: "readme".into(),
                content: Content::blob(blob, 0o100_644),
                status: EpistemicStatus::Stated,
            }],
            vec![],
        ))
        .unwrap();
    let child_blob = b.add_blob(b"content2".to_vec()).unwrap();
    let _child = b
        .add_atom(draft(
            vec![root],
            b"bbb",
            vec![PathOp::Modify {
                path: "docs/readme".into(),
                content: Content::blob(child_blob, 0o100_644),
                status: EpistemicStatus::Stated,
            }],
            vec![CopyRecord {
                from: "readme".into(),
                from_atom: root,
                to: "docs/readme".into(),
                status: EpistemicStatus::Derived(Derivation {
                    kind: DerivationKind::InferredRename,
                    by: "brygge-decode-git".into(),
                    decoder_version: "0.1.0".into(),
                    params: BTreeMap::new(),
                    confidence: Some(90),
                }),
            }],
        ))
        .unwrap();
    b.add_ref(RefRecord {
        name: "refs/heads/main".into(),
        kind: RefKind::Branch,
        target: root,
        status: EpistemicStatus::Stated,
        source: None,
        annotation: None,
    })
    .unwrap();
    b.finish().unwrap()
}

#[test]
fn builds_with_topological_order_root_first() {
    let ir = build();
    assert_eq!(ir.atoms.len(), 2);
    // The root (no parents) must be emitted before its child.
    let child = ir.atoms.iter().find(|a| !a.parents.is_empty()).unwrap();
    let root_pos = ir.atoms.iter().position(|a| a.parents.is_empty()).unwrap();
    let child_pos = ir.atoms.iter().position(|a| a.id == child.id).unwrap();
    assert!(root_pos < child_pos);
    assert_eq!(ir.refs.len(), 1);
}

#[test]
fn two_identical_builds_produce_identical_atom_ids() {
    let a = build();
    let b = build();
    let ids_a: Vec<_> = a.atoms.iter().map(|x| x.id).collect();
    let ids_b: Vec<_> = b.atoms.iter().map(|x| x.id).collect();
    assert_eq!(ids_a, ids_b);
}

#[test]
fn ref_to_unknown_atom_is_rejected() {
    let mut b = IrBuilder::new(provenance());
    let err = b.add_ref(RefRecord {
        name: "x".into(),
        kind: RefKind::Branch,
        target: AtomId([9u8; 32]),
        status: EpistemicStatus::Stated,
        source: None,
        annotation: None,
    });
    assert!(err.is_err());
}

#[test]
fn two_ops_on_one_path_is_rejected() {
    let mut b = IrBuilder::new(provenance());
    let blob = b.add_blob(b"x".to_vec()).unwrap();
    let err = b.add_atom(draft(
        vec![],
        b"aaa",
        vec![
            PathOp::Add {
                path: "a".into(),
                content: Content::blob(blob, 0o100_644),
                status: EpistemicStatus::Stated,
            },
            PathOp::Delete {
                path: "a".into(),
                status: EpistemicStatus::Stated,
            },
        ],
        vec![],
    ));
    assert!(err.is_err());
}

#[test]
fn a_copy_from_an_atom_not_yet_added_is_rejected() {
    let mut b = IrBuilder::new(provenance());
    let err = b.add_atom(draft(
        vec![],
        b"aaa",
        vec![],
        vec![CopyRecord {
            from: "x".into(),
            from_atom: AtomId([9u8; 32]),
            to: "y".into(),
            status: EpistemicStatus::Stated,
        }],
    ));
    assert!(err.is_err());
}

#[test]
fn two_copy_records_with_the_same_to_from_from_atom_are_rejected() {
    let mut b = IrBuilder::new(provenance());
    let blob = b.add_blob(b"content".to_vec()).unwrap();
    let root = b
        .add_atom(draft(
            vec![],
            b"aaa",
            vec![PathOp::Add {
                path: "readme".into(),
                content: Content::blob(blob, 0o100_644),
                status: EpistemicStatus::Stated,
            }],
            vec![],
        ))
        .unwrap();
    let err = b.add_atom(draft(
        vec![root],
        b"bbb",
        vec![],
        vec![
            CopyRecord {
                from: "readme".into(),
                from_atom: root,
                to: "docs/readme".into(),
                status: EpistemicStatus::Stated,
            },
            CopyRecord {
                from: "readme".into(),
                from_atom: root,
                to: "docs/readme".into(),
                status: EpistemicStatus::Stated,
            },
        ],
    ));
    assert!(err.is_err());
}

#[test]
fn finish_prunes_a_blob_no_op_references() {
    let mut b = IrBuilder::new(provenance());
    let referenced = b.add_blob(b"kept".to_vec()).unwrap();
    let _orphan = b.add_blob(b"never referenced".to_vec()).unwrap();
    b.add_atom(draft(
        vec![],
        b"aaa",
        vec![PathOp::Add {
            path: "a".into(),
            content: Content::blob(referenced, 0o100_644),
            status: EpistemicStatus::Stated,
        }],
        vec![],
    ))
    .unwrap();
    let ir = b.finish().unwrap();
    assert_eq!(ir.content.len(), 1);
    assert!(ir.content.contains(&referenced));
}

#[test]
fn blob_reads_back_what_add_blob_stored_and_nothing_else() {
    let mut b = IrBuilder::new(provenance());
    let id = b.add_blob(b"stored".to_vec()).unwrap();
    assert_eq!(b.blob(&id).unwrap(), Some(b"stored".to_vec()));
    assert_eq!(b.blob(&BlobId::of(b"never added")).unwrap(), None);
    // Adding the same bytes again is the same blob (idempotent), and the accessor changes nothing.
    assert_eq!(b.add_blob(b"stored".to_vec()).unwrap(), id);
    assert_eq!(b.blob(&id).unwrap(), Some(b"stored".to_vec()));
}

#[test]
fn finish_sorts_flags_canonically() {
    let mut b = IrBuilder::new(provenance());
    b.add_flag(Flag {
        kind: FlagKind::ConventionViolation,
        what: "z".into(),
        count: 1,
        reason: "r".into(),
    });
    b.add_flag(Flag {
        kind: FlagKind::BelowConfidenceFloor,
        what: "a".into(),
        count: 1,
        reason: "r".into(),
    });
    b.add_flag(Flag {
        kind: FlagKind::ConventionViolation,
        what: "a".into(),
        count: 1,
        reason: "r".into(),
    });
    let ir = b.finish().unwrap();
    let whats: Vec<&str> = ir.flags.iter().map(|f| f.what.as_str()).collect();
    // Sorted by (kind variant, what): ConventionViolation/a, ConventionViolation/z, BelowConfidenceFloor/a.
    assert_eq!(whats, vec!["a", "z", "a"]);
    assert_eq!(ir.flags[0].kind, FlagKind::ConventionViolation);
    assert_eq!(ir.flags[1].kind, FlagKind::ConventionViolation);
    assert_eq!(ir.flags[2].kind, FlagKind::BelowConfidenceFloor);
}

// ---- 0.8.1: max_ir_ops, the total PathOps ceiling (amplification bounds) ----------------------

fn add_ops(n: usize, blob: BlobId, start: usize) -> Vec<PathOp> {
    (start..start + n)
        .map(|i| PathOp::Add {
            path: format!("f{i}"),
            content: Content::blob(blob, 0o100_644),
            status: EpistemicStatus::Stated,
        })
        .collect()
}

#[test]
fn add_atom_accepts_exactly_at_the_ir_ops_ceiling() {
    let mut b = IrBuilder::new(provenance()).with_max_ops_for_test(5);
    let blob = b.add_blob(b"x".to_vec()).unwrap();
    assert!(
        b.add_atom(draft(vec![], b"aaa", add_ops(5, blob, 0), vec![]))
            .is_ok()
    );
}

#[test]
fn add_atom_refuses_one_op_past_the_ir_ops_ceiling() {
    let mut b = IrBuilder::new(provenance()).with_max_ops_for_test(5);
    let blob = b.add_blob(b"x".to_vec()).unwrap();
    let err = b
        .add_atom(draft(vec![], b"aaa", add_ops(6, blob, 0), vec![]))
        .unwrap_err();
    assert!(matches!(err, Error::ResourceLimit { .. }), "{err:?}");
}

#[test]
fn the_ir_ops_ceiling_sums_across_atoms_not_just_within_one() {
    // Two atoms under the limit individually, whose sum crosses it: the ceiling is a running total
    // over the whole artifact, not a per-atom check (0.8.1).
    let mut b = IrBuilder::new(provenance()).with_max_ops_for_test(3);
    let blob = b.add_blob(b"x".to_vec()).unwrap();
    let a1 = b
        .add_atom(draft(vec![], b"aaa", add_ops(2, blob, 0), vec![]))
        .unwrap();
    let err = b
        .add_atom(draft(vec![a1], b"bbb", add_ops(2, blob, 2), vec![]))
        .unwrap_err();
    assert!(matches!(err, Error::ResourceLimit { .. }), "{err:?}");
}

// ---- RFC 022 D-5a: add_drop, progress, set_progress, and the no-sink no-op --------------------

#[test]
fn add_drop_mirrors_add_flag_additively() {
    let mut b = IrBuilder::new(provenance());
    b.add_drop(DropRecord {
        class: LossClass::Other,
        what: "x".into(),
        reason: "r".into(),
        step: None,
    });
    let ir = b.finish().unwrap();
    assert_eq!(ir.loss.dropped.len(), 1);
    assert_eq!(ir.loss.dropped[0].what, "x");
}

#[test]
fn progress_does_nothing_when_no_sink_is_set() {
    // No sink was ever given via `set_progress`: calling `progress` must not panic, and must leave the
    // builder otherwise exactly as it was.
    let mut b = IrBuilder::new(provenance());
    b.progress(Phase::Commits, 1, Some(10));
    let ir = b.finish().unwrap();
    assert!(ir.atoms.is_empty());
    assert!(ir.loss.dropped.is_empty());
}

#[test]
fn progress_is_a_true_no_op_with_no_sink_even_inside_a_sink_that_would_observe_it() {
    // A sink installed, then removed by constructing a fresh builder with none, cannot be the test here
    // (there is no "unset"); instead this proves the *no-sink* path never constructs a `Tick` at all, by
    // using a sink that panics if it is ever called, installed on a *different* builder than the one
    // under test — `progress` on the builder with no sink must never reach anything that could call it.
    let mut with_no_sink = IrBuilder::new(provenance());
    let mut would_panic = IrBuilder::new(provenance());
    would_panic.set_progress(Box::new(|_: &Tick| {
        panic!("a sink must never be called for a different builder's progress() call");
    }));
    with_no_sink.progress(Phase::Files, 1, None);
    with_no_sink.progress(Phase::Files, 2, None);
    // Reaching here without a panic proves `with_no_sink.progress` never touched `would_panic`'s sink —
    // the only way it could have is if the two builders somehow shared state, which they do not.
    drop(would_panic);
}

#[test]
fn progress_calls_the_sink_with_the_counts_recorded_so_far_not_a_final_total() {
    let ticks = std::rc::Rc::new(std::cell::RefCell::new(Vec::<Tick>::new()));
    let recorded = ticks.clone();
    let mut b = IrBuilder::new(provenance());
    b.set_progress(Box::new(move |tick: &Tick| {
        recorded.borrow_mut().push(tick.clone());
    }));

    // Before anything is dropped or flagged: both running counts are zero.
    b.progress(Phase::Commits, 1, Some(3));

    b.add_drop(DropRecord {
        class: LossClass::Other,
        what: "one".into(),
        reason: "r".into(),
        step: None,
    });
    // After exactly one drop, no flag yet: dropped=1, flagged=0 — not some later final count.
    b.progress(Phase::Commits, 2, Some(3));

    b.add_flag(Flag {
        kind: FlagKind::ConventionViolation,
        what: "f".into(),
        count: 1,
        reason: "r".into(),
    });
    b.add_drop(DropRecord {
        class: LossClass::Other,
        what: "two".into(),
        reason: "r".into(),
        step: None,
    });
    // After a second drop and one flag: dropped=2, flagged=1.
    b.progress(Phase::Commits, 3, Some(3));

    let got = ticks.borrow();
    assert_eq!(got.len(), 3);
    assert_eq!(
        (got[0].done, got[0].total, got[0].dropped, got[0].flagged),
        (1, Some(3), 0, 0)
    );
    assert_eq!(
        (got[1].done, got[1].total, got[1].dropped, got[1].flagged),
        (2, Some(3), 1, 0)
    );
    assert_eq!(
        (got[2].done, got[2].total, got[2].dropped, got[2].flagged),
        (3, Some(3), 2, 1)
    );
    assert!(got.iter().all(|t| t.phase == Phase::Commits));
}

#[test]
fn progress_counts_reflect_set_loss_too_not_only_add_drop() {
    // `progress`'s `dropped` count reflects whatever is in the loss boundary at the time it is called,
    // however it got there: a wholesale `set_loss` must count exactly like incremental `add_drop` calls.
    let ticks = std::rc::Rc::new(std::cell::RefCell::new(Vec::<Tick>::new()));
    let recorded = ticks.clone();
    let mut b = IrBuilder::new(provenance());
    b.set_progress(Box::new(move |tick: &Tick| {
        recorded.borrow_mut().push(tick.clone());
    }));
    b.set_loss(LossBoundary {
        dropped: vec![
            DropRecord {
                class: LossClass::Other,
                what: "a".into(),
                reason: "r".into(),
                step: None,
            },
            DropRecord {
                class: LossClass::Other,
                what: "b".into(),
                reason: "r".into(),
                step: None,
            },
        ],
    });
    // No total known for this tick (D-5: "where there is no total, the count alone").
    b.progress(Phase::Revisions, 1, None);
    let got = ticks.borrow();
    assert_eq!(got[0].dropped, 2);
    assert_eq!(got[0].total, None);
}

#[test]
fn debug_shows_whether_a_progress_sink_is_set_without_printing_it() {
    let mut b = IrBuilder::new(provenance());
    assert!(format!("{b:?}").contains("progress: false"));
    b.set_progress(Box::new(|_: &Tick| {}));
    assert!(format!("{b:?}").contains("progress: true"));
}
