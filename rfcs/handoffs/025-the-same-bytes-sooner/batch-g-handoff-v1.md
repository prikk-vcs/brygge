# 0.14.0 — The same bytes, sooner: batch G, `decode git` reads file contents in parallel (v1)

**For:** the dev team. **From:** the architect, 2026-12-08.

**Authorized:** RFC 025, accepted by the owner on 2026-12-07, with its refinements:
- review 269, at acceptance;
- review 270, D-2's allocation rule;
- **review 278, at this handoff:** D-5 and D-7, written into the RFC in the commit that adds this file.

**The scope:** RFC 025 D-5, batch G, the last batch before the 0.14.0 cut.
- **Only `crates/brygge-decode-git/src/decode.rs` and its tests change,** and the CHANGELOG.
- **`brygge_ir::parallel` is used as it is.** It is not changed.
- **Any step this does not settle: stop and ask.** File `.git-exclude/review-requests/116-question-<topic>.md`.

**The branch:** `prove/g-git-parallel-reads`, from `main` at the commit that adds this file.
- One commit per step.
- **Push for CI. Nothing reaches `main` before my Approved.**

**The request:** 116.

**The rules:**
- **Every `brygge` run goes through `tools/contained.sh`.** Measurements use `--no-cpu-cap` and review 234's load
  rule.
- **Only the pinned corpus,** `fixtures/corpus/`. Run `tools/fixtures.sh verify` first.
- **The measurement script** lives in `target/batch-g-scratch/`, and stays there until my review (review 277).
- **A cause you have not checked is reported as unknown.**
- **Never** `unsafe`, a new dependency, an option, or an environment variable.

**What does not change** (D-5), all on the main thread, in today's order:
- the commit walk;
- each tree walk and its checks (`snapshot`, `walk_tree`, `SnapshotCache`);
- the diff and rename inference;
- every `IrBuilder` call;
- loss notes and progress.

**Only the blob reads move to workers.**

## The design

### The items: the main thread plans, in today's order

The commit loop in `decode_with_opened` becomes one `ordered_map_with` call:
- **its `items`:** a planning iterator;
- **its `f`:** a reader;
- **its `sink`:** an applier.

**The planning iterator** (a private struct implementing `Iterator<Item = Result<(GitItem, u64), Error>>`):
- **What it borrows:** `repo` (the main handle), `order`, `parents`, `limits`, `opts` and `&mut snap_cache`.
- **How it plans commit *k*:** with today's code, in today's order:
  1. `find_verified_object` for the commit;
  2. the child `snapshot`;
  3. the first parent's commit and its `snapshot`;
  4. the diff;
  5. the two `snap_cache.release` calls.
- **The diff:** `diff_to_ops` is split into:
  - **`plan_ops`:** today's body. Each `content_for` becomes a planned content:
    - `Planned::Blob { oid, mode }` for a blob;
    - `Planned::Ready(Content::submodule(…))` for a gitlink, as today.
  - **Rename inference** keeps today's code. It records each copy as `(from, to)` without `from_atom`. The applier
    adds `from_atom`.
- **Two results are computed while planning, and kept as `Result` values, never propagated there:**
  - `build_metadata(&commit)`;
  - `signatures_and_extras(&commit, id)`.

  **Why:** today both run after the commit's content reads, so their failures must stay at that position.
- **For each `Planned::Blob`, in plan order, it queues a read** `(oid)`. After the reads it queues the end item.
  - **The end item:** `CommitEnd(Box<CommitPlan>)`, holding:
    - the commit id;
    - the parent ids;
    - the planned ops;
    - the planned copies;
    - the two `Result`s;
    - `commit_idx`.
  - **The same blob at two paths** is two reads, as today.

**What `next()` yields:**
- **A planning failure** (any `?` in steps 1–5, or in `plan_ops`): `Err` at that point. Nothing after it is
  queued. Its position is after commit *k−1*'s end item and before *k*'s first read, as today.
- **A read:** first `repo.find_header(oid)`, with `read_err` on failure, then today's `max_blob_bytes` check with
  today's `resource_limit("a blob", …)`. Either failure is `Err` at this position, so the refusal and its message
  are unchanged.
  - **Otherwise it yields** `GitItem::Blob { oid, buf: Vec::with_capacity(size) }` with weight `size`. Allocate
    it here, at `next()`, never when the commit is planned.
  - **Why:** the allocation rule (review 270), and a blob is refused before anything is allocated for it.
- **An end item:** weight 0.

### The reader `f`, on a worker

**The handles:** a `HandlePool`, `Mutex<Vec<gix::Repository>>`, built on the main thread before the loop.
- **How many:** `workers` handles, from `repo.clone().into_sync()`, then `to_thread_local()` for each.
- **Each handle,** whatever the repository's configuration says:
  - `h.objects.set_pack_cache(|| Box::new(gix::odb::pack::cache::lru::StaticLinkedList::<64>::new(WORKER_PACK_CACHE_BYTES)))`;
  - `h.object_cache_size(0)`.
  - **`WORKER_PACK_CACHE_BYTES`** is `6 * 1024 * 1024`, a private constant whose doc names review 278.
  - **Why:** the workers' caches together stay at most 48 MiB, and a repository's own configuration cannot multiply
    its cache size by the number of workers.
- **Taking a handle:** `f` takes one with `pop()`. If the pool is empty (it never should be), it makes a new one
  the same way.
  - **It always pushes the handle back,** on success and on error.
  - **The lock is never held across a read.** Handle a poisoned lock as `parallel.rs` does, with the same
    `#[allow(clippy::expect_used)]` comment.

**`f(GitItem::Blob { oid, mut buf })`:**
1. `find_verified_object(&h, oid)?` then `.try_into_blob().map_err(read_err)?`. This is today's read, its errors
   and its messages, on the worker's handle.
2. `buf.extend_from_slice(&blob.data)`.
3. `drop(blob.detach())`. gix's buffer is freed, not kept by the handle, so no handle keeps a buffer as large as
   the largest blob it has read.
4. It returns `GitRead::Blob(buf)`.

**`f(GitItem::CommitEnd(plan))`:** returns `GitRead::CommitEnd(plan)`. Nothing else.

### The applier `sink`, on the main thread

It keeps `pending: Vec<BlobId>`.
- **On `GitRead::Blob(bytes)`:**
  - `pending.push(builder.add_blob(bytes)?)`;
  - the bytes are dropped when `add_blob` returns.

  This keeps today's `add_blob` order.
- **On `GitRead::CommitEnd(plan)`,** in today's order:
  1. **The ops:** fill the plan's ops in order. Each `Planned::Blob { mode }` takes the next `pending` id, as
     `Content::blob(id, mode)`. `pending` must then be empty.
  2. **The parent atoms:** compute `parent_atoms` as today, from `sha_to_atom`.
  3. **The copies:** build each `CopyRecord` only if `parent_atoms.first()` is `Some`, with today's fields.
  4. **Then today's code, unchanged:**
     - the plan's `build_metadata` result, through `?`;
     - the three `note_loss` checks and the `time_counts` sums;
     - the plan's `signatures_and_extras` result, through `?`;
     - `add_atom`;
     - `sha_to_atom.insert`;
     - `builder.progress`.

**The call:** `ordered_map_with(workers, planner, READ_WINDOW, reader, applier)`.
- **`READ_WINDOW`** is `16 * 1024 * 1024`.
- **`workers`** is a crate-private parameter, like H's `reuse`. It is threaded from `decode_with`, where every
  real caller passes `brygge_ir::parallel::workers()`. It is never an option.

**If a type the design needs is not `Send`:** stop and ask. That covers `gix::Repository` for the pool, and
`Error` or the plan for the items. Do not work around it.

**After the loop, nothing changes:** the refs, the loss records, and the rest.

**The doc comments** on the planner, the pool, `f` and the applier say why the first failure cannot change:
- every planning step and every header check is an item at today's position;
- every read failure is held at its own position;
- `ordered_map_with` returns the first failure in item order.

## Step 1 — the code

**The design above.**

**The commit:** `0.14.0 G step 1: decode git reads file contents in parallel (RFC 025 D-5)`.

## Step 2 — the tests (RFC 025 D-8 level 2)

In `decode/tests.rs`, with the existing fixture builders.

**The same bytes:**
- **The check:** `brygge_ir::to_bytes` is equal for `workers` = 1, 2 and 8.
- **The repositories:** each of:
  - a repository with merges, a rename, a gitlink, and the same blob at two paths;
  - the same repository with `infer_renames` on;
  - the same repository decoded to `Storage::Spill`.
- **The windows:** one repository in which several commits' reads fall in one 16 MiB window, and one blob over
  16 MiB, which forms a window of its own.

**The same first failure** (D-8: "a crafted object and a tree over a limit"), in one window, for `workers` = 1 and
8:
- **(a) The crafted blob comes first:**
  - **The repository:** commit A adds a loose blob whose bytes are replaced so they no longer hash to its id;
    commit B, after A, holds a tree over a small `max_tree_entries`.
  - **The check:** the error is the crafted blob's, `object … does not match its content`, in full text.
- **(b) The tree over the limit comes first,** with the crafted blob in a later commit.
  - **The check:** the error is the tree limit's `ResourceLimit`.
- **(c) A blob over a small `max_blob_bytes` comes before a crafted blob,** in the same commit.
  - **The check:** the error is `ResourceLimit` "a blob".
- **(d) A missing blob** (its loose file deleted) comes before a crafted blob.
  - **The check:** the error is `MissingObject` with its id.

**The base comparison:** each of (a)–(d) also asserts the exact error that `main` gives today.
- **How to get it:** write the expected values as the test's constants, after checking them once against the base
  binary.
- **In the request:** state how you checked each one.

**Every existing test,** in every crate, passes unchanged.

**The commit:** `0.14.0 G step 2: the level-2 tests (RFC 025 D-8)`.

## Step 3 — the CHANGELOG

**Under `## [Unreleased]` → `### Changed`, after H's entry, this entry.**
- **The figures:** replace `<base>`, `<batch>` and `<peak>` with step 4's medians for fish-shell: seconds with one
  decimal place, and the peak's growth in MiB, rounded up.
- **The rest:** verbatim.

```
- **`decode git` is faster** (RFC 025 D-5): it reads file contents on up to 8 threads while it walks the next
  commits' trees, and still adds every file and commit in order (fish-shell: <base> s to <batch> s). At most
  96 MiB more memory, however large the repository; the measured peak grew by <peak> MiB. Every result is
  unchanged.
```

**The guides and the threat model change at the cut, not here.** Re-read the root README, the six crate READMEs
and the book, apart from the four guides' thread line. List any other line this makes untrue. If you find one:
stop and ask.

**The commit:** `0.14.0 G step 3: the CHANGELOG entry`. Make it after step 4.

## Step 4 — the measurement (RFC 025 D-8: G must earn its place)

**The two binaries:**
- **base:** `main`'s head before this branch, built with `CARGO_TARGET_DIR=target/base` from a separate worktree;
- **batch:** the branch head after step 2.

**The runs:** `decode git`, three runs per binary per case, alternating:
- `fixtures/corpus/git/fish-shell`;
- `fixtures/corpus/git/jq`;
- `fixtures/corpus/git/jq` with `--infer-renames`;
- `fixtures/corpus/git/eza`.

**How:**
- **Through** `tools/contained.sh --no-cpu-cap`, timed with `os.wait4`.
- **The artifacts** go to `target/batch-g-scratch/`.
- **The script** is `target/batch-g-scratch/measure.py`.
- **`uptime`** before and after.

**The gate:**
- **`cmp`:** each case's base and batch artifacts are identical;
- **speed:** fish-shell's median wall is at least 10% faster;
- **memory:** each case's median peak is at most 110% of base, plus 96 MiB (D-7 as refined).

**If any fails: stop and report.** Nothing is tuned, and that includes `WORKER_PACK_CACHE_BYTES` and
`READ_WINDOW`.

**Afterwards:** delete `target/base` and the base worktree. Keep `target/batch-g-scratch/` until my review.

## Step 5 — the request

**Push.** Report CI (all nine jobs) and Mutation (deep).

**File `.git-exclude/review-requests/116-g-git-parallel-reads.md`,** with:
- the commits, and the diff stat;
- the new tests, with their CI lines from one Linux job and from the MSRV job;
- how each expected error in (a)–(d) was checked against the base;
- step 3's re-read;
- step 4's table, `cmp`, the gate, and every `uptime` reading;
- the script's path.
