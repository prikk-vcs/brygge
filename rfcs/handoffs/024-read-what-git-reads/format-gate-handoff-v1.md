# RFC 024 — Read what Git reads: the build handoff (v1)

**For:** the dev team. **From:** the architect, 2026-12-03. **Builds:** RFC 024
(`rfcs/accepted/024-read-what-git-reads.md`), all of it, including its refinement at acceptance, for 0.13.0.

**The rules:**
- **The design is fixed by RFC 024 and here.** Build exactly this. Anything neither settles: stop and ask.
- **HANDOFF §7 and §7a govern every local run:**
  - once, through `tools/contained.sh` or `tools/contained-test.sh`;
  - no MSRV run, no cross-target clippy;
  - any run of the brygge binary goes through `contained.sh`.
- **Branch `prove/g-git-format-gate`,** cut from `main` and pushed for CI. Nothing reaches `main` before my Approved.
- **Commits:** one per step, each message stating what it holds and nothing else (review 231 R-3).
- **Background:** the measured cases are in review 239 §2. Read RFC 024 D-1 to D-7 before step 1.

## Step 1 — the gate: `crates/brygge-decode-git/src/format.rs`

**A new private module** (`mod format;` in `lib.rs`), holding:

```rust
/// What the gate learned that the decode needs later (RFC 024 D-4).
pub(crate) struct RepositoryFormat {
    /// The repository is a promisor repository (D-4's three tests).
    pub(crate) promisor: bool,
}

/// RFC 024 D-1/D-2: the decision from the `config` bytes alone. `config` is `None` when the file does not
/// exist. `promisor_pack` is whether any `objects/pack/*.promisor` file exists.
pub(crate) fn check(config: Option<&[u8]>, promisor_pack: bool) -> Result<RepositoryFormat, Error>;

/// RFC 024 D-3: reads `<git_dir>/config` (bounded), and scans `objects/pack/` for `*.promisor`, then calls `check`.
pub(crate) fn read(git_dir: &Path) -> Result<RepositoryFormat, Error>;
```

### `read`
- **The size check:**
  - `std::fs::metadata` on `<git_dir>/config`;
  - if it is over `MAX_CONFIG_PROBE_BYTES` (1 MiB, the existing constant, moved here), return
    `Error::ResourceLimit { what: "the repository's config file".into(), ceiling: "1048576 bytes".into() }`;
  - a `NotFound` error means `config = None`;
  - any other I/O error is `Error::Open` with the path and the error.
- **The read:** read the file. Then re-check the length of what was read against the same ceiling (the file can
  grow between the two). Use `File::take(MAX + 1)`, never an unbounded `read_to_end`.
- **The pack scan:** `promisor_pack` is true if any entry of `<git_dir>/objects/pack` has the extension `promisor`.
  A missing `pack` directory is `false`.

### `check`: the order is fixed
1. **`None`:** return `Ok(RepositoryFormat { promisor: promisor_pack })`. That is version 0, with no extension.
2. **Parse** with `gix::config::File::from_bytes_no_includes(bytes, meta, options)`, through gix's re-export, so no
   new dependency.
   - `meta` is `gix::config::file::Metadata::from(gix::config::Source::Local)`;
   - `options` is the default.
   - **No include and no `includeIf` is ever resolved.**
   - **A parse error** is `UnsupportedFormat { what: "config", reason: R-PARSE }`.
3. **The version:** every value of `core.repositoryFormatVersion` in a section named `core` with **no** subsection.
   Section and key names are compared case-insensitively.
   - **Each occurrence's value,** trimmed, must be exactly `0` or `1`. Otherwise it is refused:
     `UnsupportedFormat { what: format!("core.repositoryFormatVersion = {value}"), reason: R-VERSION }`.
   - **A key with no value** is refused with `what = "core.repositoryFormatVersion"` and R-VERSION.
   - **The effective version** is the last occurrence's, or 0 if there is none.
4. **Every extension occurrence,** in file order:
   - **Where they come from:** every section whose name is `extensions` (case-insensitive), and every key in it.
   - **The extension's name:** the key's name, lowercased. A section with a subsection (`[extensions "a"]`) gives
     the name `<subsection>.<key>`, lowercased, which matches no known extension, as in Git.
   - **The first refused occurrence returns.** Classify it by the table below.

| Name (lowercased) | Kind | Value | Outcome |
|---|---|---|---|
| `noop`, `preciousobjects`, `worktreeconfig` | any version | any, or none | read |
| `partialclone` | any version | any value, including empty | read; sets `promisor` |
| `partialclone` | any version | no value | refused: R-NOVALUE |
| `noop-v1`, `relativeworktrees`, `submodulepathconfig` | version 1 only | any, or none | read |
| `objectformat` | version 1 only | `sha1` (ASCII case-insensitive) | read |
| `objectformat` | version 1 only | `sha256` (ASCII case-insensitive) | `FloorRefusal`, `sha256-object-format`, with today's reason text **unchanged** |
| `objectformat` | version 1 only | anything else | refused: R-OBJECTFORMAT |
| `refstorage` | version 1 only | exactly `files` | read |
| `refstorage` | version 1 only | anything else | refused: R-REFSTORAGE |
| `objectstorage` | version 1 only | exactly `files` | read |
| `objectstorage` | version 1 only | anything else | refused: R-OBJECTSTORAGE |
| `compatobjectformat` | version 1 only | any | refused: R-COMPAT |
| anything else | unknown | any | version 1: refused, R-UNKNOWN; **version 0: skipped** |

**The rules around the table:**
- **The kind is checked before the value.**
  - A version-1-only name under an effective version of 0 is refused with R-V1-UNDER-V0, whatever its value. That
    includes `objectformat = sha256`.
- **"No value"** means the key has no `=` (gix-config's implicit value):
  - for `objectformat`, `refstorage`, `objectstorage` and `compatobjectformat`, it is refused with R-NOVALUE;
  - an empty value (`key =`) is a value, and goes through the table.
- **`what`** is `format!("extensions.{key} = {value}")`, with `key` and `value` as the file wrote them (not
  lowercased). With no value, it is `format!("extensions.{key}")`.
- **After the extensions,** `promisor` is true if any of these holds:
  - `partialclone` was read;
  - `promisor_pack` is true;
  - any section `remote "<name>"` has a `promisor` key whose value gix-config reads as boolean true. A key with no
    value is true, as in Git.
  - **A `promisor` value that is not a boolean is not an error.** It is simply not true.

### The reasons, verbatim

- **R-PARSE:** `the repository's config file cannot be parsed ({e}); Git refuses it too`. Here `{e}` is gix-config's
  error, `Display`ed.
- **R-VERSION:** `brygge reads repository format versions 0 and 1, as Git does; refused rather than misread`
- **R-V1-UNDER-V0:** `this extension needs repository format version 1, and the repository declares version 0; Git
  refuses it too`
- **R-UNKNOWN:** `an extension this build does not know; refused rather than misread (Git refuses it too)`
- **R-NOVALUE:** `this extension needs a value, and has none; Git refuses it too`
- **R-OBJECTFORMAT:** `an object format Git does not define; refused rather than misread`
- **R-COMPAT:** `an incomplete Git feature that Git documents as not for end users; refused rather than misread`
- **R-REFSTORAGE:** `the refs are not stored where brygge reads them (refs/ and packed-refs). Make a copy with \`git
  clone --mirror --ref-format=files <repository> <copy>\`, which rewrites no commit, then decode the copy`
- **R-OBJECTSTORAGE:** `the objects are not stored where brygge reads them (objects/). Make a copy with \`git clone
  --mirror --ref-format=files <repository> <copy>\`, which rewrites no commit, then decode the copy`

**Each is one line in the code** (the line breaks above are only this page's). Each lives in one `const`, used at
one site.

### Tests: `crates/brygge-decode-git/src/format/tests.rs`

**Level 1:** no `git` process and no filesystem, except the four `read` tests. One `#[test]` each, named for its row:
- **Every row of the table:**
  - at version 1;
  - and, for each version-1-only name, at version 0 (R-V1-UNDER-V0);
  - and, for an unknown name, at version 0 (read) and at version 1 (R-UNKNOWN).
- **Case:** `[Extensions]` with `RefStorage = reftable` is refused. `objectFormat = SHA1` is read.
- **A subsection:** `[extensions "refstorage"]` at version 1 gives R-UNKNOWN.
- **Two keys:**
  - `refstorage = files` then `refstorage = reftable`: refused;
  - the reverse order: refused too.
- **The version:**
  - `0`, `1` and absent: read;
  - `2`, `-1`, `0x1`, `1k`, empty, and no value: each refused with R-VERSION;
  - `1` then `0`: the effective version is 0, so a following `refstorage = files` gives R-V1-UNDER-V0.
- **No value:** each of the five names. An empty value: `partialclone =` sets `promisor`, and `objectformat =` gives
  R-OBJECTFORMAT.
- **Promisor:**
  - each of the three sources alone sets it;
  - `promisor = false` and `promisor = maybe` do not;
  - `[remote]` with no subsection does not.
- **An include is not followed:** `[include] path = /nonexistent` with nothing else is read, with no error.
- **Unparseable:** `[extensions` gives R-PARSE.
- **`read`, four tests in a temporary directory:**
  - the size ceiling, at exactly 1 MiB (read) and at 1 MiB + 1 (`ResourceLimit`);
  - a missing `config`;
  - a `.promisor` pack file.

### Mutation: `crates/brygge-decode-git/src/format/mutation.rs`

**The pattern of `crates/brygge-ir/src/lfs/mutation.rs`,** with the same constants. Add `brygge-mutate` as a
dev-dependency, exactly as `brygge-decode-hg` has it.
- **Seeds:** one config per table row, plus the real `config` files of 239 §2's repositories as `git init` and
  `git clone` write them.
- **Properties:**
  - `check` never panics;
  - `check` is deterministic: the same bytes give the same outcome, compared by `Debug` text;
  - **for every mutated `m` with `check(Some(&m), false)` `Ok`,** `check` on `m` followed by this suffix is `Err`:
    `"\n\n[core]\n\trepositoryformatversion = 1\n[extensions]\n\tbryggeunknownextension = true\n"`
    - If a counterexample appears, stop and report it with its bytes. Do not weaken the property.

## Step 2 — `open()`, the open message, and the missing object

**`open.rs`:**
- **`open` returns both the repository and its format:**
  `pub(crate) struct Opened { pub(crate) repo: gix::Repository, pub(crate) format: RepositoryFormat }`.
- **The order inside:**
  - the existing not-found check;
  - `check_repository_shape`;
  - **`format::read(&git_dir_of(path))`**;
  - `gix::open_opts`.
- **Remove** `declares_sha256_object_format`, its constant and its doc. The gate replaces it. Update the module doc's
  description of what `open` checks.
- **The open-failure message:**
  - `Error::Open(format!("cannot open Git repository at {}: {e}", …))` becomes
    `Error::Open(format!("{}: {e}", path.display()))`;
  - the variant's `Display` stays `cannot open Git repository: {m}`.

**`decode.rs`:**
- **`read_err` becomes**
  `fn read_err<E: std::error::Error + Send + Sync + 'static>(e: E) -> Error`.
  - **It walks `e` and its `source()` chain.** At the first link that downcasts to a gix not-found variant carrying
    an `oid`, it returns `Error::MissingObject { id: oid.to_string() }`. Otherwise it returns
    `Error::Read(e.to_string())`.
  - **Find every such variant** that the decoder's call sites can return, starting with `gix-object`'s `find`
    module (`existing`, `existing_object`, `existing_iter`) and gix's wrappers of them. List each type in the
    request.
  - **Never match on message text.**
  - **Any call site whose error type is not `std::error::Error + Send + Sync + 'static`:** stop and report it. Do
    not add a second mapping.
- **The one conversion, at the decode entry,** where `open::open` is called today:
  - keep `format.promisor`;
  - on the way out, map `Err(Error::MissingObject { id })` to `Err(Error::UnsupportedFormat { what: "partial
    clone".into(), reason: R-PARTIAL })` when `promisor` is true;
  - leave every other error, and every `MissingObject` from a repository that is not a promisor, unchanged;
  - **it is done in that one place, never per call site.**
- **R-PARTIAL, verbatim, one line:** `object {id}, which the history needs, is not in this repository: it is a
  partial clone, whose promisor remote may omit objects, and brygge fetches nothing. Decode a full clone of the
  original repository, made with \`git clone --mirror <url>\` and no \`--filter\``

## Step 3 — the error variants and the CLI

**`crates/brygge-decode-git/src/lib.rs`, `Error` gains:**

```rust
/// The repository declares a format this build does not read (RFC 024): refused rather than misread.
UnsupportedFormat {
    /// The declaration, as the repository's `config` wrote it (e.g. `extensions.refStorage = reftable`), or
    /// `partial clone`, or `config`.
    what: String,
    /// Why, and what the user can do.
    reason: String,
},
/// An object the history needs is not in the repository (RFC 024 D-4).
MissingObject {
    /// The missing object's id, in hex.
    id: String,
},
```

**`Display`:**
- `UnsupportedFormat`: `unsupported Git repository format '{what}': {reason}`;
- `MissingObject`: `the repository is missing object {id}, which its history needs: it is incomplete or damaged
  (\`git fsck\` names what is missing)`, on one line.

**`crates/brygge/src/commands.rs`, `map_git_error`:**
- **a new arm,** placed after `FloorRefusal`:
  `GitError::UnsupportedFormat { what, reason } => (exit::FLOOR_REFUSAL, format!("unsupported Git repository format '{what}': {reason}"))`;
- **`MissingObject`** stays in the `other` arm, so it prints `decode failed: <Display>` with exit `1`.

## Step 4 — level-2 and CLI tests

**In `crates/brygge-decode-git/src/decode/tests.rs`, with the existing `git` helper:**
- **How to write the config:** always with `git config -f <git dir>/config …`, never with `git config` inside the
  repository. Git refuses to run in a repository whose extensions it does not know.
- **The cases.** Each asserts the variant and its `what`; a "read" case asserts a successful decode.

| Test | Built as | Expected |
|---|---|---|
| `ref_storage_path_is_refused` | 239's case: a repository, plus `core.repositoryformatversion 1` and `extensions.refStorage files://<another repository's git dir>` | `UnsupportedFormat`, `what` = `extensions.refStorage = files://…` |
| `reftable_declaration_is_refused` | `core.repositoryformatversion 1`, `extensions.refStorage reftable`, set by config only (no reftable support needed from the runner's Git) | `UnsupportedFormat`, `extensions.refStorage = reftable` |
| `unknown_extension_v1_is_refused` | version 1, `extensions.bryggeTestUnknown true` | R-UNKNOWN |
| `unknown_extension_v0_is_read` | version 0, the same extension | decodes; the artifact is byte-identical to the same repository without the extension |
| `v1_extension_under_v0_is_refused` | version 0, `extensions.refStorage files` | R-V1-UNDER-V0 |
| `version_2_is_refused` | `core.repositoryformatversion 2` | R-VERSION |
| `worktree_config_is_read` | `git sparse-checkout set a` (which sets `extensions.worktreeConfig`) in a non-bare repository | decodes; byte-identical to the same history without it |
| `blobless_partial_clone_is_refused` | source with `uploadpack.allowFilter true`; `git clone --bare --filter=blob:none file://<source>` | `UnsupportedFormat`, `what` = `partial clone`, reason naming a missing object |
| `treeless_partial_clone_is_refused` | the same, with `--filter=tree:0` | the same |
| `complete_promisor_repository_is_read` | an ordinary repository, plus `remote.origin.promisor true` | decodes |
| `missing_object_without_promisor` | an ordinary repository with loose objects; delete one blob's loose file | `MissingObject` with that blob's id |

**A `file://` URL on Windows:** build it from the path with forward slashes (`file:///C:/…`). If a platform's Git
cannot make the filtered clone, stop and ask. Do not skip the test on that platform.

**`crates/brygge/tests/cli_integration.rs`:**
- `decode git` on the reftable-declaration repository: exit `20`, and stderr is exactly
  `unsupported Git repository format 'extensions.refStorage = reftable': <R-REFSTORAGE>`;
- `verify --against-source` on the refStorage-path repository, against an artifact decoded from the same repository
  before its config was changed:
  - the output contains `against-source: could not be checked`;
  - it does not contain `corresponds`;
  - the exit code is the one an INCOMPLETE `verify` gives today;
- `decode git` on a path where `gix::open` fails (a directory holding a `config` but nothing else that makes it a
  repository): stderr contains `cannot open Git repository` exactly once.

## Step 5 — the published pages, verbatim

**1. `docs/src/guide/git.md`:**
- after the ceilings list ("- a chain of more than 32 tags.") and before `## Checking an import`;
- one blank line before it.

```
brygge also refuses (exit `20`) a repository whose format it does not read. The message names the line in the
repository's `config` that declares it:
- **refs or objects stored elsewhere:** `extensions.refStorage` other than `files` (reftable refs, or refs kept at
  another path), or `extensions.objectStorage` other than `files`. Make a copy with `git clone --mirror
  --ref-format=files <repository> <copy>`, which rewrites no commit, then decode the copy;
  `verify --against-source` against the original still holds.
- **a partial clone missing an object its history needs** (a `--filter` clone): brygge fetches nothing. Decode a
  full clone, made with `git clone --mirror <url>` and no `--filter`. A partial clone that holds every object is
  read.
- **an extension this build does not know,** a repository format version other than 0 or 1, a version-1
  extension in a version-0 repository, or `extensions.compatObjectFormat`: refused rather than misread.
```

**2. `crates/brygge-decode-git/README.md`:**
- the same block, directly after the floor table and before `**What it carries:**`;
- one blank line on each side;
- with "brygge also refuses (exit `20`)" changed to "This crate also refuses (exit `20` in the `brygge` CLI)".

**3. `README.md`:**
- the sentence "Replace refs, grafts and shallow clones are among the shapes refused." becomes;
- "Replace refs, grafts and shallow clones are among the shapes refused, and so is a repository format brygge does
  not read, such as reftable refs or a partial clone missing objects.";
- rewrap the bullet to the file's width.

**4. `docs/src/development/handoffs/HANDOFF.md` §8, item 2** becomes:

```
2. **Git SHA-256 and reftable repositories** (refused as `sha256-object-format`, and as an unsupported repository
   format, RFC 024): Git 3.0 making them the defaults for new repositories, or a user asking. Git 3.0 also changes
   the built-in defaults that `encode git`'s isolated `git init` takes; brygge's own check then refuses its result,
   loudly, until this item is built.
```

**5. `CHANGELOG.md`, `[Unreleased]`, each under its heading** (create the heading if absent, in the file's order):
- **`### Security`:**

  ```
  - A Git repository whose refs are kept at another path (`extensions.refStorage = files://<path>`) was read from
    its own `refs/` directory, so brygge could import a history Git does not show, and `verify --against-source`
    would report `corresponds`. brygge now applies Git's own repository format rule before reading, and refuses
    such a repository by name (RFC 024).
  ```
- **`### Changed`:**

  ```
  - A Git repository whose format brygge does not read is refused (exit `20`), naming the line of its `config`
    that declares it, and saying what you can do: reftable refs, refs or objects kept elsewhere, an extension
    brygge does not know, a format version other than 0 or 1, and `extensions.compatObjectFormat`. Each was an
    internal error (exit `1`) or was read as if the declaration were absent. A sparse checkout's
    `extensions.worktreeConfig`, and the other extensions that change nothing brygge reads, are read as before.
  - A partial clone missing an object its history needs is refused (exit `20`) by name, where the message was an
    internal "could not be found". A missing object in any other repository is named as such (exit `1`).
  - The message when a Git repository cannot be opened no longer repeats "cannot open Git repository".
  ```
- **`### Added`:**

  ```
  - `brygge_decode_git::Error::UnsupportedFormat` and `Error::MissingObject`.
  ```

**6. Every other published line this makes untrue:**
- **where to read:** the README, the six crate READMEs, the book and the rustdoc of `brygge-decode-git`;
- **what to look for:** in particular, anything saying how a SHA-256 repository is detected, or what an open or read
  failure prints;
- **what to report:** list each line, quoted with its file and line number. Do not rewrite it.

## Step 6 — level 3

**The previous release moves to 0.12.0:**
- `tools/fixtures.sha256` pins the published 0.12.0 binary, from the attested x86_64 Linux archive, as request 103 r2
  did for 0.11.0;
- report both digests.

**Corpus equality:** every corpus entry in every mode (the 20 combinations of request 103's step 6), the 0.12.0
binary against this branch's release build.
- **Artifacts, decode reports and `verify` outputs must be byte-identical.** All four Git entries are version 0, with
  no extension and no promisor, so the gate reads them as today.
- Any difference stops the batch. Report it.

**N-2:** eza, fish-shell and tortoisehg-thg, 0.12.0 against this branch, under review 234's load rule:
- `uptime` before each run and after each leg's last;
- a reading of 16 or more means that leg is run again in full;
- both legs in one window, the median of three;
- every reading in the request.
- **The gate:** a median more than 10% worse stops the batch.

**239 §2's six repositories, rebuilt, through the release build** (they are not committed):
- quote each one's stderr and exit code;
- the refStorage-path repository's `verify --against-source` output, quoted;
- 239's `git clone --mirror --ref-format=files` step on the reftable repository, then decode and
  `verify --against-source` against the original's mirror: quote the result (`corresponds`).

## Step 7 — the request

**File `.git-exclude/review-requests/105-g-git-format-gate.md`** with:
- `git log --stat main..HEAD`;
- the gix not-found types `read_err` recognizes (step 2), each with its path in gix's source;
- every test's name;
- step 5.6's list;
- step 6's tables and quotes;
- `CI` and `Mutation (deep)` on the branch head, with their run ids.
