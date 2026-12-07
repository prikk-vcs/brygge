//! 0.13.2 (RFC 019 D-1/D-2/D-3, batch S): under Git 3.0's announced defaults (SHA-256 objects, reftable
//! refs, `safe.bareRepository=explicit`), `encode git` must still write SHA-1 with `files` refs, found
//! and named by `--git-dir`, whatever the installed Git's own defaults are. A `git` wrapper simulates
//! those defaults being set globally (as Git 3.0 will set them on its own, with no configuration from
//! brygge or the operator), without needing an actual Git 3.0 build.
//!
//! Step 1's own run, before any fix (`tools/contained-test.sh -p brygge --test
//! encode_git_explicit_git`): `encode_git_writes_sha1_with_files_refs_whatever_the_installed_gits_defaults`
//! fails at `fast-import` with exit 128 ("cannot use bare repository"), because the pre-fix code finds
//! the partial repository from the working directory rather than naming it with `--git-dir`, and that
//! working directory resolves to a bare repository under `safe.bareRepository=explicit`.

#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_brygge")
}

fn scratch_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "brygge-explicit-git-test-{label}-{}-{n}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn cleanup_scratch(path: &Path) {
    let _ = std::fs::remove_dir_all(path.parent().unwrap_or(path));
}

fn git_available() -> bool {
    Command::new("git")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// The absolute path to the real `git` on this process's own `PATH`, resolved before any test changes
/// what `PATH` a child process sees.
fn real_git_path() -> PathBuf {
    let path = std::env::var_os("PATH").expect("PATH must be set to find the real git");
    std::env::split_paths(&path)
        .map(|dir| dir.join("git"))
        .find(|candidate| candidate.is_file())
        .expect("git must be on PATH")
}

fn shell_single_quote(p: &Path) -> String {
    format!("'{}'", p.to_string_lossy().replace('\'', "'\\''"))
}

/// The same race review 214 found in `stop_integration.rs`: `GitWrapper::new` writes the wrapper with a write
/// descriptor open, and a child another test thread forks at that moment inherits it until its own `exec`, so
/// executing the wrapper fails with `ETXTBSY` in the meantime. Retried here, as there, never by serializing the
/// tests. Only the probe needs it: it is each test's first `exec` of its wrapper, and once one `exec` succeeds no
/// process holds a write descriptor to it, so brygge's own later `exec` of the wrapper cannot meet the race.
fn spawn_retrying_text_busy(cmd: &mut Command) -> std::io::Result<std::process::Child> {
    const MAX_ATTEMPTS: u32 = 20;
    const RETRY_DELAY: Duration = Duration::from_millis(50);
    let mut last_err = None;
    for _ in 0..MAX_ATTEMPTS {
        match cmd.spawn() {
            Ok(child) => return Ok(child),
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                last_err = Some(e);
                thread::sleep(RETRY_DELAY);
            }
            Err(e) => return Err(e),
        }
    }
    Err(last_err.expect("MAX_ATTEMPTS > 0, so the loop ran at least once"))
}

/// A `git` wrapper (step 1 of the handoff): an executable shell script named `git`, alone in its own
/// scratch directory, that `exec`s the real `git` with Git 3.0's four announced defaults set first, so
/// anything brygge itself passes later still overrides them.
struct GitWrapper {
    dir: PathBuf,
    marker: PathBuf,
}

impl Drop for GitWrapper {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl GitWrapper {
    fn new() -> Self {
        let real_git = real_git_path();
        let dir = scratch_dir("git-wrapper");
        let marker = dir.join("marker");
        std::fs::write(&marker, "").unwrap();
        let script = format!(
            "#!/bin/sh\necho ran >> {marker}\nexec {real_git} -c safe.bareRepository=explicit \
             -c init.defaultObjectFormat=sha256 -c init.defaultRefFormat=reftable \
             -c init.defaultBranch=main \"$@\"\n",
            marker = shell_single_quote(&marker),
            real_git = shell_single_quote(&real_git),
        );
        let script_path = dir.join("git");
        std::fs::write(&script_path, script).unwrap();
        let mut perms = std::fs::metadata(&script_path).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&script_path, perms).unwrap();
        Self { dir, marker }
    }

    /// `PATH`, with this wrapper's directory first — only the brygge process under test is given this.
    fn path_with_wrapper_first(&self) -> std::ffi::OsString {
        let real_path = std::env::var_os("PATH").unwrap_or_default();
        let mut dirs = vec![self.dir.clone()];
        dirs.extend(std::env::split_paths(&real_path));
        std::env::join_paths(dirs).expect("build PATH with the wrapper first")
    }

    /// Non-empty only after the wrapper has actually run at least once.
    fn ran_at_least_once(&self) -> bool {
        std::fs::metadata(&self.marker)
            .map(|m| m.len() > 0)
            .unwrap_or(false)
    }

    /// Step 1's probe: runs the wrapper directly (not through `PATH` resolution) as `init --bare
    /// <probe>`, then asserts the real git's own `--git-dir=<probe> rev-parse --show-object-format
    /// --show-ref-format` prints `sha256` and `reftable` — proving the simulation actually took effect.
    /// Needs Git 2.45 or later.
    fn probe_takes_effect(&self) {
        let probe_dir = scratch_dir("probe");
        let probe_repo = probe_dir.join("p");
        let mut child = spawn_retrying_text_busy(
            Command::new(self.dir.join("git"))
                .args(["init", "--bare"])
                .arg(&probe_repo)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null()),
        )
        .expect("run the git wrapper for the probe");
        let status = child
            .wait()
            .expect("wait for the git wrapper's probe init --bare");
        assert!(status.success(), "the wrapper's own `init --bare` failed");

        let mut git_dir_arg = std::ffi::OsString::from("--git-dir=");
        git_dir_arg.push(probe_repo.as_os_str());
        let output = Command::new(real_git_path())
            .arg(&git_dir_arg)
            .args(["rev-parse", "--show-object-format", "--show-ref-format"])
            .output()
            .expect("probe rev-parse");
        assert!(
            output.status.success(),
            "probe rev-parse failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let probe_stdout = String::from_utf8_lossy(&output.stdout);
        let mut lines = probe_stdout.lines();
        assert_eq!(
            lines.next(),
            Some("sha256"),
            "the wrapper did not make `init --bare` write a SHA-256 repository \
             (needs a real git 2.45 or later to simulate Git 3.0's defaults): {probe_stdout}"
        );
        assert_eq!(
            lines.next(),
            Some("reftable"),
            "the wrapper did not make `init --bare` write reftable refs: {probe_stdout}"
        );
        cleanup_scratch(&probe_repo);
    }
}

struct SourceRepo {
    dir: PathBuf,
}

impl Drop for SourceRepo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl SourceRepo {
    fn new() -> Self {
        let dir = scratch_dir("source");
        let r = Self { dir };
        r.git(&["init", "-q", "--initial-branch=main"]);
        r
    }

    fn path(&self) -> &Path {
        &self.dir
    }

    fn git(&self, args: &[&str]) -> std::process::Output {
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
        assert!(
            out.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        out
    }

    fn write(&self, rel: &str, contents: &str) {
        std::fs::write(self.dir.join(rel), contents).unwrap();
    }

    fn commit(&self, rel: &str, contents: &str, msg: &str) {
        self.write(rel, contents);
        self.git(&["add", rel]);
        self.git(&["-c", "commit.gpgsign=false", "commit", "-q", "-m", msg]);
    }
}

/// The fixture (step 1): two branches, a lightweight and an annotated tag, and three commits, built
/// with the real git (no wrapper) the way `encode_git_check.rs` builds its own.
fn build_fixture_source() -> SourceRepo {
    let source = SourceRepo::new();
    source.commit("a.txt", "a\n", "first");
    source.commit("a.txt", "a changed\n", "second");
    source.git(&["checkout", "-q", "-b", "feature"]);
    source.commit("b.txt", "b\n", "third");
    source.git(&["checkout", "-q", "main"]);
    source.git(&["tag", "v-lightweight"]);
    source.git(&["tag", "-a", "v-annotated", "-m", "release"]);
    source
}

/// Decoded with plain `brygge decode git` — decode never runs `git`, so no wrapper is needed here.
fn decode_fixture(source: &Path) -> PathBuf {
    let dir = scratch_dir("artifact");
    let artifact = dir.join("artifact.ir");
    let status = Command::new(bin())
        .args(["decode", "git"])
        .arg(source)
        .arg("--out")
        .arg(&artifact)
        .status()
        .expect("run brygge decode git");
    assert!(status.success(), "brygge decode git failed");
    artifact
}

fn report_path_of(out: &Path) -> PathBuf {
    let mut p = out.as_os_str().to_os_string();
    p.push(".brygge-report");
    PathBuf::from(p)
}

fn real_git_show_object_and_ref_format(repo: &Path) -> (String, String) {
    let mut git_dir_arg = std::ffi::OsString::from("--git-dir=");
    git_dir_arg.push(repo.as_os_str());
    let output = Command::new(real_git_path())
        .arg(&git_dir_arg)
        .args(["rev-parse", "--show-object-format", "--show-ref-format"])
        .output()
        .expect("run the real git rev-parse");
    assert!(
        output.status.success(),
        "real git rev-parse --show-object-format --show-ref-format failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut lines = stdout.lines();
    let object_format = lines.next().expect("an object-format line").to_string();
    let ref_format = lines.next().expect("a ref-format line").to_string();
    (object_format, ref_format)
}

#[test]
fn encode_git_writes_sha1_with_files_refs_whatever_the_installed_gits_defaults() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let wrapper = GitWrapper::new();
    wrapper.probe_takes_effect();

    let source = build_fixture_source();
    let artifact = decode_fixture(source.path());

    let out = scratch_dir("encoded").join("repo.git");
    let output = Command::new(bin())
        .args(["encode", "git"])
        .arg(&artifact)
        .arg("--out")
        .arg(&out)
        .env("PATH", wrapper.path_with_wrapper_first())
        .output()
        .expect("run brygge encode git");
    assert!(
        wrapper.ran_at_least_once(),
        "the wrapper's marker is empty: encode git never ran it"
    );
    assert_eq!(
        output.status.code(),
        Some(0),
        "encode git failed under Git 3.0's simulated defaults: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let report = std::fs::read_to_string(report_path_of(&out)).expect("read the sidecar report");
    assert!(report.contains("encode_git.check=corresponds"), "{report}");

    let (object_format, ref_format) = real_git_show_object_and_ref_format(&out);
    assert_eq!(
        object_format, "sha1",
        "encode git wrote the wrong object format"
    );
    assert_eq!(ref_format, "files", "encode git wrote the wrong ref format");

    cleanup_scratch(&artifact);
    cleanup_scratch(&out);
}

#[test]
fn against_target_on_a_bare_kept_repository_under_git_3_defaults() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let wrapper = GitWrapper::new();
    wrapper.probe_takes_effect();

    let source = build_fixture_source();
    let artifact = decode_fixture(source.path());
    let out = scratch_dir("encoded").join("repo.git");
    let encode_status = Command::new(bin())
        .args(["encode", "git"])
        .arg(&artifact)
        .arg("--out")
        .arg(&out)
        .env("PATH", wrapper.path_with_wrapper_first())
        .status()
        .expect("run brygge encode git");
    assert!(encode_status.success(), "encode git failed");

    let output = Command::new(bin())
        .arg("verify")
        .arg(&artifact)
        .args(["--against-target", "git"])
        .arg(&out)
        .args(["--format", "machine"])
        .env("PATH", wrapper.path_with_wrapper_first())
        .output()
        .expect("run brygge verify --against-target");
    assert!(
        wrapper.ran_at_least_once(),
        "the wrapper's marker is empty: verify --against-target never ran it"
    );
    assert_eq!(
        output.status.code(),
        Some(0),
        "verify --against-target failed on the bare result: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("verify.against_target=corresponds"),
        "{stdout}"
    );

    cleanup_scratch(&artifact);
    cleanup_scratch(&out);
}

#[test]
fn against_target_on_a_non_bare_clone_under_git_3_defaults() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }
    let wrapper = GitWrapper::new();
    wrapper.probe_takes_effect();

    let source = build_fixture_source();
    let artifact = decode_fixture(source.path());
    let out = scratch_dir("encoded").join("repo.git");
    let encode_status = Command::new(bin())
        .args(["encode", "git"])
        .arg(&artifact)
        .arg("--out")
        .arg(&out)
        .env("PATH", wrapper.path_with_wrapper_first())
        .status()
        .expect("run brygge encode git");
    assert!(encode_status.success(), "encode git failed");

    // The real git (no wrapper) clones the bare result into a non-bare worktree. A plain clone gives
    // the default branch ("main") a local head, but every other branch ("feature") only a
    // refs/remotes/origin/* tracking ref — so a local branch is made for it, and the remote (with its
    // own tracking refs) is then dropped, leaving the worktree's refs matching the artifact's exactly.
    let worktree = scratch_dir("worktree").join("clone");
    let clone_status = Command::new(real_git_path())
        .args(["clone", "-q"])
        .arg(&out)
        .arg(&worktree)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .status()
        .expect("run the real git clone");
    assert!(clone_status.success(), "git clone failed");
    let branch_status = Command::new(real_git_path())
        .current_dir(&worktree)
        .args(["branch", "feature", "origin/feature"])
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .status()
        .expect("run the real git branch");
    assert!(branch_status.success(), "git branch feature failed");
    let remote_status = Command::new(real_git_path())
        .current_dir(&worktree)
        .args(["remote", "remove", "origin"])
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .status()
        .expect("run the real git remote remove");
    assert!(remote_status.success(), "git remote remove origin failed");

    let output = Command::new(bin())
        .arg("verify")
        .arg(&artifact)
        .args(["--against-target", "git"])
        .arg(&worktree)
        .args(["--format", "machine"])
        .env("PATH", wrapper.path_with_wrapper_first())
        .output()
        .expect("run brygge verify --against-target");
    assert!(
        wrapper.ran_at_least_once(),
        "the wrapper's marker is empty: verify --against-target never ran it"
    );
    assert_eq!(
        output.status.code(),
        Some(0),
        "verify --against-target failed on the non-bare clone: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("verify.against_target=corresponds"),
        "{stdout}"
    );

    cleanup_scratch(&artifact);
    cleanup_scratch(&out);
    cleanup_scratch(&worktree);
}
