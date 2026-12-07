# 0.14.0 — The same bytes, sooner: batch V, one parallel pattern and `verify` in parallel (v1)

**For:** the dev team. **From:** the architect, 2026-12-07.

**Authorized:** RFC 025 was accepted by the owner on 2026-12-07 ("Yes."), with its refinement at acceptance
(review 269).

**The scope:** RFC 025 D-2, D-3 and D-8 (levels 1 and 2), for batch V.
- **Nothing else:** not the writer (batch W), not Mercurial (H), not Git (G).
- **Any step this does not settle: stop and ask.** File `.git-exclude/review-requests/113-question-<topic>.md`.

**The branch:** `prove/v-parallel-verify`, from `main` at the commit that adds this file.
- One commit per step, with the messages below.
- **Push the branch for CI. Nothing reaches `main` before my Approved.**

**The request:** 113.

**The rules:**
- **Each local run:** once, through `tools/contained.sh` (HANDOFF §7 and §7a). Measurements use `--no-cpu-cap` and
  review 234's load rule.
- **Never** `unsafe`, a new dependency, a new option, a new environment variable, or a global or `static` pool.

## Step 1 — `brygge_ir::parallel` (RFC 025 D-2)

**The files:**
- **The module:** `crates/brygge-ir/src/parallel.rs`, declared `pub mod parallel;` in `lib.rs`, after
  `pub mod model;`.
- **Its tests:** `crates/brygge-ir/src/parallel/tests.rs`, as `artifact` keeps its own.

**The module doc, verbatim:**

```
//! brygge's one parallel pattern (RFC 025 D-2): a bounded window of items, worked on by up to
//! [`workers()`] scoped threads, with every result handed back in item order on the calling thread.
//! Output never depends on the number of threads or on which thread finished first; the failure
//! returned is always the first in item order; every thread is joined before a call returns; a
//! worker's panic is re-raised on the calling thread with its own payload. `std` only.
```

**The items, exactly:**
- **`pub const MAX_WORKERS: usize = 8;`**
- **`pub fn workers() -> usize`:**
  - `std::thread::available_parallelism()`, capped at `MAX_WORKERS`;
  - `1` if it returns an error.
- **`pub fn ordered_map<T, R, E, I, F, S>(items: I, window: u64, f: F, sink: S) -> Result<(), E>`:**
  - **It calls:** `ordered_map_with(workers(), items, window, f, sink)`.
  - **The bounds:** `I: Iterator<Item = Result<(T, u64), E>>`, `T: Send`, `R: Send`, `E: Send`,
    `F: Fn(T) -> Result<R, E> + Sync`, `S: FnMut(R) -> Result<(), E>`.
- **`pub fn ordered_map_with(workers: usize, items, window, f, sink)`:** the same, with the worker count given.
  - **Its doc says:** tests use it to compare 1 and N workers, and nothing else should.
  - **`workers` is clamped:** to the range 1 ..= `MAX_WORKERS`.

**What `ordered_map_with` must do** (its doc states each point):
1. **Windows:**
   - Items are pulled on the calling thread, in order.
   - Pulled items are gathered into a window until the next item would take the window's total weight over
     `window`.
   - **An item heavier than `window` is a window of its own.**
   - **The weight is the caller's statement of the bytes the item and its result hold together.**
2. **An `Err` from `items`:**
   - gathering stops for good;
   - the error is held at its position, after every item already pulled;
   - it is returned only if nothing before it fails;
   - `items` is never pulled again.
3. **Workers:** for each window, `min(workers, window length)` scoped threads (`std::thread::scope`).
   - **How they take items:** each takes the next item in order, one at a time, from a shared queue (a
     `Mutex` around the window's iterator), runs `f` on it, and keeps `(position, outcome)` locally.
   - **What each returns:** its list, from its join handle.
   - **No other state is shared.**
   - **`workers == 1`:** no thread is spawned. `f` runs on the calling thread, item by item, and the results are
     the same.
4. **The pipeline:** while window *n*'s workers run, the calling thread does two things, in this order:
   - first, it gathers window *n+1*;
   - then, it sinks window *n−1*'s results.

   It then joins window *n*. So at most three windows exist at once.
5. **Order and first failure:**
   - outcomes are sunk strictly in position order;
   - **at the first outcome that is an `Err`, or a `sink` that returns `Err`,** that error is returned;
   - nothing after it is sunk, and no new window is started;
   - a window already running is joined first, because the scope ends.
6. **Panics:**
   - **On a worker:** `f` runs under `std::panic::catch_unwind(AssertUnwindSafe(..))`. A panic is an outcome at its
     position.
   - **When the sink reaches that position:** `std::panic::resume_unwind(payload)` re-raises it with the original
     payload.
   - **On the calling thread** (with `workers == 1`, and in `sink`): the panic propagates as it does today.
7. **Before returning:** every spawned thread has been joined, by `std::thread::scope`.

**Level-1 tests** (`parallel/tests.rs`). Run each with `workers` 1, 2 and 8, and windows of 1, 3 and a large
number:
- **Order:** the results sunk equal the serial map, in order, including items heavier than the window.
- **The first failure:** with failing positions 3 and 7, where position 7 is made to finish first (it returns at
  once while position 3 sleeps 50 ms), the error returned is position 3's. Nothing at position 3 or after is sunk.
- **An `Err` from `items` at position 5,** with `f` failing at 2: position 2's error is returned. With `f` never
  failing, position 5's error is returned after 0 to 4 have been sunk. `items` is never pulled after the error.
- **A `sink` error at position 4:** it is returned, and 5 onward is never sunk.
- **A panic:** a payload `"boom-6"` at position 6 is re-raised with that exact payload (`catch_unwind` around the
  call, `downcast_ref::<&str>`). With a failure at 2 as well, position 2's error is returned instead.
- **Threads:** no call ever has more than `min(workers, MAX_WORKERS)` workers. Count them with an `AtomicUsize`
  high-water mark in `f`.
- **`workers()`:** it returns 1 to 8.

**The commit:** `0.14.0 V step 1: brygge_ir::parallel, one bounded ordered parallel pattern (RFC 025 D-2)`.

## Step 2 — `verify` reads frames in parallel; the whole-artifact digest stays serial (RFC 025 D-3)

**In `crates/brygge-ir/src/artifact.rs`:**
- **`const VERIFY_WINDOW: u64 = 8 * 1024 * 1024;`** Its doc says: RFC 025 D-3, the most decompressed and stored
  frame bytes in one window; at most three windows exist at once.
- **The entry point:**
  - `read_from` keeps its signature.
  - It calls a new private `read_from_with(r, workers, window)` with `(parallel::workers(), VERIFY_WINDOW)`.
  - That passes both values to `read_from_v3`.
- **`read_from_v2` is unchanged.**

**`read_from_v3`'s blob-frame loop becomes one `parallel::ordered_map_with(workers, items, window, f, sink)`.
Everything before and after the loop is unchanged.**

**`items`** (the calling thread, in frame order):
- **The checks, unchanged and in today's order:**
  1. read `codec`, then `raw_len`;
  2. check `raw_len` against the plan;
  3. read `stored_len`, then `stored_offset`, then `stored` (`sr.raw`);
  4. `check_frame_bounds`.
- **Any error is yielded as `Err`,** at that frame's position.
- **Then the frame is one item:** `{ frame_index, codec, raw_len, stored_len, stored_offset, stored, range }`.
  - **When `raw_len + stored_len ≤ window`:** the item is `Inflate`, with weight `raw_len + stored_len`.
  - **Otherwise:** the item is `Stream`, with weight `stored_len`.

**`f`** (a worker, pure):
- **`Inflate`:**
  - inflate with `frame::inflate_streamed` into one `Vec<u8>` with capacity `raw_len`. That allocation is bounded,
    because `raw_len` was already checked against the plan and is ≤ `window`;
  - feed the same chunks to a fresh `BlobBoundaryWalker::new(&table_ids, &table_lens, range)`;
  - return the bytes, the walker's `finish()`, and the frame's fields.
- **`Stream`:** return the item unchanged.

**`sink`** (the calling thread, in frame order):
- **`Inflate`:**
  - `hasher.update(&bytes)`. SHA-256 over the same bytes in the same order gives the same digest, however it is
    chunked;
  - extend `mismatches` and `lfs_pointers`;
  - push the `FrameLoc`;
  - insert the index entries, exactly as today.
- **`Stream`:** today's code, unchanged and on the calling thread. That is the walker plus `inflate_streamed`
  feeding the hasher and the walker through the 64 KiB buffer, then the same bookkeeping.

**Unchanged:**
- the trailing-bytes check, the digest comparison, and the metadata decode;
- the store-order check;
- `mismatches`, judged after the digest;
- `ContentStore::from_artifact_source_compact` and `check_structure`;
- every error message.

**Level-2 tests** (`artifact/tests.rs`):
- **Same results with any worker count:**
  - **the artifact:** about 40 blobs, ranging from 1 KiB up to 3 MiB, so some frames are packed and one blob has
    a frame of its own. Include an LFS pointer blob;
  - **how it is read:** through `read_from_with` with `workers` 1, 2 and 8, and windows of 64 KiB and 8 MiB. The 3
    MiB frame takes the `Stream` path at 64 KiB, and the `Inflate` path at 8 MiB;
  - **what must match:** the digest, the contract, `skipped_non_critical_fields`, the metadata (re-encoded, as
    bytes), every blob's bytes read back through the content store, and the LFS pointer set.
- **The first failure:**
  - **the artifact:** blob frame 1's stored DEFLATE bytes corrupted, and blob frame 4's `raw_len` changed so it
    disagrees with the plan;
  - **how it is read:** `workers` 1 and 8, with a window holding frames 1 to 4;
  - **the expected error:** frame 1's inflate error, as the serial reader gives, each time.
  - **A second case:** a frame whose blob does not match its id, with a digest that also does not match. The
    error is `DigestMismatch`, as today, because the digest comes first.
- **Every existing test** in `artifact/tests.rs`, and in every crate, passes unchanged.

**The commit:** `0.14.0 V step 2: verify reads frames in parallel; the whole-artifact digest stays serial (RFC 025 D-3)`.

## Step 3 — the CHANGELOG

**Under `## [Unreleased]`, a `### Changed` section with this entry, verbatim:**

```
- **`verify` is faster, and so is every command that reads an artifact** (RFC 025 D-3): the artifact's frames
  are inflated and checked on up to 8 threads, holding at most 24 MiB more, which does not grow with the
  artifact. The whole artifact's digest is still computed in order. Every result is unchanged.
```

**No other page changes in this batch.** The threat model and the guides change at the cut.
- **Re-read the root README, the six crate READMEs and the book,** against this entry.
- **List any line it makes untrue,** quoted with its file and line. If you find one: stop and ask.

**The commit:** `0.14.0 V step 3: the CHANGELOG entry`.

## Step 4 — the measurement (RFC 025 D-8, "each batch must earn its place")

**On a quiet machine,** following the load rule.

**The two binaries:**
- **base:** `main`'s head, built with `CARGO_TARGET_DIR=target/base`. Its product code is 0.13.2's.
- **batch:** the branch head, `target/release`.

**The artifacts:** decode `eza`, `fish-shell` and `tortoisehg-thg` once each with the base binary, into the
scratch directory.

**The timing:**
- **What runs:** `verify <artifact>` three times per binary per artifact, alternating base and batch.
- **How it is timed:** the `os.wait4` method of `release-corpus.py`, giving wall time and `ru_maxrss`.
- **What to report:** the median wall time and the median peak of each.
- **The scripts:** throwaway, in the scratch directory, never committed.

**The gate:**
- **Speed:** `fish-shell` `verify`'s median wall time must be at least 10% faster.
- **Memory:** each artifact's median peak must be at most 110% of the base binary's, plus 24 MiB.
- **If either fails:** stop, and report it in the request. Do not tune anything.

**Same output:**
- **What to compare:** for each artifact, the base and batch `verify` outputs, in both the human format and the
  machine format, and their exit codes.
- **What may differ:** only `contained.sh`'s own run-id line.

## Step 5 — the request

**Push the branch.**
- **CI:** report its run id, with all nine jobs.
- **Mutation:** dispatch Mutation (deep) on the branch, and report its run id and result. `brygge-ir` is a
  mutated crate, and `parallel`'s tests must kill its mutants.

**File `.git-exclude/review-requests/113-v-parallel-verify.md`,** with:
- each commit, and the diff stat;
- the level-1 and level-2 test names, with their CI lines from one Linux job, and from the MSRV job;
- step 3's re-read result;
- step 4's table (repository, binary, three wall times, median wall, three peaks, median peak), the gate's
  result, and every `uptime` reading;
- step 4's output comparison.
