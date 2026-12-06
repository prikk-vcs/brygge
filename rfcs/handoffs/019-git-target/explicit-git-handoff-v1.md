# 0.13.2 — encode git writes what brygge decided: the build handoff (v1)

**For:** the dev team. **From:** the architect, 2026-12-06.

**Authorized:** by the owner, 2026-12-06 ("Authorized. Proceed.").

**Scope:** review 257 §3 (the finding and the design), refined here, and record 259.

**What it fixes:**
- **The decision:** RFC 019 decided that `encode git` writes a SHA-1 repository (Non-goals: "`--object-format` is a
  later, separate decision"), and that `git` runs as a trusted tool in a fixed environment (D-1).
- **The defect:** the code leaves the result's shape to the installed Git's built-in defaults, and finds the
  repository from the working directory:
  - `git init --bare` (`crates/brygge/src/commands.rs:3480`) names only the branch.
  - `fast-import` (`:3505`), `for-each-ref`, `symbolic-ref` and `rev-parse` (`:2133`–`:2177`) rely on implicit
    discovery.
- **Git 3.0** (`BreakingChanges`) makes new repositories SHA-256 with reftable refs, and sets
  `safe.bareRepository` to `explicit`.
- **Measured on Git 2.56.1 with those values set (review 257, record 259):**
  - `fast-import` in a bare repository found from the working directory exits 128: "cannot use bare repository".
  - With `--git-dir`, all four commands succeed.
  - `-c init.defaultObjectFormat=sha1 -c init.defaultRefFormat=files` placed after the 3.0 values gives `sha1` and
    `files`.
  - `symbolic-ref --quiet HEAD` exits 1 for a detached `HEAD`, and 128 when Git refuses the repository.

**The rules:**
- **The design is fixed here.** Build exactly this. Anything this does not settle: stop and ask.
- **HANDOFF §7 and §7a govern every local run:**
  - once, through `tools/contained.sh` or `tools/contained-test.sh`;
  - no MSRV run and no cross-target clippy;
  - `cargo fmt --all -- --check` before every push.
- **The branch:** `prove/s-explicit-git`, cut from `main` at the commit carrying this handoff, and pushed for CI.
  Nothing reaches `main` before my Approved.
- **Commits:** one per step, each message stating what it holds and nothing else.
- **The request:** 109.

## Step 1 — the test that shows the defect (committed first, before any fix)

**New file `crates/brygge/tests/encode_git_explicit_git.rs`, the whole file `#[cfg(unix)]`.**

**A helper writes a `git` wrapper:**
- **Where:** an executable shell script named `git` (mode `0755`) in a fresh temp directory.
- **What it runs:** `exec <the real git> -c safe.bareRepository=explicit -c init.defaultObjectFormat=sha256
  -c init.defaultRefFormat=reftable -c init.defaultBranch=main "$@"`.
  - `<the real git>` is the absolute path the test resolved from `PATH` before changing it.
  - These four are Git 3.0's announced defaults. Placed first, any `-c` brygge passes later overrides them.
- **A marker:** before the `exec`, the wrapper appends one line to a marker file beside it. Every test asserts the
  marker is non-empty afterwards, so no test passes without the wrapper having run.
- **A probe:** before its main assertions, each test runs the wrapper as `init --bare <probe>` and asserts that
  the real git's `--git-dir=<probe> rev-parse --show-object-format --show-ref-format` prints `sha256` and
  `reftable`.
  - **Why:** this proves the simulation takes effect, and it needs Git 2.45 or later.
  - **If a CI runner's Git is older and the probe fails, stop and ask.** Never skip it.
- **How the wrapper is used:** the brygge binary runs with the wrapper's directory first on `PATH`. Only the brygge
  command under test sees it. Fixtures are built with the real git, under the same isolation the existing encode
  tests use.

**The fixture:** a small Git repository built with the real git, the way `encode_git_check.rs` builds its own:
- two branches, a lightweight and an annotated tag, and three commits;
- decoded with `brygge decode git` (no wrapper needed: decode never runs `git`).

**Three tests:**
1. **`encode_git_writes_sha1_with_files_refs_whatever_the_installed_gits_defaults`:**
   - **run:** `encode git` with the wrapper;
   - **assert:**
     - exit 0;
     - the sidecar reads `encode_git.check=corresponds`;
     - the real git's `--git-dir=<out> rev-parse --show-object-format --show-ref-format` prints `sha1` and `files`.
2. **`against_target_on_a_bare_kept_repository_under_git_3_defaults`:**
   - **run:** `verify --against-target` with the wrapper, on test 1's result;
   - **assert:** `corresponds`, exit 0.
3. **`against_target_on_a_non_bare_clone_under_git_3_defaults`:**
   - **setup:** the real git (no wrapper) runs `git clone <test 1's result> <worktree>`;
   - **run:** `verify --against-target` with the wrapper, on `<worktree>`;
   - **assert:** `corresponds`, exit 0.

**Run once** with `tools/contained-test.sh -p brygge --test encode_git_explicit_git`, before any fix. Report each
test's failure, quoted.
- **Expected:** test 1 fails at `fast-import` with exit 128.
- **Any other result:** stop and ask.

## Step 2 — every `git` that touches a repository names it (D-1)

**A rule for every call that reads or writes a repository:** the global option `--git-dir=<path>` goes before the
subcommand. It is built as an `OsString`, as `--git-dir=` followed by the path's own bytes, never through
`Display`.

**In `run_encode_git_with_check`'s writer** (`commands.rs:3477`–`3505`):
- **`init`:** `git --git-dir=<partial> init --quiet --bare --initial-branch=<name>`.
- **`fast-import`:** `git --git-dir=<partial> fast-import --quiet --done`.
- **Working directory:** `current_dir(&partial)` stays on both, unchanged. It no longer chooses the repository, and
  this step changes nothing else.

**In `list_git_refs`** (`:2130`), which now takes the git directory as its `repo` argument:
- `for-each-ref`, `symbolic-ref` and `rev-parse` each get `--git-dir=<repo>`.
- `current_dir` is removed from all three, since no working directory is needed.

**`run_against_target`** (`:2218`), in this order:
1. **The order changes:** decode the repository first, as today's second step does.
   - **Why:** the decoder's shape refusals (`brygge-decode-git` `open.rs`: a `.git` file, a symlinked `.git`, a
     `commondir`) then answer for a redirected repository with their exact reason, before any `git` runs.
   - If decode fails, return its `NotChecked`, exactly as today.
2. **Then list the refs** with `list_git_refs(&git, &env, &git_dir)`.
   - **Where `git_dir` comes from:** a new private function, `git_dir_of_accepted(repo: &Path) -> PathBuf`. It
     returns `repo/.git` if that is a directory, else `repo`.
   - **Its doc comment** says: it repeats `brygge-decode-git`'s own rule (`open.rs`, `git_dir_of`), and is called
     only after that decoder has accepted `repo`, so only that rule's two accepted shapes reach it.
3. **The comparison is unchanged.**

**`real_encode_git_check`** passes `partial`, which is the git directory itself, unchanged.

**`safe.bareRepository` is never set,** anywhere and to any value. Naming the repository explicitly needs no
weakening of that protection.

## Step 3 — the result's format is brygge's (D-2)

**`init` alone** gains `-c init.defaultObjectFormat=sha1 -c init.defaultRefFormat=files`, after `--git-dir` and
before `init`.

**Why these and not `--object-format`/`--ref-format`:**
- the flags would refuse to run on any Git older than 2.45;
- a Git that does not know a key ignores it, and such a Git writes SHA-1 with `files` refs anyway, since `GitEnv`
  clears `GIT_DEFAULT_HASH` and `GIT_DEFAULT_REF_FORMAT`.

**A comment at the call** says so, citing RFC 019's Non-goals and review 257.

**Nothing else changes.** brygge's own result check still runs as today, as a second line of defence.

## Step 4 — `HEAD` is read by Git's own exit codes (D-3)

**Factor the decision out of `list_git_refs`** into a private pure function in `commands.rs`:

```rust
/// How `HEAD` resolves, from `git symbolic-ref --quiet HEAD` and, only when that exits 1 (Git's "not a
/// symbolic ref"), `git rev-parse --verify HEAD`.
fn head_target(symbolic: (Option<i32>, &[u8]), rev_parse: impl FnOnce() -> Result<(Option<i32>, Vec<u8>), String>)
    -> Result<encode_git::GitRefTarget, String>
```

**The cases:**
- **`symbolic-ref` exit `Some(0)`:** `Symbolic(stdout, trimmed)`, with non-UTF-8 output an error, as today.
- **Exit `Some(1)`:** run `rev-parse`.
  - **If it exits `Some(0)`:** `Oid(hex20(stdout))`. Malformed output is an error, as today.
  - **Otherwise:** `Err(format!("HEAD is neither a symbolic ref nor a valid commit id (git rev-parse --verify
    HEAD exit {:?})", code))`.
- **Any other exit, `None` included:** `Err(format!("git symbolic-ref --quiet HEAD failed (exit {:?})", code))`.
  - `rev-parse` is not run.
  - "unborn" appears nowhere.

**Why:** an unborn `HEAD` is a symbolic ref, so `symbolic-ref` succeeds for it. The old message never described the
case that reached it.

**Unit tests in `commands/tests.rs`**, one per case: `0`, `1` then `0`, `1` then `128`, `128`, `None`. Each asserts
the exact result.

## Step 5 — tests pass, and CI

- **Locally:** step 1's file passes, run once through `contained-test.sh`.
- **The existing suites** `encode_git_check`, `encode_git_fast_import`, `svn_branch_lines_integration`,
  `transform_authors_integration` and `stop_integration` pass unchanged, run once as part of the branch's CI.
- **CI and Mutation (deep) on the branch head:** green.
  - Any surviving mutant in steps 2 to 4's code is killed with a test, or reported to me.

## Step 6 — the proof against a real Git 3.0 build (level 3, a proof-only commit)

**The last commit on the branch, `proof only, never on main`,** adds `.github/workflows/prove-git3.yml`:
- **Trigger:** `push` to `prove/s-explicit-git` only.
- **Runner:** `ubuntu-latest`. Every action is pinned by SHA, as in the existing workflows.

**What the job does:**
1. **Build Git 2.56.1** from `https://mirrors.edge.kernel.org/pub/software/scm/git/git-2.56.1.tar.xz`:
   - **check it:** against a SHA-256 written in the workflow. Take that value from kernel.org's signed
     `sha256sums.asc` for that directory, check the signature locally, and report both.
   - **build it:** following the tarball's own `INSTALL`, with `WITH_BREAKING_CHANGES=YesPlease`, `NO_CURL`,
     `NO_GETTEXT`, `NO_TCLTK`, `NO_PERL` and `NO_PYTHON`, into `$RUNNER_TEMP/git3`.
   - **If the switch is named otherwise in that tarball's `Makefile`, or the build needs more than its `INSTALL`
     names: stop and ask.**
2. **Probe it, and print each result:**
   - `--version`;
   - `init --bare p`, then `--git-dir=p rev-parse --show-object-format --show-ref-format`;
   - inside `p`, `symbolic-ref HEAD` and its exit code.
3. **Prepare the two builds:**
   - **"after":** a release build of brygge from the branch;
   - **"before":** the published 0.13.1 x86_64 Linux archive, checked against its `.sha256` from the release, with
     that value written in the workflow.
4. **Make the fixture:** step 1's fixture shape, built with the runner's own `/usr/bin/git`, then decoded with the
   "after" build.
5. **Run both builds,** each with `$RUNNER_TEMP/git3/bin` first on `PATH`:
   - `encode git` (exit, the stderr's last lines, and the sidecar's `encode_git.check`);
   - the 3.0 Git's `rev-parse --show-object-format --show-ref-format` on the result;
   - `verify --against-target`, on the bare result and on a non-bare clone made by `/usr/bin/git`.
6. **The job's own assertions:**
   - **"after":** `encode git` exits 0 with `corresponds`, the result is `sha1` and `files`, and both
     `--against-target` runs say `corresponds`.
   - **"before":** printed, not asserted.

**After the job is green, the proof commit stays on the branch only.** When approved, `main` is fast-forwarded to the
commit before it, never to the proof commit. Its run id goes in the request.

## Step 7 — the CHANGELOG, and the published pages

**`[Unreleased]`, under `### Fixed`,** verbatim:

```
- `encode git` left the repository it writes to the installed Git's own defaults, and found that repository
  from its working directory. Git 3.0's announced defaults (SHA-256 objects, reftable refs, and
  `safe.bareRepository=explicit`) would have made every `encode git` fail, with only Git's exit code to say
  why. It now names the repository on every `git` call and writes SHA-1 with `files` refs, as RFC 019 decided,
  whatever the installed Git's defaults; `verify --against-target` names the repository it reads the same
  way. Results on today's Git are unchanged. A `HEAD` that Git cannot read is now reported as what Git said,
  never as an unborn `HEAD`.
```

**`docs/src/guide/git-target.md`:** after the bullet "brygge verifies the artifact first, …", insert this bullet,
verbatim:

```
- **It runs the `git` on your `PATH`, Git 2.28 or later** (it passes `--initial-branch`, which Git added in
  2.28; an earlier Git refuses it, and brygge reports that failure). brygge itself chooses the repository's
  format, SHA-1 with `files` refs, and names the repository on every `git` call, so neither your Git
  configuration nor your Git's own defaults change the result's commits, refs or format.
```

**List, do not edit** (these change in the cut), each quoted with its file and line:
- HANDOFF §8 item 2's sentence "Git 3.0 also changes the built-in defaults that `encode git`'s isolated `git init`
  takes; …";
- the threat model's TB-8 row;
- any other line in `README.md`, the six crate READMEs, or the book that this makes untrue.

## Step 8 — the request

**File `.git-exclude/review-requests/109-explicit-git.md`,** with:
- `git log --stat main..HEAD`;
- step 1's failures, quoted;
- each new test's name;
- step 5's CI and Mutation (deep) run ids;
- step 6's run id, every probe line, and the "before" and "after" results side by side;
- step 7's list.
