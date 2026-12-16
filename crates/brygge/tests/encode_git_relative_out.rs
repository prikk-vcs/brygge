//! Review 284 (request 118): `encode git --out <relative path>` failed from 0.13.2 on, because `git`
//! was given the repository's relative path while brygge had already made it `git`'s own working
//! directory, so `git` resolved the relative `--git-dir` a second time against itself. These three
//! cases exercise the shapes the guide's own example takes (`--out repo.git`, with no parent; a
//! relative path with one; and one that climbs out of the working directory with `..`), each followed
//! by `verify --against-target` on the same relative path, which was never affected (it sets no working
//! directory of its own).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_brygge")
}

fn scratch_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "brygge-encode-git-relative-out-test-{label}-{}-{n}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// P-6 (RFC 022 incident 094): removes the scratch directory that contains `path` — for a path built as
/// `scratch_dir(label).join(x)`. Removing the parent removes everything that label's fixture created
/// there, not just the one entry named here.
fn cleanup_scratch(path: &Path) {
    let _ = std::fs::remove_dir_all(path.parent().unwrap_or(path));
}

/// Removes a directory returned directly from `scratch_dir` (not `.join(x)`'d first) — removing its
/// parent, as `cleanup_scratch` does, would reach `std::env::temp_dir()` itself.
fn remove_scratch_dir(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir);
}

fn git_available() -> bool {
    Command::new("git")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn git_in(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(dir)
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
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A small source repository (one commit), decoded once with `brygge_decode_git` (as
/// `encode_git_check.rs` does) and written out as an artifact — absolute, since this fixture is not
/// what these tests are about.
fn write_artifact() -> PathBuf {
    let source = scratch_dir("source");
    git_in(&source, &["init", "-q", "--initial-branch=main"]);
    std::fs::write(source.join("a.txt"), "a\n").unwrap();
    git_in(&source, &["add", "a.txt"]);
    git_in(
        &source,
        &["-c", "commit.gpgsign=false", "commit", "-q", "-m", "first"],
    );
    let ir = brygge_decode_git::decode(&source, &brygge_decode_git::Options::default())
        .expect("decode the fixture");
    let dir = scratch_dir("artifact");
    let path = dir.join("artifact.ir");
    std::fs::write(&path, brygge_ir::to_bytes(&ir)).unwrap();
    remove_scratch_dir(&source);
    path
}

/// No `*.partial-<pid>-<n>` entry is left behind in `dir` once `encode git` has finished.
fn assert_no_partial_left(dir: &Path) {
    for entry in std::fs::read_dir(dir).expect("read dir") {
        let name = entry.expect("dir entry").file_name();
        let name = name.to_string_lossy();
        assert!(
            !name.contains(".partial-"),
            "left behind in {dir:?}: {name}"
        );
    }
}

/// Runs `brygge encode git <artifact> --out <out>` with `wd` as brygge's own working directory, and
/// both paths exactly as given — relative stays relative.
fn encode_git_relative(wd: &Path, artifact: &Path, out: &str) -> std::process::Output {
    Command::new(bin())
        .current_dir(wd)
        .args(["encode", "git"])
        .arg(artifact)
        .arg("--out")
        .arg(out)
        .output()
        .expect("run brygge encode git")
}

/// Runs `brygge verify <artifact> --against-target git <repo> --format machine` with `wd` as brygge's
/// own working directory, `repo` exactly as given.
fn verify_against_target_relative(wd: &Path, artifact: &Path, repo: &str) -> std::process::Output {
    Command::new(bin())
        .current_dir(wd)
        .arg("verify")
        .arg(artifact)
        .args(["--against-target", "git"])
        .arg(repo)
        .args(["--format", "machine"])
        .output()
        .expect("run brygge verify --against-target")
}

#[test]
fn out_with_no_parent_in_the_working_directory() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let artifact = write_artifact();
    let wd = scratch_dir("wd-a");

    let encode = encode_git_relative(&wd, &artifact, "result.git");
    assert!(
        encode.status.success(),
        "encode git failed: {}",
        String::from_utf8_lossy(&encode.stderr)
    );
    assert!(wd.join("result.git").is_dir());
    assert_no_partial_left(&wd);

    let verify = verify_against_target_relative(&wd, &artifact, "result.git");
    assert!(
        verify.status.success(),
        "verify --against-target failed: {}",
        String::from_utf8_lossy(&verify.stderr)
    );
    let stdout = String::from_utf8_lossy(&verify.stdout);
    assert!(
        stdout.contains("verify.against_target=corresponds"),
        "{stdout}"
    );

    cleanup_scratch(&artifact);
    remove_scratch_dir(&wd);
}

#[test]
fn out_with_a_parent_below_the_working_directory() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let artifact = write_artifact();
    let wd = scratch_dir("wd-b");
    std::fs::create_dir(wd.join("sub")).unwrap();

    let encode = encode_git_relative(&wd, &artifact, "sub/result.git");
    assert!(
        encode.status.success(),
        "encode git failed: {}",
        String::from_utf8_lossy(&encode.stderr)
    );
    assert!(wd.join("sub/result.git").is_dir());
    assert_no_partial_left(&wd.join("sub"));

    let verify = verify_against_target_relative(&wd, &artifact, "sub/result.git");
    assert!(
        verify.status.success(),
        "verify --against-target failed: {}",
        String::from_utf8_lossy(&verify.stderr)
    );
    let stdout = String::from_utf8_lossy(&verify.stdout);
    assert!(
        stdout.contains("verify.against_target=corresponds"),
        "{stdout}"
    );

    cleanup_scratch(&artifact);
    remove_scratch_dir(&wd);
}

#[test]
fn out_that_climbs_out_of_the_working_directory() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let artifact = write_artifact();
    let root = scratch_dir("wd-c");
    let a = root.join("a");
    let b = root.join("b");
    std::fs::create_dir(&a).unwrap();
    std::fs::create_dir(&b).unwrap();

    let encode = encode_git_relative(&a, &artifact, "../b/result.git");
    assert!(
        encode.status.success(),
        "encode git failed: {}",
        String::from_utf8_lossy(&encode.stderr)
    );
    assert!(b.join("result.git").is_dir());
    assert_no_partial_left(&b);

    let verify = verify_against_target_relative(&a, &artifact, "../b/result.git");
    assert!(
        verify.status.success(),
        "verify --against-target failed: {}",
        String::from_utf8_lossy(&verify.stderr)
    );
    let stdout = String::from_utf8_lossy(&verify.stdout);
    assert!(
        stdout.contains("verify.against_target=corresponds"),
        "{stdout}"
    );

    cleanup_scratch(&artifact);
    remove_scratch_dir(&root);
}
