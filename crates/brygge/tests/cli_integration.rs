//! End-to-end subprocess tests against the real compiled binary (handoff `cli-and-verify-handoff-v2.md`
//! §5.2): properties only observable at the process boundary — real stderr, real exit codes — that a
//! unit test inside `src/` cannot see (`CARGO_BIN_EXE_brygge` is only set for `tests/*.rs`). Skips
//! without `git` on `PATH`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

const USAGE: i32 = 2;
const FLOOR_REFUSAL: i32 = 20;
#[cfg(target_os = "linux")]
const FAILURE: i32 = 1;

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn git_available() -> bool {
    Command::new("git")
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
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "brygge-cli-itest-{}-{nanos}-{n}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let r = Self { dir };
        r.git(&["init", "-q", "--initial-branch=main"]);
        r
    }

    fn path(&self) -> &Path {
        &self.dir
    }

    fn git(&self, args: &[&str]) -> String {
        let out = Command::new("git")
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
        assert!(out.status.success(), "git {args:?} failed");
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    fn commit(&self, file: &str, contents: &str, msg: &str) {
        std::fs::write(self.dir.join(file), contents).unwrap();
        self.git(&["add", "-A"]);
        self.git(&["-c", "commit.gpgsign=false", "commit", "-q", "-m", msg]);
    }

    /// Sets one key in the repository's own `config` file directly, with `git config -f <git dir>/config
    /// <key> <value>` — never plain `git config` run inside the repository (RFC 024 handoff step 4: Git
    /// refuses to run in a repository whose extensions it does not know, once one is set). Run with its
    /// current directory outside the repository, so no repository discovery happens at all.
    fn set_config_file(&self, key: &str, value: &str) {
        let config = self.dir.join(".git").join("config");
        let out = Command::new("git")
            .current_dir(std::env::temp_dir())
            .args(["config", "-f", config.to_str().unwrap(), key, value])
            .output()
            .expect("run git config -f");
        assert!(
            out.status.success(),
            "git config -f {} {key} {value} failed: {}",
            config.display(),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_brygge")
}

#[test]
fn faithfulness_statement_reaches_stderr_even_when_decode_then_fails() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let repo = TempRepo::new();
    repo.commit("a.txt", "one\n", "c1");
    // A shallow clone triggers a floor refusal (decode fails) after the statement must already be
    // printed. RFC 021 D-3 took `submodule` off this floor, so it no longer serves this purpose.
    std::fs::write(
        repo.dir.join(".git/shallow"),
        repo.git(&["rev-parse", "HEAD"]) + "\n",
    )
    .unwrap();
    let out = repo.dir.join("out.ir");
    let output = Command::new(bin())
        .args(["decode", "git"])
        .arg(repo.path())
        .arg("--out")
        .arg(&out)
        .output()
        .expect("run brygge decode");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(FLOOR_REFUSAL),
        "stderr: {stderr}"
    );
    assert!(
        stderr.contains(
            "Git: content, history and messages are carried as the source recorded them."
        ),
        "the faithfulness statement must print even though decode then fails: {stderr}"
    );
    assert!(!out.exists(), "no artifact is written on a refusal");
}

#[test]
fn faithfulness_statement_reaches_stderr_on_a_successful_decode_too() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let repo = TempRepo::new();
    repo.commit("a.txt", "one\n", "c1");
    let out = repo.dir.join("out.ir");
    let output = Command::new(bin())
        .args(["decode", "git"])
        .arg(repo.path())
        .arg("--out")
        .arg(&out)
        .output()
        .expect("run brygge decode");
    assert_eq!(output.status.code(), Some(0));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Git: content, history and messages"));
    assert!(stderr.contains(&format!("wrote {}", out.display())));
}

#[test]
fn a_usage_error_exits_2_and_names_the_problem() {
    let output = Command::new(bin())
        .args(["decode", "git", "/does-not-matter"])
        .output()
        .expect("run brygge decode without --out");
    assert_eq!(output.status.code(), Some(USAGE));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("--out"), "{stderr}");
    assert!(stderr.contains("brygge decode --help"), "{stderr}");
}

#[test]
fn an_inapplicable_option_exits_2_with_the_exact_message() {
    let output = Command::new(bin())
        .args([
            "decode",
            "svn",
            "/does-not-matter",
            "--out",
            "o.ir",
            "--infer-renames",
        ])
        .output()
        .expect("run brygge decode");
    assert_eq!(output.status.code(), Some(USAGE));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("--infer-renames applies to git, not to svn"),
        "{stderr}"
    );
}

#[test]
fn encode_with_no_target_is_a_usage_error() {
    let output = Command::new(bin())
        .arg("encode")
        .output()
        .expect("run brygge encode");
    assert_eq!(output.status.code(), Some(USAGE));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("encode needs a target"), "{stderr}");
}

#[test]
fn encode_prikk_exits_2_with_its_own_message_even_with_a_plugin_on_path() {
    // `prikk` is reserved (RFC 017 D-3): never looked up on PATH, even when a real
    // `brygge-encode-prikk` is there.
    let dir = std::env::temp_dir().join(format!(
        "brygge-cli-itest-prikk-path-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let plugin_name = if cfg!(windows) {
        "brygge-encode-prikk.exe"
    } else {
        "brygge-encode-prikk"
    };
    let plugin_path = dir.join(plugin_name);
    std::fs::write(&plugin_path, b"").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&plugin_path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let output = Command::new(bin())
        .args(["encode", "prikk", "out.ir"])
        .env("PATH", &dir)
        .output()
        .expect("run brygge encode prikk");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(output.status.code(), Some(USAGE));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("'encode prikk' is not available yet"),
        "{stderr}"
    );
}

#[test]
fn help_lists_only_existing_commands() {
    let output = Command::new(bin())
        .arg("--help")
        .output()
        .expect("run brygge --help");
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("decode"));
    assert!(stdout.contains("inspect"));
    assert!(stdout.contains("verify"));
    assert!(
        !stdout.contains("summary"),
        "the removed verb must not be listed"
    );
    assert!(
        stdout.contains("encode"),
        "encode is a real command now (RFC 017 D-3), not a placeholder"
    );
}

#[test]
fn infer_renames_for_hg_exits_2_because_mercurial_records_its_renames() {
    let output = Command::new(bin())
        .args([
            "decode",
            "hg",
            "/does-not-matter",
            "--out",
            "o.ir",
            "--infer-renames",
        ])
        .output()
        .expect("run brygge decode hg --infer-renames");
    assert_eq!(output.status.code(), Some(USAGE));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("--infer-renames applies to git, not to hg"),
        "{stderr}"
    );
    assert!(stderr.contains("brygge decode --help"), "{stderr}");
    // ... and the help says so too.
    let help = Command::new(bin()).arg("--help").output().unwrap();
    let help = String::from_utf8_lossy(&help.stdout);
    assert!(help.contains("--infer-renames (git)"), "{help}");
}

/// Every machine line is `key=value` with a key of dot-separated `[a-z0-9_]` segments.
fn assert_keys_follow_the_rule(stdout: &str, what: &str) {
    for line in stdout.lines() {
        let (key, _) = line
            .split_once('=')
            .unwrap_or_else(|| panic!("{what}: a machine line without `=`: {line:?}"));
        assert!(!key.is_empty(), "{what}: empty key in {line:?}");
        for seg in key.split('.') {
            assert!(
                !seg.is_empty()
                    && seg
                        .bytes()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_'),
                "{what}: key {key:?} breaks `^[a-z0-9_]+(\\.[a-z0-9_]+)*$`"
            );
        }
    }
}

fn percent_decode(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            out.push(
                u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap(), 16).unwrap(),
            );
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    out
}

#[test]
fn a_real_run_prints_only_rule_following_keys_one_atoms_line_and_the_exact_message_bytes() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let repo = TempRepo::new();
    repo.commit("old.txt", "some content that will move\n", "c1");
    // A non-UTF-8 commit message (Latin-1 é). Git converts an invalid-UTF-8 message to UTF-8 unless the
    // repository declares its commit encoding, so declare Latin-1: the bytes are then stored as given.
    std::fs::rename(repo.dir.join("old.txt"), repo.dir.join("new.txt")).unwrap();
    repo.git(&["add", "-A"]);
    let msg_file = repo
        .dir
        .join("..")
        .join(format!("brygge-msg-{}.txt", std::process::id()));
    std::fs::write(&msg_file, b"caf\xe9 100%\n").unwrap();
    repo.git(&[
        "-c",
        "commit.gpgsign=false",
        "-c",
        "i18n.commitEncoding=ISO-8859-1",
        "commit",
        "-q",
        "-F",
        msg_file.to_str().unwrap(),
    ]);
    let _ = std::fs::remove_file(&msg_file);

    let out = repo.dir.join("out.ir");
    let decode = Command::new(bin())
        .args(["decode", "git"])
        .arg(repo.path())
        .arg("--out")
        .arg(&out)
        .args(["--infer-renames", "--format", "machine"])
        .output()
        .unwrap();
    let decode_out = String::from_utf8(decode.stdout).unwrap();
    assert_keys_follow_the_rule(&decode_out, "decode");
    assert!(
        decode_out.lines().any(|l| l == "report_version=3"),
        "{decode_out}"
    );
    assert!(
        decode_out
            .lines()
            .any(|l| l == "skipped_non_critical_fields=0")
    );
    assert!(
        decode_out
            .lines()
            .any(|l| l.starts_with("derived.inferred_rename=")),
        "{decode_out}"
    );

    let inspect = Command::new(bin())
        .args(["inspect"])
        .arg(&out)
        .args(["--atoms", "--format", "machine"])
        .output()
        .unwrap();
    assert_eq!(inspect.status.code(), Some(0));
    let inspect_out = String::from_utf8(inspect.stdout).unwrap();
    assert_keys_follow_the_rule(&inspect_out, "inspect --atoms");
    assert_eq!(
        inspect_out
            .lines()
            .filter(|l| l.starts_with("atoms="))
            .count(),
        1,
        "one key, one line:\n{inspect_out}"
    );
    assert!(inspect_out.lines().any(|l| l == "inspect_version=4"));
    let message = inspect_out
        .lines()
        .filter_map(|l| l.strip_prefix("atom.1.message="))
        .next()
        .unwrap_or_else(|| panic!("no atom.1.message in\n{inspect_out}"));
    assert_eq!(
        percent_decode(message),
        b"caf\xe9 100%\n",
        "the exact bytes"
    );

    let verify = Command::new(bin())
        .args(["verify"])
        .arg(&out)
        .args(["--format", "machine"])
        .output()
        .unwrap();
    assert_eq!(verify.status.code(), Some(0));
    let verify_out = String::from_utf8(verify.stdout).unwrap();
    assert_keys_follow_the_rule(&verify_out, "verify");
    for line in [
        "verify_version=5",
        "verify.skipped_non_critical_fields=0",
        "verify.check.source_invariants=pass",
        "verify.check.loss_boundary=pass",
        "verify.result=pass",
    ] {
        assert!(
            verify_out.lines().any(|l| l == line),
            "{line} in\n{verify_out}"
        );
    }
}

#[test]
fn a_check_that_could_not_run_says_not_checked_in_both_forms_and_its_detail_follows_its_line() {
    // An artifact that fails to decode: `integrity` fails, and every other check cannot run.
    let path = std::env::temp_dir().join(format!("brygge-garbage-{}.ir", std::process::id()));
    std::fs::write(&path, b"this is not an artifact").unwrap();

    let machine = Command::new(bin())
        .args(["verify"])
        .arg(&path)
        .args(["--format", "machine"])
        .output()
        .unwrap();
    assert_eq!(machine.status.code(), Some(50));
    let m = String::from_utf8(machine.stdout).unwrap();
    assert_keys_follow_the_rule(&m, "verify (garbage)");
    let lines: Vec<&str> = m.lines().collect();
    let structure = lines
        .iter()
        .position(|l| *l == "verify.check.structure=not-checked")
        .unwrap_or_else(|| panic!("{m}"));
    assert!(
        lines[structure + 1].starts_with("verify.check.structure.detail="),
        "{m}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("verify.check.integrity.detail="))
    );
    assert!(!m.contains("n/a"), "{m}");

    let human = Command::new(bin())
        .args(["verify"])
        .arg(&path)
        .output()
        .unwrap();
    let h = String::from_utf8(human.stdout).unwrap();
    assert!(h.contains("[not-checked] structure"), "{h}");
    assert!(!h.contains("n/a"), "{h}");
    let _ = std::fs::remove_file(&path);
}

// ---- the CLI must not panic when its reader closes the pipe (handoff `cli-broken-pipe-handoff-v1.md`) ---

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read as _};

/// Spawn `args`, read at most one line of stdout, then drop that handle (closing our end of the pipe)
/// before waiting for the child. Returns the exit code and the full stderr text.
fn run_and_close_stdout_after_one_line(args: &[&str]) -> (Option<i32>, String) {
    let mut child = Command::new(bin())
        .args(args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("spawn brygge");
    {
        let stdout = child.stdout.take().expect("piped stdout");
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        let _ = reader.read_line(&mut line); // best effort; some reports are a single short line
        // `reader` (and the `ChildStdout` it owns) is dropped here, closing our read end before `wait`.
    }
    let status = child.wait().expect("wait for brygge");
    let mut stderr = String::new();
    child
        .stderr
        .take()
        .expect("piped stderr")
        .read_to_string(&mut stderr)
        .expect("read stderr");
    (status.code(), stderr)
}

/// A synthetic artifact with `n` atoms (one file, modified `n` times), so `inspect --atoms` renders a
/// report far bigger than any pipe buffer (RFC 010-scale default is 64 KiB on Linux): the writer is then
/// genuinely still writing, not merely racing a reader that already drained everything, when our one-line
/// read closes the pipe underneath it.
fn big_artifact(n: usize) -> std::path::PathBuf {
    let mut builder = brygge_ir::builder::IrBuilder::new(brygge_ir::ImportProvenance {
        source: brygge_ir::SourceIdentity {
            kind: brygge_ir::SourceKind::Git,
            repo_id: b"r".to_vec(),
            atom_id: b"r".to_vec(),
            signatures: Vec::new(),
            extras: Vec::new(),
        },
        brygge_version: "0.1.0".into(),
        decoder: "brygge-decode-git".into(),
        decoder_version: "0.1.0".into(),
        params: BTreeMap::new(),
    });
    let mut parent = None;
    for i in 0..n {
        let blob = builder
            .add_blob(format!("content {i}").into_bytes())
            .unwrap();
        let op = if i == 0 {
            brygge_ir::model::PathOp::Add {
                path: "f".into(),
                content: brygge_ir::model::Content::blob(blob, 0o100_644),
                status: brygge_ir::status::EpistemicStatus::Stated,
            }
        } else {
            brygge_ir::model::PathOp::Modify {
                path: "f".into(),
                content: brygge_ir::model::Content::blob(blob, 0o100_644),
                status: brygge_ir::status::EpistemicStatus::Stated,
            }
        };
        let id = builder
            .add_atom(brygge_ir::builder::AtomDraft {
                parents: parent.into_iter().collect(),
                ops: vec![op],
                copies: Vec::new(),
                metadata: brygge_ir::model::MetadataClaims::default(),
                source: brygge_ir::model::SourceIdentity {
                    kind: brygge_ir::SourceKind::Git,
                    repo_id: b"r".to_vec(),
                    atom_id: format!("c{i}").into_bytes(),
                    signatures: Vec::new(),
                    extras: Vec::new(),
                },
                status: brygge_ir::status::EpistemicStatus::Stated,
            })
            .expect("add_atom");
        parent = Some(id);
    }
    let ir = builder.finish().expect("finish");
    let bytes = brygge_ir::to_bytes(&ir);
    let path = std::env::temp_dir().join(format!("brygge-cli-big-{}.ir", std::process::id()));
    std::fs::write(&path, &bytes).unwrap();
    path
}

#[test]
fn version_through_a_closed_pipe_does_not_panic() {
    let (code, stderr) = run_and_close_stdout_after_one_line(&["--version"]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert!(!stderr.contains("panicked"), "{stderr}");
}

#[test]
fn inspect_of_a_large_report_through_a_closed_pipe_does_not_panic() {
    // Large enough that the single `write_all` of the rendered report cannot complete in one pipe
    // buffer: the writer is still blocked, mid-write, when our read end closes.
    let path = big_artifact(5_000);
    let (code, stderr) =
        run_and_close_stdout_after_one_line(&["inspect", path.to_str().unwrap(), "--atoms"]);
    let _ = std::fs::remove_file(&path);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert!(!stderr.contains("panicked"), "{stderr}");
}

#[test]
fn decode_through_a_closed_pipe_still_writes_a_complete_verifying_artifact() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let repo = TempRepo::new();
    repo.commit("a.txt", "one\n", "c1");
    let out = repo.dir.join("out.ir");
    let (code, stderr) = run_and_close_stdout_after_one_line(&[
        "decode",
        "git",
        repo.path().to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
    ]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert!(!stderr.contains("panicked"), "{stderr}");
    // The artifact itself does not depend on anyone having read the stdout report.
    assert!(out.exists());
    let verify = Command::new(bin())
        .args(["verify"])
        .arg(&out)
        .output()
        .unwrap();
    assert_eq!(verify.status.code(), Some(0));
}

#[cfg(unix)]
#[test]
fn a_stdout_write_error_that_is_not_a_broken_pipe_exits_failure_with_a_message() {
    // /dev/full always answers ENOSPC: a real, non-pipe stdout write error.
    let full = match std::fs::OpenOptions::new().write(true).open("/dev/full") {
        Ok(f) => f,
        Err(_) => {
            eprintln!("skipping: /dev/full is not available");
            return;
        }
    };
    let out = Command::new(bin())
        .args(["--version"])
        .stdout(full)
        .stderr(std::process::Stdio::piped())
        .output()
        .expect("run brygge");
    assert_eq!(
        out.status.code(),
        Some(1),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("cannot write to stdout"), "{stderr}");
    assert!(!stderr.contains("panicked"), "{stderr}");
}

// ---- RFC 015 D-3a: the spill file is never left behind, however the process ends ------------------

/// A `git fast-import` stream of `n` trivial commits on one file, all pointing at the same blob (so the
/// import itself stays fast) — large enough that `brygge decode` is still running a short time after it
/// starts, which `killing_a_decode_mid_run_leaves_no_spill_file_on_windows` relies on (review 076/077
/// F-1: Unix's cleanup is already proven by "no entry once created"; Windows needs a decode caught
/// genuinely still open when the process ends some other way than a normal return).
#[cfg(windows)]
fn fast_import_stream(n: u32) -> String {
    let mut s = String::with_capacity(64 + n as usize * 96);
    s.push_str("blob\nmark :1\ndata 6\nhello\n");
    let mut prev: Option<u32> = None;
    for i in 0..n {
        let mark = i + 2;
        s.push_str(&format!("commit refs/heads/main\nmark :{mark}\n"));
        s.push_str("author A U Thor <a@example.com> 1112912793 +0000\n");
        s.push_str("committer C O Mitter <c@example.com> 1112912793 +0000\n");
        let msg = format!("c{i}");
        s.push_str(&format!("data {}\n{msg}\n", msg.len()));
        if let Some(p) = prev {
            s.push_str(&format!("from :{p}\n"));
        }
        s.push_str("M 100644 :1 a.txt\n");
        prev = Some(mark);
    }
    s
}

#[cfg(windows)]
fn fast_import(repo: &TempRepo, stream: &str) {
    use std::io::Write as _;
    let mut fi = Command::new("git")
        .current_dir(repo.path())
        .args(["fast-import", "--quiet"])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("spawn git fast-import");
    fi.stdin
        .take()
        .expect("fast-import stdin")
        .write_all(stream.as_bytes())
        .expect("write the fast-import stream");
    assert!(fi.wait().expect("wait on fast-import").success());
}

#[cfg(windows)]
#[test]
fn killing_a_decode_mid_run_leaves_no_spill_file_on_windows() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let repo = TempRepo::new();
    // 200,000 commits: a few seconds for `brygge decode` to walk and verify, ample margin over the
    // short sleep below on any CI runner.
    fast_import(&repo, &fast_import_stream(200_000));

    let out = repo.dir.join("out.ir");
    let spill_dir = repo.dir.join("spill");
    std::fs::create_dir_all(&spill_dir).unwrap();

    let mut child = Command::new(bin())
        .args(["decode", "git"])
        .arg(repo.path())
        .arg("--out")
        .arg(&out)
        .arg("--spill-dir")
        .arg(&spill_dir)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("spawn brygge decode");

    std::thread::sleep(std::time::Duration::from_millis(300));
    let still_running = matches!(child.try_wait(), Ok(None));
    child.kill().expect("terminate the decode");
    let _ = child.wait();

    assert!(
        still_running,
        "the decode already finished before it could be killed; make the fixture larger"
    );
    assert!(!out.exists(), "no artifact from a killed decode");
    let remaining: Vec<_> = std::fs::read_dir(&spill_dir)
        .expect("read the spill directory")
        .collect();
    assert!(
        remaining.is_empty(),
        "a spill file was left behind: {remaining:?}"
    );
}

/// On Unix, [`ContentStore::spilling`]'s own unit tests already prove the directory holds no entry at
/// all once the spill file opens (`content/spill/tests.rs`); that covers a killed process too, since
/// there is never a directory entry for a signal to leave behind.
#[cfg(unix)]
#[test]
fn on_unix_a_killed_decode_is_covered_by_the_no_entry_once_created_proof() {}

/// `--spill-dir` into a filesystem that fills up partway through a decode: a typed error naming the
/// spill directory, a non-zero exit, no artifact, and no leftover temp file (review 076/077 F-3,
/// handoff §5.3). Needs an unprivileged user+mount namespace (`unshare --user --map-root-user`) to
/// create a tiny `tmpfs` without root; skips with a message where that is not available.
#[cfg(target_os = "linux")]
#[test]
fn spill_dir_disk_full_is_a_typed_error_with_no_artifact_and_no_leftover_temp() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    if !Command::new("unshare")
        .args(["--mount", "--user", "--map-root-user", "true"])
        .status()
        .is_ok_and(|s| s.success())
    {
        eprintln!("skipping: unprivileged user+mount namespaces are not available here");
        return;
    }

    let repo = TempRepo::new();
    // A blob well over the 1 MiB tmpfs below, so the spill write fails partway through the decode.
    let big = "x".repeat(2 * 1024 * 1024);
    repo.commit("big.txt", &big, "a big file");

    let out = repo.dir.join("out.ir");
    let spill_dir = repo.dir.join("spill");
    std::fs::create_dir_all(&spill_dir).unwrap();

    let script = format!(
        "mount -t tmpfs -o size=1m tmpfs {} && exec {} decode git {} --out {} --spill-dir {}",
        shell_quote(&spill_dir),
        shell_quote(Path::new(bin())),
        shell_quote(repo.path()),
        shell_quote(&out),
        shell_quote(&spill_dir),
    );
    let output = Command::new("unshare")
        .args(["--mount", "--user", "--map-root-user", "sh", "-c"])
        .arg(&script)
        .output()
        .expect("run brygge decode inside the size-limited tmpfs");

    assert_eq!(output.status.code(), Some(FAILURE), "{output:?}");
    assert!(
        !out.exists(),
        "no artifact when the spill file could not be written"
    );
    let leftovers: Vec<_> = std::fs::read_dir(&repo.dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().contains("brygge-tmp"))
        .collect();
    assert!(
        leftovers.is_empty(),
        "a temporary artifact was left behind: {leftovers:?}"
    );
}

/// Single-quote `path` for a POSIX shell (the fixture paths here are plain temp-dir paths with no
/// single quote in them, so this is simple escaping, not a general-purpose shell-safety claim).
#[cfg(target_os = "linux")]
fn shell_quote(path: &Path) -> String {
    format!("'{}'", path.display())
}

// --- RFC 024, the Git repository format gate (handoff step 4) ---------------------------------------

#[test]
fn decode_git_on_a_reftable_declaration_exits_20_with_the_exact_message() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let repo = TempRepo::new();
    repo.commit("f.txt", "one\n", "c1");
    repo.set_config_file("core.repositoryformatversion", "1");
    repo.set_config_file("extensions.refStorage", "reftable");

    let out = repo.dir.join("out.ir");
    let output = Command::new(bin())
        .args(["decode", "git"])
        .arg(repo.path())
        .arg("--out")
        .arg(&out)
        .output()
        .expect("run brygge decode");
    assert_eq!(output.status.code(), Some(FLOOR_REFUSAL));
    let stderr = String::from_utf8_lossy(&output.stderr);
    let lines: Vec<&str> = stderr.lines().collect();
    assert_eq!(lines.len(), 2, "{stderr}");
    assert!(
        lines[0].starts_with(
            "Git: content, history and messages are carried as the source recorded them."
        ),
        "{stderr}"
    );
    assert_eq!(
        lines[1],
        "unsupported Git repository format 'extensions.refStorage = reftable': the refs are not \
         stored where brygge reads them (refs/ and packed-refs). Make a copy with `git clone \
         --mirror --ref-format=files <repository> <copy>`, which rewrites no commit, then decode \
         the copy"
    );
    assert!(!out.exists());
}

#[test]
fn verify_against_source_on_a_changed_ref_storage_path_cannot_be_checked() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let repo = TempRepo::new();
    repo.commit("f.txt", "one\n", "c1");

    let out = repo.dir.join("out.ir");
    let decode_output = Command::new(bin())
        .args(["decode", "git"])
        .arg(repo.path())
        .arg("--out")
        .arg(&out)
        .output()
        .expect("run brygge decode");
    assert_eq!(decode_output.status.code(), Some(0));

    // The config is changed only after the artifact above was built from the unchanged repository.
    let other = TempRepo::new();
    let other_git_dir = other.path().join(".git");
    let url = format!(
        "files://{}",
        other_git_dir.to_str().unwrap().replace('\\', "/")
    );
    repo.set_config_file("core.repositoryformatversion", "1");
    repo.set_config_file("extensions.refStorage", &url);

    let verify_output = Command::new(bin())
        .arg("verify")
        .arg(&out)
        .arg("--against-source")
        .arg(repo.path())
        .output()
        .expect("run brygge verify --against-source");
    let stdout = String::from_utf8_lossy(&verify_output.stdout);
    assert!(
        stdout.contains("against-source: could not be checked"),
        "{stdout}"
    );
    assert!(!stdout.contains("corresponds"), "{stdout}");
    // The exit code an incomplete `verify` gives today (commands.rs: "exit `1` if a requested
    // comparison could not be checked at all and nothing that ran failed").
    assert_eq!(verify_output.status.code(), Some(1));
}

#[test]
fn decode_git_where_gix_open_fails_prints_cannot_open_git_repository_once() {
    let dir = std::env::temp_dir().join(format!(
        "brygge-cli-itest-not-a-repo-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    // A `config` file exists, but nothing else makes this a Git repository: `check_repository_shape`
    // and the format gate both pass (there is no `.git` redirect, no borrowed objects, and the config
    // is empty), so this reaches `gix::open_opts`, which then fails.
    std::fs::write(dir.join("config"), b"").unwrap();

    let out = dir.join("out.ir");
    let output = Command::new(bin())
        .args(["decode", "git"])
        .arg(&dir)
        .arg("--out")
        .arg(&out)
        .output()
        .expect("run brygge decode");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        stderr.matches("cannot open Git repository").count(),
        1,
        "{stderr}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
