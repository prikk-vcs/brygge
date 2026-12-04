# RFC 024 — Read what Git reads: the Git repository format gate (0.13.0)

**Status.** **Accepted (2026-12-03)** by the owner: "Yes. Accepted." Handoffs: `rfcs/handoffs/024-read-what-git-reads/`.
Proposed the same day by the architect.
**Refinement at acceptance (the architect, 2026-12-03, review 241):**
- D-4 needs a typed signal from deep inside the decoder, so `brygge_decode_git::Error` gains a second additive variant,
  **`MissingObject { id: String }`**. `read_err` returns it when it finds gix's not-found error in the source chain.
- **`decode` converts it once, at its entry point,** into `UnsupportedFormat { what: "partial clone", … }` when the
  repository is a promisor repository. Otherwise it is returned as is, and its message is D-4's "incomplete or
  damaged" text, with exit 1.

**Refinement at review (the architect, 2026-12-04, review 243):** D-3's parser is gix-config's event parser,
`gix::config::parse::Events::from_bytes`, the one `File::from_bytes_no_includes` itself calls. The gate walks each key's
events, so a key with no `=` is told from an empty value at every occurrence, not only the last, and every occurrence
is judged in file order. No include is resolved, and D-3's other terms are unchanged.

**Done (2026-12-04): implemented in 0.13.0.**

**The owner's decisions it rests on** (2026-12-03, review 239 §5):
- the theme ("Read what Git reads", this RFC alone, in 0.13.0);
- **the class:** these refusals are "a format this build does not read", not floor items;
- **reftable:** refused by name now. Reading it is deferred to the Git 3.0 trigger.

## Summary

- **Git's contract:**
  - `core.repositoryFormatVersion` and the `extensions.*` keys say how a repository must be read;
  - Git refuses a repository whose declaration it does not understand.
- **brygge's Git decoder does not apply it.** It scans for one value (`objectFormat = sha256`), and gix 0.87 ignores
  the rest. Mercurial's decoder applies its equivalent (`.hg/requires`, RFC 005); the Git decoder never got one.
- **Measured in 239 §2:**
  - **A false `corresponds`:**
    - **the case:** a repository with `extensions.refStorage = files://<another repository>`, a documented Git
      feature;
    - **Git** shows the other repository's single commit;
    - **brygge** imports the repository's own `refs/`, a different history of two commits;
    - **`verify --against-source`** reports `corresponds`.
  - **Internal gix messages, exit 1:**
    - reftable gives "The reference at "refs/heads" could not be instantiated";
    - a partial clone gives "An object with id … could not be found".
  - **An extension Git refuses as unknown** is read by brygge as if it were absent.
- **The change:**
  - **the gate:** before opening, brygge applies Git's own format rule;
  - **what is read:** what Git would read, exactly as today;
  - **what is refused:** what brygge cannot read as Git would. It is refused by name, with exit 20 and the command
    that makes a readable copy.
- **What does not change:**
  - the artifact, the IR contract (0.4.0), the floor and `params["floor"]`;
  - every repository with no extension, which includes every corpus repository;
  - there is no new flag and no new command.

## The one name

- **"repository format",** Git's own term. Each refusal names the key as the repository wrote it, e.g.
  `extensions.refStorage = reftable` or `core.repositoryFormatVersion = 2`. The user can find that line in their
  `config`.
- **The class** is the one Mercurial and SVN refusals already use: a format this build does not read.
- **The partial-clone case is named "partial clone",** Git's own term.

## Decisions

### D-1 — The rule is Git's own

**The source:** `setup.c` (`check_repo_format`, `handle_extension_v0`, `handle_extension`,
`verify_repository_format`), at git `566b6997dd47` (2026-11-30), and Git 2.56.1. The gate reproduces it:
- **The version:**
  - absent means 0;
  - 0 and 1 are read;
  - anything else is refused: above 1, negative, or not an integer.
- **Extension names** are compared case-insensitively, as Git's config keys are.
- **Four extensions are honoured at any version** (`handle_extension_v0`): `noop`, `preciousObjects`, `partialClone`,
  `worktreeConfig`.
- **Seven are version-1 only** (`handle_extension`): `noop-v1`, `objectFormat`, `compatObjectFormat`, `refStorage`,
  `objectStorage`, `relativeWorktrees`, `submodulePathConfig`.
- **At version 0:**
  - **a version-1-only extension is refused.** Git refuses it too: "repo version is 0, but v1-only extension
    found";
  - **an unknown extension is ignored, because Git ignores it.** Git's reading is then unaffected, so brygge's is
    too.
- **At version 1, an unknown extension is refused.** Git refuses it: "unknown repository extension found".

### D-2 — Each extension's outcome

| Extension | Outcome | Why |
|---|---|---|
| `noop`, `noop-v1` | read | it changes nothing (Git's own words) |
| `preciousObjects` | read | it only forbids deleting objects |
| `worktreeConfig` | read | it adds per-worktree config files; `git sparse-checkout` sets it, so it is common |
| `relativeWorktrees` | read | it changes how linked worktrees are recorded; a linked worktree's own `.git` file is still refused (`redirected-git-directory`) |
| `submodulePathConfig` | read | it changes where submodule repositories live, and brygge never reads them (RFC 021) |
| `partialClone` | read, then D-4 | complete objects are read exactly |
| `objectFormat = sha1` | read | the default |
| `objectFormat = sha256` | **floor**, `sha256-object-format`, unchanged | owner-ratified (RFC 004 D-A); only where it is detected moves |
| `objectFormat`, any other value | refused | Git refuses it as invalid |
| `refStorage = files` | read | the default, with no path |
| `refStorage`, any other value (`reftable`, any `<format>://<path>`) | refused | the refs are not where brygge reads |
| `objectStorage = files` | read | the default, with no path |
| `objectStorage`, any other value | refused | the objects are not where brygge reads |
| `compatObjectFormat` | refused | Git documents it as incomplete and "not designed to be enabled by end users" |
| any other, at version 1 | refused | D-1 |
| any other, at version 0 | ignored | D-1 |

**A further rule for every row:**
- **More than one occurrence of a key:** every occurrence is checked, and any refused one refuses.
  - Git keeps the last. Where the two differ, brygge refuses what Git would read. That fails closed, and no real
    repository writes a key twice.
- **A key with no value, where Git requires one, is refused,** as Git refuses it. That is `objectFormat`,
  `compatObjectFormat`, `refStorage`, `objectStorage` and `partialClone`.

### D-3 — Where the gate reads, and how

- **What it reads:** `<git dir>/config` only, where Git reads the format. A `commondir` stays refused (C-2c).
  - Git does not read the format from `config.worktree`, and neither does the gate.
- **The bound:** the size is checked before reading, at the existing 1 MiB (`MAX_CONFIG_PROBE_BYTES`). A larger
  `config` is refused as a resource ceiling (exit 20, the existing message form). Today such a file is passed to
  gix.
- **The parser:** gix-config, through gix's re-export (`gix::config::File::from_bytes_no_includes`). So:
  - there is no new dependency;
  - there is no hand-written config grammar;
  - **no `include` or `includeIf` is followed.** Git's own format check does not follow them either
    (`git_config_from_file`).
- **A `config` gix-config cannot parse is refused** (Git dies on it too).
- **A missing `config`** is version 0 with no extension, as in Git.
- **Where it runs:** in `open()`, after `check_repository_shape` and before `gix::open`.
  - It replaces `declares_sha256_object_format`, so the format is read in one place.
  - `decode git` and `verify --against-source` both pass through `open()`. So `verify` on a refused repository says
    "could not be checked" (exit 1), **never `corresponds`**.

### D-4 — Partial clones: refused where something is missing, and only there

- **A promisor repository** is one where at least one of these holds:
  - `extensions.partialClone` is set;
  - any `remote.<name>.promisor` is true (what Git 2.56.1 writes);
  - any `objects/pack/*.promisor` file exists.
- **It is read like any other repository.** If every object the history needs is present, the import is complete
  and exact.
- **When an object the history needs is absent:**
  - **the detection:** the decoder's one read-error mapping (`read_err`) finds gix's typed not-found error in the
    error's source chain. It never matches message text.
  - **In a promisor repository:** refused, with exit 20. The message names the missing object and says brygge
    fetches nothing (INV-3). It gives the step: decode a full clone of the original repository, made with
    `git clone --mirror <url>` and no `--filter`.
  - **In any other repository:** exit 1, in brygge's words: the repository is incomplete or damaged, and
    `git fsck` names what is missing.
- **Why not refuse every declared partial clone:**
  - a complete one is not an approximation;
  - Git keeps the promisor marker after the missing objects are fetched (measured: after `git fetch --refetch`, nothing
    missing, `remote.origin.promisor` still true, a `.promisor` pack present), so the user would have no way past the
    refusal.

### D-5 — Class, message and exit

- **The library:** `brygge_decode_git::Error` gains `UnsupportedFormat { what: String, reason: String }`. Its fields
  are SVN's, and the enum is already `#[non_exhaustive]`, so the change is additive. It also gains `MissingObject`
  (see the refinement above).
- **The CLI** maps it as it maps Mercurial's and SVN's, with exit `20`:
  `unsupported Git repository format '<what>': <reason>`.
  - `machine-output.md` §4's row for `20` already names "an unsupported format".
- **`what`** is the key and value as written (D-2), or `partial clone`.
- **Each reason** says why, then what the user can do. The handoff fixes the exact text.
  - **For `refStorage` and `objectStorage`** (reftable, or a path), the step is one command, verified on 239's
    repositories: `git clone --mirror --ref-format=files <repository> <copy>`, then decode the copy.
    - It rewrites no commit, so `verify --against-source` against the original's commits still holds. Measured:
      a reftable repository's import, checked against such a clone, gives `corresponds`.
    - `--ref-format=files` keeps the step right after Git 3.0 changes the default.
  - **For an unknown extension:** "refused rather than misread", the Mercurial gate's words.
- **The open-failure message** states "cannot open Git repository" once. Today it is doubled.

### D-6 — The published pages

- **`docs/src/guide/git.md` and `crates/brygge-decode-git/README.md`** each gain a section after the floor table, as
  `guide/hg.md` has: "These also exit `20`: …". It lists the refused formats and each one's step.
  - The floor tables, and the G-1 and G-2 checks, are unchanged.
- **The threat model:** C-2c gains "brygge reads what Git would read, or refuses", with this RFC.
- **HANDOFF §8 item 2** (the Git 3.0 trigger) gains two lines:
  - reading reftable joins SHA-256 there;
  - `encode git`'s isolated `git init` will take Git 3.0's built-in defaults. Then brygge's own check refuses its
    result: loud, not silent.
- **The CHANGELOG:**
  - **`### Security`:** the false `corresponds`;
  - **`### Changed`:** the newly refused repositories, each with its step;
  - **`### Added`:** the two error variants.
- **The handoff lists every published line this makes untrue** (review 227's rule).

### D-7 — The proof

- **Level 1:** the gate is a function of the `config` bytes and the promisor-pack check. Every row of D-2 is a test,
  at version 0 and at version 1, with:
  - case variants;
  - duplicates;
  - a key with no value;
  - the size ceiling;
  - a config that cannot be parsed.
- **Mutation, at both depths:** the gate reads untrusted input. It must never panic, and must stay bounded.
- **Level 2:** 239 §2's repositories, built for the test, each with its expected outcome:
  - **refused by name:**
    - the `refStorage` path;
    - reftable;
    - an unknown extension at version 1;
    - a version-1-only extension at version 0;
    - version 2;
  - **read:**
    - an unknown extension at version 0;
    - `worktreeConfig`, whose artifact is byte-identical to the same repository without it;
  - **partial clones:**
    - `--filter=blob:none`, refused as a partial clone;
    - `--filter=tree:0`, refused as a partial clone;
    - a complete promisor repository, read;
  - **missing objects:**
    - a missing object without a promisor, exit 1 in brygge's words;
    - `verify --against-source` on the `refStorage` path repository, which says "could not be checked", never
      `corresponds`.
- **Level 3:**
  - every corpus artifact and report byte-identical to 0.12.0's (all four Git entries are version 0, with no
    extension);
  - N-2 under the tightened load rule;
  - the cross-version checks.

## Security

- **The false `corresponds`** (239 §2) is closed. A repository can no longer make brygge import, and confirm, a
  history Git does not show.
- **C-2c covered the older ways to keep storage elsewhere** (alternates, `gitdir:`, `commondir`). It now also covers
  the ones Git added through `extensions.*`.
- **A future extension is refused until brygge knows it,** at version 1, as Git does.
- **The new reading is bounded, uses an existing parser, follows no include, and is mutation-tested.**

## prikk

No letter: the IR, the contract and every artifact are unchanged.

## Not in scope

- **Reading reftable,** or a ref or object store kept elsewhere: deferred to the Git 3.0 trigger (HANDOFF §8 item 2).
- **SHA-256:** the same trigger.
- **Fetching a partial clone's missing objects:** never. brygge fetches nothing (INV-3).

## Owner decisions

- **Made (2026-12-03):**
  - the theme;
  - the class (a format, not the floor);
  - reftable is refused.
- **Accepted (2026-12-03):** this RFC.
