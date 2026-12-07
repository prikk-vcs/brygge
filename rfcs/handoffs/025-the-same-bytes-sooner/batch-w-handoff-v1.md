# 0.14.0 — The same bytes, sooner: batch W, the writer on the one parallel pattern (v1)

**For:** the dev team. **From:** the architect, 2026-12-07.

**Authorized:** RFC 025, accepted by the owner on 2026-12-07, and its refinements: at acceptance (review 269), and
at review (review 270, D-2's allocation rule).

**The scope:** RFC 025 D-6, batch W.
- **Nothing else:** not Mercurial (H), not Git (G), and not the reader, which is done in V.
- **Any step this does not settle: stop and ask.** File `.git-exclude/review-requests/114-question-<topic>.md`.

**The branch:** `prove/w-writer-on-parallel`, from `main` at the commit that adds this file.
- One commit per step.
- **Push for CI. Nothing reaches `main` before my Approved.**

**The request:** 114.

**The rules:** HANDOFF §7 and §7a; review 234's load rule. Never `unsafe`, a new dependency, an option, or an
environment variable.

**W's gate (the refinement at acceptance):**
- the same bytes, everywhere;
- no slowdown beyond the 10% band;
- peak within 110% of `main`'s.

W is not required to be faster: it exists so that the code base has one parallel pattern.

## Step 1 — one compression routine that fills a buffer the caller allocated

**In `crates/brygge-ir/src/artifact/frame.rs`, add
`pub(super) fn compress_frame_into(raw: &[u8], out: &mut Vec<u8>) -> Codec`.**

**What it does:**
1. **Its precondition:** `out.capacity() >= raw.len()`. The caller allocated it. Then `out.clear()` and
   `out.resize(raw.len(), 0)`. That stays within capacity, so nothing is allocated.
2. **The compressor:** `CompressorOxide::new(create_comp_flags_from_zip_params(6, 0, 0))`, from
   `miniz_oxide::deflate::core`. These are exactly the flags `compress_to_vec(raw, 6)` uses, at miniz_oxide 0.9.1
   `deflate/mod.rs:148`.
   - **Its own state is fixed in size,** not proportional to the frame, so a worker may allocate it.
3. **The loop:** call `compress(&mut c, input, &mut out[pos..], TDEFLFlush::Finish)`, then `pos += bytes_out`.
   - **On `Done`:**
     - if `pos < raw.len()`, call `out.truncate(pos)` and return `Codec::Deflate`;
     - otherwise, return `Codec::Stored`.
   - **On `Okay`:**
     - set `input` to the rest of `input` after `bytes_in`;
     - if `pos == out.len()`, the stream is not shorter than `raw`: return `Codec::Stored`;
     - if the call made no progress (`bytes_in == 0 && bytes_out == 0`) while room remains, fall through to step 4.
   - **Any other status:** fall through to step 4.
4. **The fallback, which should never be reached:**
   - compute `compress_to_vec(raw, 6)` and apply today's rule (Deflate only if strictly shorter);
   - copy the result into `out` if it is Deflate, within capacity, since it is shorter than `raw`;
   - return the codec.
   - **Why it exists:** the same bytes are guaranteed even if miniz_oxide behaves unexpectedly, and a decode never
     fails here. Its doc says so.
5. **With `Codec::Stored`,** `out`'s contents are unspecified, and the caller writes `raw`.

**Why the bytes are the same:**
- **Its doc states it:** `compress_to_vec` drives the same `compress` with `TDEFLFlush::Finish` over a buffer that
  grows. The bytes produced do not depend on the output buffer's size.
- **So:**
  - a stream that finishes shorter than `raw` is byte-identical to `compress_to_vec`'s;
  - a stream that fills `raw.len()` bytes is at least as long as `raw`, which today's rule stores.

**`compress_frame` becomes a thin wrapper,** so that there is one implementation. It allocates
`Vec::with_capacity(raw.len())` and calls `compress_frame_into`. It returns `(Deflate, out)` or
`(Stored, raw.to_vec())`. Metadata frames and `write_one_frame` keep using it.

**Level-2 tests** (`artifact/tests.rs`): `compress_frame_into` against the reference, which is `compress_to_vec(raw,
6)` with today's rule written inline in the test.
- **What must match:** the codec, and the bytes for `Deflate`.
- **The inputs:**
  - empty; 1 byte; 1 MiB of zeros; 1 MiB of repeated text;
  - pseudo-random bytes (fixed seed) of every length from 0 to 300, and of 4,096, 65,536 and 1,048,576;
  - for lengths 1 to 2,000, random bytes followed by 0, 8, 16 or 32 zero bytes. This puts the DEFLATE length
    within a few bytes of `raw.len()` either way, which is the boundary.
- **The fallback:** a counter (`#[cfg(test)]`) shows it is never reached in these tests.

**The commit:** `0.14.0 W step 1: one compression routine that fills a buffer the caller allocated (RFC 025 D-2 allocation rule)`.

## Step 2 — the writer moves onto `parallel::ordered_map_with` (RFC 025 D-6)

**In `artifact.rs`:**
- **`write_blob_frames`'s loop becomes one `parallel::ordered_map_with(workers, items, WRITE_WINDOW, f, sink)`.**
- **`const WRITE_WINDOW: u64 = 32 * 1024 * 1024;`** Its doc says: RFC 025 D-6; at most three windows; each
  item's weight is its raw bytes plus the output buffer allocated for it.
- **`write_to` and `to_bytes` keep their signatures.**
  - They pass `(parallel::workers(), WRITE_WINDOW)` through a new private `write_to_with(…, workers, window)`.
  - Tests use it.

**`items`** (the calling thread, in plan order):
- **For each `flen` in `frame_lens`:** assemble the frame's raw buffer, exactly as today: `hashed_blob_bytes` in
  `order`, which updates the digest in order, and "the frame packing plan ran out of blobs" as `Err` at that
  position.
- **The output buffer:**
  - **when `force_stored` is off:** allocate `Vec::with_capacity(raw.len())`;
  - **otherwise:** allocate none.
- **Yield `(item, weight)`,** with weight `2 × raw.len()` when compressing and `raw.len()` when storing.

**`f`** (a worker):
- **when compressing:** `compress_frame_into(&raw, &mut out)`;
- **when `force_stored` is on:** `Codec::Stored`.
- **It returns** `(codec, raw, out)`.

**`sink`** (the calling thread, in order): `write_frame_body(out_writer, codec, raw.len(), if Deflate { &out } else
{ &raw })`.

**Removed:** `PARALLEL_WINDOW`, `flush_pending` and `compress_many_parallel`.
- **`write_one_frame` stays:** metadata frames, and the tests' independent reference writer, use it.
- **Update the doc comments** that name the removed items.
- **Test comments that name `PARALLEL_WINDOW`** (`tests.rs` around line 1808) now name `WRITE_WINDOW`, without
  changing the test.

**Level-2 tests:**
- **Same bytes with any worker count:** an artifact of about 300 blobs, 1 KiB to 3 MiB, some incompressible, with
  one blob over the test window. Write it through `write_to_with` with `workers` 1, 2 and 8, and windows of 64 KiB
  and 32 MiB.
  - **What must match:** every output, byte for byte, and `to_bytes`'s output.
  - **The cross-check:** each is read back through `read_from` with its digest checked.
- **Every existing test passes unchanged,** including the golden artifact (`tests.rs` around line 1223) and the
  independent reference writer (around line 1868).

**The commit:** `0.14.0 W step 2: the writer moves onto brygge_ir::parallel (RFC 025 D-6)`.

## Step 3 — the published pages and the CHANGELOG

**What the four decoder guides say** (`docs/src/guide/{git,hg,svn,cvs}.md`): "Compressing the artifact uses up to
8 threads and about 100 MiB more memory than before (not growing with the repository)".
- **Leave them unchanged in this batch.** The cut rewrites them, with every stage and its measured figure.
- **Do not add a CHANGELOG entry:** nothing a user sees changes.
- **Re-read** the root README, the six crate READMEs and the book, and list any line this batch makes untrue.

**No commit**, unless a line is found. If one is: stop and ask.

## Step 4 — the measurement (W's gate)

**On a quiet machine, with the load rule.**

**The two binaries:**
- **base:** `main`'s head before this branch, built with `CARGO_TARGET_DIR=target/base`;
- **batch:** the branch head.

**The runs:** `decode git fish-shell`, `decode hg tortoisehg-thg` and `decode git eza`, three runs per binary per
repository, alternating, using the `os.wait4` method. Report each run's wall time and peak, and their medians.

**Same bytes:** `cmp` the base and batch artifacts of each repository. They must be identical; the version stamp
is the same.

**The gate:**
- every artifact identical;
- each median wall within 110% of base;
- each median peak within 110% of base.
- **If any fails:** stop and report. Do not tune anything.

## Step 5 — the request

**Push.** Report the CI run (all nine jobs) and Mutation (deep).

**File `.git-exclude/review-requests/114-w-writer-on-parallel.md`,** with:
- the commits, and the diff stat;
- the new tests, with their CI lines from one Linux job and from the MSRV job;
- step 3's re-read;
- step 4's table, the `cmp` results, the gate, and every `uptime` reading.
