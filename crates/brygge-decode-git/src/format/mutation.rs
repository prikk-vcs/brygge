//! Mutation tests for the Git repository format gate (RFC 014 D-1, RFC 024 D-7): the gate reads
//! untrusted input (a repository's own `config`), so it must never panic, must be deterministic, and
//! must stay refused once an unknown version-1 extension is appended to anything it would otherwise
//! read.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::time::Duration;

use brygge_mutate::harness::{self, Outcome, Seed};

use super::check;

const QUICK_ITERATIONS: u64 = 250;
const DEEP_FACTOR: u64 = 400;
const TIME_BUDGET: Duration = Duration::from_secs(2);

/// Appended to any input `check` already accepted: an unknown extension at version 1 must still refuse
/// it (RFC 024 D-1), so appending this suffix to anything `check` read must turn it into a refusal.
const UNKNOWN_V1_SUFFIX: &[u8] =
    b"\n\n[core]\n\trepositoryformatversion = 1\n[extensions]\n\tbryggeunknownextension = true\n";

/// One seed per `D-2` table row, plus the real `config` files `git init`/`git clone` write for 239 §2's
/// scenarios (reproduced here as literal text, since level 1 runs no `git` process).
fn seeds() -> Vec<Vec<u8>> {
    vec![
        // a plain `git init` config (version 0, no extension).
        b"[core]\n\trepositoryformatversion = 0\n\tfilemode = true\n\tbare = false\n\tlogallrefupdates = true\n"
            .to_vec(),
        // `git init --object-format=sha256` / a version-1 repository with the always-honoured extensions.
        b"[core]\n\trepositoryformatversion = 1\n[extensions]\n\tobjectFormat = sha1\n\tworktreeConfig = true\n"
            .to_vec(),
        // 239 §2: refs kept at another path.
        b"[core]\n\trepositoryformatversion = 1\n[extensions]\n\trefStorage = files:///another/repo/.git\n"
            .to_vec(),
        // 239 §2: reftable.
        b"[core]\n\trepositoryformatversion = 1\n[extensions]\n\trefStorage = reftable\n".to_vec(),
        // 239 §2: a partial clone (promisor remote).
        b"[core]\n\trepositoryformatversion = 0\n[remote \"origin\"]\n\turl = https://example/repo.git\n\
          \tpromisor = true\n\tpartialclonefilter = blob:none\n"
            .to_vec(),
        // 239 §2: an unknown extension at version 0 (ignored) and version 1 (refused).
        b"[core]\n\trepositoryformatversion = 0\n[extensions]\n\tsomeFutureThing = true\n".to_vec(),
        b"[core]\n\trepositoryformatversion = 1\n[extensions]\n\tsomeFutureThing = true\n".to_vec(),
        // a sparse checkout's `worktreeConfig`, set by `git sparse-checkout set`.
        b"[core]\n\trepositoryformatversion = 0\n\tworktree = /tmp/wt\n[extensions]\n\tworktreeConfig = true\n"
            .to_vec(),
        // objectFormat = sha256, at version 1 (the floor refusal) and under version 0 (R-V1-UNDER-V0).
        b"[core]\n\trepositoryformatversion = 1\n[extensions]\n\tobjectFormat = sha256\n".to_vec(),
        b"[core]\n\trepositoryformatversion = 0\n[extensions]\n\tobjectFormat = sha256\n".to_vec(),
        // an invalid version.
        b"[core]\n\trepositoryformatversion = 2\n".to_vec(),
        // a config gix-config cannot parse.
        b"[extensions".to_vec(),
        // an include, not followed.
        b"[include]\n\tpath = /nonexistent\n[core]\n\trepositoryformatversion = 0\n".to_vec(),
        // empty.
        Vec::new(),
    ]
}

fn check_fn(bytes: &[u8]) -> Outcome {
    let first = format!("{:?}", check(Some(bytes), false));
    let second = format!("{:?}", check(Some(bytes), false));
    if first != second {
        return Outcome::Violation(format!(
            "check is not deterministic for the same bytes: {first:?} then {second:?}"
        ));
    }

    if check(Some(bytes), false).is_ok() {
        let mut suffixed = bytes.to_vec();
        suffixed.extend_from_slice(UNKNOWN_V1_SUFFIX);
        if check(Some(&suffixed), false).is_ok() {
            return Outcome::Violation(format!(
                "accepted with an unknown version-1 extension appended; bytes before the suffix: {bytes:?}"
            ));
        }
    }
    Outcome::Ok
}

#[test]
fn checking_a_mutated_config_never_panics_and_always_refuses_once_the_unknown_extension_is_appended()
 {
    let fixtures = seeds();
    let seeds: Vec<Seed<'_>> = fixtures.iter().map(|f| Seed::generic(f)).collect();
    harness::run(
        env!("CARGO_MANIFEST_DIR"),
        "checking_a_mutated_config_never_panics_and_always_refuses_once_the_unknown_extension_is_appended",
        &seeds,
        QUICK_ITERATIONS,
        DEEP_FACTOR,
        TIME_BUDGET,
        |_seed_index, bytes| check_fn(bytes),
    );
}
