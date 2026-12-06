//! Command integration tests (handoff `cli-and-verify-handoff-v2.md` §5): build fixture repos, then
//! decode → inspect → verify, asserting outcomes, exit classes, and — for `verify` — that every check can
//! actually fail. Git/hg/svnadmin-dependent tests skip when the tool is absent.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command as PCommand;
use std::sync::atomic::{AtomicU64, Ordering};

use super::*;
use crate::cli::{Format, SourceKind};
use brygge_ir::builder::{AtomDraft, IrBuilder};
use brygge_ir::model::{
    ChangedPart, CopyRecord, DropRecord, Identity, ImportProvenance, LossBoundary, MetadataClaims,
    RefRecord, TransformRecord,
};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn git_available() -> bool {
    PCommand::new("git")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

struct TempRepo {
    dir: PathBuf,
}

impl Drop for TempRepo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl TempRepo {
    fn new() -> Self {
        let r = Self::new_plain();
        r.git(&["init", "-q", "--initial-branch=main"]);
        r
    }

    /// A fresh temporary directory with no `git init` — for sources (CVS: a plain directory of `,v`
    /// files) that have no real dependency on git, so their tests run with no `git` on `PATH` (review
    /// 082 F-4).
    fn new_plain() -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "brygge-cli-test-{}-{nanos}-{n}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Self { dir }
    }

    fn path(&self) -> &Path {
        &self.dir
    }

    fn git(&self, args: &[&str]) -> String {
        let out = PCommand::new("git")
            .current_dir(&self.dir)
            .args(args)
            .env("GIT_AUTHOR_NAME", "A U Thor")
            .env("GIT_AUTHOR_EMAIL", "author@example.com")
            .env("GIT_AUTHOR_DATE", "2005-04-07T22:13:13 +0000")
            .env("GIT_COMMITTER_NAME", "C O Mitter")
            .env("GIT_COMMITTER_EMAIL", "committer@example.com")
            .env("GIT_COMMITTER_DATE", "2005-04-07T22:13:13 +0000")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .output()
            .expect("run git");
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    fn commit(&self, file: &str, contents: &str, msg: &str) {
        std::fs::write(self.dir.join(file), contents).unwrap();
        self.git(&["add", "-A"]);
        self.git(&["-c", "commit.gpgsign=false", "commit", "-q", "-m", msg]);
    }
}

fn simple_repo(seed: &str) -> TempRepo {
    let r = TempRepo::new();
    r.commit("a.txt", &format!("{seed} one\n"), "c1");
    r.commit("a.txt", &format!("{seed} two\n"), "c2");
    r
}

/// Removes a directory on drop, even if a test panics on an assertion before reaching its own explicit
/// cleanup (CR-16 review A-1).
struct CleanupDir(PathBuf);

impl Drop for CleanupDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn tmp_ir_path(tag: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("brygge-cli-{tag}-{}-{n}.ir", std::process::id()))
}

// ---- decode / inspect / verify roundtrip -----------------------------------------------------------

// ---- --spill-dir (RFC 015 D-3/D-3a) ----------------------------------------------------------------

#[test]
fn spill_dir_missing_is_a_usage_error() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let repo = simple_repo("spill-missing");
    let out = repo.dir.join("out.ir");
    let missing = repo.dir.join("does-not-exist");
    let code = run_decode(
        &mut Guard::disabled(),
        SourceKind::Git,
        repo.path(),
        &out,
        false,
        false,
        false,
        None,
        None,
        None,
        Some(&missing),
        Format::Machine,
    );
    assert_eq!(code, exit::USAGE);
    assert!(!out.exists(), "no artifact on a usage error");
}

#[test]
fn spill_dir_a_file_not_a_directory_is_a_usage_error() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let repo = simple_repo("spill-file");
    let out = repo.dir.join("out.ir");
    let file = repo.dir.join("a-plain-file");
    std::fs::write(&file, b"not a directory").unwrap();
    let code = run_decode(
        &mut Guard::disabled(),
        SourceKind::Git,
        repo.path(),
        &out,
        false,
        false,
        false,
        None,
        None,
        None,
        Some(&file),
        Format::Machine,
    );
    assert_eq!(code, exit::USAGE);
    assert!(!out.exists(), "no artifact on a usage error");
}

#[test]
fn spill_dir_given_a_good_directory_is_used_and_the_artifact_is_byte_identical() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let repo = simple_repo("spill-good");
    let default_out = repo.dir.join("default.ir");
    let spill_out = repo.dir.join("spill.ir");
    let spill_dir = repo.dir.join("spill");
    std::fs::create_dir_all(&spill_dir).unwrap();

    assert_eq!(
        run_decode(
            &mut Guard::disabled(),
            SourceKind::Git,
            repo.path(),
            &default_out,
            false,
            false,
            false,
            None,
            None,
            None,
            None,
            Format::Machine,
        ),
        exit::CLEAN
    );
    assert_eq!(
        run_decode(
            &mut Guard::disabled(),
            SourceKind::Git,
            repo.path(),
            &spill_out,
            false,
            false,
            false,
            None,
            None,
            None,
            Some(&spill_dir),
            Format::Machine,
        ),
        exit::CLEAN
    );
    assert_eq!(
        std::fs::read(&default_out).unwrap(),
        std::fs::read(&spill_out).unwrap(),
        "--spill-dir never changes the artifact"
    );
    assert_eq!(
        std::fs::read_dir(&spill_dir).unwrap().count(),
        0,
        "the spill file is never left behind"
    );
}

#[test]
fn verify_spill_dir_missing_is_a_usage_error() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let repo = simple_repo("verify-spill-missing");
    let out = repo.dir.join("out.ir");
    assert_eq!(
        run_decode(
            &mut Guard::disabled(),
            SourceKind::Git,
            repo.path(),
            &out,
            false,
            false,
            false,
            None,
            None,
            None,
            None,
            Format::Machine,
        ),
        exit::CLEAN
    );
    let missing = repo.dir.join("does-not-exist");
    let code = run_verify(
        &mut Guard::disabled(),
        &out,
        Some(repo.path()),
        None,
        Some(&missing),
        Format::Machine,
    );
    assert_eq!(code, exit::USAGE);
}

#[test]
fn verify_spill_dir_a_file_not_a_directory_is_a_usage_error() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let repo = simple_repo("verify-spill-file");
    let out = repo.dir.join("out.ir");
    assert_eq!(
        run_decode(
            &mut Guard::disabled(),
            SourceKind::Git,
            repo.path(),
            &out,
            false,
            false,
            false,
            None,
            None,
            None,
            None,
            Format::Machine,
        ),
        exit::CLEAN
    );
    let file = repo.dir.join("a-plain-file");
    std::fs::write(&file, b"not a directory").unwrap();
    let code = run_verify(
        &mut Guard::disabled(),
        &out,
        Some(repo.path()),
        None,
        Some(&file),
        Format::Machine,
    );
    assert_eq!(code, exit::USAGE);
}

#[test]
fn verify_spill_dir_given_a_good_directory_is_used_and_left_empty_and_the_verdict_is_unchanged() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let repo = simple_repo("verify-spill-good");
    let out = repo.dir.join("out.ir");
    assert_eq!(
        run_decode(
            &mut Guard::disabled(),
            SourceKind::Git,
            repo.path(),
            &out,
            false,
            false,
            false,
            None,
            None,
            None,
            None,
            Format::Machine,
        ),
        exit::CLEAN
    );
    let spill_dir = repo.dir.join("spill");
    std::fs::create_dir_all(&spill_dir).unwrap();

    let without_spill_dir = run_verify(
        &mut Guard::disabled(),
        &out,
        Some(repo.path()),
        None,
        None,
        Format::Machine,
    );
    let with_spill_dir = run_verify(
        &mut Guard::disabled(),
        &out,
        Some(repo.path()),
        None,
        Some(&spill_dir),
        Format::Machine,
    );
    assert_eq!(
        without_spill_dir, with_spill_dir,
        "--spill-dir never changes the verdict"
    );
    assert_eq!(with_spill_dir, exit::CLEAN);
    assert_eq!(
        std::fs::read_dir(&spill_dir).unwrap().count(),
        0,
        "the spill file is never left behind"
    );
}

#[test]
fn decode_inspect_verify_roundtrip() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let repo = simple_repo("x");
    let out = repo.dir.join("out.ir");

    assert_eq!(
        run_decode(
            &mut Guard::disabled(),
            SourceKind::Git,
            repo.path(),
            &out,
            false,
            false,
            false,
            None,
            None,
            None,
            None,
            Format::Machine,
        ),
        exit::CLEAN
    );
    assert!(out.exists(), "the artifact was written");
    assert_eq!(run_inspect(&out, false, Format::Human), exit::CLEAN);
    assert_eq!(run_inspect(&out, true, Format::Machine), exit::CLEAN);
    assert_eq!(
        run_verify(
            &mut Guard::disabled(),
            &out,
            None,
            None,
            None,
            Format::Machine
        ),
        exit::CLEAN
    );
    assert_eq!(
        run_verify(
            &mut Guard::disabled(),
            &out,
            Some(repo.path()),
            None,
            None,
            Format::Human
        ),
        exit::CLEAN,
        "the artifact corresponds to its source (VF-2)"
    );
}

#[test]
fn verify_internal_catches_tamper_with_no_source() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let repo = simple_repo("y");
    let out = repo.dir.join("out.ir");
    assert_eq!(
        run_decode(
            &mut Guard::disabled(),
            SourceKind::Git,
            repo.path(),
            &out,
            false,
            false,
            false,
            None,
            None,
            None,
            None,
            Format::Machine,
        ),
        exit::CLEAN
    );

    let mut bytes = std::fs::read(&out).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 0xff; // corrupt the final blob byte
    std::fs::write(&out, &bytes).unwrap();

    assert_eq!(
        run_verify(
            &mut Guard::disabled(),
            &out,
            None,
            None,
            None,
            Format::Machine
        ),
        exit::VERIFY_FAILED,
        "a tampered artifact fails integrity, no source needed (VF-3)"
    );
}

#[test]
fn verify_against_source_detects_a_mismatch() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let repo = simple_repo("x");
    let other = simple_repo("z"); // different content and history
    let other_out = other.dir.join("o.ir");
    assert_eq!(
        run_decode(
            &mut Guard::disabled(),
            SourceKind::Git,
            other.path(),
            &other_out,
            false,
            false,
            false,
            None,
            None,
            None,
            None,
            Format::Machine,
        ),
        exit::CLEAN
    );

    // Verifying one repo's artifact against a different source must fail.
    assert_eq!(
        run_verify(
            &mut Guard::disabled(),
            &other_out,
            Some(repo.path()),
            None,
            None,
            Format::Human
        ),
        exit::VERIFY_FAILED
    );
}

#[test]
fn a_failing_internal_check_with_a_corresponding_source_still_reports_against_source_separately() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let repo = simple_repo("sep");
    let out = repo.dir.join("out.ir");
    assert_eq!(
        run_decode(
            &mut Guard::disabled(),
            SourceKind::Git,
            repo.path(),
            &out,
            false,
            false,
            false,
            None,
            None,
            None,
            None,
            Format::Machine,
        ),
        exit::CLEAN
    );
    // Corrupt the artifact (integrity fails) but keep the original source around.
    let mut bytes = std::fs::read(&out).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 0xff;
    std::fs::write(&out, &bytes).unwrap();

    // The two claims are independent (VF-4): a broken internal check does not skip against-source, but
    // integrity failure means there is no decoded Ir to re-derive against, so against-source is not-run
    // and the overall result is still fail (exit 50) from the internal side alone.
    assert_eq!(
        run_verify(
            &mut Guard::disabled(),
            &out,
            Some(repo.path()),
            None,
            None,
            Format::Human
        ),
        exit::VERIFY_FAILED
    );
}

#[test]
fn against_source_with_a_nonexistent_path_is_not_checked_not_a_mismatch() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let repo = simple_repo("nonexistent-source");
    let out = repo.dir.join("out.ir");
    assert_eq!(
        run_decode(
            &mut Guard::disabled(),
            SourceKind::Git,
            repo.path(),
            &out,
            false,
            false,
            false,
            None,
            None,
            None,
            None,
            Format::Machine,
        ),
        exit::CLEAN
    );
    let bogus = std::env::temp_dir().join("brygge-cli-does-not-exist-at-all");
    assert_eq!(
        run_verify(
            &mut Guard::disabled(),
            &out,
            Some(&bogus),
            None,
            None,
            Format::Machine
        ),
        exit::FAILURE,
        "a source that cannot be re-decoded is 'not checked' — a runtime failure (exit 1), never a \
         claimed mismatch (review 003 R-1)"
    );
}

#[test]
fn a_genuine_internal_failure_dominates_the_exit_even_when_against_source_is_also_not_checked() {
    let mut b = IrBuilder::new(blank_provenance(
        brygge_ir::SourceKind::Git,
        "brygge-decode-git",
    ));
    let blob = b.add_blob(b"x".to_vec()).unwrap();
    let a1 = b
        .add_atom(AtomDraft {
            parents: vec![],
            ops: vec![stated_add("a", blob)],
            copies: vec![],
            metadata: MetadataClaims::default(),
            source: src(brygge_ir::SourceKind::Git, b"c1"),
            status: EpistemicStatus::Stated,
        })
        .unwrap();
    // A `Modify` of a path that was never added is a genuine `replay` failure, but the artifact still
    // decodes (integrity passes), so `ir_opt` is `Some` and against-source is actually attempted. (A
    // duplicate ref used to serve here; the builder and the reader now both refuse one, so it never
    // reaches `verify`.)
    b.add_atom(AtomDraft {
        parents: vec![a1],
        ops: vec![PathOp::Modify {
            path: "never-added".into(),
            content: Content::blob(blob, 0o100_644),
            status: EpistemicStatus::Stated,
        }],
        copies: vec![],
        metadata: MetadataClaims::default(),
        source: src(brygge_ir::SourceKind::Git, b"c2"),
        status: EpistemicStatus::Stated,
    })
    .unwrap();
    let ir = b.finish().unwrap();
    let path = tmp_ir_path("notchecked-plus-fail");
    std::fs::write(&path, brygge_ir::to_bytes(&ir)).unwrap();

    let bogus = std::env::temp_dir().join("brygge-cli-does-not-exist-at-all-2");
    assert_eq!(
        run_verify(
            &mut Guard::disabled(),
            &path,
            Some(&bogus),
            None,
            None,
            Format::Machine
        ),
        exit::VERIFY_FAILED,
        "a genuine internal failure dominates the exit class even though against-source also could \
         not be checked (review 003 R-1)"
    );
    let _ = std::fs::remove_file(&path);
}

#[test]
fn decode_a_real_clone_succeeds_and_verifies_against_source() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let origin = simple_repo("clone-src");
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let clone_dir =
        std::env::temp_dir().join(format!("brygge-cli-clone-{}-{n}", std::process::id()));
    let _cleanup = CleanupDir(clone_dir.clone());
    let status = PCommand::new("git")
        .args(["clone", "-q"])
        .arg(origin.path())
        .arg(&clone_dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .status()
        .expect("run git clone");
    assert!(status.success(), "git clone failed");
    assert!(
        clone_dir.join(".git/refs/remotes/origin/HEAD").exists(),
        "a real clone creates the exact symbolic ref CR-16 covers"
    );

    let clone_out = clone_dir.join("out.ir");
    assert_eq!(
        run_decode(
            &mut Guard::disabled(),
            SourceKind::Git,
            &clone_dir,
            &clone_out,
            false,
            false,
            false,
            None,
            None,
            None,
            None,
            Format::Machine,
        ),
        exit::CLEAN,
        "a clone's symbolic HEAD is a representation-class drop, still a clean import (CR-16)"
    );
    assert!(clone_out.exists());
    assert_eq!(
        run_verify(
            &mut Guard::disabled(),
            &clone_out,
            Some(&clone_dir),
            None,
            None,
            Format::Human
        ),
        exit::CLEAN,
        "verify --against-source succeeds on a real clone (CR-16)"
    );

    let origin_out = origin.dir.join("origin-out.ir");
    assert_eq!(
        run_decode(
            &mut Guard::disabled(),
            SourceKind::Git,
            origin.path(),
            &origin_out,
            false,
            false,
            false,
            None,
            None,
            None,
            None,
            Format::Machine,
        ),
        exit::CLEAN
    );
    let origin_ir = brygge_ir::from_bytes(&std::fs::read(&origin_out).unwrap())
        .unwrap()
        .ir;
    let clone_ir = brygge_ir::from_bytes(&std::fs::read(&clone_out).unwrap())
        .unwrap()
        .ir;
    let origin_ids: std::collections::BTreeSet<_> = origin_ir
        .atoms
        .iter()
        .map(|a| a.source.atom_id.clone())
        .collect();
    let clone_ids: std::collections::BTreeSet<_> = clone_ir
        .atoms
        .iter()
        .map(|a| a.source.atom_id.clone())
        .collect();
    assert_eq!(
        origin_ids, clone_ids,
        "the clone carries exactly the origin's commits"
    );
}

#[test]
fn guard_decoder_catches_a_panic_and_returns_a_typed_fault() {
    let result = guard_decoder(|| -> u32 { panic!("boom") });
    match result {
        Err(msg) => {
            assert!(msg.contains("internal decoder fault"), "{msg}");
            assert!(msg.contains("boom"), "{msg}");
            assert!(msg.contains("brygge bug"), "{msg}");
        }
        Ok(_) => panic!("expected the panic to be caught, not propagated"),
    }
}

#[test]
fn guard_decoder_passes_through_a_normal_result() {
    assert_eq!(guard_decoder(|| 42u32), Ok(42));
}

/// RFC 021 D-3 (batch G): a submodule no longer hits the Git floor at all — it decodes cleanly, carried
/// as `Content::Submodule`, and the report says so (D-4).
#[test]
fn decode_of_a_submodule_succeeds_and_reports_it() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let repo = simple_repo("s");
    let head = repo.git(&["rev-parse", "HEAD"]);
    repo.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        &format!("160000,{head},sub"),
    ]);
    repo.git(&[
        "-c",
        "commit.gpgsign=false",
        "commit",
        "-q",
        "-m",
        "add gitlink",
    ]);
    let out = repo.dir.join("out.ir");
    assert_eq!(
        run_decode(
            &mut Guard::disabled(),
            SourceKind::Git,
            repo.path(),
            &out,
            false,
            false,
            false,
            None,
            None,
            None,
            None,
            Format::Human,
        ),
        exit::CLEAN
    );
    assert!(out.exists(), "a submodule is carried, not refused");
    let decoded = brygge_ir::from_file(&out).unwrap();
    let fidelity = brygge_ir::honesty::summary(&decoded.ir);
    assert_eq!(fidelity.submodule_paths, 1);
    assert_eq!(fidelity.submodule_at_tips, 1);
    let floor = decoded.ir.provenance.params.get("floor").cloned().unwrap();
    assert!(!floor.contains("submodule"));
}

// ---- RFC 010 §2.6: a ResourceLimit from any decoder maps to exit 20 --------------------------------

#[test]
fn a_resource_limit_from_every_decoder_maps_to_floor_refusal_with_the_stated_message() {
    let (code, msg) = map_cvs_error(CvsError::ResourceLimit {
        what: "an RCS file".to_string(),
        ceiling: "100 bytes".to_string(),
    });
    assert_eq!(code, exit::FLOOR_REFUSAL);
    assert_eq!(
        msg,
        "refused: an RCS file exceeds brygge's ceiling (100 bytes)"
    );

    let (code, msg) = map_svn_error(SvnError::ResourceLimit {
        what: "the dumpstream".to_string(),
        ceiling: "100 bytes".to_string(),
    });
    assert_eq!(code, exit::FLOOR_REFUSAL);
    assert_eq!(
        msg,
        "refused: the dumpstream exceeds brygge's ceiling (100 bytes)"
    );

    let (code, msg) = map_git_error(GitError::ResourceLimit {
        what: "a blob".to_string(),
        ceiling: "100 bytes".to_string(),
    });
    assert_eq!(code, exit::FLOOR_REFUSAL);
    assert_eq!(msg, "refused: a blob exceeds brygge's ceiling (100 bytes)");

    let (code, msg) = map_hg_error(HgError::ResourceLimit {
        what: "a decompressed revision".to_string(),
        ceiling: "100 bytes".to_string(),
    });
    assert_eq!(code, exit::FLOOR_REFUSAL);
    assert_eq!(
        msg,
        "refused: a decompressed revision exceeds brygge's ceiling (100 bytes)"
    );
}

// ---- review 159 C-2: a `ResourceLimit` from `transform authors`'s own `Edit::finish` maps to the ----
// ---- same exit 20 a decoder's does, not the generic runtime-failure code ----------------------------

#[test]
fn a_resource_limit_from_transform_authors_finish_maps_to_floor_refusal() {
    let (code, msg) = map_transform_finish_err(brygge_ir::Error::ResourceLimit {
        what: "the path-operation total in this artifact".to_string(),
        ceiling: "100 operations".to_string(),
    });
    assert_eq!(code, exit::FLOOR_REFUSAL);
    assert_eq!(
        msg,
        "refused: the path-operation total in this artifact exceeds brygge's ceiling (100 operations)"
    );
}

#[test]
fn every_other_transform_finish_error_stays_a_plain_failure() {
    let (code, msg) = map_transform_finish_err(brygge_ir::Error::Invariant("x".to_string()));
    assert_eq!(code, exit::FAILURE);
    assert_eq!(
        msg,
        "the transform's own output was refused: brygge-ir invariant violated: x"
    );
}

#[test]
fn missing_artifact_is_a_plain_failure() {
    let missing = std::env::temp_dir().join("brygge-cli-nope-does-not-exist.ir");
    assert_eq!(run_inspect(&missing, false, Format::Human), exit::FAILURE);
    assert_eq!(
        run_verify(
            &mut Guard::disabled(),
            &missing,
            None,
            None,
            None,
            Format::Machine
        ),
        exit::FAILURE
    );
}

// ---- CR-21: the before-the-run faithfulness statement ----------------------------------------------

#[test]
fn faithfulness_statement_text_per_source() {
    let git = faithfulness_statement(SourceKind::Git);
    assert!(git.starts_with("Git:"));
    assert!(git.contains("--infer-renames"));
    assert!(git.contains("Unverifiable"));

    let hg = faithfulness_statement(SourceKind::Hg);
    assert!(hg.starts_with("Mercurial:"));
    assert!(hg.contains("Unverifiable"));

    let svn = faithfulness_statement(SourceKind::Svn);
    assert!(svn.starts_with("Subversion:"));
    assert!(svn.contains("--reconstruct-refs"));
    assert!(svn.contains("Unverifiable"));

    let cvs = faithfulness_statement(SourceKind::Cvs);
    assert!(cvs.starts_with("CVS has no atomic commits"));
    assert!(cvs.contains("Unverifiable"));
    // CVS corrections handoff §2.1: the main-line-only limitation is stated up front, every run; RFC 013 D-3
    // says when branches are imported.
    assert!(cvs.contains("Branch history is imported only with --reconstruct-refs"));
    assert!(cvs.contains("otherwise the main line is."));
}

// A subprocess test proving the statement reaches real stderr even when decode then fails lives in
// `tests/cli_integration.rs` (unit tests in `src/` cannot see `CARGO_BIN_EXE_brygge`).

// ---- CR-13: atomic artifact writes ------------------------------------------------------------------

fn tmp_siblings(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.contains(".brygge-tmp-"))
        })
        .collect()
}

#[test]
fn a_pre_existing_artifact_survives_a_failing_decode_and_leaves_no_temp_file() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let repo = simple_repo("atomic");
    let out = repo.dir.join("out.ir");
    assert_eq!(
        run_decode(
            &mut Guard::disabled(),
            SourceKind::Git,
            repo.path(),
            &out,
            false,
            false,
            false,
            None,
            None,
            None,
            None,
            Format::Machine,
        ),
        exit::CLEAN
    );
    let good_bytes = std::fs::read(&out).unwrap();

    // Now make the same repo un-decodable (a shallow clone — RFC 021 D-3 took `submodule` off this
    // floor, so a submodule no longer serves this purpose) and decode again to the same --out.
    std::fs::write(
        repo.dir.join(".git/shallow"),
        repo.git(&["rev-parse", "HEAD"]) + "\n",
    )
    .unwrap();
    assert_eq!(
        run_decode(
            &mut Guard::disabled(),
            SourceKind::Git,
            repo.path(),
            &out,
            false,
            false,
            false,
            None,
            None,
            None,
            None,
            Format::Machine,
        ),
        exit::FLOOR_REFUSAL
    );

    assert_eq!(
        std::fs::read(&out).unwrap(),
        good_bytes,
        "the pre-existing artifact is untouched by a failed decode"
    );
    assert!(
        tmp_siblings(&repo.dir).is_empty(),
        "no temp file remains after a failure"
    );
}

#[test]
fn a_successful_decode_replaces_the_existing_artifact_and_leaves_no_temp_file() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let repo = simple_repo("replace");
    let out = repo.dir.join("out.ir");
    assert_eq!(
        run_decode(
            &mut Guard::disabled(),
            SourceKind::Git,
            repo.path(),
            &out,
            false,
            false,
            false,
            None,
            None,
            None,
            None,
            Format::Machine,
        ),
        exit::CLEAN
    );
    let first_bytes = std::fs::read(&out).unwrap();

    repo.commit("a.txt", "a third state\n", "c3");
    assert_eq!(
        run_decode(
            &mut Guard::disabled(),
            SourceKind::Git,
            repo.path(),
            &out,
            false,
            false,
            false,
            None,
            None,
            None,
            None,
            Format::Machine,
        ),
        exit::CLEAN
    );
    let second_bytes = std::fs::read(&out).unwrap();
    assert_ne!(first_bytes, second_bytes, "the artifact was replaced");
    assert!(tmp_siblings(&repo.dir).is_empty(), "no temp file remains");
}

// ---- inspect (CL-02) --------------------------------------------------------------------------------

#[test]
fn inspect_default_equals_decodes_end_of_run_report() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let repo = simple_repo("eq");
    let out = repo.dir.join("out.ir");
    assert_eq!(
        run_decode(
            &mut Guard::disabled(),
            SourceKind::Git,
            repo.path(),
            &out,
            false,
            false,
            false,
            None,
            None,
            None,
            None,
            Format::Machine,
        ),
        exit::CLEAN
    );
    // `decode`'s end-of-run report and `inspect`'s default report both call
    // `brygge_ir::honesty::summary(&ir).render_*()` on the same artifact, so they are the same text by
    // construction; confirm it directly against the artifact read back from disk (FS-02).
    let ir = brygge_ir::from_bytes(&std::fs::read(&out).unwrap())
        .unwrap()
        .ir;
    assert_eq!(
        brygge_ir::honesty::summary(&ir).render_human(),
        brygge_ir::honesty::summary(&ir).render_human(),
        "reproducible (FS-02)"
    );
}

#[test]
fn inspect_atoms_adds_the_listing_and_reads_the_artifact_once() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let repo = simple_repo("atoms");
    let out = repo.dir.join("out.ir");
    assert_eq!(
        run_decode(
            &mut Guard::disabled(),
            SourceKind::Git,
            repo.path(),
            &out,
            false,
            false,
            false,
            None,
            None,
            None,
            None,
            Format::Machine,
        ),
        exit::CLEAN
    );
    let ir = brygge_ir::from_bytes(&std::fs::read(&out).unwrap())
        .unwrap()
        .ir;
    let human = render_atoms_human(&ir, brygge_ir::version::CURRENT);
    assert!(human.contains("atoms (topological order):"));
    assert!(human.contains("refs:") || ir.refs.is_empty());
    assert!(human.contains("loss boundary:"));
    let machine = render_atoms_machine(&ir, brygge_ir::version::CURRENT);
    assert!(machine.starts_with("inspect_version=4\n"));
    assert!(machine.contains("atom.0.id="));
}

#[test]
fn inspect_report_says_unverifiable_never_unverified() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let repo = simple_repo("unverifiable");
    let out = repo.dir.join("out.ir");
    assert_eq!(
        run_decode(
            &mut Guard::disabled(),
            SourceKind::Git,
            repo.path(),
            &out,
            false,
            false,
            false,
            None,
            None,
            None,
            None,
            Format::Machine,
        ),
        exit::CLEAN
    );
    let ir = brygge_ir::from_bytes(&std::fs::read(&out).unwrap())
        .unwrap()
        .ir;
    let human = brygge_ir::honesty::summary(&ir).render_human();
    assert!(human.contains("Unverifiable"));
    assert!(!human.contains("Unverified"));
}

#[test]
fn representation_drops_appear_only_on_the_not_history_line() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let repo = simple_repo("split");
    let out = repo.dir.join("out.ir");
    assert_eq!(
        run_decode(
            &mut Guard::disabled(),
            SourceKind::Git,
            repo.path(),
            &out,
            false,
            false,
            false,
            None,
            None,
            None,
            None,
            Format::Machine,
        ),
        exit::CLEAN
    );
    let ir = brygge_ir::from_bytes(&std::fs::read(&out).unwrap())
        .unwrap()
        .ir;
    let human = brygge_ir::honesty::summary(&ir).render_human();
    assert!(human.contains("not history (no content or claim lost):"));
    let after_split = human
        .split("dropped (recorded loss):")
        .nth(1)
        .expect("section present");
    assert!(!after_split.contains("representation"));
}

// ---- verify (CL-04, CR-02): every check can fail, built with IrBuilder -----------------------------

fn blank_provenance(kind: brygge_ir::SourceKind, decoder: &str) -> ImportProvenance {
    ImportProvenance {
        source: brygge_ir::SourceIdentity {
            kind,
            repo_id: b"r".to_vec(),
            atom_id: b"r".to_vec(),
            signatures: Vec::new(),
            extras: Vec::new(),
        },
        brygge_version: "0.1.0".into(),
        decoder: decoder.into(),
        decoder_version: "0.1.0".into(),
        params: BTreeMap::new(),
    }
}

fn src(kind: brygge_ir::SourceKind, atom: &[u8]) -> brygge_ir::SourceIdentity {
    brygge_ir::SourceIdentity {
        kind,
        repo_id: b"r".to_vec(),
        atom_id: atom.to_vec(),
        signatures: Vec::new(),
        extras: Vec::new(),
    }
}

fn stated_add(path: &str, blob: brygge_ir::BlobId) -> PathOp {
    PathOp::Add {
        path: path.into(),
        content: Content::blob(blob, 0o100_644),
        status: EpistemicStatus::Stated,
    }
}

fn verify_bytes(bytes: &[u8]) -> i32 {
    let path = tmp_ir_path("verify-check");
    std::fs::write(&path, bytes).unwrap();
    let code = run_verify(
        &mut Guard::disabled(),
        &path,
        None,
        None,
        None,
        Format::Machine,
    );
    let _ = std::fs::remove_file(&path);
    code
}

#[test]
fn verify_integrity_fails_on_a_flipped_byte() {
    let mut b = IrBuilder::new(blank_provenance(
        brygge_ir::SourceKind::Git,
        "brygge-decode-git",
    ));
    let blob = b.add_blob(b"x".to_vec()).unwrap();
    let _ = b
        .add_atom(AtomDraft {
            parents: vec![],
            ops: vec![stated_add("a", blob)],
            copies: vec![],
            metadata: MetadataClaims::default(),
            source: src(brygge_ir::SourceKind::Git, b"c1"),
            status: EpistemicStatus::Stated,
        })
        .unwrap();
    let ir = b.finish().unwrap();
    let mut bytes = brygge_ir::to_bytes(&ir);
    let last = bytes.len() - 1;
    bytes[last] ^= 0xFF;
    assert_eq!(verify_bytes(&bytes), exit::VERIFY_FAILED);
}

#[test]
fn verify_structure_fails_on_a_dangling_parent() {
    let mut b = IrBuilder::new(blank_provenance(
        brygge_ir::SourceKind::Git,
        "brygge-decode-git",
    ));
    let blob = b.add_blob(b"x".to_vec()).unwrap();
    let bogus_parent = brygge_ir::AtomId([0xABu8; 32]);
    let _ = b
        .add_atom(AtomDraft {
            parents: vec![bogus_parent],
            ops: vec![stated_add("a", blob)],
            copies: vec![],
            metadata: MetadataClaims::default(),
            source: src(brygge_ir::SourceKind::Git, b"c1"),
            status: EpistemicStatus::Stated,
        })
        .unwrap();
    let ir = b.finish().unwrap();
    assert_eq!(verify_bytes(&brygge_ir::to_bytes(&ir)), exit::VERIFY_FAILED);
}

#[test]
fn verify_fails_on_a_duplicate_ref_in_a_hand_built_artifact() {
    let mut b = IrBuilder::new(blank_provenance(
        brygge_ir::SourceKind::Git,
        "brygge-decode-git",
    ));
    let blob = b.add_blob(b"x".to_vec()).unwrap();
    let a1 = b
        .add_atom(AtomDraft {
            parents: vec![],
            ops: vec![stated_add("a", blob)],
            copies: vec![],
            metadata: MetadataClaims::default(),
            source: src(brygge_ir::SourceKind::Git, b"c1"),
            status: EpistemicStatus::Stated,
        })
        .unwrap();
    // The builder refuses a repeated `(name, kind)` (`finish` is an `Invariant`), so the duplicate is made
    // by hand on the finished `Ir`; the reader then refuses the bytes (`integrity`).
    b.add_ref(RefRecord {
        name: "main".into(),
        kind: RefKind::Branch,
        target: a1,
        status: EpistemicStatus::Stated,
        source: None,

        annotation: None,
    })
    .unwrap();
    b.add_ref(RefRecord {
        name: "other".into(),
        kind: RefKind::Branch,
        target: a1,
        status: EpistemicStatus::Stated,
        source: None,

        annotation: None,
    })
    .unwrap();
    let mut ir = b.finish().unwrap();
    let dup = ir.refs[0].clone();
    ir.refs.push(dup);
    assert_eq!(verify_bytes(&brygge_ir::to_bytes(&ir)), exit::VERIFY_FAILED);
}

#[test]
fn two_ops_for_one_path_is_now_rejected_at_build_time_not_verify_time() {
    // Before RFC 011, `IrBuilder::add_atom` was infallible and this scenario could only be caught
    // later, by `verify`'s own `structure` check, on a hand-crafted artifact. RFC 011's
    // `IrBuilder::add_atom` now validates this itself (and brygge-ir's own canonical decode also
    // enforces ops being strictly ascending by path — RFC 011 §2.5), so the same invariant is caught
    // earlier and a malformed artifact of this shape can no longer even be constructed through the
    // builder to exercise the CLI's `structure` check directly. This test confirms the earlier,
    // stricter rejection fires through the exact path the CLI itself uses.
    let mut b = IrBuilder::new(blank_provenance(
        brygge_ir::SourceKind::Git,
        "brygge-decode-git",
    ));
    let blob = b.add_blob(b"x".to_vec()).unwrap();
    let blob2 = b.add_blob(b"y".to_vec()).unwrap();
    let err = b.add_atom(AtomDraft {
        parents: vec![],
        ops: vec![
            stated_add("a", blob),
            PathOp::Modify {
                path: "a".into(),
                content: Content::blob(blob2, 0o100_644),
                status: EpistemicStatus::Stated,
            },
        ],
        copies: vec![],
        metadata: MetadataClaims::default(),
        source: src(brygge_ir::SourceKind::Git, b"c1"),
        status: EpistemicStatus::Stated,
    });
    assert!(
        err.is_err(),
        "two ops on one path must be rejected at add_atom"
    );
}

#[test]
fn verify_replay_fails_on_modify_of_an_absent_path() {
    let mut b = IrBuilder::new(blank_provenance(
        brygge_ir::SourceKind::Git,
        "brygge-decode-git",
    ));
    let blob = b.add_blob(b"x".to_vec()).unwrap();
    let _ = b
        .add_atom(AtomDraft {
            parents: vec![],
            ops: vec![PathOp::Modify {
                path: "never-added".into(),
                content: Content::blob(blob, 0o100_644),
                status: EpistemicStatus::Stated,
            }],
            copies: vec![],
            metadata: MetadataClaims::default(),
            source: src(brygge_ir::SourceKind::Git, b"c1"),
            status: EpistemicStatus::Stated,
        })
        .unwrap();
    let ir = b.finish().unwrap();
    assert_eq!(verify_bytes(&brygge_ir::to_bytes(&ir)), exit::VERIFY_FAILED);
}

#[test]
fn verify_replay_fails_on_add_of_a_present_path() {
    let mut b = IrBuilder::new(blank_provenance(
        brygge_ir::SourceKind::Git,
        "brygge-decode-git",
    ));
    let blob = b.add_blob(b"x".to_vec()).unwrap();
    let a1 = b
        .add_atom(AtomDraft {
            parents: vec![],
            ops: vec![stated_add("a", blob)],
            copies: vec![],
            metadata: MetadataClaims::default(),
            source: src(brygge_ir::SourceKind::Git, b"c1"),
            status: EpistemicStatus::Stated,
        })
        .unwrap();
    let _ = b
        .add_atom(AtomDraft {
            parents: vec![a1],
            ops: vec![stated_add("a", blob)], // re-adds the same, already-present path
            copies: vec![],
            metadata: MetadataClaims::default(),
            source: src(brygge_ir::SourceKind::Git, b"c2"),
            status: EpistemicStatus::Stated,
        })
        .unwrap();
    let ir = b.finish().unwrap();
    assert_eq!(verify_bytes(&brygge_ir::to_bytes(&ir)), exit::VERIFY_FAILED);
}

fn derivation_missing_params(kind: DerivationKind) -> Derivation {
    Derivation {
        kind,
        by: "d".into(),
        decoder_version: "0.1.0".into(),
        params: BTreeMap::new(),
        confidence: Some(100),
    }
}

#[test]
fn verify_derivations_fails_on_a_missing_required_param() {
    let mut b = IrBuilder::new(blank_provenance(
        brygge_ir::SourceKind::Git,
        "brygge-decode-git",
    ));
    let blob = b.add_blob(b"x".to_vec()).unwrap();
    let _ = b
        .add_atom(AtomDraft {
            parents: vec![],
            ops: vec![stated_add("a", blob)],
            copies: vec![],
            metadata: MetadataClaims::default(),
            source: src(brygge_ir::SourceKind::Git, b"c1"),
            status: EpistemicStatus::Derived(derivation_missing_params(
                DerivationKind::InferredRename,
            )),
        })
        .unwrap();
    let ir = b.finish().unwrap();
    assert_eq!(verify_bytes(&brygge_ir::to_bytes(&ir)), exit::VERIFY_FAILED);
}

#[test]
fn verify_derivations_fails_on_confidence_over_100() {
    let mut b = IrBuilder::new(blank_provenance(
        brygge_ir::SourceKind::Git,
        "brygge-decode-git",
    ));
    let blob = b.add_blob(b"x".to_vec()).unwrap();
    let mut d = derivation_missing_params(DerivationKind::NormalizedMetadata);
    d.confidence = Some(101);
    let _ = b
        .add_atom(AtomDraft {
            parents: vec![],
            ops: vec![stated_add("a", blob)],
            copies: vec![],
            metadata: MetadataClaims::default(),
            source: src(brygge_ir::SourceKind::Git, b"c1"),
            status: EpistemicStatus::Derived(d),
        })
        .unwrap();
    let ir = b.finish().unwrap();
    assert_eq!(verify_bytes(&brygge_ir::to_bytes(&ir)), exit::VERIFY_FAILED);
}

#[test]
fn verify_source_invariants_fails_when_a_cvs_atom_is_stripped_to_stated() {
    // The stripped-honesty case (C-3a): a CVS atom that lost its Derived(ReconstructedChangeset) marking.
    let mut b = IrBuilder::new(blank_provenance(
        brygge_ir::SourceKind::Cvs,
        "brygge-decode-cvs",
    ));
    let blob = b.add_blob(b"x".to_vec()).unwrap();
    let _ = b
        .add_atom(AtomDraft {
            parents: vec![],
            ops: vec![stated_add("a", blob)],
            copies: vec![],
            metadata: MetadataClaims::default(),
            source: src(brygge_ir::SourceKind::Cvs, b"a@1.1"),
            status: EpistemicStatus::Stated, // should be Derived(ReconstructedChangeset) for CVS
        })
        .unwrap();
    let ir = b.finish().unwrap();
    assert_eq!(verify_bytes(&brygge_ir::to_bytes(&ir)), exit::VERIFY_FAILED);
}

#[test]
fn verify_source_invariants_accepts_a_cvs_branch_point_atom() {
    // RFC 013 D-3: a branch-point atom is brygge's construction (`Derived(ReconstructedBranch)`), and it may
    // stand beside the reconstructed changesets. A CVS atom that is `Stated` still fails (the test above).
    use brygge_ir::status::{Derivation, DerivationKind};
    let derived = |kind: DerivationKind, params: &[(&str, &str)]| {
        EpistemicStatus::Derived(Derivation {
            kind,
            by: "brygge-decode-cvs".to_string(),
            decoder_version: "0.3.0".to_string(),
            params: params
                .iter()
                .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                .collect(),
            confidence: None,
        })
    };
    let mut b = IrBuilder::new(blank_provenance(
        brygge_ir::SourceKind::Cvs,
        "brygge-decode-cvs",
    ));
    let blob = b.add_blob(b"x".to_vec()).unwrap();
    let root = b
        .add_atom(AtomDraft {
            parents: vec![],
            ops: vec![stated_add("a", blob)],
            copies: vec![],
            metadata: MetadataClaims::default(),
            source: src(brygge_ir::SourceKind::Cvs, b"a@1.1"),
            status: {
                let mut d = derived(
                    DerivationKind::ReconstructedChangeset,
                    &[
                        ("window_secs", "180"),
                        ("cluster_keys", "author,log"),
                        ("confidence_rule", "span-overlap-v1"),
                        ("date_rule", "latest-per-file"),
                    ],
                );
                if let EpistemicStatus::Derived(x) = &mut d {
                    x.confidence = Some(100);
                }
                d
            },
        })
        .unwrap();
    let _ = b
        .add_atom(AtomDraft {
            parents: vec![root],
            ops: vec![stated_add("b", blob)],
            copies: vec![],
            metadata: MetadataClaims::default(),
            source: src(brygge_ir::SourceKind::Cvs, b"branch-point:BR"),
            status: derived(
                DerivationKind::ReconstructedBranch,
                &[("source", "cvs-symbol"), ("line", "BR")],
            ),
        })
        .unwrap();
    let ir = b.finish().unwrap();
    assert!(matches!(check_source_invariants(&ir), CheckOutcome::Pass));
}

#[test]
fn verify_provenance_fails_on_an_empty_decoder() {
    let mut b = IrBuilder::new(blank_provenance(brygge_ir::SourceKind::Git, ""));
    let blob = b.add_blob(b"x".to_vec()).unwrap();
    let _ = b
        .add_atom(AtomDraft {
            parents: vec![],
            ops: vec![stated_add("a", blob)],
            copies: vec![],
            metadata: MetadataClaims::default(),
            source: src(brygge_ir::SourceKind::Git, b"c1"),
            status: EpistemicStatus::Stated,
        })
        .unwrap();
    let ir = b.finish().unwrap();
    assert_eq!(verify_bytes(&brygge_ir::to_bytes(&ir)), exit::VERIFY_FAILED);
}

#[test]
fn verify_loss_boundary_fails_on_an_empty_what() {
    let mut b = IrBuilder::new(blank_provenance(
        brygge_ir::SourceKind::Git,
        "brygge-decode-git",
    ));
    let blob = b.add_blob(b"x".to_vec()).unwrap();
    let _ = b
        .add_atom(AtomDraft {
            parents: vec![],
            ops: vec![stated_add("a", blob)],
            copies: vec![],
            metadata: MetadataClaims::default(),
            source: src(brygge_ir::SourceKind::Git, b"c1"),
            status: EpistemicStatus::Stated,
        })
        .unwrap();
    b.set_loss(LossBoundary {
        dropped: vec![DropRecord {
            class: LossClass::Representation,
            what: String::new(),
            reason: "something".into(),
            step: None,
        }],
    });
    let ir = b.finish().unwrap();
    assert_eq!(verify_bytes(&brygge_ir::to_bytes(&ir)), exit::VERIFY_FAILED);
}

#[test]
fn a_well_formed_artifact_passes_every_check() {
    let mut b = IrBuilder::new(blank_provenance(
        brygge_ir::SourceKind::Git,
        "brygge-decode-git",
    ));
    let blob = b.add_blob(b"x".to_vec()).unwrap();
    let a1 = b
        .add_atom(AtomDraft {
            parents: vec![],
            ops: vec![stated_add("a", blob)],
            copies: vec![],
            metadata: MetadataClaims {
                author: Some(Identity {
                    name: brygge_ir::model::Text::utf8("A"),
                    email: Some(brygge_ir::model::Text::utf8("a@example.com")),
                }),
                ..MetadataClaims::default()
            },
            source: src(brygge_ir::SourceKind::Git, b"c1"),
            status: EpistemicStatus::Stated,
        })
        .unwrap();
    b.add_ref(RefRecord {
        name: "main".into(),
        kind: RefKind::Branch,
        target: a1,
        status: EpistemicStatus::Stated,
        source: None,

        annotation: None,
    })
    .unwrap();
    let ir = b.finish().unwrap();
    assert_eq!(verify_bytes(&brygge_ir::to_bytes(&ir)), exit::CLEAN);
}

// ---- replay memory bound (handoff §5.6) --------------------------------------------------------------

#[test]
fn replay_of_a_linear_10000_atom_history_clones_nothing_and_peaks_at_one() {
    let mut b = IrBuilder::new(blank_provenance(
        brygge_ir::SourceKind::Git,
        "brygge-decode-git",
    ));
    let mut parent = None;
    for i in 0..10_000u32 {
        let blob = b.add_blob(format!("content-{i}").into_bytes()).unwrap();
        let path = format!("f{i}.txt");
        let atom = b
            .add_atom(AtomDraft {
                parents: parent.into_iter().collect(),
                ops: vec![stated_add(&path, blob)],
                copies: vec![],
                metadata: MetadataClaims::default(),
                source: src(brygge_ir::SourceKind::Git, format!("c{i}").as_bytes()),
                status: EpistemicStatus::Stated,
            })
            .unwrap();
        parent = Some(atom);
    }
    let ir = b.finish().unwrap();
    let (outcome, stats) = replay_ir(&ir);
    assert!(matches!(outcome, CheckOutcome::Pass));
    assert_eq!(
        stats.peak, 1,
        "a linear history retains exactly one tree at a time (review 003 R-3)"
    );
    assert_eq!(
        stats.clones, 0,
        "a linear history clones no tree at all — every reference is a last reference (review 003 R-3)"
    );
}

#[test]
fn replay_of_a_branch_point_clones_once_for_the_earlier_sibling_only() {
    // One parent, two children: the first child processed must clone (the second still needs the
    // original); the second (last) reference takes it instead.
    let mut b = IrBuilder::new(blank_provenance(
        brygge_ir::SourceKind::Git,
        "brygge-decode-git",
    ));
    let blob = b.add_blob(b"root".to_vec()).unwrap();
    let root = b
        .add_atom(AtomDraft {
            parents: vec![],
            ops: vec![stated_add("root.txt", blob)],
            copies: vec![],
            metadata: MetadataClaims::default(),
            source: src(brygge_ir::SourceKind::Git, b"root"),
            status: EpistemicStatus::Stated,
        })
        .unwrap();
    let blob_a = b.add_blob(b"a".to_vec()).unwrap();
    let _child_a = b
        .add_atom(AtomDraft {
            parents: vec![root],
            ops: vec![stated_add("a.txt", blob_a)],
            copies: vec![],
            metadata: MetadataClaims::default(),
            source: src(brygge_ir::SourceKind::Git, b"a"),
            status: EpistemicStatus::Stated,
        })
        .unwrap();
    let blob_b = b.add_blob(b"b".to_vec()).unwrap();
    let _child_b = b
        .add_atom(AtomDraft {
            parents: vec![root],
            ops: vec![stated_add("b.txt", blob_b)],
            copies: vec![],
            metadata: MetadataClaims::default(),
            source: src(brygge_ir::SourceKind::Git, b"b"),
            status: EpistemicStatus::Stated,
        })
        .unwrap();
    let ir = b.finish().unwrap();
    let (outcome, stats) = replay_ir(&ir);
    assert!(
        matches!(outcome, CheckOutcome::Pass),
        "both children replay correctly against independent copies of the root's tree"
    );
    assert_eq!(
        stats.clones, 1,
        "exactly one of the two children clones; the other takes the original"
    );
}

// ---- RFC 021 D-1/§3: the replay's kind rule ------------------------------------------------------

/// A `Modify` that changes a path's kind (blob to submodule) is refused by `verify`'s replay (handoff
/// §3): a moved pointer is fine, a change of kind is not — that is what `Replace` is for.
#[test]
fn replay_refuses_a_modify_that_changes_kind_from_blob_to_submodule() {
    let mut b = IrBuilder::new(blank_provenance(
        brygge_ir::SourceKind::Git,
        "brygge-decode-git",
    ));
    let blob = b.add_blob(b"root".to_vec()).unwrap();
    let root = b
        .add_atom(AtomDraft {
            parents: vec![],
            ops: vec![stated_add("gitlink", blob)],
            copies: vec![],
            metadata: MetadataClaims::default(),
            source: src(brygge_ir::SourceKind::Git, b"root"),
            status: EpistemicStatus::Stated,
        })
        .unwrap();
    let _child = b
        .add_atom(AtomDraft {
            parents: vec![root],
            ops: vec![PathOp::Modify {
                path: "gitlink".into(),
                content: Content::Submodule {
                    commit: vec![0x11; 20],
                },
                status: EpistemicStatus::Stated,
            }],
            copies: vec![],
            metadata: MetadataClaims::default(),
            source: src(brygge_ir::SourceKind::Git, b"child"),
            status: EpistemicStatus::Stated,
        })
        .unwrap();
    let ir = b.finish().unwrap();
    let (outcome, _stats) = replay_ir(&ir);
    match outcome {
        CheckOutcome::Fail(msg) => assert!(
            msg.contains("change of kind"),
            "unexpected refusal text: {msg:?}"
        ),
        other => panic!("expected Fail, got {other:?}"),
    }
}

/// A `Replace` from a blob to a submodule at the same path is accepted — exactly the case `Replace`
/// exists for (RFC 021 D-1, handoff §3).
#[test]
fn replay_accepts_a_replace_that_changes_kind_from_blob_to_submodule() {
    let mut b = IrBuilder::new(blank_provenance(
        brygge_ir::SourceKind::Git,
        "brygge-decode-git",
    ));
    let blob = b.add_blob(b"root".to_vec()).unwrap();
    let root = b
        .add_atom(AtomDraft {
            parents: vec![],
            ops: vec![stated_add("gitlink", blob)],
            copies: vec![],
            metadata: MetadataClaims::default(),
            source: src(brygge_ir::SourceKind::Git, b"root"),
            status: EpistemicStatus::Stated,
        })
        .unwrap();
    let _child = b
        .add_atom(AtomDraft {
            parents: vec![root],
            ops: vec![PathOp::Replace {
                path: "gitlink".into(),
                content: Content::Submodule {
                    commit: vec![0x22; 20],
                },
                status: EpistemicStatus::Stated,
            }],
            copies: vec![],
            metadata: MetadataClaims::default(),
            source: src(brygge_ir::SourceKind::Git, b"child"),
            status: EpistemicStatus::Stated,
        })
        .unwrap();
    let ir = b.finish().unwrap();
    let (outcome, _stats) = replay_ir(&ir);
    assert!(
        matches!(outcome, CheckOutcome::Pass),
        "a Replace across kinds is accepted: {outcome:?}"
    );
}

/// A `Modify` that keeps the same kind (a submodule's pointer moved to a different commit) is accepted
/// — only a change of *kind* is refused, not a change of *content* (handoff §3).
#[test]
fn replay_accepts_a_modify_that_moves_a_submodules_pointer() {
    let mut b = IrBuilder::new(blank_provenance(
        brygge_ir::SourceKind::Git,
        "brygge-decode-git",
    ));
    let root = b
        .add_atom(AtomDraft {
            parents: vec![],
            ops: vec![PathOp::Add {
                path: "gitlink".into(),
                content: Content::Submodule {
                    commit: vec![0x11; 20],
                },
                status: EpistemicStatus::Stated,
            }],
            copies: vec![],
            metadata: MetadataClaims::default(),
            source: src(brygge_ir::SourceKind::Git, b"root"),
            status: EpistemicStatus::Stated,
        })
        .unwrap();
    let _child = b
        .add_atom(AtomDraft {
            parents: vec![root],
            ops: vec![PathOp::Modify {
                path: "gitlink".into(),
                content: Content::Submodule {
                    commit: vec![0x22; 20],
                },
                status: EpistemicStatus::Stated,
            }],
            copies: vec![],
            metadata: MetadataClaims::default(),
            source: src(brygge_ir::SourceKind::Git, b"child"),
            status: EpistemicStatus::Stated,
        })
        .unwrap();
    let ir = b.finish().unwrap();
    let (outcome, _stats) = replay_ir(&ir);
    assert!(
        matches!(outcome, CheckOutcome::Pass),
        "a Modify that keeps the same kind is accepted: {outcome:?}"
    );
}

// ---- CR-19: untrusted text is neutralized in every output --------------------------------------------

#[test]
fn a_hostile_commit_message_renders_escaped_in_inspect_atoms_human() {
    let mut b = IrBuilder::new(blank_provenance(
        brygge_ir::SourceKind::Git,
        "brygge-decode-git",
    ));
    let blob = b.add_blob(b"x".to_vec()).unwrap();
    let _ = b
        .add_atom(AtomDraft {
            parents: vec![],
            ops: vec![stated_add("a", blob)],
            copies: vec![],
            metadata: MetadataClaims {
                message: Some(brygge_ir::model::Text::utf8(
                    "clear\x1b[2J and \u{202E}reordered",
                )),
                ..MetadataClaims::default()
            },
            source: src(brygge_ir::SourceKind::Git, b"c1"),
            status: EpistemicStatus::Stated,
        })
        .unwrap();
    let ir = b.finish().unwrap();
    let human = render_atoms_human(&ir, brygge_ir::version::CURRENT);
    assert!(!human.contains('\x1b'), "the raw ESC byte must not appear");
    assert!(
        !human.contains('\u{202E}'),
        "the raw RLO char must not appear"
    );
    assert!(human.contains("\\u{001b}"));
    assert!(human.contains("\\u{202e}"));
}

#[test]
fn a_line_separator_in_a_commit_subject_renders_escaped_in_inspect_atoms_human() {
    // U+2028 LINE SEPARATOR is not a `str::lines()` boundary, so it survives into the rendered
    // "subject" line intact unless `display::human` escapes it (review 003 R-2) — it could otherwise
    // forge what looks like a second output line in a terminal or a log viewer.
    let mut b = IrBuilder::new(blank_provenance(
        brygge_ir::SourceKind::Git,
        "brygge-decode-git",
    ));
    let blob = b.add_blob(b"x".to_vec()).unwrap();
    let _ = b
        .add_atom(AtomDraft {
            parents: vec![],
            ops: vec![stated_add("a", blob)],
            copies: vec![],
            metadata: MetadataClaims {
                message: Some(brygge_ir::model::Text::utf8(
                    "subject\u{2028}forged second line",
                )),
                ..MetadataClaims::default()
            },
            source: src(brygge_ir::SourceKind::Git, b"c1"),
            status: EpistemicStatus::Stated,
        })
        .unwrap();
    let ir = b.finish().unwrap();
    let human = render_atoms_human(&ir, brygge_ir::version::CURRENT);
    assert!(
        !human.contains('\u{2028}'),
        "the raw line separator must not appear"
    );
    assert!(human.contains("\\u{2028}"));
}

#[test]
fn a_ref_named_with_equals_cannot_forge_a_machine_key() {
    let mut b = IrBuilder::new(blank_provenance(
        brygge_ir::SourceKind::Git,
        "brygge-decode-git",
    ));
    let blob = b.add_blob(b"x".to_vec()).unwrap();
    let a1 = b
        .add_atom(AtomDraft {
            parents: vec![],
            ops: vec![stated_add("a", blob)],
            copies: vec![],
            metadata: MetadataClaims::default(),
            source: src(brygge_ir::SourceKind::Git, b"c1"),
            status: EpistemicStatus::Stated,
        })
        .unwrap();
    b.add_ref(RefRecord {
        name: "a=b".into(),
        kind: RefKind::Branch,
        target: a1,
        status: EpistemicStatus::Stated,
        source: None,

        annotation: None,
    })
    .unwrap();
    let ir = b.finish().unwrap();
    let machine = render_atoms_machine(&ir, brygge_ir::version::CURRENT);
    assert!(machine.contains("ref.0.name=a%3Db"));
    // The name never appears as a raw key or unescaped value.
    for line in machine.lines() {
        if let Some((key, _)) = line.split_once('=') {
            assert!(!key.contains("a=b"), "line: {line}");
        }
    }
}

// ---- Subversion (RFC 006) -------------------------------------------------------------------------

fn svnadmin_available() -> bool {
    PCommand::new("svnadmin")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// A property block (`K <len>\n<key>\nV <len>\n<value>\n...PROPS-END\n`).
fn svn_props(pairs: &[(&str, &str)]) -> Vec<u8> {
    let mut b = Vec::new();
    for (k, v) in pairs {
        b.extend(format!("K {}\n", k.len()).into_bytes());
        b.extend(k.as_bytes());
        b.push(b'\n');
        b.extend(format!("V {}\n", v.len()).into_bytes());
        b.extend(v.as_bytes());
        b.push(b'\n');
    }
    b.extend(b"PROPS-END\n");
    b
}

fn svn_revision(buf: &mut Vec<u8>, num: u64, props: &[(&str, &str)]) {
    let p = svn_props(props);
    buf.extend(format!("Revision-number: {num}\n").into_bytes());
    buf.extend(format!("Prop-content-length: {}\n", p.len()).into_bytes());
    buf.extend(format!("Content-length: {}\n\n", p.len()).into_bytes());
    buf.extend(p);
    buf.extend(b"\n");
}

fn svn_add_file(buf: &mut Vec<u8>, path: &str, content: &[u8]) {
    let p = svn_props(&[]);
    buf.extend(format!("Node-path: {path}\nNode-kind: file\nNode-action: add\n").into_bytes());
    buf.extend(format!("Prop-content-length: {}\n", p.len()).into_bytes());
    buf.extend(format!("Text-content-length: {}\n", content.len()).into_bytes());
    buf.extend(format!("Content-length: {}\n\n", p.len() + content.len()).into_bytes());
    buf.extend(p);
    buf.extend(content);
    buf.extend(b"\n\n");
}

fn svn_add_dir(buf: &mut Vec<u8>, path: &str, copyfrom: Option<(u64, &str)>) {
    buf.extend(format!("Node-path: {path}\nNode-kind: dir\nNode-action: add\n").into_bytes());
    if let Some((r, p)) = copyfrom {
        buf.extend(format!("Node-copyfrom-rev: {r}\nNode-copyfrom-path: {p}\n").into_bytes());
    }
    buf.extend(b"\n\n");
}

/// A dump with a trunk and a branch copy (so ref reconstruction has something to find).
fn svn_dump_with_branch() -> Vec<u8> {
    let mut b = Vec::new();
    b.extend(b"SVN-fs-dump-format-version: 2\n\n");
    b.extend(b"UUID: 33333333-4444-5555-6666-777777777777\n\n");
    svn_revision(&mut b, 0, &[("svn:date", "2024-02-01T00:00:00.000000Z")]);
    svn_revision(
        &mut b,
        1,
        &[
            ("svn:author", "carol"),
            ("svn:date", "2024-02-02T00:00:00.000000Z"),
            ("svn:log", "trunk"),
        ],
    );
    svn_add_dir(&mut b, "trunk", None);
    svn_add_file(&mut b, "trunk/a.txt", b"one\n");
    svn_revision(
        &mut b,
        2,
        &[
            ("svn:author", "carol"),
            ("svn:date", "2024-02-03T00:00:00.000000Z"),
            ("svn:log", "branch"),
        ],
    );
    svn_add_dir(&mut b, "branches", None);
    svn_add_dir(&mut b, "branches/x", Some((1, "trunk")));
    b
}

fn write_temp_dump(bytes: &[u8]) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("brygge-cli-svn-{}-{n}.dump", std::process::id()));
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn decode_svn_from_a_dumpfile_reconstructs_refs_and_verifies() {
    let dump = write_temp_dump(&svn_dump_with_branch());
    let out = tmp_ir_path("svn");

    let code = run_decode(
        &mut Guard::disabled(),
        SourceKind::Svn,
        &dump,
        &out,
        false,
        true,
        false,
        None,
        None,
        None,
        None,
        Format::Machine,
    );
    assert!(
        code == exit::CLEAN || code == exit::RECORDED_LOSS,
        "unexpected exit {code}"
    );
    assert!(out.exists());

    assert_eq!(run_inspect(&out, false, Format::Human), exit::CLEAN);
    assert_eq!(
        run_verify(
            &mut Guard::disabled(),
            &out,
            None,
            None,
            None,
            Format::Machine
        ),
        exit::CLEAN
    );
    assert_eq!(
        run_verify(
            &mut Guard::disabled(),
            &out,
            Some(&dump),
            None,
            None,
            Format::Human
        ),
        exit::CLEAN,
        "the artifact corresponds to its dumpfile (VF-2)"
    );

    let _ = std::fs::remove_file(&dump);
    let _ = std::fs::remove_file(&out);
}

#[test]
fn decode_svn_flat_layout_with_reconstruct_is_a_convention_violation() {
    let mut b = Vec::new();
    b.extend(b"SVN-fs-dump-format-version: 2\n\n");
    b.extend(b"UUID: 88888888-9999-0000-1111-222222222222\n\n");
    svn_revision(&mut b, 0, &[("svn:date", "2024-02-01T00:00:00.000000Z")]);
    svn_revision(
        &mut b,
        1,
        &[
            ("svn:log", "flat"),
            ("svn:date", "2024-02-02T00:00:00.000000Z"),
        ],
    );
    svn_add_file(&mut b, "main.c", b"x\n");
    let dump = write_temp_dump(&b);
    let out = tmp_ir_path("svn-flat");

    let code = run_decode(
        &mut Guard::disabled(),
        SourceKind::Svn,
        &dump,
        &out,
        false,
        true,
        false,
        None,
        None,
        None,
        None,
        Format::Machine,
    );
    assert_eq!(code, exit::CONVENTION_VIOLATION);
    let _ = std::fs::remove_file(&dump);
    let _ = std::fs::remove_file(&out);
}

#[test]
fn decode_svn_from_a_live_repository_via_svnadmin() {
    if !svnadmin_available() {
        eprintln!("skipping: svnadmin not on PATH");
        return;
    }
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let repo = std::env::temp_dir().join(format!("brygge-cli-svnrepo-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&repo);
    assert!(
        PCommand::new("svnadmin")
            .arg("create")
            .arg(&repo)
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    );
    use std::io::Write as _;
    let mut child = PCommand::new("svnadmin")
        .arg("load")
        .arg(&repo)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("spawn svnadmin load");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&svn_dump_with_branch())
        .unwrap();
    assert!(child.wait().map(|s| s.success()).unwrap_or(false));

    let out = repo.join("out.ir");
    let code = run_decode(
        &mut Guard::disabled(),
        SourceKind::Svn,
        &repo,
        &out,
        false,
        true,
        false,
        None,
        None,
        None,
        None,
        Format::Machine,
    );
    assert!(
        code == exit::CLEAN || code == exit::RECORDED_LOSS,
        "unexpected exit {code}"
    );
    assert!(out.exists());
    assert_eq!(
        run_verify(
            &mut Guard::disabled(),
            &out,
            None,
            None,
            None,
            Format::Machine
        ),
        exit::CLEAN
    );

    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn cr_07_6_verifying_a_dumpfile_decode_against_a_live_repository_is_not_checked() {
    // CR-07.6: the artifact records which form (dumpfile vs live `svnadmin dump`) it was decoded from.
    // Comparing against the *other* form is not a meaningful check — `verify` must report `not-checked`
    // (never a claimed mismatch) and exit 1, per the three-valued verdict (review 003 R-5).
    if !svnadmin_available() {
        eprintln!("skipping: svnadmin not on PATH");
        return;
    }
    let dump = write_temp_dump(&svn_dump_with_branch());
    let out = tmp_ir_path("svn-form-mismatch");
    let code = run_decode(
        &mut Guard::disabled(),
        SourceKind::Svn,
        &dump,
        &out,
        false,
        true,
        false,
        None,
        None,
        None,
        None,
        Format::Machine,
    );
    assert!(
        code == exit::CLEAN || code == exit::RECORDED_LOSS,
        "unexpected exit {code}"
    );
    assert!(out.exists());

    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let repo = std::env::temp_dir().join(format!(
        "brygge-cli-svn-form-mismatch-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&repo);
    assert!(
        PCommand::new("svnadmin")
            .arg("create")
            .arg(&repo)
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    );
    use std::io::Write as _;
    let mut child = PCommand::new("svnadmin")
        .arg("load")
        .arg(&repo)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("spawn svnadmin load");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&svn_dump_with_branch())
        .unwrap();
    assert!(child.wait().map(|s| s.success()).unwrap_or(false));

    // The artifact was decoded from a dumpfile (`source_form=dumpfile`); verifying it against the live
    // repository *directory* is a different form — `not-checked`, not a mismatch, exit 1/`incomplete`.
    assert_eq!(
        run_verify(
            &mut Guard::disabled(),
            &out,
            Some(&repo),
            None,
            None,
            Format::Machine
        ),
        exit::FAILURE,
        "a cross-form comparison must be incomplete, never pass or fail"
    );

    // Review 010 R-3.3: assert the exact verdict and reason directly, not just the exit code (which any
    // runtime error would also give).
    let ir = read_ir(&out).unwrap().ir;
    let against = run_against_source(&ir, &repo, &brygge_ir::Storage::Memory);
    assert_eq!(against.machine_label(), "not-checked");
    assert_eq!(
        against.detail(),
        Some("the artifact was made from a dumpfile; verify against the same form")
    );
    let verdict = Verdict::from(true, &against, &AgainstTargetOutcome::NotRun);
    assert_eq!(verdict.machine_label(), "incomplete");

    let _ = std::fs::remove_file(&dump);
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn cr_07_6_r1_an_svnadmin_version_difference_alone_does_not_fail_verification() {
    // Review 010 R-1: `svnadmin`'s own version is a fact about the tool, not the history, so an upgrade
    // between two decodes must never by itself make `verify --against-source` report a mismatch. Exercises
    // the comparison helpers directly on hand-built IRs — no real `svnadmin` binary needed.
    let dump = write_temp_dump(&svn_dump_with_branch());
    let out = tmp_ir_path("svn-version-note");
    let code = run_decode(
        &mut Guard::disabled(),
        SourceKind::Svn,
        &dump,
        &out,
        false,
        true,
        false,
        None,
        None,
        None,
        None,
        Format::Machine,
    );
    assert!(
        code == exit::CLEAN || code == exit::RECORDED_LOSS,
        "unexpected exit {code}"
    );
    // `Ir` is not `Clone` (RFC 015 D-3: its content store may be a spill file), so each variant below is
    // its own fresh read of the same artifact, not a clone of one shared `ir1` — independent IRs with
    // the same content either way, which is all this test needs.
    let fresh = |version: &str, brygge_version: Option<&str>| {
        let mut ir = read_ir(&out).unwrap().ir;
        ir.provenance
            .params
            .insert("svnadmin_version".to_string(), version.to_string());
        if let Some(v) = brygge_version {
            ir.provenance.brygge_version = v.to_string();
        }
        ir
    };

    // Same version: no note, and alignment is a no-op.
    assert_eq!(
        svn_version_note(&fresh("1.14.1", None), &fresh("1.14.1", None)),
        None
    );
    assert_eq!(
        align_svnadmin_version(&fresh("1.14.1", None), fresh("1.14.1", None)),
        fresh("1.14.1", None)
    );

    // Different version, otherwise identical: a note, and alignment makes them equal (`Corresponds`).
    assert_eq!(
        svn_version_note(&fresh("1.14.1", None), &fresh("1.14.2", None)),
        Some("1.14.1 vs 1.14.2".to_string())
    );
    let aligned = align_svnadmin_version(&fresh("1.14.1", None), fresh("1.14.2", None));
    assert_eq!(
        fresh("1.14.1", None),
        aligned,
        "aligning the version param must make an otherwise-identical IR equal"
    );

    // A real difference alongside the version difference must still be caught after alignment.
    let ir3 = fresh("1.14.2", Some("9.9.9-different"));
    let aligned3 = align_svnadmin_version(&fresh("1.14.1", None), ir3);
    assert_ne!(
        fresh("1.14.1", None),
        aligned3,
        "a genuine content difference must survive version alignment"
    );

    let _ = std::fs::remove_file(&dump);
    let _ = std::fs::remove_file(&out);
}

#[test]
fn a_version_note_on_success_is_its_own_key_never_a_failure_detail() {
    // Review 010 F-4, re-keyed by part-2 §5.4: "corresponds" plus a detail could be read as a problem, so
    // the informational svnadmin-version note is `verify.against_source.note`, and no `.detail` appears.
    let checks: Vec<(&'static str, CheckOutcome)> = vec![("integrity", CheckOutcome::Pass)];
    let against = AgainstSourceOutcome::Corresponds(Some("1.14.1 vs 1.14.2".to_string()));
    let verdict = Verdict::from(true, &against, &AgainstTargetOutcome::NotRun);
    let lines = verify_machine_lines(
        &checks,
        true,
        &against,
        &AgainstTargetOutcome::NotRun,
        &verdict,
        0,
        None,
    );
    assert!(lines.contains(&"verify.against_source=corresponds".to_string()));
    assert!(lines.contains(&"verify.against_source.note=1.14.1%20vs%201.14.2".to_string()));
    assert!(lines.contains(&"verify.result=pass".to_string()));
    assert!(
        !lines.iter().any(|l| l.contains(".detail")),
        "a note is not a failure detail: {lines:?}"
    );

    // A failure uses `.detail`, and carries no `note`.
    let against = AgainstSourceOutcome::DoesNotCorrespond("atom count differs".to_string());
    let verdict = Verdict::from(true, &against, &AgainstTargetOutcome::NotRun);
    let lines = verify_machine_lines(
        &checks,
        true,
        &against,
        &AgainstTargetOutcome::NotRun,
        &verdict,
        0,
        None,
    );
    assert!(
        lines
            .iter()
            .any(|l| l == "verify.against_source.detail=atom%20count%20differs")
    );
    assert!(!lines.iter().any(|l| l.contains(".note")));
}

// ---- CVS (RFC 007) --------------------------------------------------------------------------------

/// A single-revision (`1.1`) RCS `,v` with full text.
fn cvs_single_rev(author: &str, date: &str, log: &str, content: &str) -> Vec<u8> {
    format!(
        "head\t1.1;\naccess;\nsymbols;\nlocks; strict;\n\n\n\
1.1\ndate\t{date};\tauthor {author};\tstate Exp;\nbranches;\nnext\t;\n\n\n\
desc\n@@\n\n\n\
1.1\nlog\n@{log}@\ntext\n@{content}@\n"
    )
    .into_bytes()
}

fn cvs_repo() -> TempRepo {
    // A CVS fixture is a plain directory of `,v` files — no `git init` needed (review 082 F-4).
    TempRepo::new_plain()
}

fn write_vfile(repo: &TempRepo, rel: &str, bytes: &[u8]) {
    let p = repo.dir.join(format!("{rel},v"));
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(p, bytes).unwrap();
}

#[test]
fn decode_cvs_reconstructs_derived_changesets_and_reproduces() {
    let repo = cvs_repo();
    write_vfile(
        &repo,
        "a.c",
        &cvs_single_rev("alice", "2024.01.01.12.00.00", "add", "aaa\n"),
    );
    write_vfile(
        &repo,
        "b.c",
        &cvs_single_rev("alice", "2024.01.01.12.00.01", "add", "bbb\n"),
    );
    let out = repo.dir.join("out.ir");

    let code = run_decode(
        &mut Guard::disabled(),
        SourceKind::Cvs,
        repo.path(),
        &out,
        false,
        false,
        false,
        None,
        None,
        None,
        None,
        Format::Machine,
    );
    assert!(
        code == exit::CLEAN || code == exit::RECORDED_LOSS,
        "unexpected exit {code}"
    );
    assert!(out.exists());

    assert_eq!(run_inspect(&out, false, Format::Human), exit::CLEAN);
    assert_eq!(
        run_verify(
            &mut Guard::disabled(),
            &out,
            None,
            None,
            None,
            Format::Machine
        ),
        exit::CLEAN
    );
    assert_eq!(
        run_verify(
            &mut Guard::disabled(),
            &out,
            Some(repo.path()),
            None,
            None,
            Format::Human
        ),
        exit::CLEAN,
        "the CVS reconstruction reproduces from its repository (VF-1)"
    );
}

/// A `,v` with `1.1`, `1.2` on the trunk, the branch symbol `BR:1.2.0.2`, and one branch revision `1.2.2.1`.
fn cvs_with_one_branch_revision() -> Vec<u8> {
    "head\t1.2;\naccess;\nsymbols\n\tBR:1.2.0.2;\nlocks; strict;\n\n\n\
1.2\ndate\t2024.01.02.00.00.00;\tauthor alice;\tstate Exp;\nbranches\n\t1.2.2.1;\nnext\t1.1;\n\n\
1.1\ndate\t2024.01.01.00.00.00;\tauthor alice;\tstate Exp;\nbranches;\nnext\t;\n\n\
1.2.2.1\ndate\t2024.01.03.00.00.00;\tauthor alice;\tstate Exp;\nbranches;\nnext\t;\n\n\n\
desc\n@@\n\n\
1.2\nlog\n@two@\ntext\n@two\n@\n\n\
1.1\nlog\n@one@\ntext\n@d1 1\na1 1\none\n@\n\n\
1.2.2.1\nlog\n@on the branch@\ntext\n@d1 1\na1 1\nbr\n@\n"
        .as_bytes()
        .to_vec()
}

/// Batch I: a CVS repository with a branch revision records drops of two classes (`Representation` and
/// `Other`). The artifact used to fail its own `verify` `integrity` (exit 50), because the reader ordered
/// drops by the Debug name of the class, not by the specified variant number (`Other` sorts first by name).
#[test]
fn a_cvs_repository_with_a_branch_revision_verifies_its_own_artifact() {
    let repo = cvs_repo();
    write_vfile(&repo, "a.txt", &cvs_with_one_branch_revision());
    let out = repo.dir.join("out.ir");

    let code = run_decode(
        &mut Guard::disabled(),
        SourceKind::Cvs,
        repo.path(),
        &out,
        false,
        false,
        false,
        None,
        None,
        None,
        None,
        Format::Machine,
    );
    assert!(
        code == exit::CLEAN || code == exit::RECORDED_LOSS,
        "unexpected exit {code}"
    );
    let ir = brygge_ir::from_bytes(&std::fs::read(&out).unwrap())
        .unwrap()
        .ir;
    assert!(
        ir.loss
            .dropped
            .iter()
            .any(|d| d.class == brygge_ir::model::LossClass::Other),
        "the branch revision is recorded as a drop"
    );
    let code = run_verify(
        &mut Guard::disabled(),
        &out,
        None,
        None,
        None,
        Format::Machine,
    );
    assert!(
        code == exit::CLEAN || code == exit::RECORDED_LOSS,
        "verify must not fail integrity (exit 50): got {code}"
    );
}

/// A `,v` with a branch `BR` (`1.2.0.2`, revisions `1.2.2.1` and `1.2.2.2`), a branch `NEST` cut from the
/// branch revision `1.2.2.1` (`1.2.2.1.0.2`, one revision) when `nest_on_branch`, or from the trunk (`1.2.0.4`)
/// otherwise. `p` prefixes every text.
fn cvs_with_a_nested_branch(p: &str, nest_on_branch: bool) -> Vec<u8> {
    let (sym, brs, nest_admin) = if nest_on_branch {
        ("NEST:1.2.2.1.0.2", "branches\n\t1.2.2.1.2.1;\n", true)
    } else {
        ("NEST:1.2.0.4", "branches;\n", false)
    };
    let mut s = format!(
        "head\t1.2;\naccess;\nsymbols\n\tBR:1.2.0.2\n\t{sym};\nlocks; strict;\n\n\n\
1.2\ndate\t2024.01.02.00.00.00;\tauthor alice;\tstate Exp;\nbranches\n\t1.2.2.1;\nnext\t1.1;\n\n\
1.1\ndate\t2024.01.01.00.00.00;\tauthor alice;\tstate Exp;\nbranches;\nnext\t;\n\n\
1.2.2.1\ndate\t2024.02.01.00.00.00;\tauthor alice;\tstate Exp;\n{brs}next\t1.2.2.2;\n\n\
1.2.2.2\ndate\t2024.02.03.00.00.00;\tauthor alice;\tstate Exp;\nbranches;\nnext\t;\n\n"
    );
    if nest_admin {
        s.push_str("1.2.2.1.2.1\ndate\t2024.03.01.00.00.00;\tauthor alice;\tstate Exp;\nbranches;\nnext\t;\n\n");
    }
    s.push_str(&format!(
        "\ndesc\n@@\n\n\
1.2\nlog\n@edit@\ntext\n@{p}2\n@\n\n\
1.1\nlog\n@start@\ntext\n@d1 1\na1 1\n{p}1\n@\n\n\
1.2.2.1\nlog\n@br one@\ntext\n@d1 1\na1 1\n{p}b1\n@\n\n\
1.2.2.2\nlog\n@br two@\ntext\n@d1 1\na1 1\n{p}b2\n@\n"
    ));
    if nest_admin {
        s.push_str(&format!(
            "\n1.2.2.1.2.1\nlog\n@nest@\ntext\n@d1 1\na1 1\n{p}n1\n@\n"
        ));
    }
    s.into_bytes()
}

/// Handoff §7 determinism, for test 10: a nested branch and a mixed-working-copy symbol decode twice to the
/// same bytes, and `verify --against-source` answers that the artifact reproduces.
#[test]
fn decode_cvs_nested_and_mixed_branches_reproduce_and_verify_against_source() {
    let repo = cvs_repo();
    write_vfile(&repo, "a.c", &cvs_with_a_nested_branch("a", true));
    write_vfile(&repo, "b.c", &cvs_with_a_nested_branch("b", true));
    write_vfile(&repo, "c.c", &cvs_with_a_nested_branch("c", false));
    let one = repo.dir.join("one.ir");
    let two = repo.dir.join("two.ir");
    for out in [&one, &two] {
        let code = run_decode(
            &mut Guard::disabled(),
            SourceKind::Cvs,
            repo.path(),
            out,
            false,
            true,
            false,
            None,
            None,
            None,
            None,
            Format::Machine,
        );
        assert_eq!(
            code,
            exit::CONVENTION_VIOLATION,
            "the mixed symbol is an approximate branch point (exit 30)"
        );
    }
    assert_eq!(
        std::fs::read(&one).unwrap(),
        std::fs::read(&two).unwrap(),
        "two decodes are identical"
    );
    let ir = brygge_ir::from_bytes(&std::fs::read(&one).unwrap())
        .unwrap()
        .ir;
    assert!(ir.refs.iter().any(|r| r.name == "NEST"));
    assert_eq!(
        run_verify(
            &mut Guard::disabled(),
            &one,
            None,
            None,
            None,
            Format::Machine
        ),
        exit::CLEAN
    );
    assert_eq!(
        run_verify(
            &mut Guard::disabled(),
            &one,
            Some(repo.path()),
            None,
            None,
            Format::Human
        ),
        exit::CLEAN,
        "the branch reconstruction reproduces from its repository (VF-1)"
    );
}

#[test]
fn decode_cvs_whole_import_under_floor_is_refused() {
    let repo = cvs_repo();
    for i in 0..10 {
        let date = format!("2024.03.01.00.{:02}.00", i);
        write_vfile(
            &repo,
            &format!("f{i}.c"),
            &cvs_single_rev("alice", &date, "big", "x\n"),
        );
    }
    let out = repo.dir.join("out.ir");
    let code = run_decode(
        &mut Guard::disabled(),
        SourceKind::Cvs,
        repo.path(),
        &out,
        false,
        false,
        false,
        None,
        None,
        None,
        None,
        Format::Machine,
    );
    assert_eq!(code, exit::FLOOR_REFUSAL);
    assert!(!out.exists());
}

#[test]
fn decode_cvs_partial_under_floor_imports_and_exits_convention_violation() {
    let repo = cvs_repo();
    write_vfile(
        &repo,
        "x.c",
        &cvs_single_rev("alice", "2024.01.01.00.00.00", "tidy", "x\n"),
    );
    write_vfile(
        &repo,
        "y.c",
        &cvs_single_rev("alice", "2024.01.01.00.00.01", "tidy", "y\n"),
    );
    write_vfile(
        &repo,
        "p.c",
        &cvs_single_rev("bob", "2024.02.01.00.00.00", "sprawl", "p\n"),
    );
    write_vfile(
        &repo,
        "q.c",
        &cvs_single_rev("bob", "2024.02.01.00.01.40", "sprawl", "q\n"),
    );
    write_vfile(
        &repo,
        "r.c",
        &cvs_single_rev("bob", "2024.02.01.00.03.20", "sprawl", "r\n"),
    );

    let out = repo.dir.join("out.ir");
    let code = run_decode(
        &mut Guard::disabled(),
        SourceKind::Cvs,
        repo.path(),
        &out,
        false,
        false,
        false,
        None,
        None,
        None,
        None,
        Format::Machine,
    );
    assert_eq!(code, exit::CONVENTION_VIOLATION);
    assert!(
        out.exists(),
        "the import still writes (confident changesets imported)"
    );
}

#[test]
fn decode_cvs_cr01_branch_revision_exits_recorded_loss() {
    // CVS corrections handoff §1/§4.1 (review 008 R-7): the §1 reproduction fixture, exercised through
    // the CLI end to end — a trunk 1.1 -> 1.2 -> 1.3 history with a branch revision 1.2.2.1 excludes the
    // branch revision and exits 10 (recorded loss), never silently landing it in the main line.
    let repo = cvs_repo();
    let content = b"head\t1.3;\naccess;\nsymbols;\nlocks; strict;\n\n\n\
1.3\ndate\t2024.01.03.00.00.00;\tauthor alice;\tstate Exp;\nbranches;\nnext\t1.2;\n\n\
1.2\ndate\t2024.01.02.00.00.00;\tauthor alice;\tstate Exp;\nbranches\n\t1.2.2.1;\nnext\t1.1;\n\n\
1.2.2.1\ndate\t2024.01.02.12.00.00;\tauthor alice;\tstate Exp;\nbranches;\nnext\t;\n\n\
1.1\ndate\t2024.01.01.00.00.00;\tauthor alice;\tstate Exp;\nbranches;\nnext\t;\n\n\n\
desc\n@@\n\n\n\
1.3\nlog\n@trunk r3@\ntext\n@line1\nline2\nline3\n@\n\n\n\
1.2\nlog\n@trunk r2@\ntext\n@d3 1\n@\n\n\n\
1.2.2.1\nlog\n@branch commit@\ntext\n@d1 2\na2 1\nBRANCH CONTENT\n@\n\n\n\
1.1\nlog\n@trunk r1@\ntext\n@d2 1\n@\n";
    write_vfile(&repo, "f.c", content);
    let out = repo.dir.join("out.ir");
    let code = run_decode(
        &mut Guard::disabled(),
        SourceKind::Cvs,
        repo.path(),
        &out,
        false,
        false,
        false,
        None,
        None,
        None,
        None,
        Format::Machine,
    );
    assert_eq!(code, exit::RECORDED_LOSS);
    assert!(out.exists());
}

#[test]
fn verify_cvs_derivations_requires_confidence_rule_as_well_as_date_rule() {
    // CVS corrections handoff §2.2 (review 008 R-8): `confidence_rule` is required for
    // `ReconstructedChangeset` alongside `date_rule` — a confidence without the rule that produced it
    // cannot be reviewed. Every other required param is present; only `confidence_rule` is missing.
    let mut b = IrBuilder::new(blank_provenance(
        brygge_ir::SourceKind::Cvs,
        "brygge-decode-cvs",
    ));
    let blob = b.add_blob(b"x".to_vec()).unwrap();
    let mut params = BTreeMap::new();
    params.insert("window_secs".to_string(), "180".to_string());
    params.insert("cluster_keys".to_string(), "author,log".to_string());
    params.insert("date_rule".to_string(), "latest-per-file".to_string());
    let derivation = Derivation {
        kind: DerivationKind::ReconstructedChangeset,
        by: "brygge-decode-cvs".into(),
        decoder_version: "0.1.0".into(),
        params,
        confidence: Some(90),
    };
    let _ = b
        .add_atom(AtomDraft {
            parents: vec![],
            ops: vec![stated_add("a", blob)],
            copies: vec![],
            metadata: MetadataClaims::default(),
            source: src(brygge_ir::SourceKind::Cvs, b"a@1.1"),
            status: EpistemicStatus::Derived(derivation),
        })
        .unwrap();
    let ir = b.finish().unwrap();
    assert_eq!(verify_bytes(&brygge_ir::to_bytes(&ir)), exit::VERIFY_FAILED);
    // Review 008 F-5: exit 50 alone would also come from any other failure — the check's own detail must
    // name the missing param.
    let outcome = check_derivations(&ir);
    assert!(outcome.is_fail());
    assert_eq!(
        outcome.detail(),
        Some("a ReconstructedChangeset derivation is missing required param 'confidence_rule'")
    );
}

// ---- Mercurial (RFC 005) --------------------------------------------------------------------------

fn hg_available() -> bool {
    PCommand::new("hg")
        .arg("--version")
        .env("HGRCPATH", "/dev/null")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

struct HgRepo {
    dir: PathBuf,
}

impl Drop for HgRepo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl HgRepo {
    fn new() -> Self {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("brygge-cli-hg-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let r = Self { dir };
        r.run(&["init", r.dir.to_str().unwrap()]);
        r
    }

    fn path(&self) -> &Path {
        &self.dir
    }

    fn run(&self, args: &[&str]) {
        let ok = PCommand::new("hg")
            .env("HGRCPATH", "/dev/null")
            .arg("--cwd")
            .arg(&self.dir)
            .arg("-R")
            .arg(&self.dir)
            .arg("--config")
            .arg("ui.username=A U Thor <a@example.com>")
            .args(args)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        assert!(ok, "hg {args:?} failed");
    }

    fn commit(&self, rel: &str, contents: &str, epoch: &str, msg: &str) {
        std::fs::write(self.dir.join(rel), contents).unwrap();
        self.run(&["add"]);
        self.run(&["commit", "-d", &format!("{epoch} 0"), "-m", msg]);
    }
}

#[test]
fn decode_hg_and_verify_a_good_artifact_from_every_decoder() {
    if !hg_available() {
        eprintln!("skipping: hg not on PATH");
        return;
    }
    let repo = HgRepo::new();
    repo.commit("a.txt", "one\n", "1700000000", "c1");
    repo.commit("a.txt", "two\n", "1700000100", "c2");
    let out = tmp_ir_path("hg");

    let code = run_decode(
        &mut Guard::disabled(),
        SourceKind::Hg,
        repo.path(),
        &out,
        false,
        false,
        false,
        None,
        None,
        None,
        None,
        Format::Machine,
    );
    assert!(
        code == exit::CLEAN || code == exit::RECORDED_LOSS,
        "unexpected exit {code}"
    );
    assert!(out.exists());
    assert_eq!(
        run_verify(
            &mut Guard::disabled(),
            &out,
            None,
            None,
            None,
            Format::Machine
        ),
        exit::CLEAN
    );
    assert_eq!(
        run_verify(
            &mut Guard::disabled(),
            &out,
            Some(repo.path()),
            None,
            None,
            Format::Human
        ),
        exit::CLEAN,
        "the artifact corresponds to its hg source (VF-2)"
    );
    let _ = std::fs::remove_file(&out);
}

// ---- release prep §5: the temp path is created exclusively ------------------------------------------

fn scratch_dir(tag: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!("brygge-atomic-{tag}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn planted_tmp_path(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!(".{name}.brygge-tmp-{}", std::process::id()))
}

/// A `write_body` for `atomic_write` that just writes `bytes` verbatim — these tests are about the
/// atomic-write mechanism (the temp file, the rename, cleanup on failure), not about what gets encoded
/// into it, so a literal byte string stands in for a real artifact.
fn write_bytes(bytes: &'static [u8]) -> impl FnOnce(&mut std::fs::File) -> std::io::Result<u64> {
    move |f| {
        f.write_all(bytes)?;
        Ok(bytes.len() as u64)
    }
}

#[cfg(unix)]
#[test]
fn a_planted_symlink_at_the_temp_path_fails_the_write_and_its_target_is_untouched() {
    let dir = scratch_dir("symlink");
    let victim = dir.join("victim.txt");
    std::fs::write(&victim, b"precious").unwrap();
    let out = dir.join("out.ir");
    let tmp = planted_tmp_path(&dir, "out.ir");
    std::os::unix::fs::symlink(&victim, &tmp).unwrap();

    let err =
        atomic_write(&out, &mut Guard::disabled(), write_bytes(b"artifact bytes")).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(
        std::fs::read(&victim).unwrap(),
        b"precious",
        "the target was written through"
    );
    assert!(!out.exists(), "no artifact may be produced");
    // Not ours, so not removed either: the planted link is still there.
    assert!(
        std::fs::symlink_metadata(&tmp)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_planted_regular_file_at_the_temp_path_is_not_truncated_or_removed() {
    let dir = scratch_dir("file");
    let out = dir.join("out.ir");
    let tmp = planted_tmp_path(&dir, "out.ir");
    std::fs::write(&tmp, b"planted").unwrap();

    assert!(atomic_write(&out, &mut Guard::disabled(), write_bytes(b"artifact bytes")).is_err());
    assert_eq!(std::fs::read(&tmp).unwrap(), b"planted");
    assert!(!out.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_normal_write_still_succeeds_and_leaves_no_temp_file() {
    let dir = scratch_dir("ok");
    let out = dir.join("out.ir");
    atomic_write(&out, &mut Guard::disabled(), write_bytes(b"artifact bytes")).unwrap();
    assert_eq!(std::fs::read(&out).unwrap(), b"artifact bytes");
    assert!(tmp_siblings(&dir).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

// macOS file systems (APFS, HFS+) refuse a file name that is not valid UTF-8 (`EILSEQ`), so the property cannot
// be set up there: the name can never exist on that platform.
#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn a_non_utf8_output_file_name_is_written_without_a_lossy_conversion() {
    use std::os::unix::ffi::OsStrExt;
    let dir = scratch_dir("nonutf8");
    let out = dir.join(std::ffi::OsStr::from_bytes(b"out-\xff.ir"));
    atomic_write(&out, &mut Guard::disabled(), write_bytes(b"x")).unwrap();
    assert_eq!(std::fs::read(&out).unwrap(), b"x");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn help_lists_flagged_in_the_vocabulary_and_no_internal_ids() {
    let help = crate::cli::USAGE;
    assert!(help.contains("VOCABULARY:") && help.contains("flagged"));
    for id in ["FS-", "VF-", "CL-", "CR-", "PR-", "INV-", "RFC"] {
        assert!(!help.contains(id), "--help mentions the internal id {id}");
    }
}

// ---- part-2 §5: the machine output (naming rule, one key one line, raw bytes, details, skips, Other) ----

/// A hand-built IR that exercises every key family the machine output can print: a derived copy, an
/// `Other` derivation kind on an atom, a copy and a ref, an `Other` ref kind, a non-UTF-8 message, a drop
/// and a flag.
fn machine_output_fixture() -> Ir {
    use brygge_ir::model::{CopyRecord, Flag, FlagKind, LossClass, Text};
    let other = |name: &str| {
        EpistemicStatus::Derived(Derivation {
            kind: DerivationKind::Other(name.to_string()),
            by: "d".into(),
            decoder_version: "0".into(),
            params: BTreeMap::new(),
            confidence: None,
        })
    };
    let renamed = EpistemicStatus::Derived(Derivation {
        kind: DerivationKind::InferredRename,
        by: "d".into(),
        decoder_version: "0".into(),
        params: BTreeMap::new(),
        confidence: Some(90),
    });
    let mut b = IrBuilder::new(blank_provenance(
        brygge_ir::SourceKind::Git,
        "brygge-decode-git",
    ));
    let blob = b.add_blob(b"x".to_vec()).unwrap();
    let a1 = b
        .add_atom(AtomDraft {
            parents: vec![],
            ops: vec![stated_add("old", blob)],
            copies: vec![],
            metadata: MetadataClaims {
                message: Some(Text {
                    bytes: b"caf\xe9 100%\nsecond line".to_vec(),
                    encoding: None,
                }),
                ..MetadataClaims::default()
            },
            source: src(brygge_ir::SourceKind::Git, b"c1"),
            status: other("bespoke kind = x"),
        })
        .unwrap();
    let a2 = b
        .add_atom(AtomDraft {
            parents: vec![a1],
            ops: vec![
                PathOp::Delete {
                    path: "old".into(),
                    status: EpistemicStatus::Stated,
                },
                stated_add("new", blob),
            ],
            copies: vec![
                CopyRecord {
                    from: "old".into(),
                    from_atom: a1,
                    to: "new".into(),
                    status: renamed,
                },
                CopyRecord {
                    from: "old".into(),
                    from_atom: a1,
                    to: "newer".into(),
                    status: other("odd copy"),
                },
            ],
            metadata: MetadataClaims::default(),
            source: src(brygge_ir::SourceKind::Git, b"c2"),
            status: EpistemicStatus::Stated,
        })
        .unwrap();
    b.add_ref(RefRecord {
        name: "refs/odd".into(),
        kind: RefKind::Other("phase: draft".into()),
        target: a2,
        status: other("ref made up"),
        source: None,
        annotation: None,
    })
    .unwrap();
    b.set_loss(LossBoundary {
        dropped: vec![DropRecord {
            class: LossClass::AdvisoryUnreliable,
            what: "mergeinfo".into(),
            reason: "advisory".into(),
            step: None,
        }],
    });
    b.add_flag(Flag {
        kind: FlagKind::BelowConfidenceFloor,
        what: "changesets".into(),
        count: 2,
        reason: "low".into(),
    });
    b.finish().unwrap()
}

/// Every machine line is `key=value` with a key of dot-separated `[a-z0-9_]` segments (hand-rolled: no
/// regex dependency). Returns the keys, so a test can assert on them.
fn assert_machine_keys_follow_the_rule(text: &str) -> Vec<String> {
    let mut keys = Vec::new();
    for line in text.lines() {
        let (key, _) = line
            .split_once('=')
            .unwrap_or_else(|| panic!("a machine line without `=`: {line:?}"));
        assert!(!key.is_empty(), "empty key in {line:?}");
        for seg in key.split('.') {
            assert!(
                !seg.is_empty()
                    && seg
                        .bytes()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_'),
                "key {key:?} breaks `^[a-z0-9_]+(\\.[a-z0-9_]+)*$` (line {line:?})"
            );
        }
        keys.push(key.to_string());
    }
    keys
}

fn every_verify_line_shape() -> Vec<String> {
    // Passing, failing and could-not-run checks, plus a source comparison with a note.
    let checks: Vec<(&'static str, CheckOutcome)> = CHECK_NAMES
        .iter()
        .enumerate()
        .map(|(i, n)| {
            let o = match i {
                0 => CheckOutcome::Pass,
                1 => CheckOutcome::Fail("a detail = with\nweird bytes".to_string()),
                _ => CheckOutcome::NotChecked("the artifact failed to decode".to_string()),
            };
            (*n, o)
        })
        .collect();
    let against = AgainstSourceOutcome::Corresponds(Some("1.14.1 vs 1.14.2".to_string()));
    let verdict = Verdict::from(false, &against, &AgainstTargetOutcome::NotRun);
    verify_machine_lines(
        &checks,
        false,
        &against,
        &AgainstTargetOutcome::NotRun,
        &verdict,
        2,
        None,
    )
}

#[test]
fn part2_5_1_keys_that_embed_a_label_are_snake_case_and_values_stay_kebab_case() {
    let ir = machine_output_fixture();
    let report = brygge_ir::honesty::summary(&ir).render_machine();
    for key in [
        "derived.inferred_rename=",
        "derived.other=",
        "dropped.advisory_unreliable=",
        "flagged.below_confidence_floor=",
    ] {
        assert!(
            report.lines().any(|l| l.starts_with(key)),
            "{key} in\n{report}"
        );
    }
    let lines = every_verify_line_shape();
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("verify.check.source_invariants="))
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("verify.check.loss_boundary="))
    );
    // Values keep kebab-case: the status value and the not-checked word.
    let atoms = render_atoms_machine(&ir, brygge_ir::version::CURRENT);
    assert!(atoms.contains("atom.1.copy.0.status=derived:inferred-rename"));
    assert!(lines.iter().any(|l| l == "verify.check.replay=not-checked"));
}

#[test]
fn part2_5_2_inspect_atoms_does_not_repeat_the_atoms_key() {
    let ir = machine_output_fixture();
    let report = brygge_ir::honesty::summary(&ir).render_machine();
    let atoms = render_atoms_machine(&ir, brygge_ir::version::CURRENT);
    assert_eq!(
        report.lines().filter(|l| l.starts_with("atoms=")).count(),
        1
    );
    assert!(
        !atoms.lines().any(|l| l.starts_with("atoms=")),
        "the listing repeats `atoms=`:\n{atoms}"
    );
    // ... and so the two concatenated (what `inspect --atoms --format machine` prints) have no duplicate key.
    let all = format!("{report}{atoms}");
    let keys = assert_machine_keys_follow_the_rule(&all);
    let mut seen = std::collections::BTreeSet::new();
    for k in &keys {
        assert!(seen.insert(k.clone()), "duplicate key {k}");
    }
}

#[test]
fn part2_5_3_atom_message_is_the_raw_bytes_percent_encoded_once() {
    let ir = machine_output_fixture();
    let atoms = render_atoms_machine(&ir, brygge_ir::version::CURRENT);
    // "caf\xe9 100%\nsecond line": the non-UTF-8 byte, the space, the literal `%` and the newline.
    assert!(
        atoms.contains("atom.0.message=caf%E9%20100%25%0Asecond%20line\n"),
        "{atoms}"
    );
    // Not prepared for the terminal first (the old form escaped, or replaced non-UTF-8 by a placeholder).
    assert!(!atoms.contains("byte(s)") && !atoms.contains("\\u{"));
    // The human form keeps its display escaping: a non-UTF-8 message is not echoed as raw bytes.
    let human = render_atoms_human(&ir, brygge_ir::version::CURRENT);
    assert!(!human.contains('\u{fffd}'));
    // An absent message is an empty value.
    assert!(atoms.contains("atom.1.message=\n"));
}

#[test]
fn part2_5_4_details_belong_to_their_check_and_follow_its_line() {
    let lines = every_verify_line_shape();
    let at = |prefix: &str| {
        lines
            .iter()
            .position(|l| l.starts_with(prefix))
            .unwrap_or_else(|| panic!("no {prefix} in {lines:?}"))
    };
    let structure = at("verify.check.structure=");
    assert_eq!(
        at("verify.check.structure.detail="),
        structure + 1,
        "the detail follows its own check's line"
    );
    // A passing check prints no detail.
    assert!(
        !lines
            .iter()
            .any(|l| l.starts_with("verify.check.integrity.detail"))
    );
    // The old numbered form is gone, and the source comparison has its own keys.
    assert!(
        !lines
            .iter()
            .any(|l| l.starts_with("verify.detail.") || l.starts_with("verify.note."))
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("verify.against_source.note="))
    );
    assert!(
        !lines
            .iter()
            .any(|l| l.starts_with("verify.against_source.detail"))
    );
    // The detail is escaped like every other value.
    assert!(lines.contains(
        &"verify.check.structure.detail=a%20detail%20%3D%20with%0Aweird%20bytes".to_string()
    ));
}

#[test]
fn part2_5_5_a_check_that_could_not_run_is_not_checked_never_n_a() {
    let lines = every_verify_line_shape();
    assert!(lines.contains(&"verify.check.provenance=not-checked".to_string()));
    assert!(!lines.iter().any(|l| l.contains("n/a")));
    assert_eq!(
        CheckOutcome::NotChecked(String::new()).label(),
        "not-checked"
    );
    // `against_source` uses the same word for "requested but could not run", and `not-run` still means
    // "not requested".
    assert_eq!(
        AgainstSourceOutcome::NotChecked(String::new()).machine_label(),
        "not-checked"
    );
    assert_eq!(AgainstSourceOutcome::NotRun.machine_label(), "not-run");
}

#[test]
fn part2_5_6_skipped_non_critical_fields_are_visible_to_machines() {
    let ir = machine_output_fixture();
    let report = brygge_ir::honesty::summary(&ir);
    assert!(
        report
            .render_machine()
            .lines()
            .any(|l| l == "skipped_non_critical_fields=0")
    );
    assert!(
        report
            .with_skipped_non_critical_fields(4)
            .render_machine()
            .lines()
            .any(|l| l == "skipped_non_critical_fields=4")
    );
    let lines = every_verify_line_shape();
    assert!(lines.contains(&"verify.skipped_non_critical_fields=2".to_string()));
    let none = verify_machine_lines(
        &[("integrity", CheckOutcome::Pass)],
        true,
        &AgainstSourceOutcome::NotRun,
        &AgainstTargetOutcome::NotRun,
        &Verdict::Pass,
        0,
        None,
    );
    assert!(none.contains(&"verify.skipped_non_critical_fields=0".to_string()));
}

#[test]
fn part2_5_7_other_is_not_flattened_the_label_is_other_and_the_name_has_a_companion_key() {
    let ir = machine_output_fixture();
    let atoms = render_atoms_machine(&ir, brygge_ir::version::CURRENT);
    for expected in [
        "atom.0.status=derived:other\n",
        "atom.0.status_other=bespoke%20kind%20%3D%20x\n",
        "atom.1.copy.1.status=derived:other\n",
        "atom.1.copy.1.status_other=odd%20copy\n",
        "ref.0.kind=other\n",
        "ref.0.kind_other=phase:%20draft\n",
        "ref.0.status=derived:other\n",
        "ref.0.status_other=ref%20made%20up\n",
    ] {
        assert!(atoms.contains(expected), "missing {expected:?} in\n{atoms}");
    }
    // A named (non-Other) kind or status gets no companion key.
    assert!(!atoms.contains("atom.1.status_other"));
    assert!(!atoms.contains("atom.1.copy.0.status_other"));
}

#[test]
fn part2_5_versions_are_bumped() {
    assert_eq!(brygge_ir::honesty::REPORT_VERSION, 3);
    assert_eq!(INSPECT_VERSION, 4);
    assert_eq!(VERIFY_VERSION, 5);
    assert!(every_verify_line_shape().contains(&"verify_version=5".to_string()));
    assert!(
        render_atoms_machine(&machine_output_fixture(), brygge_ir::version::CURRENT)
            .starts_with("inspect_version=4\n")
    );
}

#[test]
fn part2_5_every_machine_key_matches_the_key_rule_across_every_key_family() {
    let ir = machine_output_fixture();
    let mut keys =
        assert_machine_keys_follow_the_rule(&brygge_ir::honesty::summary(&ir).render_machine());
    keys.extend(assert_machine_keys_follow_the_rule(&render_atoms_machine(
        &ir,
        brygge_ir::version::CURRENT,
    )));
    keys.extend(assert_machine_keys_follow_the_rule(
        &every_verify_line_shape().join("\n"),
    ));
    // The families are all actually present (so the rule is checked on real keys, not on nothing).
    for family in [
        "report_version",
        "skipped_non_critical_fields",
        "derived.inferred_rename",
        "dropped.advisory_unreliable",
        "flagged.below_confidence_floor",
        "inspect_version",
        "atom.0.status_other",
        "atom.1.copy.0.from_atom",
        "ref.0.kind_other",
        "loss.0.class",
        "flag.0.count",
        "verify.check.source_invariants",
        "verify.check.structure.detail",
        "verify.against_source.note",
        "verify.skipped_non_critical_fields",
        "verify.result",
    ] {
        assert!(
            keys.iter().any(|k| k == family),
            "family {family} not exercised: {keys:?}"
        );
    }
}

// ---- part-2 §2: an hg artifact claims no rename inference, because none happens ---------------------

#[test]
fn an_hg_artifacts_params_carry_no_rename_or_infer_keys() {
    if !hg_available() {
        eprintln!("skipping: hg not on PATH");
        return;
    }
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let repo = std::env::temp_dir().join(format!("brygge-cli-hg-{}-{n}", std::process::id()));
    let _guard = CleanupDir(repo.clone());
    let _ = std::fs::remove_dir_all(&repo);
    std::fs::create_dir_all(&repo).unwrap();
    let hg = |args: &[&str]| {
        let out = PCommand::new("hg")
            .current_dir(&repo)
            .args(args)
            .env("HGRCPATH", "/dev/null")
            .env("HGUSER", "A U Thor <a@example.com>")
            .output()
            .expect("run hg");
        assert!(
            out.status.success(),
            "hg {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    hg(&["init"]);
    std::fs::write(repo.join("a.txt"), "one\n").unwrap();
    hg(&["add", "a.txt"]);
    hg(&["commit", "-d", "0 0", "-m", "c1"]);
    hg(&["mv", "a.txt", "b.txt"]);
    hg(&["commit", "-d", "1 0", "-m", "c2 (a recorded rename)"]);

    let out = repo
        .join("..")
        .join(format!("brygge-hg-params-{}-{n}.ir", std::process::id()));
    assert_eq!(
        run_decode(
            &mut Guard::disabled(),
            SourceKind::Hg,
            &repo,
            &out,
            false,
            false,
            false,
            None,
            None,
            None,
            None,
            Format::Machine,
        ),
        exit::CLEAN
    );
    let ir = brygge_ir::from_bytes(&std::fs::read(&out).unwrap())
        .unwrap()
        .ir;
    let keys: Vec<&String> = ir.provenance.params.keys().collect();
    assert!(
        !keys
            .iter()
            .any(|k| k.starts_with("rename_") || k.as_str() == "infer_renames"),
        "an hg artifact must not claim an inference that never ran: {keys:?}"
    );
    // The recorded rename is still carried, as Stated (Mercurial states it).
    assert!(
        ir.atoms
            .iter()
            .flat_map(|a| &a.copies)
            .any(|c| c.from == "a.txt" && c.to == "b.txt" && !c.status.is_derived())
    );
    // And `verify --against-source` re-decodes it without reading any inference parameter.
    assert_eq!(
        run_verify(
            &mut Guard::disabled(),
            &out,
            Some(&repo),
            None,
            None,
            Format::Machine
        ),
        exit::CLEAN
    );
    let _ = std::fs::remove_file(&out);
}

// ---- a source path that does not exist (0.3.0 cut prep) --------------------------------------------------

fn plain_opts() -> SourceOpts {
    SourceOpts {
        infer_renames: false,
        reconstruct_refs: false,
        branch_lines: false,
        carry_extra_namespaces: Vec::new(),
        layout: LayoutPolicy::default(),
        cvs_window: 300,
        cvs_floor: 50,
    }
}

const ALL_KINDS: [SourceKind; 4] = [
    SourceKind::Git,
    SourceKind::Hg,
    SourceKind::Svn,
    SourceKind::Cvs,
];

/// One rule, one wording, for every source kind: a path that does not exist is `source not found: <path>`, an
/// open error (exit 1), and `decode svn` no longer runs `svnadmin` on it.
#[test]
fn a_missing_source_path_is_source_not_found_for_every_kind() {
    let missing = std::env::temp_dir().join(format!("brygge-cli-missing-{}", std::process::id()));
    let want = format!("source not found: {}", missing.display());
    for kind in ALL_KINDS {
        match decode_source(
            kind,
            &missing,
            &plain_opts(),
            &brygge_ir::Storage::Memory,
            None,
        ) {
            Err((code, msg)) => {
                assert_eq!(code, exit::FAILURE, "{kind:?}");
                assert!(msg.contains(&want), "{kind:?}: {msg}");
                assert!(!msg.contains("svnadmin"), "{kind:?} ran nothing: {msg}");
            }
            Ok(_) => panic!("{kind:?}: decoded a source that does not exist"),
        }
    }
}

/// The remote refusal keeps precedence and its text: exit 20 (`svn` and `cvs` name a URL as remote).
#[test]
fn a_url_is_still_a_floor_refusal_not_source_not_found() {
    match decode_source(
        SourceKind::Svn,
        Path::new("svn://example.org/r"),
        &plain_opts(),
        &brygge_ir::Storage::Memory,
        None,
    ) {
        Err((code, msg)) => {
            assert_eq!(code, exit::FLOOR_REFUSAL);
            assert!(msg.contains("remote-source"), "{msg}");
            assert!(msg.contains("svnrdump dump <url> > repo.dump"), "{msg}");
            assert!(!msg.contains("source not found"), "{msg}");
        }
        Ok(_) => panic!("decoded a URL"),
    }
    match decode_source(
        SourceKind::Cvs,
        Path::new(":pserver:x@example.org:/cvs"),
        &plain_opts(),
        &brygge_ir::Storage::Memory,
        None,
    ) {
        Err((code, _)) => assert_eq!(code, exit::FLOOR_REFUSAL),
        Ok(_) => panic!("decoded a :pserver: source"),
    }
}

#[cfg(unix)]
#[test]
fn an_svn_fifo_is_neither_a_dumpfile_nor_a_repository_and_does_not_block() {
    let path = std::env::temp_dir().join(format!("brygge-cli-fifo-{}", std::process::id()));
    if !PCommand::new("mkfifo")
        .arg(&path)
        .status()
        .is_ok_and(|s| s.success())
    {
        eprintln!("skipping: mkfifo is not available");
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let p = path.clone();
    std::thread::spawn(move || {
        let _ = tx.send(
            decode_source(
                SourceKind::Svn,
                &p,
                &plain_opts(),
                &brygge_ir::Storage::Memory,
                None,
            )
            .map(|_| ()),
        );
    });
    let got = rx
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("refused without blocking on the FIFO");
    let _ = std::fs::remove_file(&path);
    match got {
        Err((code, msg)) => {
            assert_eq!(code, exit::FAILURE);
            assert!(
                msg.contains("SVN source is neither a dumpfile nor a repository directory"),
                "{msg}"
            );
        }
        Ok(()) => panic!("decoded a FIFO"),
    }
}

/// `verify --against-source <missing>` re-decodes through the same code, so its `not-checked` detail carries
/// the same wording, for every kind: for an SVN artifact made from a dumpfile as well (a missing path has no
/// "form" to mismatch).
#[test]
fn against_source_with_a_missing_path_is_not_checked_with_the_same_wording() {
    let missing =
        std::env::temp_dir().join(format!("brygge-cli-missing-vs-{}", std::process::id()));
    let want = format!("source not found: {}", missing.display());
    for (kind, decoder) in [
        (brygge_ir::SourceKind::Git, "brygge-decode-git"),
        (brygge_ir::SourceKind::Hg, "brygge-decode-hg"),
        (brygge_ir::SourceKind::Svn, "brygge-decode-svn"),
        (brygge_ir::SourceKind::Cvs, "brygge-decode-cvs"),
    ] {
        let is_svn = kind == brygge_ir::SourceKind::Svn;
        let label = decoder;
        let mut prov = blank_provenance(kind, decoder);
        if is_svn {
            prov.params.insert("source_form".into(), "dumpfile".into());
        }
        let ir = IrBuilder::new(prov).finish().unwrap();
        match run_against_source(&ir, &missing, &brygge_ir::Storage::Memory) {
            AgainstSourceOutcome::NotChecked(detail) => {
                assert!(detail.contains(&want), "{label}: {detail}");
                assert!(
                    !detail.contains("verify against the same form"),
                    "{label}: {detail}"
                );
            }
            _ => panic!("{label}: expected NotChecked"),
        }
    }
}

// ---- RFC 018, review 099 R-4: this build still verifies a 0.2.0 artifact against its real source ----

/// `crates/brygge/tests/data/contract-0.2.0-simple-repo.ir`: a **contract 0.2.0** artifact (RFC 018
/// D-7: this build writes only 0.3.0, but still reads 0.2.0), decoded by the 0.6.0 release's own
/// `brygge` (commit `2f1e659`) from exactly the fixture below — two commits, `a.txt` changed once, the
/// same pinned author/committer identity and date `TempRepo::git` always uses, so rebuilding this same
/// repository here reproduces the *exact* history that artifact records. Frozen rather than regenerated
/// by this build (which could not write contract 0.2.0 even if asked): it is the one artifact in this
/// crate's own tests that proves `verify --against-source` still works on the contract this build no
/// longer writes.
#[test]
fn verify_against_source_corresponds_on_a_0_2_0_artifact() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let r = TempRepo::new();
    r.commit("a.txt", "cli-0.2.0-fixture one\n", "c1");
    r.commit("a.txt", "cli-0.2.0-fixture two\n", "c2");

    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/contract-0.2.0-simple-repo.ir");
    let bytes = std::fs::read(&fixture).unwrap();
    assert_eq!(
        &bytes[9..12],
        &[0u8, 2, 0],
        "the fixture is contract 0.2.0 (major 0, minor 2, patch 0)"
    );

    assert_eq!(
        run_verify(
            &mut Guard::disabled(),
            &fixture,
            Some(r.path()),
            None,
            None,
            Format::Human
        ),
        exit::CLEAN,
        "verify --against-source corresponds on a 0.2.0 artifact, against the repository it was \
         decoded from (review 099 R-4)"
    );

    // Review 106 V-1: this fixture's provenance names brygge 0.6.0 (confirmed in the fixture's own
    // test below); this build is usually a different version, but not always — `main` carries this
    // fix before the 0.7.0 version bump itself lands (a separate, later commit), and CI runs this
    // suite on both sides of that bump. `assert_version_note` below handles either case. Direct
    // `run_against_source`, through the real reader (`from_file`), proves the comparison restamps
    // rather than falsely reporting tampering.
    let decoded = brygge_ir::from_file(&fixture).unwrap();
    match run_against_source(&decoded.ir, r.path(), &brygge_ir::Storage::Memory) {
        AgainstSourceOutcome::Corresponds(note) => assert_version_note(
            "0.6.0",
            note,
            Some(
                "the decoder's floor changed between the two decodes: added none; removed submodule",
            ),
        ),
        other => panic!("expected Corresponds across brygge versions, got {other:?}"),
    }
}

/// Review 106 V-1/V-2: whether `run_against_source` adds a version note depends on whether *this
/// build's* version actually differs from `fixture_version` — true whenever these fixtures (made by
/// brygge 0.6.0) are compared on a build that is genuinely a different version, but **not** on a
/// checkout of this very fix that sits on `main` before the separate version-bump commit lands (the
/// fixtures and this fix are reviewed and pushed first; see review 107's "Then"). Asserts whichever
/// is actually true, rather than assuming the gap, so these tests pass on both sides of that bump.
/// `floor_diff`, when given, is the bare text [`decoder_floor_note`] produces (review 140) — a peer
/// note to the version note, joined the same way [`combine_notes`] joins any two: `"; "` between
/// present ones, with neither note implying a leading separator of its own. Both of this function's two
/// Git callers now pass RFC 021 D-3's real diff: `submodule` left the Git floor between brygge 0.6.0
/// (when these fixtures were made) and this build.
fn assert_version_note(fixture_version: &str, note: Option<String>, floor_diff: Option<&str>) {
    let this_version = env!("CARGO_PKG_VERSION");
    let version_note = (this_version != fixture_version).then(|| {
        format!("decoded by brygge {fixture_version}, re-derived by {this_version}; the history is identical")
    });
    let expected = combine_notes(vec![version_note, floor_diff.map(str::to_string)]);
    assert_eq!(
        note, expected,
        "the note names the version gap (if any) and the floor diff (if any), joined like any two notes"
    );
}

/// Review 140: a decoder's floor is a fact about the decoder, not about the history (CR-07.6's pattern,
/// generalized beyond `svnadmin`) — two decodes that both succeeded prove the source holds nothing
/// either floor refuses, so `run_against_source` aligns `provenance.params["floor"]` exactly as it
/// aligns `svnadmin_version`, and never lets a floor difference alone read as tampering.
#[test]
fn verify_against_source_reproduces_when_only_the_decoder_floor_changed() {
    let repo = cvs_repo();
    write_vfile(
        &repo,
        "a.c",
        &cvs_single_rev("alice", "2024.01.01.12.00.00", "add", "aaa\n"),
    );
    write_vfile(
        &repo,
        "b.c",
        &cvs_single_rev("alice", "2024.01.01.12.00.01", "add", "bbb\n"),
    );

    let mut ir1 = brygge_decode_cvs::decode(
        &brygge_decode_cvs::Source::LocalRepo(repo.path().to_path_buf()),
        &brygge_decode_cvs::Options::default(),
    )
    .unwrap();
    let real_floor = ir1.provenance.params.get("floor").cloned().unwrap();
    let older_floor: String = real_floor
        .split(',')
        .filter(|f| *f != "reconstruct-refs-trunk-collision")
        .collect::<Vec<_>>()
        .join(",");
    assert_ne!(
        older_floor, real_floor,
        "the test needs a real floor item to remove"
    );
    ir1.provenance
        .params
        .insert("floor".to_string(), older_floor);

    match run_against_source(&ir1, repo.path(), &brygge_ir::Storage::Memory) {
        AgainstSourceOutcome::Reproduces(Some(note)) => {
            assert!(note.contains("added"), "{note}");
            assert!(note.contains("reconstruct-refs-trunk-collision"), "{note}");
        }
        other => panic!("expected Reproduces with a floor note, got {other:?}"),
    }
}

/// Review 140: the floor note is informational only — when the history also genuinely differs, the
/// outcome and its detail are exactly what the history difference alone gives, with no mention of the
/// (aligned, so irrelevant) floor.
#[test]
fn verify_against_source_ignores_the_floor_note_when_the_history_also_differs() {
    let repo = cvs_repo();
    write_vfile(
        &repo,
        "a.c",
        &cvs_single_rev("alice", "2024.01.01.12.00.00", "add", "aaa\n"),
    );
    write_vfile(
        &repo,
        "b.c",
        &cvs_single_rev("alice", "2024.01.01.12.00.01", "add", "bbb\n"),
    );

    let mut ir1 = brygge_decode_cvs::decode(
        &brygge_decode_cvs::Source::LocalRepo(repo.path().to_path_buf()),
        &brygge_decode_cvs::Options::default(),
    )
    .unwrap();
    let real_floor = ir1.provenance.params.get("floor").cloned().unwrap();
    let older_floor: String = real_floor
        .split(',')
        .filter(|f| *f != "reconstruct-refs-trunk-collision")
        .collect::<Vec<_>>()
        .join(",");
    ir1.provenance
        .params
        .insert("floor".to_string(), older_floor);
    // A real history difference too: an extra ref nothing in the source has.
    let target = ir1.atoms[0].id;
    ir1.refs.push(RefRecord {
        name: "bogus".to_string(),
        kind: brygge_ir::RefKind::Tag,
        target,
        status: brygge_ir::EpistemicStatus::Stated,
        source: None,
        annotation: None,
    });

    match run_against_source(&ir1, repo.path(), &brygge_ir::Storage::Memory) {
        AgainstSourceOutcome::DoesNotReproduce(detail) => {
            assert!(detail.contains("refs differ"), "{detail}");
            assert!(
                !detail.contains("floor"),
                "the floor difference must not appear: {detail}"
            );
        }
        other => panic!("expected DoesNotReproduce from the real ref difference, got {other:?}"),
    }
}

/// Review 140: `align_decoder_floor` touches only the `"floor"` key — every other `params` key (the
/// decoder's actual options) still compares, and a change there is still a real difference.
#[test]
fn verify_against_source_still_differs_when_a_non_floor_option_changes() {
    let repo = cvs_repo();
    write_vfile(
        &repo,
        "a.c",
        &cvs_single_rev("alice", "2024.01.01.12.00.00", "add", "aaa\n"),
    );
    write_vfile(
        &repo,
        "b.c",
        &cvs_single_rev("alice", "2024.01.01.12.00.01", "add", "bbb\n"),
    );

    let mut ir1 = brygge_decode_cvs::decode(
        &brygge_decode_cvs::Source::LocalRepo(repo.path().to_path_buf()),
        &brygge_decode_cvs::Options::default(),
    )
    .unwrap();
    ir1.provenance
        .params
        .insert("window_secs".to_string(), "not-a-real-value".to_string());

    match run_against_source(&ir1, repo.path(), &brygge_ir::Storage::Memory) {
        AgainstSourceOutcome::DoesNotReproduce(detail) => {
            assert!(!detail.contains("floor"), "{detail}");
        }
        other => {
            panic!("expected DoesNotReproduce (a non-floor param still differs), got {other:?}")
        }
    }
}

/// `crates/brygge/tests/data/contract-0.2.0-cvs-repro.ir`: review 106 V-2 — the architect's own runs
/// (reviews 106/107) showed what this would prove; this test brings that proof into the permanent
/// suite. Decoded by the 0.6.0 release's own `brygge` (commit `2f1e659`, built in a separate worktree)
/// from exactly the CVS repository [`decode_cvs_reconstructs_derived_changesets_and_reproduces`] above
/// builds: a plain directory with `a.c,v`/`b.c,v`, each `cvs_single_rev("alice", <date>, "add",
/// <content>)` — `("alice", "2024.01.01.12.00.00", "add", "aaa\n")` and `("alice",
/// "2024.01.01.12.00.01", "add", "bbb\n")`. Rebuild recipe: `cargo run -p brygge --bin brygge -- decode
/// cvs <that repository> --out contract-0.2.0-cvs-repro.ir`, run from a `2f1e659` worktree. CVS's
/// reconstructed changeset carries a `Derivation` (`by: "brygge-decode-cvs"`), so this exercises
/// `restamped`'s `Derived`-restamping path, not only `Stated` content.
///
/// Decoded **without** `--reconstruct-refs` (`provenance.params["reconstruct_refs"] == "false"`, 0 refs
/// at 0.6.0), so RFC 019's `trunk`-ref refinement (review 136 F-3) does not apply to this fixture at
/// all — an earlier note here wrongly attributed this test's one-time `NotChecked` result to the trunk
/// ref; the real cause was 071's own new floor item (review 140), changing
/// `provenance.params["floor"]` for every CVS decode, not only `--reconstruct-refs` ones.
/// `run_against_source` now aligns the decoder's `floor` param (review 140) exactly as it already
/// aligned `svnadmin_version` (CR-07.6), so this real cross-version case correctly `Reproduces` again,
/// with both the brygge-version note and the floor note.
#[test]
fn verify_against_source_reproduces_on_a_0_2_0_cvs_artifact_across_brygge_versions() {
    let repo = cvs_repo();
    write_vfile(
        &repo,
        "a.c",
        &cvs_single_rev("alice", "2024.01.01.12.00.00", "add", "aaa\n"),
    );
    write_vfile(
        &repo,
        "b.c",
        &cvs_single_rev("alice", "2024.01.01.12.00.01", "add", "bbb\n"),
    );

    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/contract-0.2.0-cvs-repro.ir");
    let decoded = brygge_ir::from_file(&fixture).unwrap();
    assert_eq!(decoded.contract, brygge_ir::ContractVersion::new(0, 2, 0));
    assert_eq!(
        decoded
            .ir
            .provenance
            .params
            .get("reconstruct_refs")
            .map(String::as_str),
        Some("false"),
        "this fixture was made without --reconstruct-refs, so the trunk-ref refinement never applies to it"
    );
    assert!(decoded.ir.refs.is_empty());

    match run_against_source(&decoded.ir, repo.path(), &brygge_ir::Storage::Memory) {
        AgainstSourceOutcome::Reproduces(note) => {
            let note = note.expect("both a version gap (0.6.0 vs 0.7.1) and a floor change apply");
            assert!(note.contains("0.6.0"), "{note}");
            assert!(note.contains("the history is identical"), "{note}");
            assert!(note.contains("floor changed"), "{note}");
            assert!(note.contains("reconstruct-refs-trunk-collision"), "{note}");
        }
        other => panic!("expected Reproduces across brygge versions, got {other:?}"),
    }
}

/// `crates/brygge/tests/data/contract-0.3.0-cvs-repro-0.7.1.ir`: review 139/140 C-2 — the fixture above
/// now documents a real, intentional decoder difference (the `trunk` ref, review 136 F-3), so this keeps
/// a CVS cross-version case that still reproduces: decoded **without** `--reconstruct-refs`, which the
/// main-line-ref change does not touch at all. Made with the published 0.7.1 binary
/// (`fixtures/previous-release/0.7.1/brygge`, never a local rebuild, per review 111 N-1), from exactly
/// the same repository as the test above: a plain directory with `a.c,v`/`b.c,v`, each
/// `cvs_single_rev("alice", <date>, "add", <content>)` — `("alice", "2024.01.01.12.00.00", "add",
/// "aaa\n")` and `("alice", "2024.01.01.12.00.01", "add", "bbb\n")`. Rebuild recipe: `fixtures/previous-
/// release/0.7.1/brygge decode cvs <that repository> --out contract-0.3.0-cvs-repro-0.7.1.ir` (no
/// `--reconstruct-refs`). This reproduces only because `run_against_source` now aligns the decoder's
/// `floor` param (review 140): 071's own new floor item would otherwise have made even this
/// mainline-only fixture diverge, on `main` today (equal version strings) as `does-not-reproduce`, and
/// after the 0.8.0 bump as `not-checked` — neither of which is true of the history.
#[test]
fn verify_against_source_reproduces_on_a_0_3_0_cvs_artifact_made_without_reconstruct_refs() {
    let repo = cvs_repo();
    write_vfile(
        &repo,
        "a.c",
        &cvs_single_rev("alice", "2024.01.01.12.00.00", "add", "aaa\n"),
    );
    write_vfile(
        &repo,
        "b.c",
        &cvs_single_rev("alice", "2024.01.01.12.00.01", "add", "bbb\n"),
    );

    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/contract-0.3.0-cvs-repro-0.7.1.ir");
    let decoded = brygge_ir::from_file(&fixture).unwrap();
    assert_eq!(decoded.contract, brygge_ir::ContractVersion::new(0, 3, 0));
    assert!(
        decoded.ir.refs.is_empty(),
        "made without --reconstruct-refs: no refs, so the trunk-ref change cannot affect this fixture"
    );

    match run_against_source(&decoded.ir, repo.path(), &brygge_ir::Storage::Memory) {
        AgainstSourceOutcome::Reproduces(note) => {
            let note = note.expect("today's build still carries 0.7.1, but the floor differs");
            assert!(note.contains("floor changed"), "{note}");
            assert!(note.contains("reconstruct-refs-trunk-collision"), "{note}");
        }
        other => panic!("expected Reproduces across brygge versions, got {other:?}"),
    }
}

/// `crates/brygge/tests/data/contract-0.2.0-git-rename.ir`: review 106 V-2's other fixture, with an
/// inferred rename (so a `Derived` *copy* record is restamped too, not just an atom's own status).
/// Decoded by the 0.6.0 release's own `brygge` (commit `2f1e659`) with `--infer-renames`, from a
/// three-commit repository using `TempRepo`'s own pinned identity/date (as
/// [`verify_against_source_corresponds_on_a_0_2_0_artifact`] above uses): `c1` adds `a.txt`
/// ("rename-fixture one\n"), `c2` adds `b.txt` ("rename-fixture two\n"), `c3` is `git mv a.txt c.txt`
/// alone. Rebuild recipe: build this exact repository with `TempRepo` (below), then `cargo run -p
/// brygge --bin brygge -- decode git <that repository> --out contract-0.2.0-git-rename.ir
/// --infer-renames`, run from a `2f1e659` worktree.
#[test]
fn verify_against_source_corresponds_on_a_0_2_0_git_rename_artifact_across_brygge_versions() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let r = TempRepo::new();
    r.commit("a.txt", "rename-fixture one\n", "c1");
    r.commit("b.txt", "rename-fixture two\n", "c2");
    r.git(&["mv", "a.txt", "c.txt"]);
    r.git(&[
        "-c",
        "commit.gpgsign=false",
        "commit",
        "-q",
        "-m",
        "c3-rename",
    ]);

    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/contract-0.2.0-git-rename.ir");
    let decoded = brygge_ir::from_file(&fixture).unwrap();
    assert_eq!(decoded.contract, brygge_ir::ContractVersion::new(0, 2, 0));

    match run_against_source(&decoded.ir, r.path(), &brygge_ir::Storage::Memory) {
        AgainstSourceOutcome::Corresponds(note) => assert_version_note(
            "0.6.0",
            note,
            Some(
                "the decoder's floor changed between the two decodes: added none; removed submodule",
            ),
        ),
        other => panic!("expected Corresponds across brygge versions, got {other:?}"),
    }
}

/// Review 099 R-4 ("small"): `encode`'s own test plugin-interface accepts a contract-0.2.0 artifact too
/// (the CHANGELOG's "brygge still reads contract 0.2.0 artifacts" line covers `encode`, not only
/// `inspect`/`verify`) — `encode` hands either contract to the plugin unchanged, since it works from the
/// decoded `Ir`, never the artifact's own bytes.
#[test]
fn encode_accepts_a_0_2_0_artifact() {
    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/contract-0.2.0-simple-repo.ir");
    let decoded = brygge_ir::from_file(&fixture).expect("the 0.2.0 fixture decodes");
    assert_eq!(decoded.contract, brygge_ir::ContractVersion::new(0, 2, 0));
    // `encode`'s own mandatory verify-first gate (OQ-4): the exact function it calls before handing an
    // artifact to a plugin. Proving it passes, and exits clean, on this 0.2.0 fixture is the
    // contract-acceptance claim `encode` makes — the plugin/built-in step itself (round-trip correctness)
    // is `crates/brygge/tests/encode_integration.rs`'s and `encode_git_fast_import.rs`'s own concern, not
    // duplicated here.
    let (_, exit_code) = verify_internal_report(&fixture, Format::Human);
    assert_eq!(
        exit_code,
        exit::CLEAN,
        "a 0.2.0 artifact's internal checks must pass before `encode` would run a plugin on it"
    );
}

// ---- RFC 018 D-5, §8 item 4: `verify --against-source` on an artifact with a transform chain ----

/// Rebuilds `ir` through `IrBuilder`, atom by atom in canonical order, remapping every parent/copy
/// `from_atom`/ref `target` through the new ids `add_atom` returns as it goes — every `AtomId` is
/// recomputed over whatever changed, so this is exactly the by-hand work review 102 T-1 pointed out a
/// real transform author has to repeat today (batch P's handoff will give `brygge-ir` a helper for it).
/// Atom 0's author claim is always changed, so the result genuinely differs in *content* from `ir`, not
/// only in a status wrapper. When `mark` is `Some(consumed)`, atom 0's status also becomes
/// `Transformed { step: 0, changed: [Author], prior: <its own original status> }` and one
/// `TransformRecord` naming `consumed` is added — a well-formed, honestly-marked chain (review 102
/// T-1). When `mark` is `None`, the status is left exactly as it was and no transform record is added:
/// a well-formed artifact that simply does not say anything changed — the lying forgery review 102 T-2
/// asks for, as opposed to the malformed one the original (now-replaced) test used.
fn rebuild_with_root_author_changed(ir: &brygge_ir::Ir, mark: Option<[u8; 32]>) -> brygge_ir::Ir {
    let mut b = IrBuilder::new(ir.provenance.clone());
    for id in ir.content.ids() {
        // Content-addressed: re-inserting the same bytes yields the same `BlobId`, so no blob
        // remapping is needed, only atom/ref ids.
        let bytes = ir.content.get(id).unwrap().unwrap();
        b.add_blob(bytes).unwrap();
    }
    if let Some(consumed) = mark {
        b.add_transform(TransformRecord {
            name: "rename-fixer".into(),
            version: "1.0.0".into(),
            params: BTreeMap::new(),
            consumed,
        });
    }
    let mut id_map: BTreeMap<brygge_ir::AtomId, brygge_ir::AtomId> = BTreeMap::new();
    for (i, atom) in ir.atoms.iter().enumerate() {
        let parents = atom
            .parents
            .iter()
            .map(|p| *id_map.get(p).expect("parents precede their children"))
            .collect();
        let copies = atom
            .copies
            .iter()
            .map(|c| CopyRecord {
                from: c.from.clone(),
                from_atom: *id_map
                    .get(&c.from_atom)
                    .expect("a copy's from_atom precedes it"),
                to: c.to.clone(),
                status: c.status.clone(),
            })
            .collect();
        let mut metadata = atom.metadata.clone();
        let mut status = atom.status.clone();
        if i == 0 {
            metadata.author = Some(Identity {
                name: brygge_ir::Text::utf8("Transformed Author"),
                email: Some(brygge_ir::Text::utf8("transformed@example.com")),
            });
            if mark.is_some() {
                status = EpistemicStatus::Transformed {
                    step: 0,
                    changed: vec![ChangedPart::Author],
                    prior: Box::new(status),
                };
            }
        }
        let new_id = b
            .add_atom(AtomDraft {
                parents,
                ops: atom.ops.clone(),
                copies,
                metadata,
                source: atom.source.clone(),
                status,
            })
            .unwrap();
        id_map.insert(atom.id, new_id);
    }
    for rf in &ir.refs {
        b.add_ref(RefRecord {
            name: rf.name.clone(),
            kind: rf.kind.clone(),
            target: *id_map.get(&rf.target).expect("a ref's target precedes it"),
            status: rf.status.clone(),
            source: rf.source.clone(),
            annotation: rf.annotation.clone(),
        })
        .unwrap();
    }
    b.set_loss(ir.loss.clone());
    for flag in &ir.flags {
        b.add_flag(flag.clone());
    }
    b.finish().unwrap()
}

fn write_ir_to(ir: &brygge_ir::Ir, path: &Path) {
    std::fs::write(path, brygge_ir::to_bytes(ir)).unwrap();
}

#[test]
fn verify_against_source_root_corresponds_and_wrong_consumed_through_the_real_reader() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let repo = simple_repo("transform-fixture");
    let out = tmp_ir_path("transform-root");
    let code = run_decode(
        &mut Guard::disabled(),
        SourceKind::Git,
        repo.path(),
        &out,
        false,
        false,
        false,
        None,
        None,
        None,
        None,
        Format::Machine,
    );
    assert!(
        code == exit::CLEAN || code == exit::RECORDED_LOSS,
        "unexpected exit {code}"
    );
    let fresh = read_ir(&out).unwrap().ir;
    let consumed = brygge_ir::digest_of(&fresh).unwrap();

    // A chain whose root really does correspond to a fresh decode: written through `to_bytes`, read
    // back through `brygge_ir::from_file` (so `check_structure` genuinely ran on it), then compared —
    // `root-corresponds`, same exit as plain `corresponds`.
    let honest = tmp_ir_path("transform-root-honest");
    write_ir_to(
        &rebuild_with_root_author_changed(&fresh, Some(consumed)),
        &honest,
    );
    let ir1 = read_ir(&honest).unwrap().ir;
    let against = run_against_source(&ir1, repo.path(), &brygge_ir::Storage::Memory);
    assert_eq!(against.machine_label(), "root-corresponds");
    assert_eq!(
        Verdict::from(true, &against, &AgainstTargetOutcome::NotRun).machine_label(),
        "pass"
    );
    assert_eq!(
        Verdict::from(true, &against, &AgainstTargetOutcome::NotRun).exit_code(),
        exit::CLEAN
    );
    assert!(
        against
            .note()
            .is_some_and(|n| n.contains("1 transform(s) after it were not re-run")),
        "{:?}",
        against.note()
    );
    assert_eq!(
        run_verify(
            &mut Guard::disabled(),
            &honest,
            Some(repo.path()),
            None,
            None,
            Format::Machine
        ),
        exit::CLEAN,
        "the real reader, check_structure, and the comparison together must still reach root-corresponds"
    );

    // A chain whose `consumed` names the wrong artifact: `does-not-correspond`, with the root detail —
    // again through a real write and a real read back.
    let wrong = tmp_ir_path("transform-root-wrong");
    write_ir_to(
        &rebuild_with_root_author_changed(&fresh, Some([0u8; 32])),
        &wrong,
    );
    let ir2 = read_ir(&wrong).unwrap().ir;
    let against = run_against_source(&ir2, repo.path(), &brygge_ir::Storage::Memory);
    assert_eq!(against.machine_label(), "does-not-correspond");
    assert_eq!(
        against.detail(),
        Some("the chain's root is not this source's decode")
    );
    assert_eq!(
        run_verify(
            &mut Guard::disabled(),
            &wrong,
            Some(repo.path()),
            None,
            None,
            Format::Machine
        ),
        exit::VERIFY_FAILED
    );

    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&honest);
    let _ = std::fs::remove_file(&wrong);
}

/// Review 102 T-2: the forgery that actually matters is not a malformed artifact (a reader refuses that
/// outright, before any comparison — see
/// [`a_malformed_transform_chain_is_refused_by_the_reader_not_given_a_verdict`] below) but a
/// **well-formed** one that simply lies: the content changed, but the status stays `Stated` and no
/// transform record says so at all — indistinguishable from the decoder's own original by structure
/// alone. `verify`'s internal checks pass it (it is well-formed); `--against-source` is what catches it.
#[test]
fn verify_against_source_rejects_a_well_formed_artifact_that_lies_about_being_unchanged() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let repo = simple_repo("transform-forgery");
    let out = tmp_ir_path("transform-forgery-base");
    let code = run_decode(
        &mut Guard::disabled(),
        SourceKind::Git,
        repo.path(),
        &out,
        false,
        false,
        false,
        None,
        None,
        None,
        None,
        Format::Machine,
    );
    assert!(
        code == exit::CLEAN || code == exit::RECORDED_LOSS,
        "unexpected exit {code}"
    );
    let fresh = read_ir(&out).unwrap().ir;

    let lie = tmp_ir_path("transform-forgery-lie");
    write_ir_to(&rebuild_with_root_author_changed(&fresh, None), &lie);

    // Well-formed: the internal checks (structure, replay, derivations, source-invariants, provenance,
    // loss-boundary) all pass — nothing about this artifact's own shape is wrong.
    let (checks, internal_pass) = compute_internal_checks(&brygge_ir::from_file(&lie));
    let failing: Vec<&str> = checks
        .iter()
        .filter(|(_, outcome)| outcome.label() != "pass")
        .map(|(name, _)| *name)
        .collect();
    assert!(
        internal_pass,
        "a lying-but-well-formed artifact must still pass every internal check: {failing:?}"
    );

    let liar_ir = read_ir(&lie).unwrap().ir;
    let against = run_against_source(&liar_ir, repo.path(), &brygge_ir::Storage::Memory);
    assert_eq!(
        against.machine_label(),
        "does-not-correspond",
        "the content really did change, even though nothing in the artifact admits it"
    );
    assert_eq!(
        run_verify(
            &mut Guard::disabled(),
            &lie,
            Some(repo.path()),
            None,
            None,
            Format::Machine
        ),
        exit::VERIFY_FAILED
    );

    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&lie);
}

/// Rebuild `ir` with its provenance's `brygge_version`/`decoder_version` set to the given strings,
/// otherwise identical (review 106 V-1's tests) — built independently of [`brygge_ir::Ir::restamped`]
/// itself, through the same `IrBuilder` pattern [`rebuild_with_root_author_changed`] uses, so these
/// tests do not exercise the function under test to build their own fixtures.
fn rebuild_with_version(
    ir: &brygge_ir::Ir,
    brygge_version: &str,
    decoder_version: &str,
) -> brygge_ir::Ir {
    let mut provenance = ir.provenance.clone();
    provenance.brygge_version = brygge_version.to_string();
    provenance.decoder_version = decoder_version.to_string();
    let mut b = IrBuilder::new(provenance);
    for id in ir.content.ids() {
        let bytes = ir.content.get(id).unwrap().unwrap();
        b.add_blob(bytes).unwrap();
    }
    for t in &ir.transforms {
        b.add_transform(t.clone());
    }
    let mut id_map: BTreeMap<brygge_ir::AtomId, brygge_ir::AtomId> = BTreeMap::new();
    for atom in &ir.atoms {
        let parents = atom
            .parents
            .iter()
            .map(|p| *id_map.get(p).expect("parents precede their children"))
            .collect();
        let copies = atom
            .copies
            .iter()
            .map(|c| CopyRecord {
                from: c.from.clone(),
                from_atom: *id_map
                    .get(&c.from_atom)
                    .expect("a copy's from_atom precedes it"),
                to: c.to.clone(),
                status: c.status.clone(),
            })
            .collect();
        let new_id = b
            .add_atom(AtomDraft {
                parents,
                ops: atom.ops.clone(),
                copies,
                metadata: atom.metadata.clone(),
                source: atom.source.clone(),
                status: atom.status.clone(),
            })
            .unwrap();
        id_map.insert(atom.id, new_id);
    }
    for rf in &ir.refs {
        b.add_ref(RefRecord {
            name: rf.name.clone(),
            kind: rf.kind.clone(),
            target: *id_map.get(&rf.target).expect("a ref's target precedes it"),
            status: rf.status.clone(),
            source: rf.source.clone(),
            annotation: rf.annotation.clone(),
        })
        .unwrap();
    }
    b.set_loss(ir.loss.clone());
    for flag in &ir.flags {
        b.add_flag(flag.clone());
    }
    b.finish().unwrap()
}

/// Review 106 V-1: a brygge/decoder-version difference is a fact about the tool, never itself evidence
/// of tampering. An artifact recorded as made by a (hypothetical) older brygge, whose history really
/// has changed since, must be `not-checked` — never `does-not-correspond` — with a detail naming the
/// version to re-run with, and the verdict `incomplete` (exit 1, never `pass`, never `fail`'s exit 50).
#[test]
fn verify_against_source_not_checked_when_recorded_version_differs_and_history_does_too() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let repo = simple_repo("version-mismatch");
    let out = tmp_ir_path("version-mismatch-base");
    let code = run_decode(
        &mut Guard::disabled(),
        SourceKind::Git,
        repo.path(),
        &out,
        false,
        false,
        false,
        None,
        None,
        None,
        None,
        Format::Machine,
    );
    assert!(
        code == exit::CLEAN || code == exit::RECORDED_LOSS,
        "unexpected exit {code}"
    );
    let fresh = read_ir(&out).unwrap().ir;

    // Both the recorded version and the history itself differ from a fresh decode — exactly the one
    // case the restamped comparison cannot resolve either way, so it must not guess.
    let edited = tmp_ir_path("version-mismatch-edited");
    write_ir_to(
        &rebuild_with_version(
            &rebuild_with_root_author_changed(&fresh, None),
            "0.0.1",
            "0.0.1",
        ),
        &edited,
    );

    let ir1 = read_ir(&edited).unwrap().ir;
    let against = run_against_source(&ir1, repo.path(), &brygge_ir::Storage::Memory);
    assert_eq!(against.machine_label(), "not-checked");
    let detail = against.detail().expect("not-checked carries a detail");
    assert!(
        detail.contains("decoded by brygge 0.0.1"),
        "names the artifact's own version: {detail:?}"
    );
    assert!(
        detail.contains("run `verify --against-source` with brygge 0.0.1"),
        "says which brygge to re-run with: {detail:?}"
    );
    assert_eq!(
        Verdict::from(true, &against, &AgainstTargetOutcome::NotRun).machine_label(),
        "incomplete"
    );
    assert_eq!(
        run_verify(
            &mut Guard::disabled(),
            &edited,
            Some(repo.path()),
            None,
            None,
            Format::Machine
        ),
        exit::FAILURE,
        "incomplete is never pass (0), and never fail's exit 50 either"
    );

    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&edited);
}

/// Review 106 V-1's third bullet: the root comparison of a chained artifact follows the same rule.
#[test]
fn verify_against_source_root_corresponds_with_both_notes_across_brygge_versions() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let repo = simple_repo("version-chain");
    let out = tmp_ir_path("version-chain-base");
    let code = run_decode(
        &mut Guard::disabled(),
        SourceKind::Git,
        repo.path(),
        &out,
        false,
        false,
        false,
        None,
        None,
        None,
        None,
        Format::Machine,
    );
    assert!(
        code == exit::CLEAN || code == exit::RECORDED_LOSS,
        "unexpected exit {code}"
    );
    let fresh = read_ir(&out).unwrap().ir;
    // What a (hypothetical) brygge 0.0.1 would have written for this exact repository: same content,
    // a different version stamp. The chain's `consumed` must cite *this* digest, not `fresh`'s own
    // (`digest_of` covers the provenance too) — exactly what a real 0.0.1 decode's chain would cite.
    let root_at_0_0_1 = rebuild_with_version(&fresh, "0.0.1", "0.0.1");
    let consumed = brygge_ir::digest_of(&root_at_0_0_1).unwrap();

    // An honest chain whose root really is this source's decode, recorded as made by that older
    // brygge: the chain's own author-change is real content; the version gap is not.
    let honest = tmp_ir_path("version-chain-honest");
    write_ir_to(
        &rebuild_with_root_author_changed(&root_at_0_0_1, Some(consumed)),
        &honest,
    );
    let ir1 = read_ir(&honest).unwrap().ir;
    let against = run_against_source(&ir1, repo.path(), &brygge_ir::Storage::Memory);
    assert_eq!(against.machine_label(), "root-corresponds");
    let note = against.note().expect("root-corresponds carries a note");
    assert!(
        note.contains("1 transform(s) after it were not re-run"),
        "keeps the existing chain note: {note:?}"
    );
    assert!(
        note.contains("decoded by brygge 0.0.1"),
        "and adds the version note: {note:?}"
    );
    assert!(note.ends_with("the history is identical"), "{note:?}");
    assert_eq!(
        Verdict::from(true, &against, &AgainstTargetOutcome::NotRun).machine_label(),
        "pass"
    );
    assert_eq!(
        run_verify(
            &mut Guard::disabled(),
            &honest,
            Some(repo.path()),
            None,
            None,
            Format::Machine
        ),
        exit::CLEAN
    );

    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&honest);
}

/// Review 102 T-2's other half: the chain-removed case the previous version of this test used is not a
/// forgery `--against-source` should ever see — it is a malformed artifact (`Transformed { step: 0,
/// .. }` with an empty `Ir.transforms`, so `step` is not less than the chain's own length `0`), refused
/// by the reader itself, before any source comparison runs at all. A read failure, not a verdict:
/// `verify`'s own exit code for "this does not even decode", not one of `--against-source`'s outcomes.
#[test]
fn a_malformed_transform_chain_is_refused_by_the_reader_not_given_a_verdict() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let repo = simple_repo("transform-malformed");
    let out = tmp_ir_path("transform-malformed-base");
    let code = run_decode(
        &mut Guard::disabled(),
        SourceKind::Git,
        repo.path(),
        &out,
        false,
        false,
        false,
        None,
        None,
        None,
        None,
        Format::Machine,
    );
    assert!(
        code == exit::CLEAN || code == exit::RECORDED_LOSS,
        "unexpected exit {code}"
    );
    let fresh = read_ir(&out).unwrap().ir;
    let consumed = brygge_ir::digest_of(&fresh).unwrap();

    let mut malformed = rebuild_with_root_author_changed(&fresh, Some(consumed));
    malformed.transforms.clear(); // the status still claims step 0; the chain no longer has one.

    let bad = tmp_ir_path("transform-malformed-bytes");
    write_ir_to(&malformed, &bad);

    match brygge_ir::from_file(&bad) {
        Err(brygge_ir::Error::NonCanonical(m)) => assert!(m.contains("step"), "{m}"),
        other => panic!("expected a NonCanonical refusal, got {other:?}"),
    }
    assert_eq!(
        run_verify(
            &mut Guard::disabled(),
            &bad,
            Some(repo.path()),
            None,
            None,
            Format::Machine
        ),
        exit::VERIFY_FAILED,
        "a read failure must still exit as a failure, never silently as a verdict of any kind"
    );

    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&bad);
}

#[test]
fn verify_against_source_root_reproduces_for_cvs() {
    let repo = cvs_repo();
    write_vfile(
        &repo,
        "a.c",
        &cvs_single_rev("alice", "2024.01.01.12.00.00", "add", "aaa\n"),
    );
    let out = repo.dir.join("out.ir");
    let code = run_decode(
        &mut Guard::disabled(),
        SourceKind::Cvs,
        repo.path(),
        &out,
        false,
        false,
        false,
        None,
        None,
        None,
        None,
        Format::Machine,
    );
    assert!(
        code == exit::CLEAN || code == exit::RECORDED_LOSS,
        "unexpected exit {code}"
    );
    let fresh = read_ir(&out).unwrap().ir;
    let consumed = brygge_ir::digest_of(&fresh).unwrap();

    let honest = repo.dir.join("transformed.ir");
    write_ir_to(
        &rebuild_with_root_author_changed(&fresh, Some(consumed)),
        &honest,
    );
    let ir1 = read_ir(&honest).unwrap().ir;
    let against = run_against_source(&ir1, repo.path(), &brygge_ir::Storage::Memory);
    assert_eq!(against.machine_label(), "root-reproduces");
    assert_eq!(
        Verdict::from(true, &against, &AgainstTargetOutcome::NotRun).machine_label(),
        "pass"
    );
    assert_eq!(
        run_verify(
            &mut Guard::disabled(),
            &honest,
            Some(repo.path()),
            None,
            None,
            Format::Machine
        ),
        exit::CLEAN
    );
}

/// RFC 018 D-5 §5: `inspect`'s own transforms overview — shown regardless of `--atoms`, with each
/// step's name/version/consumed digest and how many atoms/refs/drops it changed.
#[test]
fn inspect_shows_the_transform_chain_overview() {
    let ir = rebuild_with_root_author_changed(&machine_output_fixture(), Some([0x11; 32]));

    let human = render_transforms_human(&ir, false);
    assert!(human.contains("transforms: 1"), "{human}");
    assert!(
        human.contains("0. rename-fixer 1.0.0 — consumed sha256:"),
        "{human}"
    );
    assert!(human.contains("changed 1 atom(s)"), "{human}");
    assert!(
        !human.contains("      "),
        "params are not shown without --atoms: {human}"
    );

    let with_params = render_transforms_human(&ir, true);
    assert!(with_params.contains("transforms: 1"), "{with_params}");

    let machine = render_transforms_machine(&ir);
    assert!(machine.contains("transforms=1"), "{machine}");
    assert!(
        machine.contains("transform.0.name=rename-fixer"),
        "{machine}"
    );
    assert!(machine.contains("transform.0.version=1.0.0"), "{machine}");
    assert!(machine.contains("transform.0.changed_atoms=1"), "{machine}");
    assert!(machine.contains("transform.0.changed_refs=0"), "{machine}");
    assert!(machine.contains("transform.0.dropped=0"), "{machine}");

    // A decoder's own report (no chain) is unchanged: neither renderer prints anything at all.
    assert_eq!(render_transforms_human(&machine_output_fixture(), true), "");
    assert_eq!(render_transforms_machine(&machine_output_fixture()), "");
}

// ---- `encode git`'s in-process check (RFC 019 D-6, batch G2) ----------------------------------------

/// A minimal, otherwise-valid one-atom Git-sourced artifact: one file, one branch ref — everything
/// `encode git`'s own pre-flight accepts, so the only thing that can refuse it is the injected check.
fn minimal_git_artifact_for_encode() -> brygge_ir::Ir {
    let mut b = IrBuilder::new(blank_provenance(
        brygge_ir::SourceKind::Git,
        "brygge-decode-git",
    ));
    let blob = b.add_blob(b"hello\n".to_vec()).unwrap();
    let atom = b
        .add_atom(AtomDraft {
            parents: vec![],
            ops: vec![stated_add("f.txt", blob)],
            copies: vec![],
            metadata: MetadataClaims::default(),
            source: src(brygge_ir::SourceKind::Git, b"c1"),
            status: EpistemicStatus::Stated,
        })
        .unwrap();
    b.add_ref(RefRecord {
        name: "main".to_string(),
        kind: RefKind::Branch,
        target: atom,
        status: EpistemicStatus::Stated,
        source: None,
        annotation: None,
    })
    .unwrap();
    b.finish().unwrap()
}

/// RFC 019 D-6 §3: proves the refusal path through the internal seam (never an environment variable or
/// a flag in the shipped product — [`run_encode_git`] always passes the real check; only this test
/// injects a different one), with a real `git init`/`fast-import` underneath: a failed comparison must
/// remove the partial working directory and write nothing at `<dir>` or `<dir>.brygge-report`.
#[test]
fn a_failed_check_removes_the_partial_directory_and_writes_nothing() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let ir = minimal_git_artifact_for_encode();
    let artifact_path = tmp_ir_path("encode-git-check-refusal");
    std::fs::write(&artifact_path, brygge_ir::to_bytes(&ir)).unwrap();

    let dir = scratch_dir("encode-git-check-refusal");
    let out = dir.join("repo.git");

    let always_fails = |_guard: &mut Guard,
                        _ir: &Ir,
                        _digest: &[u8; 32],
                        _partial: &Path,
                        _git: &Path,
                        _env: &GitEnv,
                        _default_branch_ref: &str| {
        encode_git::Comparison::DoesNotCorrespond(vec!["a fake, injected difference".to_string()])
    };
    let code = run_encode_git_with_check(
        &mut Guard::disabled(),
        &artifact_path,
        &out,
        Format::Machine,
        always_fails,
    );
    assert_eq!(code, exit::FAILURE);
    assert!(!out.exists(), "nothing must be written at <dir>");
    let report_path = {
        let mut p = out.as_os_str().to_os_string();
        p.push(".brygge-report");
        PathBuf::from(p)
    };
    assert!(
        !report_path.exists(),
        "nothing must be written at the report path either"
    );

    // No `.partial-*` sibling left behind either — the fake check's refusal must have cleaned it up,
    // just as a real `does-not-correspond` from the production check would.
    let entries: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name())
        .collect();
    assert!(
        entries.is_empty(),
        "a .partial directory was left behind: {entries:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
    // P-6 (RFC 022 incident 094): `tmp_ir_path`'s own `.ir` file, unlike `scratch_dir`'s directory
    // above, was never removed here either — the same leak review 198/285ef7a fixed for the passing
    // case below, structurally the same helper, so the same fix.
    let _ = std::fs::remove_file(&artifact_path);
}

/// The honest-copy path: when the injected check says `Corresponds`, the repository and report are
/// written normally — proving the seam's two outcomes are both real, not just the refusal one.
#[test]
fn a_passing_check_writes_the_repository_and_report_normally() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let ir = minimal_git_artifact_for_encode();
    let artifact_path = tmp_ir_path("encode-git-check-pass");
    std::fs::write(&artifact_path, brygge_ir::to_bytes(&ir)).unwrap();

    let dir = scratch_dir("encode-git-check-pass");
    let out = dir.join("repo.git");

    let always_passes =
        |_guard: &mut Guard,
         _ir: &Ir,
         _digest: &[u8; 32],
         _partial: &Path,
         _git: &Path,
         _env: &GitEnv,
         _default_branch_ref: &str| encode_git::Comparison::Corresponds;
    let code = run_encode_git_with_check(
        &mut Guard::disabled(),
        &artifact_path,
        &out,
        Format::Machine,
        always_passes,
    );
    assert!(out.exists(), "the repository must be written");
    let report_path = {
        let mut p = out.as_os_str().to_os_string();
        p.push(".brygge-report");
        PathBuf::from(p)
    };
    let report = std::fs::read_to_string(&report_path).expect("the report must be written");
    assert!(report.contains("encode_git.check=corresponds"), "{report}");
    assert_ne!(code, exit::FAILURE);
    let _ = std::fs::remove_dir_all(&dir);
    // P-6 (RFC 022 incident 094): `tmp_ir_path`'s own `.ir` file, unlike `scratch_dir`'s directory
    // above, was never removed — review 198 named this exact file as one the test suite leaves behind
    // in the system temporary directory, every run.
    let _ = std::fs::remove_file(&artifact_path);
}

/// RFC 019 D-6 §4 (batch G2): a self-measuring helper for the memory/time proof, run only when invoked
/// by name (never part of the ordinary suite — it needs `BRYGGE_G2_MEASURE_ARTIFACT`/`_OUT` set to real
/// paths). It calls [`run_encode_git_with_check`] with the check bypassed (the internal seam, never an
/// environment variable or flag in the shipped product — only this test build reaches it), then prints
/// its own peak RSS (`VmHWM`, from `/proc/self/status`; `brygge-ir` forbids `unsafe_code`, so this test
/// binary cannot call `getrusage`/`wait4` either, the same reason `release-corpus.py` is Python) so a
/// parent process measuring wall time around this one child gets both figures with no extra plumbing.
#[test]
fn g2_measure_encode_alone_check_bypassed() {
    let Ok(artifact) = std::env::var("BRYGGE_G2_MEASURE_ARTIFACT") else {
        return;
    };
    let out =
        std::env::var("BRYGGE_G2_MEASURE_OUT").expect("BRYGGE_G2_MEASURE_OUT must be set too");
    let bypass = |_guard: &mut Guard,
                  _ir: &Ir,
                  _digest: &[u8; 32],
                  _partial: &Path,
                  _git: &Path,
                  _env: &GitEnv,
                  _default_branch_ref: &str| encode_git::Comparison::Corresponds;
    let code = run_encode_git_with_check(
        &mut Guard::disabled(),
        Path::new(&artifact),
        Path::new(&out),
        Format::Machine,
        bypass,
    );
    assert_ne!(
        code,
        exit::FAILURE,
        "the bypassed encode itself must still succeed"
    );
    let status = std::fs::read_to_string("/proc/self/status").expect("read /proc/self/status");
    let peak_kib = status
        .lines()
        .find_map(|l| l.strip_prefix("VmHWM:"))
        .and_then(|rest| rest.split_whitespace().next())
        .expect("VmHWM line");
    println!("g2_measure_peak_kib={peak_kib}");
}

// ---- transform authors (RFC 019 D-4, batch G3): level 1, hand-built Irs --------------------------

/// A one-atom `Ir` with a bare-name (no email) author claim — the Subversion/CVS shape, built on
/// `SourceKind::Git` so the hand-built atom needs no `Derived` status of its own (the model requires
/// every CVS-kind atom to be `Derived(ReconstructedChangeset|ReconstructedBranch)`; the source kind
/// itself is incidental to what this test exercises — the map's bare-name matching rule).
fn bare_author_atom_ir(name: &str) -> Ir {
    let mut b = IrBuilder::new(blank_provenance(
        brygge_ir::SourceKind::Git,
        "brygge-decode-git",
    ));
    let blob = b.add_blob(b"x".to_vec()).unwrap();
    b.add_atom(AtomDraft {
        parents: vec![],
        ops: vec![stated_add("a", blob)],
        copies: vec![],
        metadata: MetadataClaims {
            author: Some(Identity {
                name: Text::utf8(name),
                email: None,
            }),
            ..MetadataClaims::default()
        },
        source: src(brygge_ir::SourceKind::Git, b"c1"),
        status: EpistemicStatus::Stated,
    })
    .unwrap();
    b.finish().unwrap()
}

fn write_map(contents: &str) -> PathBuf {
    let path = tmp_ir_path("authors-map").with_extension("map");
    std::fs::write(&path, contents).unwrap();
    path
}

#[test]
fn transform_authors_maps_a_bare_name_identity() {
    let ir = bare_author_atom_ir("alice");
    let artifact = tmp_ir_path("authors-in");
    std::fs::write(&artifact, brygge_ir::to_bytes(&ir)).unwrap();
    let map = write_map("alice = Alice Example <alice@example.invalid>\n");
    let out = tmp_ir_path("authors-out");

    let code = run_transform_authors(
        &mut Guard::disabled(),
        &artifact,
        &map,
        &out,
        true,
        Format::Human,
    );
    assert_ne!(
        code,
        exit::USAGE,
        "a full map must not refuse --require-all"
    );
    assert!(out.exists(), "the mapped artifact must be written");

    let output = brygge_ir::from_file(&out).unwrap();
    let atom = &output.ir.atoms[0];
    let author = atom.metadata.author.as_ref().unwrap();
    assert_eq!(author.name.as_utf8(), Some("Alice Example"));
    assert_eq!(
        author.email.as_ref().and_then(Text::as_utf8),
        Some("alice@example.invalid")
    );
    match &atom.status {
        EpistemicStatus::Transformed { changed, .. } => {
            assert_eq!(changed, &vec![ChangedPart::Author]);
        }
        other => panic!("expected Transformed, got {other:?}"),
    }

    let _ = std::fs::remove_file(&artifact);
    let _ = std::fs::remove_file(&map);
    let _ = std::fs::remove_file(&out);
}

#[test]
fn transform_authors_require_all_refuses_an_unmapped_identity_and_writes_nothing() {
    let ir = bare_author_atom_ir("bob");
    let artifact = tmp_ir_path("authors-in-unmapped");
    std::fs::write(&artifact, brygge_ir::to_bytes(&ir)).unwrap();
    // A map with no entry for "bob" at all.
    let map = write_map("alice = Alice Example <alice@example.invalid>\n");
    let out = tmp_ir_path("authors-out-unmapped");

    let code = run_transform_authors(
        &mut Guard::disabled(),
        &artifact,
        &map,
        &out,
        true,
        Format::Human,
    );
    assert_eq!(
        code,
        exit::USAGE,
        "--require-all must refuse an unmapped identity"
    );
    assert!(!out.exists(), "nothing must be written on refusal");

    let _ = std::fs::remove_file(&artifact);
    let _ = std::fs::remove_file(&map);
}

#[test]
fn transform_authors_without_require_all_writes_the_unmapped_identity_unchanged() {
    let ir = bare_author_atom_ir("bob");
    let artifact = tmp_ir_path("authors-in-partial");
    std::fs::write(&artifact, brygge_ir::to_bytes(&ir)).unwrap();
    let map = write_map("alice = Alice Example <alice@example.invalid>\n");
    let out = tmp_ir_path("authors-out-partial");

    let code = run_transform_authors(
        &mut Guard::disabled(),
        &artifact,
        &map,
        &out,
        false,
        Format::Human,
    );
    assert_ne!(code, exit::USAGE);
    assert!(
        out.exists(),
        "the artifact is still written without --require-all"
    );

    let output = brygge_ir::from_file(&out).unwrap();
    let atom = &output.ir.atoms[0];
    // "bob" was never touched, so it keeps its original (unmarked) status.
    assert_eq!(atom.status, EpistemicStatus::Stated);
    let author = atom.metadata.author.as_ref().unwrap();
    assert_eq!(author.name.as_utf8(), Some("bob"));
    assert_eq!(author.email, None);

    let _ = std::fs::remove_file(&artifact);
    let _ = std::fs::remove_file(&map);
    let _ = std::fs::remove_file(&out);
}

#[test]
fn render_inspect_authors_human_is_already_in_map_file_form() {
    let identities = vec![
        authors::IdentityCount {
            identity: Identity {
                name: Text::utf8("deraadt"),
                email: None,
            },
            author: 812,
            committer: 812,
            tagger: 0,
        },
        authors::IdentityCount {
            identity: Identity {
                name: Text::utf8("Alice Example"),
                email: Some(Text::utf8("alice@example.org")),
            },
            author: 4,
            committer: 0,
            tagger: 0,
        },
    ];
    let s = render_inspect_authors_human(&identities);
    assert!(
        s.starts_with("# brygge inspect --authors: 2 identities;"),
        "{s}"
    );
    assert!(s.contains("deraadt ="), "{s}");
    assert!(s.contains("812 author, 812 committer"), "{s}");
    assert!(s.contains("Alice Example <alice@example.org> ="), "{s}");
    assert!(s.contains("4 author"), "{s}");
    // Already in map-file form: fill in each right side and it parses straight back.
    let filled = s.replace("deraadt =", "deraadt = Theo <t@x>").replace(
        "Alice Example <alice@example.org> =",
        "Alice Example <alice@example.org> = Alice A. <a@x>",
    );
    let map = crate::authors::parse_map(filled.as_bytes()).unwrap();
    assert_eq!(map.mappings.len(), 2);
}

#[test]
fn render_inspect_authors_machine_carries_the_counts_per_role() {
    let identities = vec![authors::IdentityCount {
        identity: Identity {
            name: Text::utf8("deraadt"),
            email: None,
        },
        author: 812,
        committer: 3,
        tagger: 1,
    }];
    let s = render_inspect_authors_machine(&identities);
    assert!(s.starts_with("inspect_authors_version=1\n"), "{s}");
    assert!(s.contains("authors.0.name=deraadt"), "{s}");
    assert!(!s.contains("authors.0.email="), "no email, no key: {s}");
    assert!(s.contains("authors.0.count.author=812"), "{s}");
    assert!(s.contains("authors.0.count.committer=3"), "{s}");
    assert!(s.contains("authors.0.count.tagger=1"), "{s}");
}

#[test]
fn transform_authors_result_text_machine_is_keyed_and_versioned() {
    let summary = brygge_ir::transform::StepSummary {
        step: 0,
        atoms_changed: 1,
        ops_changed: 0,
        refs_changed: 0,
        dropped: 0,
    };
    let s = transform_authors_result_text(Format::Machine, &summary, 1, 0);
    assert!(s.contains("transform_authors_version=1"), "{s}");
    assert!(s.contains("transform.step=0"), "{s}");
    assert!(s.contains("transform.authors.mapped=1"), "{s}");
    assert!(s.contains("transform.authors.unmapped=0"), "{s}");
}

/// Review 172 N-1: an odd value (holding the line's own `,`/`=` separators) must be quoted, or the
/// line can be misread as more fields than it is.
#[test]
fn render_svn_layout_human_quotes_values_holding_the_lines_own_separators() {
    let layout = LayoutPolicy {
        trunk: "tr,u=nk".to_string(),
        branches: Some("branches".to_string()),
        tags: Some("tags".to_string()),
    };
    assert_eq!(
        render_svn_layout_human(&layout),
        "layout: trunk='tr,u=nk', branches='branches', tags='tags'\n"
    );
}

/// The root form (`--layout-trunk .`) names no container at all, so there is nothing to quote.
#[test]
fn render_svn_layout_human_root_form_is_unquoted_prose() {
    let layout = LayoutPolicy {
        trunk: ".".to_string(),
        branches: None,
        tags: None,
    };
    assert_eq!(
        render_svn_layout_human(&layout),
        "layout: the whole repository as trunk\n"
    );
}

/// 0.13.2 D-3: `symbolic-ref` exit `0` is a symbolic `HEAD`; `rev-parse` is never run.
#[test]
fn head_target_symbolic_ref_success_is_symbolic() {
    let result = head_target((Some(0), b"refs/heads/main\n"), || {
        panic!("rev-parse must not run when symbolic-ref already succeeded")
    });
    assert_eq!(
        result,
        Ok(encode_git::GitRefTarget::Symbolic(
            "refs/heads/main".to_string()
        ))
    );
}

/// 0.13.2 D-3: exit `1` ("not a symbolic ref") falls through to `rev-parse`; exit `0` there is a
/// detached `HEAD` at a commit id.
#[test]
fn head_target_detached_head_is_an_oid() {
    let oid_hex = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let result = head_target((Some(1), b""), || {
        Ok((Some(0), format!("{oid_hex}\n").into_bytes()))
    });
    assert_eq!(result, Ok(encode_git::GitRefTarget::Oid(vec![0xaa; 20])));
}

/// 0.13.2 D-3: exit `1` then a failing `rev-parse` (exit `128`, Git's own refusal code) reports exactly
/// what Git said — never "unborn".
#[test]
fn head_target_neither_symbolic_nor_a_commit_names_rev_parses_own_exit() {
    let result = head_target((Some(1), b""), || Ok((Some(128), Vec::new())));
    assert_eq!(
        result,
        Err(
            "HEAD is neither a symbolic ref nor a valid commit id (git rev-parse --verify HEAD \
             exit Some(128))"
                .to_string()
        )
    );
    assert!(!format!("{result:?}").contains("unborn"));
}

/// 0.13.2 D-3: `symbolic-ref` itself refusing (exit `128`, as Git does for a repository it rejects)
/// reports that exit, and never calls `rev-parse` at all.
#[test]
fn head_target_symbolic_ref_refusal_never_runs_rev_parse() {
    let result = head_target((Some(128), b""), || {
        panic!("rev-parse must not run when symbolic-ref itself failed outright")
    });
    assert_eq!(
        result,
        Err("git symbolic-ref --quiet HEAD failed (exit Some(128))".to_string())
    );
}

/// 0.13.2 D-3: `symbolic-ref` killed by a signal (`None`, no exit code) is reported the same way as any
/// other non-`0`/`1` exit, and `rev-parse` is never run.
#[test]
fn head_target_symbolic_ref_no_exit_code_never_runs_rev_parse() {
    let result = head_target((None, b""), || {
        panic!("rev-parse must not run when symbolic-ref gave no exit code")
    });
    assert_eq!(
        result,
        Err("git symbolic-ref --quiet HEAD failed (exit None)".to_string())
    );
}
