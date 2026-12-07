# 0.14.0 — The same bytes, sooner: batch H, `decode hg` keeps the last revision it rebuilt (v1)

**For:** the dev team. **From:** the architect, 2026-12-08.

**Authorized:** RFC 025, accepted by the owner on 2026-12-07, with its refinements (reviews 269 and 270).

**The scope:** RFC 025 D-4, batch H.
- **No threads.** `brygge_ir::parallel` is not used here.
- **Nothing else changes.**
- **Any step this does not settle: stop and ask.** File `.git-exclude/review-requests/115-question-<topic>.md`.

**The branch:** `prove/h-hg-revision-cache`, from `main` at the commit that adds this file.
- One commit per step.
- **Push for CI. Nothing reaches `main` before my Approved.**

**The request:** 115.

**The rules** (review 275 restated them):
- **Every `brygge` run goes through `tools/contained.sh`.** Measurements use `--no-cpu-cap` and review 234's load
  rule.
- **Only the pinned corpus,** `fixtures/corpus/`, run `tools/fixtures.sh verify` first. Never
  `~/Desktop/prikk/corpus-scratch/`.
- **A cause you have not checked is reported as unknown.**
- **Never** `unsafe`, a new dependency, an option, or an environment variable.

**Why** (RFC 025 "The evidence"):
- **The manifest log:** tortoisehg-thg's has an average delta chain of 208, and 87% of its deltas are against the
  previous revision.
- **What happens today:** `Revlog::revision_with` rebuilds every revision from its snapshot. The decode loop reads
  each changeset's manifest, and then its parent's again.

## Step 1 — `Revlog` keeps its last rebuilt revision, when asked (RFC 025 D-4)

**In `crates/brygge-decode-hg/src/revlog.rs`:**
1. **`Revlog` gains a field:** `last: Option<std::cell::RefCell<Option<Kept>>>`.
   - **`Kept`** is a private struct with three fields: `rev: usize`, `max_revision_bytes: u64` (the `Limits` it
     was built under), and `text: Vec<u8>`.
   - **Why the ceiling is kept with it:** a kept text skips the steps before it, so it is used only under the
     ceiling it passed. Under any other `Limits`, today's path runs and nothing is kept.
   - **`None`** (the default from every constructor): nothing is kept, exactly as today.
   - **Filelogs never turn it on** (RFC 025 D-4: one per path, so their texts together would grow with the
     working tree).
2. **`pub(crate) fn keep_last_revision(mut self) -> Self`** sets it to `Some(RefCell::new(None))`.
   - **Its doc says:** RFC 025 D-4, Mercurial's own `_revisioncache`; for the changelog and the manifest log only.
3. **In `revision_with`, with `last` on, and nothing else changed:**
   - **First, as today:** `check_flags(e)` for `rev`.
   - **Every use of the kept revision below** also requires `limits.max_revision_bytes` to equal its
     `max_revision_bytes`.
   - **If `rev` is the kept revision:**
     - take a copy of its text;
     - run `verify_node(rev, &text)`, as every returned revision is checked today;
     - return it.
   - **Building the chain:** walk back from `rev`, as today. Stop at a full snapshot, as today, **or at the kept
     revision**.
     - **Stopping at the kept revision:** start from a copy of its text, and apply only the chain steps after it.
     - **Unchanged for each step:**
       - the decompression and its limits;
       - `mpatch` and its limits;
       - the CR-17 length check against that step's index entry.
     - **The cycle and over-length guard is unchanged.**
   - **After `verify_node(rev, &text)` succeeds,** and only then, replace the kept revision with
     `rev`, `limits.max_revision_bytes` and `text.clone()`. A text that failed its node check is never kept.
4. **The doc of `revision_with` states both of these:**
   - **why the first failure cannot change:** the kept text passed every check when it was built, and any fault in a
     step at or before it would have stopped the decode then;
   - **the memory:** one text per revlog that keeps one.

**In `decode.rs`:**
- `Revlog::open(…00changelog.i)` and `Revlog::open(…00manifest.i)` (lines 92–93) gain `.keep_last_revision()`.
- `open_with_data`, used for filelogs, is unchanged.
- **The copy-source walk** (`manifest_maps`, about line 668) reads through the same two revlogs. It is unchanged,
  and the kept revision serves it under the same rules.
- **No `Revlog` is shared between threads** in this crate today. If the `RefCell` makes anything fail to compile,
  stop and ask.

**Level-2 tests** (`revlog/tests.rs`, building repositories with the real `hg` and skipping when it is absent, as
the existing tests do):
- **The same texts:**
  - **The repository:** 400 commits, each changing one line of a 2,000-line file, so the file's revlog and the
    manifest have long chains under the default store (generaldelta, sparse-revlog).
  - **The check:** for the manifest log and the file's revlog, read every revision in order, in reverse order,
    and in a fixed shuffled order (seeded), through a revlog with `keep_last_revision()`. Compare each text with
    a fresh revlog without it.
- **The work is less:**
  - **The counter:** a `#[cfg(test)]` counter of `decompress` calls.
  - **The check:** reading the manifest log's revisions in order with the kept revision makes at most 2 × the
    number of revisions calls, and fewer than without it. Print both counts.
- **The same failure:**
  - **The damage:** in the same repository (split, not inline), corrupt one byte of a delta chunk at revision
    *j*, near the middle, inside the stored chunk.
  - **The check:** for each order (in order, and reverse), the first error met in that order is the same error, in
    text and kind, with and without the kept revision.
  - **Another ceiling never uses the kept text:** keep revision *k*, then read *k+1* with a `Limits` too small for
    *k+1*. It fails with the same `ResourceLimit` as on a fresh revlog.
  - **A kept text that failed its node check is never kept:** with the kept revision on, reading *j* fails, and
    reading *j+1* afterwards fails exactly as it does on a fresh revlog.

**The commit:** `0.14.0 H step 1: the changelog and the manifest log keep their last rebuilt revision (RFC 025 D-4)`.

## Step 2 — the decode loop reuses the parent it has just read (RFC 025 D-4)

**In `decode.rs`'s changeset loop:**
- **Keep `prev: Option<(usize, BTreeMap<String, manifest::Entry>)>`:** the last served changeset's revision
  number, and its parsed manifest (`this_manifest`).
  - **When it is set:** at the end of each served changeset's iteration, replacing the previous one. Move the map
    in; do not clone it.
- **The parent manifest:**
  - **when `p1_rev` is `Some(p1)` and `prev` holds `p1`:** take its manifest instead of
    `changelog::parse(&changelog.revision(p1)?)?` and `manifest_of(…)`;
  - **otherwise** (no `prev`, a different parent, or a parent that was not served): today's code, unchanged.
- **The doc comment says why no failure is lost:** `p1`'s changelog entry and manifest were read, parsed and
  node-checked when `p1` itself was decoded, in this same run.
- **Nothing else in the loop changes:** not `this_manifest`, not `diff_manifests`, nor its reads of `p2`.

**Level-2 tests** (`decode/tests.rs`, or where the decode tests live, with the real `hg`):
- **The same artifact bytes:** for a repository with branches, merges, copies and a closed branch, decode with the
  reuse and the kept revisions on and off.
  - **How to turn them off:** a crate-private parameter that tests set, threaded from `decode_with` (never an
    option).
  - **The repository:** reuse the existing decode fixtures if one covers this; otherwise build one.
- **Every existing test,** in every crate, passes unchanged.

**The commit:** `0.14.0 H step 2: the decode loop reuses the parent changeset it has just read (RFC 025 D-4)`.

## Step 3 — the CHANGELOG

**Under `## [Unreleased]` → `### Changed`, after V's entry, this entry.**
- **The figures:** replace `<base>` and `<batch>` with step 4's medians for tortoisehg-thg, in seconds with one
  decimal place.
- **The rest:** verbatim.

```
- **`decode hg` is faster** (RFC 025 D-4): it keeps the last changelog and manifest revision it rebuilt, as
  Mercurial itself does, instead of rebuilding each from its full delta chain every time, and reuses the parent
  changeset it has just read (tortoisehg-thg: <base> s to <batch> s). Every result is unchanged.
```

**Re-read** the root README, the six crate READMEs and the book, and list any line this makes untrue. If you find
one: stop and ask.

**The commit:** `0.14.0 H step 3: the CHANGELOG entry`. Make it after step 4.

## Step 4 — the measurement (RFC 025 D-8: H must earn its place)

**The two binaries:**
- **base:** `main`'s head before this branch, built with `CARGO_TARGET_DIR=target/base`;
- **batch:** the branch head after step 2.

**The runs:** `decode hg` on `fixtures/corpus/hg/tortoisehg-thg` and `fixtures/corpus/hg/evolve`, three runs per
binary per repository, alternating.
- **Through:** `tools/contained.sh --no-cpu-cap`, using `os.wait4`.
- **The artifacts:** on a disk-backed path (`target/batch-h-scratch/`), never the scratchpad (tmpfs).

**Accepted exits:** 0 and 10. tortoisehg-thg exits 10, its recorded loss.

**The gate:**
- **`cmp`:** each repository's base and batch artifacts are identical;
- **speed:** tortoisehg-thg's median wall is at least 10% faster;
- **memory:** each median peak is within 110% of base.

**If any fails: stop and report. Nothing is tuned.**

**Afterwards:** delete `target/batch-h-scratch/` and the base worktree.

## Step 5 — the request

**Push.** Report CI (all nine jobs) and Mutation (deep).

**File `.git-exclude/review-requests/115-h-hg-revision-cache.md`,** with:
- the commits, and the diff stat;
- the new tests, with their CI lines from one Linux job and from the MSRV job, including the two decompression
  counts;
- step 3's re-read;
- step 4's table, `cmp`, the gate, and every `uptime` reading;
- the measurement script's path, so that I can read it.
