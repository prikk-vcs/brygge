//! Mutation tests for the Git LFS pointer grammar (RFC 014 D-1, RFC 023 D-7): [`is_pointer`] must never
//! panic on any input, must never accept 1,024 bytes or more or anything containing `\r`, and must agree
//! with every other place the same decision is made from the same bytes — a [`ContentStore`] insert
//! (memory and spilling backings) and an artifact round trip through both of [`read_from`]'s blob paths
//! (compressed frames, from [`write_to`]; stored frames, from `write_to_stored_only`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::Cursor;
use std::time::Duration;

use brygge_mutate::harness::{self, Outcome, Seed};

use super::is_pointer;
use crate::artifact::{read_from, write_to, write_to_stored_only};
use crate::builder::{AtomDraft, IrBuilder};
use crate::content::ContentStore;
use crate::model::{Content, ImportProvenance, PathOp, SourceIdentity, SourceKind};
use crate::status::EpistemicStatus;

const QUICK_ITERATIONS: u64 = 250;
const DEEP_FACTOR: u64 = 400;
const TIME_BUDGET: Duration = Duration::from_secs(2);

fn provenance() -> ImportProvenance {
    ImportProvenance {
        source: SourceIdentity {
            kind: SourceKind::Git,
            repo_id: b"repo".to_vec(),
            atom_id: b"root".to_vec(),
            signatures: Vec::new(),
            extras: Vec::new(),
        },
        brygge_version: "0.1.0".into(),
        decoder: "brygge-decode-git".into(),
        decoder_version: "0.1.0".into(),
        params: BTreeMap::new(),
    }
}

/// A single-atom, single-blob `Ir` holding exactly `bytes` as its one blob, referenced so it is never an
/// orphan — the minimal fixture [`write_to`]/`write_to_stored_only` can serialize.
fn ir_with_blob(bytes: &[u8]) -> crate::model::Ir {
    let mut b = IrBuilder::new(provenance());
    let blob = b.add_blob(bytes.to_vec()).unwrap();
    b.add_atom(AtomDraft {
        parents: vec![],
        ops: vec![PathOp::Add {
            path: "f".into(),
            content: Content::blob(blob, 0o100_644),
            status: EpistemicStatus::Stated,
        }],
        copies: vec![],
        metadata: crate::model::MetadataClaims::default(),
        source: SourceIdentity {
            kind: SourceKind::Git,
            repo_id: b"repo".to_vec(),
            atom_id: b"c0".to_vec(),
            signatures: Vec::new(),
            extras: Vec::new(),
        },
        status: EpistemicStatus::Stated,
    })
    .unwrap();
    b.finish().unwrap()
}

/// Round-trip `bytes` as the one blob of a fresh artifact, written by `write`, and report whether the
/// blob reads back as a pointer.
fn round_trip(
    bytes: &[u8],
    write: impl Fn(&crate::model::Ir, &mut Cursor<Vec<u8>>) -> crate::Result<()>,
) -> Outcome {
    let ir = ir_with_blob(bytes);
    let mut buf = Cursor::new(Vec::new());
    if let Err(e) = write(&ir, &mut buf) {
        return Outcome::Violation(format!("could not write the round-trip artifact: {e:?}"));
    }
    let decoded = match read_from(buf) {
        Ok(d) => d,
        Err(e) => {
            return Outcome::Violation(format!(
                "could not read back the round-trip artifact: {e:?}"
            ));
        }
    };
    let Some(&id) = decoded.ir.content.ids().next() else {
        return Outcome::Violation("the round-trip artifact holds no blob".to_string());
    };
    let got = decoded.ir.content.is_lfs_pointer(&id);
    let want = is_pointer(bytes);
    if got == want {
        Outcome::Ok
    } else {
        Outcome::Violation(format!(
            "round trip says is_lfs_pointer={got}, is_pointer(bytes)={want}"
        ))
    }
}

fn check(mem: &RefCell<ContentStore>, spill: &RefCell<ContentStore>, bytes: &[u8]) -> Outcome {
    let accepted = is_pointer(bytes);
    if accepted && bytes.len() >= 1024 {
        return Outcome::Violation(format!(
            "accepted an input of {} bytes, the ceiling is 1,024",
            bytes.len()
        ));
    }
    if accepted && bytes.contains(&b'\r') {
        return Outcome::Violation("accepted an input containing \\r".to_string());
    }

    let mem_id = match mem.borrow_mut().insert(bytes.to_vec()) {
        Ok(id) => id,
        Err(e) => return Outcome::Violation(format!("memory-backed insert failed: {e:?}")),
    };
    if mem.borrow().is_lfs_pointer(&mem_id) != accepted {
        return Outcome::Violation(
            "memory-backed ContentStore::insert disagreed with is_pointer".to_string(),
        );
    }

    let spill_id = match spill.borrow_mut().insert(bytes.to_vec()) {
        Ok(id) => id,
        Err(e) => return Outcome::Violation(format!("spilling-backed insert failed: {e:?}")),
    };
    if spill.borrow().is_lfs_pointer(&spill_id) != accepted {
        return Outcome::Violation(
            "spilling-backed ContentStore::insert disagreed with is_pointer".to_string(),
        );
    }

    let compact = round_trip(bytes, write_to);
    if !matches!(compact, Outcome::Ok) {
        return compact;
    }
    round_trip(bytes, write_to_stored_only)
}

fn seeds() -> Vec<Vec<u8>> {
    vec![
        b"version https://git-lfs.github.com/spec/v1\n\
oid sha256:4d7a214614ab2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393\n\
size 12345\n"
            .to_vec(),
        b"version https://hawser.github.com/spec/v1\noid sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\nsize 0\n".to_vec(),
        b"version https://git-lfs.github.com/spec/v1\na-pre value1\noid sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\nsize 1\nz-post value2\n".to_vec(),
        b"not a pointer at all, just ordinary file content".to_vec(),
    ]
}

#[test]
fn is_pointer_and_every_decision_point_agree_on_a_mutated_input() {
    let fixtures = seeds();
    let seeds: Vec<Seed<'_>> = fixtures.iter().map(|f| Seed::generic(f)).collect();
    let mem = RefCell::new(ContentStore::new());
    let dir = std::env::temp_dir().join(format!("brygge-ir-lfs-mutation-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let spill = RefCell::new(ContentStore::spilling(&dir).unwrap());
    harness::run(
        env!("CARGO_MANIFEST_DIR"),
        "is_pointer_and_every_decision_point_agree_on_a_mutated_input",
        &seeds,
        QUICK_ITERATIONS,
        DEEP_FACTOR,
        TIME_BUDGET,
        |_seed_index, bytes| check(&mem, &spill, bytes),
    );
    let _ = std::fs::remove_dir_all(&dir);
}
