# RFC 025 — The same bytes, sooner (0.14.0)

**Status.** **Accepted (2026-12-07)** by the owner: "Yes." Handoffs: `rfcs/handoffs/025-the-same-bytes-sooner/`.
Proposed the same day by the architect.

**Done (2026-12-20):** implemented in 0.14.0, in four batches (V, W, H and G).

**The owner accepted the trade-off knowingly** (2026-12-07). Where more speed would have cost the same bytes,
bounded memory, or the hardened refusals, this RFC takes less speed. That covers:
- the cap of 8 threads;
- no subtree reuse;
- no rayon;
- small fixed windows;
- content ids computed only by the IR crate.

Each item stays in "Not in scope", so it can come back later as a measured decision of its own.

**Refinement at acceptance (the architect, 2026-12-07, review 269):**
- **D-9's batch P is split:**
  - **D-2's module comes with batch V,** its first user, whose target is the large `verify` gain.
  - **D-6, the writer moving onto it, becomes batch W.**
  - **Why:** the writer's share of fish-shell's decode is about 4 s of 49, which could miss D-8's 10% gate. Yet
    every later batch needs the module.
- **W's gate:** W exists for D-2's "one pattern, in one place", not for speed. So D-8's gate for W is: the same
  bytes, and no slowdown beyond the cut's 10% band. It is not 10% faster.
- **D-2's `items` may yield an error.** It is held at its position like any other (the reader's frame headers are
  parsed while gathering).
- **D-3's frame over the window:** its item is the stored bytes alone. `f` passes it through, and `sink` streams
  it through today's 64 KiB path, on the calling thread, in order.

**Refinement at review (the architect, 2026-12-07, review 270), D-2's allocation rule:**
- **Who allocates:** each item's large buffers are allocated on the calling thread, when the item is gathered and
  weighed.
- **What `f` does:** fills them, and never grows them.
- **Why:** batch V's first build allocated each frame's output inside its worker. glibc kept those buffers
  reserved in the workers' own arenas after they were freed. fish-shell's `verify` peak grew 46 MiB, against the
  designed 24 MiB.
- **The evidence:** with `MALLOC_ARENA_MAX=1`, which was diagnostic only, the peak was the design's, at the same
  speed.
- **With the buffers allocated on the calling thread,** the gate passed.
- **This binds W and G:**
  - **W:** the writer's compressed output.
  - **G:** a blob's bytes, sized by its header.

**Refinement at the batch G handoff (the architect, 2026-12-08, review 278), D-5 and D-7:**
- **The header check moves to gathering:**
  - **What happens there:** the size from `find_header` and the `max_blob_bytes` refusal now run on the main
    thread, when the read is gathered, before its buffer is allocated.
  - **Why:** D-2's allocation rule needs the size first, and a blob over the ceiling must be refused before
    anything is allocated for it.
  - **What stays the same:** the refusal, its message and its position. The worker does the read and the
    object-id check.
- **Each worker's own gix handle has a fixed, small cache:**
  - **The pack cache:** 6 MiB, and no object cache, whatever the repository's configuration says.
  - **Why:** with gix's default of up to 96 MiB per handle, eight handles could add 768 MiB. A repository's own
    configuration could also multiply its cache size by the number of workers.
  - **Where the handles come from:** they are made once per decode, and reused.
- **No handle keeps gix's read buffer.** After each read the bytes are copied into the buffer the main thread
  allocated. gix's buffer is then freed, so no worker keeps a buffer as large as the largest blob it has read.
- **The sink adds each blob as it arrives,** in today's `add_blob` order, and the atom at the commit's end. A blob's
  bytes are freed as soon as they are stored.
- **D-7's D-5 row** is 96 MiB: 48 MiB of windows and 48 MiB of worker pack caches.

**What it rests on:**
- **the owner's question** (2026-12-06): "Is there any possibility to improve performance? For example, can rayon
  crate boost encoding or decoding on IR safely enough?";
- **review 258:** rayon judged, and not recommended;
- **P0, the measurement** (request 111, `tools/bench/README.md` "Where the time goes"), and review 267's reading
  of it;
- **three facts I measured on 2026-12-07,** in addition to P0. They are in "The evidence".

## Summary

- **brygge is slow in four places,** and in each the cause is known:
  - **`verify` runs on one core.** It hashes every decompressed byte twice.
  - **`decode git` reads, checks and stores file contents one at a time,** on one core.
  - **`decode hg` rebuilds every manifest from its full snapshot, twice per changeset:** about 208 zstd chunks
    for each read, on average. Mercurial itself keeps the last text, so that it does not do this.
  - **The writer's compression threads wait for the main thread,** and the main thread waits for them.
- **The change, in two halves:**
  - **Do less:** Mercurial's own revision cache.
  - **Do the rest at once:** one bounded, ordered, parallel pattern. brygge already uses it in the writer; it is
    applied to `verify`, to Git's file contents, and to the writer itself.
- **What does not change:**
  - every artifact, report, refusal, exit code and `encode git` result, byte for byte;
  - the first failure reported, when there are several;
  - the IR contract (0.4.0), and every option;
  - no new dependency and no `unsafe`;
  - nothing for users to configure.
- **Expected on fish-shell and tortoisehg-thg** (to be measured, not promised):

  | Command | Today | Expected |
  |---|---:|---:|
  | `verify` fish-shell | 9.3 s | about 3 s |
  | `decode git` fish-shell | 49 s | about 35 s |
  | `decode hg` tortoisehg-thg | 69 s | about 35 s |
  | `encode git` fish-shell | 86 s | about 65 s |

## The evidence

**From P0** (0.13.2, AMD Ryzen 9 9950X, one run each; review 267 Part 2):

| Command | Wall | Where it goes |
|---|---:|---|
| `verify` fish-shell | 9.3 s | one core: inflate 5.1 s, SHA-256 3.4 s |
| `decode git` fish-shell | 49.3 s | main thread 35.8 s (object-id check 11.1 s, inflate 6.4 s, content SHA-256 3.6 s); about 9 s waiting for 8 deflate workers (73.9 s of CPU) |
| `decode hg` tortoisehg-thg | 69.5 s | main thread 66.7 s, of which `ruzstd` 39.1 s (10% building tables) and the object-id check 6.2 s |
| `encode git` fish-shell | 85.9 s | Git 19.3 s; brygge 67.0 s, which is verifying the artifact and decoding the result to check it |

**Measured by me, 2026-12-07:**
1. **fish-shell's Git decode hashes about 4.6 GB of file contents (64,357 reads), against about 1.5 GB of trees.**
   - **How measured:** with Git itself, over the decoder's own reads. Each commit walks its whole root tree, and
     reads only the contents of changed paths.
   - **So file contents are about three quarters** of the per-object read-and-check cost.
2. **tortoisehg-thg's manifest log:**
   - **its size:** 20,594 revisions;
   - **its delta chains:** an average chain of **208**, at most 707;
   - **the delta bases:** 87% of deltas are against the previous revision (`hg debugrevlog -m`).
   - **What the decoder does with it:** `Revlog::revision_with` rebuilds every revision from its snapshot, and
     keeps nothing.
   - **How often:** the decode loop reads each changeset's manifest, then the parent changeset and *its* manifest
     again.
   - **The result:** about 2 × 20,594 × 208 ≈ 8.6 million chunk decompressions, where about 41,000 would do.
3. **`verify`'s whole-artifact digest is SHA-256 over the decompressed stream** (`artifact.rs`, `read_from_v3`).
   - That digest is serial by nature: about 2 s on fish-shell.
   - Everything else in `verify` is per frame: inflating, and each blob's own hash.

**Not candidates:**
- **Changing the compression level, codec or library.** Each changes artifact bytes.
- **Encoding SVN and CVS.** They decode one sequential stream.
- **Git's own `fast-import`** (19 s). That is Git's own time.

## Decisions

### D-1 — The rule: the same bytes, the same outcomes; doing less before doing it at once

- **Every change in this RFC keeps:**
  - **every output, byte for byte:** artifacts, reports, `encode git` results, messages and exit codes, on every
    input (C-9);
  - **the first failure in today's order:** when an input has several faults, the one reported is the one today's
    serial code reports (FA-5). A thread scheduler never chooses it.
  - **the same refusals:** every RFC 010 limit is checked at the same point in the same order.
- **Doing less comes first.** Work that need not be done at all (D-4) is removed before work is spread across
  cores.
- **Threads only where the work is independent and large,** and through D-2 alone.

### D-2 — One parallel pattern, in one place: `brygge_ir::parallel`

**One module in `brygge-ir`** holds brygge's only parallel code. The writer moves onto it (D-6), and every new
parallel stage uses it.

**`workers()`:** `std::thread::available_parallelism()`, capped at 8, and 1 when it is unknown.
- **This is the writer's rule today** (review 099 R-6), and it follows a container's CPU limit.
- **The cap stays 8.** Raising it is not in this RFC.

**`ordered_map(items, window, f, sink)`:**
- **`items`:** an iterator, pulled on the calling thread. Each item comes with its weight in bytes: the bytes its
  result will hold.
- **Windows:** items are gathered in order into windows of total weight ≤ `window`.
  - An item heavier than `window` forms a window of its own.
  - Its work is still done on a worker, never split.
- **`f`:** runs on each item of a window, across at most `workers()` scoped threads.
  - Workers take items in order, one at a time, from a shared index. This keeps them balanced, unlike today's
    fixed slices.
- **`sink`:** called on the calling thread, once per result, **in item order.**
- **Pipelined:** while window *n*'s workers run, the calling thread first gathers window *n+1*, then sinks window
  *n−1*. So at most three windows are held at once.
- **First failure:**
  - each `Err`, whether from `f` or from `sink`, is held at its item's position;
  - results are sunk in order up to the first failing position, and its error is returned;
  - nothing after that position is sunk, and no further window is started;
  - every started thread is joined before return.
- **Panics:**
  - **How a worker runs:** each runs `f` under `catch_unwind`.
  - **What happens to a panic:** it is held at its item's position like an error. When that position is reached,
    `resume_unwind` re-raises it on the calling thread with its original payload.
  - **So `guard_decoder`** (CR-16) reports the same message as it does today. A scoped thread's panic never
    crosses the scope by itself, because that would change the message.
- **What it never does:**
  - shared mutable state between workers;
  - a global pool;
  - a thread that outlives the call;
  - `unsafe`;
  - any dependency outside `std`.

**Why not rayon** (review 258 §2): it has no memory bound by default, its pool is global, and order-dependent state
can enter it silently. D-2 is the writer's proven pattern, with its window and order written in one place and
reviewed there.

### D-3 — `verify` reads frames in parallel; the whole-artifact digest stays serial

**This applies to every command that reads an artifact,** because every one verifies first: `verify`,
`encode git`, `transform`, and the rest.

**In `read_from_v3`:**
- **Items:** the blob frames, in file order.
- **Each item's weight:** its `raw_len`. It is checked against the packing plan before it is weighed, so a frame
  is never weighed by an unchecked length (review 099 R-1, unchanged).
- **The window:** 8 MiB. Frames are at most 1 MiB (`FRAME_CAP`) unless one blob alone is larger.
- **`f`:**
  - inflate the frame;
  - walk its blob boundaries, hashing each blob (`BlobBoundaryWalker`);
  - return the decompressed bytes, the mismatches and the LFS pointers.
- **`sink`:**
  - feed the decompressed bytes to the whole-artifact digest, in order;
  - record the frame's location;
  - keep mismatches and pointers in today's order.
- **A frame larger than the window** goes through today's serial streaming path: a 64 KiB inflate buffer, hashed
  as it streams. It is never held whole, so review 099 R-1's bound for large frames is unchanged.
- **Unchanged:**
  - mismatches are judged after the digest has matched (review 099 R-1, precedence);
  - every structural finding comes in the same order;
  - the contract 0.2.0 reader (`read_from_v2`) is unchanged.
- **Memory:** at most 3 × 8 MiB = 24 MiB more than today, whatever the artifact's size.

### D-4 — `decode hg` keeps the last revision it rebuilt, as Mercurial does

**No threads.** This is less work, not more cores.

**`Revlog` keeps its last rebuilt revision:**
- **What it keeps:** the revision number and its full text.
- **Where:** only for the changelog and the manifest log, each of which is opened once.
- **Filelogs keep nothing:** there is one per path, so their cached texts together would grow with the working
  tree (RFC 015 D-3).
- **When it is used:** a chain walk that reaches the cached revision stops there, and patches forward from its
  text. This is Mercurial's own `_revisioncache` behaviour.
- **What is unchanged:**
  - every step after the cached revision is checked as today: the length against the index (CR-17), and the
    limits on decompression and patching;
  - **the node check runs on every returned revision,** as today;
  - the cached text was already checked when it was built.
- **Why the first failure cannot change:** a fault in a chain step at or before the cached revision would have
  stopped the decode when that revision was built.

**The decode loop keeps the previous changeset's changelog entry and parsed manifest,** keyed by their nodes:
- **The parent:** the parent changeset's entry and manifest are taken from it when the nodes match, which is
  every linear step.
- **Otherwise:** they are read as today.

**Memory:** two manifest texts and two parsed manifests. Each is bounded by the existing per-revision limits, and
none grows with the history.

**Expected:** most of `ruzstd`'s 39.1 s and of the patching goes away. If it does not, D-4's batch shows it, and
the batch is not merged (D-8).

### D-5 — `decode git` fetches file contents in parallel; everything else stays on the main thread, in order

**Unchanged, on the main thread, in today's order:**
- the commit walk, each tree walk and its checks (depth, path, UTF-8, entries);
- the diff, and rename inference;
- every `IrBuilder` call, including `add_blob`, so the content store still computes every `BlobId` itself and
  trusts no hash from elsewhere;
- loss notes and progress.

**The change:** `diff_to_ops` is split into two steps.
- **Planning:** the ops, with each changed path's object id where its content will go.
- **Applying:** today's `add_blob` and `add_atom` calls, in today's order.

**The planned reads run through D-2:**
- **Items:** each content read, in today's order.
- **Each item's weight:** the object's size from `find_header`. Today's `max_blob_bytes` check runs when the item is
  gathered, before its buffer is allocated, so the refusal and its message are unchanged (the refinement at the
  batch G handoff).
- **The window:** 16 MiB.
- **`f`:** today's read, run on the worker's own repository handle.
  - **What it does:** the read and the object-id check (`find_verified_object`), into the buffer the main thread
    allocated.
  - **The handle:** made from `ThreadSafeRepository` with `to_thread_local`. gix's `parallel` feature is already
    on, so no new feature is needed.
- **`sink`:** adds each blob as it arrives, in today's order, and applies the commit at its end item (the
  refinement at the batch G handoff).

**The pipeline:**
- While a window is read, the main thread plans the commits after it: it walks their trees and diffs them.
- **A planning error is held at its position:** a tree walk's refusal, or a limit. It is reported only if no
  earlier item failed. Today, the walk of commit *k* comes after every read of commit *k−1* and before commit
  *k*'s own reads, and that order is kept.

**Memory:** at most 3 × 16 MiB = 48 MiB more, plus 48 MiB of worker pack caches (the refinement at the batch G
handoff), plus the plans of the commits read ahead. Those plans are metadata the
IR will hold anyway, and the read-ahead goes at most two windows past the commit being applied.

**Not changed:**
- the tree walk, which reads about a quarter of the bytes;
- reusing a parent's subtrees. Path and depth limits depend on where a subtree sits, and RFC 010's refusals are
  not reopened for speed.

### D-6 — The writer overlaps reading with compressing

- **`write_blob_frames` moves onto D-2:**
  - **items:** frames, in plan order;
  - **`f`:** compress;
  - **`sink`:** write.
- **The window halves to 32 MiB.** The pipeline holds at most three windows, against today's 64 MiB input plus
  its output.
- **What the main thread does meanwhile:** reads the next window's content, and hashes it into the digest.
- **Unchanged:**
  - level 6;
  - each frame compressed whole;
  - frames written in plan order, so the bytes are the same;
  - a frame over the window still forms its own window.
- **Memory:** at most 3 × 32 MiB = 96 MiB, against today's at most 128 MiB.

### D-7 — Memory, stated

| Stage | Added at most | Grows with the repository? |
|---|---:|---|
| D-3, verify | 24 MiB | no |
| D-4, Mercurial | two manifests | no |
| D-5, Git contents | 128 MiB: 48 MiB of windows, 48 MiB of worker pack caches, and 32 MiB of gix's working buffers for the window being read (review 279); measured +45 to +55 MiB (jq, eza) and +124 MiB (fish-shell) | no, beyond metadata (RFC 015 D-3); a crafted pack whose deltas name large bases is RR-total-memory's |
| D-6, the writer | 32 MiB less than today | no |

**The cut's peak gate:** each changed command's median peak stays within 110% of 0.13.2's, plus the figure in
this table for its stage.
- **Per command:** `decode git` and `encode git` (which decodes its result) 128 MiB; `verify` 24 MiB; `decode hg`
  none beyond the 10%.
- **Review 279:** the 96 MiB first written for D-5 left out gix's working buffers. A read holds its result in gix's
  buffer while it is copied, and a delta read also holds its base. `MALLOC_ARENA_MAX=1` did not lower fish-shell's
  peak, so this is live memory, not allocator retention.

### D-8 — The proof

**Level 1** (unit tests in `brygge_ir::parallel`):
- **Order and bytes:** results come out in order and identical for 1, 2 and 8 workers, with any window.
- **First failure:** the first failing position wins, even when a later item fails first in time.
- **Stopping:** nothing after it is sunk.
- **Panics:** a panic is re-raised with its own payload.
- **Threads:** every thread is joined.

**Level 2** (each stage):
- **Same bytes:** the stage's output is byte-identical with `workers` forced to 1 and to N (a crate-private
  parameter that tests set, never an option).
- **First failure:** a fixture with two faults in one window reports today's first fault: a corrupt frame and a
  digest error for D-3; a crafted object and a tree over a limit for D-5.
- **The existing determinism, refusal and fuzz-regression tests** pass unchanged.

**Level 3** (the cut):
- **Same bytes at the same stamp:** §A as at every cut, byte-identical against published 0.13.2 at the same
  stamp, for jq (plain and `--infer-renames`), openbsd-games (`--reconstruct-refs`), evolve, and tortoisehg-thg.
  This covers artifacts, reports, `encode git` results and `--against-target`.
- **The real corpus:** a median of three, with D-7's peak gate.

**Each batch must earn its place.** A batch whose target command (named in D-9) is not at least 10% faster in wall
time, as a median of three on fish-shell or tortoisehg-thg, is not merged, and the RFC is amended to say so.

### D-9 — The batches, one at a time

| Batch | What | Target |
|---|---|---|
| **V** | D-2's module and its level-1 tests, and D-3 | `verify` fish-shell |
| **W** | D-6: the writer moves onto D-2 | the same bytes, and no slowdown (the refinement at acceptance) |
| **H** | D-4 | `decode hg` tortoisehg-thg |
| **G** | D-5 | `decode git` fish-shell |

- **The order:**
  - **V first:** everything uses its module, it has the lowest risk, and it reaches every command.
  - **Then W,** so the code base has one pattern from then on.
  - **Then H,** which has no threads.
  - **Then G,** which is the most change.
- **Each batch:** handed off by me, approved by me, and pushed to `main` only after my Approved.
- **The release:** 0.14.0 is cut after the last merged batch.

### D-10 — The published pages

- **The four decoder guides** (`docs/src/guide/{git,hg,svn,cvs}.md`) say "Compressing the artifact uses up to 8
  threads and about 100 MiB more memory". That stays true for compression. Each batch's handoff gives the exact
  new text, naming every stage that now uses threads and its memory.
- **The threat model:** RR-total-memory's thread line (line 287) gains D-7's table. D-2 is added under C-9.
- **The CHANGELOG headline:** written at the cut.

## Security

- **No new input, parser, format, dependency, process or `unsafe`.** D-2 is `std` alone.
- **Determinism (C-9):**
  - **Results are consumed in input order by construction.**
  - **Workers share nothing mutable:** each has its own gix handle, and `f` is pure.
  - **The proof is level 2's 1-against-N byte comparison,** and the cut's §A.
- **Bounded:**
  - **Threads:** at most 8, all joined before each call returns.
  - **Memory:** each stage's addition is a stated constant (D-7). RR-total-memory gains these lines and no
    open-ended term.
- **Containment unchanged:**
  - **Panics:** every panic is returned to the calling thread with its payload, so CR-16's `guard_decoder` still
    turns it into the same typed error.
  - **The limits:** RFC 010's limits are checked in the same place.
- **Availability:**
  - **A worker count:** `available_parallelism` follows the cgroup's CPU limit, so a sandboxed run (RR-1) uses
    what it is given.
  - **`tools/contained.sh` and the CI timeouts** are unchanged.

## prikk

No letter. Nothing prikk reads changes.

## Not in scope

- **Raising the thread cap above 8.**
- **A `--jobs` option.** There is nothing for users to configure.
- **Reusing Git subtrees.**
- **A faster compressor, or another library.** These would change bytes.
- **Parallel Mercurial reading.** Revisit only if D-4's measurement leaves `decode hg` large.

## Owner decisions

1. **Accept RFC 025 as written:** the rule (D-1), one pattern (D-2), the four batches in D-9's order, and the gate
   that drops a batch that does not earn its place?
