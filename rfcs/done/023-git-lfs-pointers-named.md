# RFC 023 — Git LFS pointers, named (0.12.0, "Nothing unsaid")

**Status.** **Accepted (2026-12-02)** by the owner: "RFC 023 is accepted." Handoffs: `rfcs/handoffs/023-git-lfs-pointers/`.
Proposed the same day by the architect. The owner's decision it rests on, also made that day: Git LFS is carried and
named, not refused (review 227 §6, ruled in 228).
**Refinement at batch L (the architect, 2026-12-02, review 233):**
- **`verify` states both sentences.** D-5 listed `verify`, but `verify` printed no fidelity report, and RFC 021 never
  wired the submodule sentence to it. A reader of `corresponds` could take it to cover what was never read. So
  `verify` prints the submodule and Git LFS pointer blocks exactly as `inspect` does, from the same functions:
  - human: after its `authorship:` line;
  - machine: after `verify.authorship=unverifiable`, each block under its own version key, so `verify_version`
    stays 5.
- **`encode_git_version` becomes 3,** under `machine-output.md`'s rule that a version is bumped whenever a key is
  added. The sidecar gains `encode_git.lfs_pointers.*`; 0.10.0 had added `encode_git.submodules.*` without a bump.
- **D-2.5's "at most once" includes `version`:** a later line whose key is `version` is refused.

**Done (2026-12-03): implemented in 0.12.0.**

## Summary

- **The gap today:** a Git repository using Git LFS stores, for each large file, a short **pointer**. The pointer is
  a text file naming the large file by its SHA-256 and size. The large file itself lives in a separate LFS store,
  outside the repository.
  - **What brygge does:** it carries the pointer exactly, which is right: it is what Git records and hashes.
  - **What it fails to say:** that the file it names was never there. Measured in 227: a 12,345-byte file is
    reported as `preserved: … 175 content byte(s)` and `dropped (recorded loss): nothing`.
- **The change:** every report names the Git LFS pointers it carries, in the words and places RFC 021 uses for
  submodules: the files they name were not read, imported or verified.
- **What does not change:**
  - the artifact, the IR contract (0.4.0) and the floor;
  - every report of a history holding no pointer;
  - there is no new flag and no new command.

## The one name

**Git LFS pointer**, everywhere: the report sentence, the machine keys (`lfs_pointers`), the API, the guides and the
CHANGELOG. It is the Git LFS specification's own term. "Large file" alone is not used, since brygge never sees one.

## Decisions

### D-1 — Carried unchanged (the owner, 2026-12-02)

- **A pointer stays an ordinary blob,** carried byte for byte. `verify --against-source` checks it as it checks every
  blob, and `encode git` writes it back unchanged.
- **The large file is never fetched or read:** no network (INV-3), and no filter run (INV-2).
- **Mercurial's `lfs` and `largefiles` stay refused.** Mercurial's node hashes the real file, which the repository
  does not hold (`REVIDX_EXTSTORED`). Carrying the stored text would carry text the node does not hash. Git's blob id
  hashes the pointer itself, so carrying it is faithful.

### D-2 — What a Git LFS pointer is: the format alone, strictly

**A blob is a Git LFS pointer if, and only if, all of these hold** (git-lfs `docs/spec.md`, v1):
1. **Size and encoding:**
   - it is 1 to 1,023 bytes long (the spec: "less than 1024 bytes");
   - it is valid UTF-8.
2. **Lines:**
   - it is a sequence of lines, each ending in exactly one `\n`;
   - there is no `\r` anywhere, and no empty line;
   - the last byte is `\n`.
3. **The first line** is exactly `version https://git-lfs.github.com/spec/v1` or
   `version https://hawser.github.com/spec/v1` (the spec's legacy value, which git-lfs still reads). The comparison
   is plain bytes.
4. **Every later line** is `<key> <value>`:
   - `key` matches `[a-z0-9.-]+`;
   - exactly one space separates it from the value;
   - `value` is non-empty, and contains no `\r` or `\n`.
5. **Order:** the keys after `version` are in strictly ascending byte order, so a key appears at most once.
6. **The keys `oid` and `size` are present:**
   - `oid` is `sha256:` followed by exactly 64 characters of `[0-9a-f]`;
   - `size` is `0`, or a digit `1`–`9` followed by digits, and fits in a `u64`.
7. **Other keys** (the spec's extension lines) are allowed. The spec requires tools to preserve them.

**Not a pointer:** anything else, including the empty blob. The spec calls an empty file "the pointer for an empty
file", but nothing about it is held elsewhere.

**Why the format alone, and not `.gitattributes`:**
- The sentence states a fact about the bytes. A blob in this format names a file that brygge did not read, whatever
  the attributes say.
- Evaluating attributes would be a second parser of untrusted input (per-directory files, patterns, macros), for no
  truer statement.

**Why strict:**
- **A false negative** (a pointer not named) is the silence this RFC removes, so the grammar follows the
  specification exactly.
- **A false positive** is impossible by construction: a blob that passes is, byte for byte, a pointer.

### D-3 — Where it is decided: once per distinct blob, when its bytes are already in hand

- **The content store decides it at the one moment it already holds the bytes:**
  - `ContentStore::insert`, when decoding or building;
  - the reader's verifying pass, which hashes every blob once (RFC 015 D-4), for `inspect`, `verify`, `transform` and
    `encode git`.
- **No blob is ever read again for this.**
  - The check is a length test first: 1,023 bytes or more, or under the shortest possible pointer, is not a pointer.
    Only then is the grammar run.
  - The store keeps the set of pointer ids. It is small: one 32-byte id per pointer.
- **So `honesty::summary(&Ir)` stays a pure, infallible function of the IR.** It asks the store
  `is_lfs_pointer(&BlobId)`.
- **Every artifact brygge has ever written is covered,** because the decision is made from the objects on every
  read (FS-02).

### D-4 — What is counted

**`P` and `T`, exactly as RFC 021 D-4 counts submodules:**
- **`P`:** distinct paths that ever held a Git LFS pointer, anywhere in the history;
- **`T`:** distinct paths holding one at any ref's own target.

**The walk to the tips** is the submodule walk, extended to track both kinds in the same pass. It is never a second
pass over the history.

### D-5 — What is said, and where

**Human, directly after the submodule sentence wherever that appears** (`decode`, `inspect`, `verify`, and `encode
git`'s `wrote …` line), and absent when `P` is 0:

```
Git LFS pointers: P path(s) in the history, T at the branch and tag tips; the files they name were not read, imported or verified
```

**Machine, absent when `P` is 0,** following the submodule keys:

```
decode_lfs_pointers_version=1
decode.lfs_pointers.paths=P
decode.lfs_pointers.at_tips=T
```

- **`REPORT_VERSION` stays 3:** a history without pointers prints exactly what it does today.
- **The new keys carry their own version,** as `decode_submodules_version` does.
- **`encode git`'s sentence is built from the same constant** as the report's, not kept equal by hand. This replaces
  the comment at `commands.rs` that says the submodule line is "kept byte-identical to it by hand": both sentences
  move to constants in `brygge_ir::honesty`.

### D-6 — The library API

**Breaking, for the library only, once:**
- `FidelityReport` gains `lfs_pointer_paths` and `lfs_pointer_at_tips`, and becomes `#[non_exhaustive]`.
- **Why:** adding a public field to an exhaustive struct is breaking. 0.10.0 did so for the submodule fields without
  saying so. `#[non_exhaustive]` makes every later addition non-breaking, so this is the last such break.
- **The CHANGELOG** states it under `### Breaking`.

**Additive:**
- `ContentStore::is_lfs_pointer(&BlobId) -> bool`;
- `brygge_ir::lfs::is_pointer(&[u8]) -> bool`, the D-2 grammar, public so that an encoder applies the same rule.

### D-7 — The proof

**Level 1, the grammar, as a table:**
- **Accepted:**
  - the spec's example;
  - the hawser version;
  - an extension key before `oid`, and one after `size`;
  - 1,023 bytes;
  - `size 0`.
- **Refused:**
  - empty;
  - 1,024 bytes;
  - `\r\n`;
  - a missing final `\n`;
  - an empty line;
  - two spaces;
  - an uppercase key;
  - unsorted or duplicate keys;
  - a missing `oid` or `size`;
  - uppercase hex;
  - 63 or 65 hex characters;
  - `sha1:`;
  - `size 01`;
  - a `size` over `u64`;
  - non-UTF-8;
  - any other version line.
- **The mutation suite (RFC 014)** gains the grammar at both depths. It is a new parser of untrusted bytes.

**Level 2, the CLI, on a repository the test builds** (as 227 measured: `.gitattributes`, a pointer, and a plain
file; no git-lfs needed):
- `decode`, `inspect`, `verify` and `encode git` each print the sentence and the machine keys, with `P` and `T`
  correct;
- the tips walk is shown on a pointer removed before the tip (`P` 1, `T` 0).
- **The same repository with the pointer replaced by its content** prints neither.

**Level 3, the real corpus:**
- **Artifacts:** every entry, in every mode, is `cmp`-equal to 0.11.0's.
- **Reports:** every report is byte-identical, unless the history holds a pointer. A report that changes is listed,
  and must change only by the new lines.
- **One public Git LFS repository is added to the corpus,** chosen by the architect in the measurement handoff. It is
  decoded, verified against its source and encoded to Git; `T` is checked against `git lfs ls-files` at its tips,
  run by the architect.
- **N-2:** decode, `inspect` and `verify` medians no more than 10% worse than 0.11.0's.

## Security

- **New untrusted input:** the grammar reads blob bytes, but only blobs under 1,024 bytes. It is bounded by
  construction and allocates nothing.
- **No new process, dependency, network access or `unsafe`.**
- **The threat model,** v0.17:
  - C-1 gains the statement;
  - C-2d gains the bound;
  - the stale RFC 010 line is corrected (227 §3).

## prikk

- **Letter 009,** before release, with the owner's authorization. It informs, and asks nothing:
  - an artifact may hold Git LFS pointers;
  - they are ordinary blobs, and every report names them;
  - the files they name are not in the artifact.
- **brygge's prikk encoder (B1)** will carry them as content, with the statement, unless prikk decides otherwise.

## Not in scope

- reading `.gitattributes`;
- ever fetching an LFS object;
- Mercurial changes;
- a flag to hide the sentence;
- naming other kinds of content held elsewhere, each of which is already refused by name.

## Owner decisions

- **Made 2026-12-02:** carry and name (D-1).
- **None open.**
