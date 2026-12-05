# 0.13.1 — The same memory for older artifacts: the build handoff (v1)

**For:** the dev team. **From:** the architect, 2026-12-05. **Authorized:** by the owner, 2026-12-05 ("0.13.1 is
authorized"). **Scope:** review 250 §2–§3.

**What it fixes:**
- **The path:** `verify --against-source` on an artifact written by another brygge version calls `Ir::restamped`
  (`crates/brygge/src/commands.rs:1862`).
- **The defect:** `restamped` rebuilds through `IrBuilder::new`, the in-memory store, and copies every blob into it
  (`crates/brygge-ir/src/restamp.rs:49-55`). That undoes RFC 015 D-3: the fresh decode had kept its content in a
  spill file.
- **Since:** 0.7.0 (`e4b5cdf`).
- **Measured (review 250):**
  - tortoisehg-thg peaks at 1,841,080 KiB, where the same check on a current artifact peaked at 201 MiB (the 0.5.0
    record);
  - fish-shell `--infer-renames` was killed at 8 GiB (request 106).

**The rules:**
- **The design is fixed here.** Build exactly this. Anything this does not settle: stop and ask.
- **HANDOFF §7 and §7a govern every local run:**
  - once, through `tools/contained.sh` or `tools/contained-test.sh`;
  - no MSRV run, no cross-target clippy;
  - every run of the brygge binary goes through `contained.sh`;
  - `cargo fmt --all -- --check` before every push.
- **Branch `prove/r-restamp-keeps-content`,** cut from `main` at `482dabe` or later, and pushed for CI. Nothing
  reaches `main` before my Approved.
- **Commits:** one per step, each message stating what it holds and nothing else.
- **Request:** 107.

## Step 1 — `restamped` keeps the store it was given

**`crates/brygge-ir/src/builder.rs`:** a new crate-private constructor, beside `with_storage`:

```rust
/// Start a build that takes over `content`, an existing store, instead of an empty one (0.13.1): used by
/// [`Ir::restamped`], which changes no blob, so nothing is copied, read or re-hashed. Every blob already in
/// `content` stays where it is, in memory or in its spill file.
pub(crate) fn with_content(provenance: ImportProvenance, content: ContentStore) -> Self
```

- **Every other field is set exactly as `new` sets it.**
- **It is not public,** and no other caller uses it.

**`crates/brygge-ir/src/restamp.rs`:**
- **Replace** `IrBuilder::new(new_provenance)` and the loop that copies `content` blob by blob with
  `IrBuilder::with_content(new_provenance, content)`.
- **Change nothing else in the function:** the atoms, ops, copies, refs, loss, flags and transforms are rebuilt as
  today.
- **The doc comment:**
  - **remove nothing;**
  - **add one sentence** after "…stays consistent with the relabelled atoms.": "It keeps this `Ir`'s own content
    store, reading and copying no blob, since a restamp changes no content and a blob's id is its content's
    address."

**Why this gives the same `Ir`:**
- **The blobs:**
  - a restamp neither adds nor removes an op, so the set of referenced blobs is unchanged;
  - `finish`'s `retain` prunes only the index, and has nothing to prune here;
  - the store's `lfs_pointers` set is the same one the copy would have rebuilt, blob by blob.
- **Every atom id, ref and digest** is computed exactly as today.

## Step 2 — `Edit::finish` states its memory cost

**`crates/brygge-ir/src/transform/edit.rs`, `finish`'s doc comment:** after its first paragraph, a new paragraph,
verbatim:

```
It holds every blob of the input, and every blob the edit added, in memory while it builds the result, so a
transform over a large repository needs memory for its whole content.
```

**No code change** to `Edit`.

## Step 3 — tests

**`crates/brygge-ir/src/restamp/tests.rs`:**
- **`restamping_keeps_the_content_store_and_gives_the_same_ir_as_a_full_copy`:**
  - **the setup:** build an `Ir` with a decoder's `Derived` statuses on an atom, an op, a copy and a ref, plus a
    `Transformed` prior and two blobs;
  - **the reference result:** restamp it through a test-only helper in the same file, `restamped_by_copy`. It is
    today's implementation, kept verbatim (the `IrBuilder::new` plus copy loop);
  - **the result under test:** restamp an equal `Ir` through `restamped`;
  - **the assertion:** `brygge_ir::digest_of` is equal for the two, and so are the bytes `brygge_ir::write_to` writes
    for each.
- **`restamping_a_spilled_ir_leaves_its_content_in_the_spill_file`:**
  - **the setup:** an `Ir` built with `IrBuilder::with_storage(…, &Storage::Spill(<temp dir>))`;
  - **the assertion:** after `restamped`, the store's backing is still the file.
  - **How to see the backing:** through a `#[cfg(test)] pub(crate) fn is_file_backed(&self) -> bool` on
    `ContentStore`. It is test-only and returns `true` for `Backing::File`.
  - **Also:** the same digest equality as above.
- **The existing restamp tests stay,** unchanged, and pass.

## Step 4 — the proof at real size (level 3)

**Builds:**
- **the cross-version writer:** `fixtures/previous-release/0.12.0/brygge`;
- **the branch's release build:** it stamps `0.13.0`, because there is no bump in this batch.

**For each of eza, tortoisehg-thg and fish-shell `--infer-renames`:**
- **(a) same version:** decode with the branch build, then `verify --against-source` with the branch build.
- **(b) cross-version:** decode with 0.12.0, then `verify --against-source` with the branch build.
- **Measure each `verify --against-source`:**
  - its peak RSS and wall time;
  - by the same method for every run, stated in the request (`release-corpus.py`'s, or `getrusage` of the
    child);
  - through `tools/contained.sh --no-cpu-cap`;
  - (a) and (b) back to back, in one window;
  - `uptime` before each run, and the load rule of review 234: a reading of 16 or more, and both are run again.
- **The gates:**
  - **(b) completes** for every repository, under `contained.sh`'s 8 GiB;
  - **(b)'s peak is at most 110% of (a)'s,** for every repository;
  - **(b)'s outcome lines** (`against-source: …` and `=> …`) are what 0.13.0's release build prints for the same
    artifact (`target/release/brygge` at `17cf31c`, SHA-256 `38c3cf30…`), for eza and tortoisehg-thg. 0.13.0
    cannot finish fish-shell; for it, (b) must give `corresponds` with the version note.
- **Any gate missed stops the batch. Report it.**
- **No artifact comparison is needed:** decode is not touched. The cut compares at the same stamp.

## Step 5 — the CHANGELOG

**`[Unreleased]`, under `### Fixed`** (create it in the file's order), verbatim:

```
- `verify --against-source` on an artifact written by an earlier brygge version held the content of every file in
  memory while it compared, where the same check on a current artifact keeps it on disk. This was so since 0.7.0.
  Measured with 0.13.0: about 1.8 GB for tortoisehg-thg, against about 0.2 GB for a current artifact, and more
  than 8 GiB for fish-shell, where the check was stopped. Such a check now keeps file content on disk, as
  `decode` does, and needs about the same memory as for a current artifact. Its result is unchanged.
```

**Published pages:**
- **the guides' "Memory while decoding" sections:** they become true on this path, so they change only if a line
  is untrue;
- **the rest:** read `README.md`, the six crate READMEs, the book and `brygge-ir`'s rustdoc for any line this makes
  untrue. List each, quoted with its file and line. Do not rewrite it.

## Step 6 — the request

**File `.git-exclude/review-requests/107-restamp-keeps-content.md`,** with:
- `git log --stat main..HEAD`;
- each new test's name;
- step 4's table: per repository, (a) and (b) peak and time, every `uptime` reading, the method, and (b)'s outcome
  lines beside 0.13.0's;
- step 5's list;
- `CI` and `Mutation (deep)` on the branch head, with their run ids.
