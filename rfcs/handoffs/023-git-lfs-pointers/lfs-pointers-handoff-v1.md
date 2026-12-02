# RFC 023 — Git LFS pointers, named: the build handoff (v1)

**For:** the dev team. **From:** the architect, 2026-12-02. **Builds:** RFC 023 (`rfcs/accepted/023-git-lfs-pointers-named.md`),
all of it, for 0.12.0.

**The rules:**
- **The design is fixed by RFC 023 and here.** Build exactly this. Anything neither settles: stop and ask.
- **HANDOFF §7 governs every local run:**
  - once, through `tools/contained.sh` or `tools/contained-test.sh`;
  - no MSRV run, no cross-target clippy;
  - any run of the brygge binary goes through `contained.sh`.
- **Batch B (`228`) comes first,** and lands on `main` before this batch's branch is cut.
- **Branch `prove/l-lfs-pointers`,** pushed for CI. Nothing reaches `main` before my Approved.

## Step M0 — the corpus candidate (facts only; I choose)

Nothing in this step is built. It only measures.

**Criteria:**
- a public Git repository;
- a stated licence, recorded in the entry as the others are (the corpus reads a repository as test input; nothing
  from it enters brygge's tree, so the owner's dependency-licence rule does not apply to it);
- **under 50 MB packed;**
- a `.gitattributes` with `filter=lfs`;
- **at least one LFS pointer at its default branch's tip,** and at least one path that held a pointer earlier but
  not at the tip;
- maintained (a commit within two years).

**Measure up to five candidates:**
- **Clone** each into a scratch directory, with `GIT_LFS_SKIP_SMUDGE=1` and no git-lfs needed. Clones are untrusted
  data: run no hook, and nothing from the repository.
- **Count, for each,** with git alone:
  - `P`: distinct paths whose blob, in any commit reachable from any branch or tag, is under 1,024 bytes and starts
    with `version https://git-lfs.github.com/spec/v1\n`;
  - `T`: the same, at the branch and tag tips;
  - the commit count, the packed size and the licence (`SPDX`).
- **Report** each candidate's URL, the commit you measured at, and these figures, in request 103.
- **Remove** the clones afterwards.

**I pick one,** and its `real.toml` entry (`pin`, `refs`, `license`, `note`) follows in my review.

## Step 1 — the grammar: `brygge_ir::lfs`

**New module, `crates/brygge-ir/src/lfs.rs`:** `pub fn is_pointer(bytes: &[u8]) -> bool`. It implements RFC 023 D-2
exactly, and in this order:
- the length test (1..=1,023);
- UTF-8;
- the line split;
- the version line;
- the key lines.

**How it must be written:**
- no allocation, no indexing by a value from the input, no `unwrap` or `expect`; slices are taken with
  `split`/`strip_prefix`/`get` only;
- `size` is parsed with checked arithmetic.

**Tests, `crates/brygge-ir/src/lfs/tests.rs`:**
- every row of RFC 023 D-7's level-1 table, by name, each a separate `#[test]`;
- the spec example, byte for byte:

  ```
  version https://git-lfs.github.com/spec/v1
  oid sha256:4d7a214614ab2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393
  size 12345
  ```

**Mutation, `crates/brygge-ir/src/lfs/mutation.rs`** (RFC 014, the pattern of `artifact/mutation.rs`, both depths),
seeded from the accepted rows. For every mutated input:
- `is_pointer` never panics;
- an input of 1,024 bytes or more, or containing `\r`, is never accepted;
- **the four decision points agree** (step 2): `is_pointer(m)` equals the store's answer after `insert` (memory
  backing), after `insert` (spilling backing), and after an artifact round trip through each of `read_from`'s
  blob paths (compact, from `write_to`; stored, from `write_to_stored_only`).

## Step 2 — deciding once, with the bytes in hand (D-3)

**`ContentStore`** (`content.rs`):
- **a new field,** `lfs_pointers: BTreeSet<BlobId>`;
- **`insert`:** on the first insert of an id (the `or_insert` and `Vacant` arms, never on a repeat), insert the id
  into the set when `is_pointer(&bytes)`;
- **`from_artifact_source` and `from_artifact_source_compact`** take the set as a new argument;
- **`pub fn is_lfs_pointer(&self, id: &BlobId) -> bool`;**
- **unchanged:** `PartialEq` (ids only; equal ids imply equal sets).

**The readers** (`artifact.rs`):
- **the in-memory reader** (`ir.content.insert(data)` at about line 551): covered by `insert`;
- **the stored reader** (`read_from_v2`, the loop at about line 966): for `len < 1024`,
  `SequentialReader::blob_body_hash` (`artifact/sequential.rs:187`) also returns the blob's bytes. It already
  reads them in one chunk, since `CHUNK` is 64 KiB. Change its return to `([u8; 32], Option<Vec<u8>>)`. The
  `Option` is `Some` only under 1,024 bytes, and is used only for `is_pointer` and then dropped;
- **the compact reader** (`read_from_v3`, the frame loop at about line 1064): `BlobBoundaryWalker` gains the same
  rule. It keeps a blob's bytes only when `table_lens[i] < 1024`, runs `is_pointer` at that blob's end, and
  `finish` returns the pointer ids beside the mismatches.
- **Never** call `ContentStore::get` for this.

## Step 3 — counting `P` and `T` (D-4), and saying it (D-5)

**`honesty.rs`:**
- **`FidelityReport`** gains `lfs_pointer_paths: u64` and `lfs_pointer_at_tips: u64`, and becomes
  `#[non_exhaustive]`. Fix every construction site the compiler names.
- **`summary`:**
  - `P` is counted in the existing per-op loop, beside `submodule_paths_ever`: a `Content::Blob` whose id
    `ir.content.is_lfs_pointer(…)`;
  - **`submodules_at_tips` becomes one walk returning both tip sets.** Rename it `tips_of(ir)`, returning a struct
    `{ submodules, lfs_pointers }`. Each atom's state is one `Rc` holding both sets. Keep the retention rule
    (`remaining`) exactly as it is. A `Content::Blob` that is a pointer inserts its path into the pointer set and
    removes it from the submodule set; a non-pointer blob, or `None`, removes the path from both; a submodule does
    the reverse.
- **The sentences, as `pub const` in `honesty.rs`** (D-5), the only copies:
  - `SUBMODULES_SENTENCE_TAIL`: `"at the branch and tag tips; their own repositories were not read, imported or
    verified"`;
  - `LFS_POINTERS_SENTENCE_TAIL`: `"at the branch and tag tips; the files they name were not read, imported or
    verified"`;
  - `pub fn submodules_sentence(p, t) -> String` and `pub fn lfs_pointers_sentence(p, t) -> String` build
    `submodules: {p} path(s) in the history, {t} ` and `Git LFS pointers: {p} path(s) in the history, {t} `, each
    followed by its tail.
- **`render_human`:** the LFS sentence on its own line, directly after the submodule line, only when `P > 0`.
- **`render_machine`:** after the submodule keys, only when `P > 0`:
  - `decode_lfs_pointers_version={LFS_POINTERS_REPORT_VERSION}` (a new `pub const`, `1`);
  - `decode.lfs_pointers.paths=P`;
  - `decode.lfs_pointers.at_tips=T`.

**`crates/brygge/src/commands.rs`, the `encode git` `wrote …` line** (about line 3600):
- build both suffixes with the two functions, `; ` before each;
- remove the comment that says the line is kept identical "by hand".

**Everywhere else the submodule sentence reaches the user,** the LFS sentence follows it. Find each site with
`grep -rn submodule_paths crates/brygge/src` and list them in the request.

## Step 4 — the CLI tests (level 2)

**In `crates/brygge/tests/`, beside the submodule tests,** build the repository in the test with `git` (as 227
measured; git-lfs not needed):
- **commit 1:** `.gitattributes` (`*.bin filter=lfs diff=lfs merge=lfs -text`), `model.bin` (the spec example), and
  `README`;
- **commit 2:** adds `old.bin`, a second pointer (a different oid);
- **commit 3:** deletes `old.bin`.
- **The ref:** `main` at commit 3.

**Assert:**
- **`decode`'s human report:** exactly `Git LFS pointers: 2 path(s) in the history, 1 at the branch and tag tips; the
  files they name were not read, imported or verified`;
- **machine output:** the three keys, with `paths=2` and `at_tips=1`;
- **`inspect`, `verify`, and `encode git`'s `wrote …` line:** the same sentence;
- **the same history with each pointer replaced by 12 bytes of other content:** no `Git LFS` and no `lfs_pointers`
  anywhere in any output;
- **`encode git`'s repository:** `model.bin`'s blob is byte-identical to the source's, which the existing check
  already proves; assert it once explicitly.

## Step 5 — the pages this makes untrue, and the words to add

**`docs/src/guide/git.md`:**
- **after "## Submodules", a section `## Git LFS pointers`**, verbatim:

  ```
  ## Git LFS pointers

  A repository using Git LFS keeps each large file outside the repository, and commits a short pointer in its
  place: a text file naming the large file by its SHA-256 and size. Git records and hashes the pointer, so brygge
  carries exactly that, and `verify --against-source` checks it. brygge never fetches or reads the large files.

  Wherever a pointer appears, every report says so:

  > `Git LFS pointers: P path(s) in the history, T at the branch and tag tips; the files they name were not read,
  > imported or verified`

  A file counts as a pointer only if its bytes are a pointer in the Git LFS specification's format; brygge does not
  read `.gitattributes` for this. `brygge encode git` writes each pointer back unchanged, so a repository it writes
  needs the large files from their original LFS store.
  ```

**Elsewhere:**
- **`docs/src/guide/git-target.md`:** one sentence where it describes what is written: "A Git LFS pointer is written
  back unchanged; the large file it names is not (see the Git guide)."
- **`docs/src/reference/machine-output.md`:** the three keys, after the submodule keys, in that page's own form.
- **`crates/brygge-decode-git/README.md`'s "What it carries"** (as batch B leaves it): add ", and a Git LFS pointer
  as the pointer it is" before the full stop of its first sentence.
- **`README.md`'s Git bullet:** after the submodule sentence, add "A Git LFS pointer is carried as the pointer; the
  file it names is not read."
- **`CHANGELOG.md` `[Unreleased]`:**
  - `### Added`: "Every report names the Git LFS pointers an import carries: `Git LFS pointers: P path(s) in the
    history, T at the branch and tag tips; the files they name were not read, imported or verified` (RFC 023). The
    artifact is unchanged.";
  - `### Breaking`: "Library only: `brygge_ir::honesty::FidelityReport` gains `lfs_pointer_paths` and
    `lfs_pointer_at_tips`, and is now `#[non_exhaustive]`, so later fields are not breaking.";
  - `### Added` (library): "`brygge_ir::lfs::is_pointer`, `ContentStore::is_lfs_pointer`, and `honesty`'s two
    sentence functions."

**Then re-read** every page batch B's §6 listed, against these entries, and list any further line made untrue. List
it; do not fix it.

**Not yours:** the threat model v0.17 and letter 009 are the architect's.

## Step 6 — the level-3 proof (after my M0 pick, on the release-candidate build)

1. **Byte identity:** every corpus entry, in every mode (224 §A's table), decoded by 0.11.0
   (`fixtures/previous-release/0.11.0/brygge`, added with its `fixtures.sha256` line) and by this build:
   - `cmp` every artifact pair: equal;
   - `cmp` every human and machine report pair: equal, unless that history holds a pointer. Then the diff is
     exactly the new lines; quote it.
2. **The LFS entry:**
   - decode, then `verify --against-source`: `corresponds`, as for every Git entry;
   - `encode git`, then the check passes;
   - `P` and `T` equal M0's figures.
3. **N-2:** `release-corpus.py`, as 224 §3, both binaries in one session, the `uptime` gate. Decode, `inspect` and
   `verify` medians must be no more than 10% worse.

## Step 7 — checks and the request

**Locally, once (§7):**
- fmt;
- native clippy;
- one contained test run of the whole workspace;
- `cargo deny`, `cargo audit`;
- the isolation check (`brygge-ir` gains no dependency);
- links, the book, `check-floor-tables.sh`.

**CI:** `CI` (all nine jobs) and `Mutation (deep)` on the branch head, with run ids, and the deep run's iterations and
time.

**Requests:**
- **103** (`103-l-lfs-pointers.md`): M0, then steps 1–5 with the diff summary, the step-4 outputs quoted, and the
  CI ids;
- **step 6** follows as `103-l-lfs-pointers-r2.md`, after my review and pick.
