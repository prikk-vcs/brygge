# Changelog

All notable changes to brygge are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow the `0.y` rule of
`ROADMAP.md`: until 1.0, a minor release may make breaking changes, and they are marked **Breaking**. The
IR contract has its own version, carried in every artifact (`docs/src/reference/ir-artifact-format.md`).
Every handoff adds its own entry in its own commit.

## [Unreleased]

## [0.14.1] — 2026-12-20

**Installs without a warning.** `cargo install --locked brygge` printed three warnings that `serde`
1.0.229 and its two companion crates are yanked: their authors withdrew that version on 2026-12-08, for how
older Rust versions resolve it, not for security. brygge never builds serde, so no binary was affected. The
lockfile now names 1.0.230, and nothing else changes. Artifacts are unchanged, and the IR contract stays
0.4.0. Install with `cargo install --locked brygge`, or download a binary from the GitHub release.

The detailed changes that made up 0.14.1 follow.

### Fixed

- **`cargo install --locked brygge` warned that `serde`, `serde_core` and `serde_derive` 1.0.229 are yanked**
  (every release up to 0.14.0, since their authors withdrew that version on 2026-12-08, for how older Rust
  versions resolve it, not for security): brygge never builds them, so no binary was affected. The lockfile now
  names 1.0.230.

## [0.14.0] — 2026-12-20

**The same bytes, sooner.** brygge is faster where it spent its time, and every result is unchanged. From
0.13.2 to 0.14.0, on the measured repositories: `decode git` on fish-shell, 49.4 s to 34.2 s; `decode hg` on
tortoisehg-thg, 71.1 s to 47.8 s; `verify` on fish-shell, 9.2 s to 2.5 s. `decode hg` keeps the last revision it
rebuilt, as Mercurial does. `verify`, `decode git`'s file reads and the artifact writer work on up to 8
threads through one pattern that hands every result back in order, so every artifact, report and refusal is
byte-identical to 0.13.2's, proven at the same version stamp. Each stage's added memory is a stated constant,
given in the entries below. It also fixes `encode git --out` with a relative path, which 0.13.2 broke.
Artifacts are unchanged, and the IR contract stays 0.4.0. Install with
`cargo install --locked brygge`, or download a binary from the GitHub release.

The detailed changes that made up 0.14.0 follow.

### Changed

- **`verify` is faster, and so is every command that reads an artifact** (RFC 025 D-3): the artifact's frames
  are inflated and checked on up to 8 threads (fish-shell's `verify`: 9.2 s to 2.5 s). At most 24 MiB of frames
  are in flight, however large the artifact; the measured peak grew by 15 to 26 MiB. The whole artifact's digest
  is still computed in order. Every result is unchanged.

- **`decode hg` is faster** (RFC 025 D-4): it keeps the last changelog and manifest revision it rebuilt, as
  Mercurial itself does, instead of rebuilding each from its full delta chain every time, and reuses the parent
  changeset it has just read (tortoisehg-thg: 69.7 s to 49.0 s). Every result is unchanged.

- **`decode git` is faster** (RFC 025 D-5): it reads file contents on up to 8 threads while it walks the next
  commits' trees, and still adds every file and commit in order (fish-shell: 50.7 s to 37.0 s). At most 48 MiB
  of file contents are in flight, and each of the up to 8 readers keeps a 6 MiB cache of its own, however large
  the repository; the measured peak grew by 45 to 55 MiB on jq and eza, and by 124 MiB on fish-shell. Every
  result is unchanged.

### Fixed

- **`encode git --out` with a relative path failed** (0.13.2): `git` was given the repository's relative path
  while already running inside it, so it looked in the wrong place, and `encode git` stopped with
  `fatal: Invalid path …` and wrote nothing. An absolute `--out` worked, and no result was ever wrong. brygge now
  gives `git` the absolute path.

## [0.13.2] — 2026-12-07

**encode git writes what brygge decided.** `encode git` took the shape of the repository it writes from the
installed Git's own defaults, and found that repository from its working directory. Git 3.0, announced but not
yet dated, changes those defaults, and every `encode git` would then have failed. brygge now names the
repository on every `git` call and writes SHA-1 with `files` refs itself, as it always meant to. On today's Git
every result is unchanged. Artifacts are unchanged, and the IR contract stays 0.4.0. Install with
`cargo install --locked brygge`, or download a binary from the GitHub release.

The detailed changes that made up 0.13.2 follow.

### Fixed

- `encode git` left the repository it writes to the installed Git's own defaults, and found that repository
  from its working directory. Git 3.0's announced defaults (SHA-256 objects, reftable refs, and
  `safe.bareRepository=explicit`) would have made every `encode git` fail, with only Git's exit code to say
  why. It now names the repository on every `git` call and writes SHA-1 with `files` refs, as RFC 019 decided,
  whatever the installed Git's defaults; `verify --against-target` names the repository it reads the same
  way. Results on today's Git are unchanged. A `HEAD` that Git cannot read is now reported as what Git said,
  never as an unborn `HEAD`.

## [0.13.1] — 2026-12-06

**The same memory for older artifacts.** `verify --against-source` on an artifact made by an earlier brygge
version held the content of every file in memory while it compared, so on a large repository the check could
be stopped for lack of memory. After any release, that is every artifact you already have. This was so since
0.7.0. The check now keeps file content on disk, as `decode` does, and needs about the same memory as for an
artifact made by this version. Its result is unchanged. Artifacts are unchanged, and the IR contract stays
0.4.0. Install with `cargo install --locked brygge`, or download a binary from the GitHub release.

The detailed changes that made up 0.13.1 follow.

### Fixed

- `verify --against-source` on an artifact written by an earlier brygge version held the content of every file in
  memory while it compared, where the same check on a current artifact keeps it on disk. This was so since 0.7.0.
  Measured with 0.13.0: about 1.8 GB for tortoisehg-thg, against about 0.2 GB for a current artifact, and more
  than 8 GiB for fish-shell, where the check was stopped. Such a check now keeps file content on disk, as
  `decode` does, and needs about the same memory as for a current artifact. Its result is unchanged.

## [0.13.0] — 2026-12-04

**Read what Git reads.** brygge now reads a Git repository only as Git itself would, or refuses it by name. A
Git repository can declare in its `config` that its refs are kept at another path. brygge read the repository's
own `refs/` instead, so it could import a history Git does not show, and `verify --against-source` would report
`corresponds`. This is fixed, and stated under Security. brygge now applies Git's own repository format rule
before it reads anything: reftable refs, refs or objects kept elsewhere, an extension brygge does not know, and a
partial clone missing objects are each refused (exit `20`), with what you can do. Before, each was an internal
error or was read as if the declaration were absent. Sparse checkouts, and the other extensions that change
nothing brygge reads, are read as before. Artifacts are unchanged, and the IR contract stays 0.4.0. Install with
`cargo install --locked brygge`, or download a binary from the GitHub release.

The detailed changes that made up 0.13.0 follow.

### Security

- A Git repository whose refs are kept at another path (`extensions.refStorage = files://<path>`) was read from
  its own `refs/` directory, so brygge could import a history Git does not show, and `verify --against-source`
  would report `corresponds`. brygge now applies Git's own repository format rule before reading, and refuses
  such a repository by name (RFC 024).

### Changed

- A Git repository whose format brygge does not read is refused (exit `20`), naming the line of its `config`
  that declares it, and saying what you can do: reftable refs, refs or objects kept elsewhere, an extension
  brygge does not know, a format version other than 0 or 1, and `extensions.compatObjectFormat`. Each was an
  internal error (exit `1`) or was read as if the declaration were absent. A sparse checkout's
  `extensions.worktreeConfig`, and the other extensions that change nothing brygge reads, are read as before.
- A partial clone missing an object its history needs is refused (exit `20`) by name, where the message was an
  internal "could not be found". A missing object in any other repository is named as such (exit `1`).
- The message when a Git repository cannot be opened no longer repeats "cannot open Git repository".

### Added

- `brygge_decode_git::Error::UnsupportedFormat` and `Error::MissingObject`.

## [0.12.0] — 2026-12-03

**Nothing unsaid.** brygge now says plainly what it carried but did not read. A Git repository using Git LFS
stores a short pointer in place of each large file. brygge has always carried that pointer exactly, as Git
records it, but its reports counted it as preserved content. Every report now names the Git LFS pointers it
carries, and says the files they name were not read, imported or verified. `verify` now says this too, and the
same for submodules, so that `corresponds` is never read as covering them. The published pages (the README,
each crate's page and the guides) were re-read against every release and corrected, and each decoder's table
of refused shapes is now checked against the code. Artifacts are unchanged, and the IR contract stays 0.4.0.
Two changes are breaking, for library users and machine-output consumers only. Install with `cargo install
--locked brygge`, or download a binary from the GitHub release.

The detailed changes that made up 0.12.0 follow.

### Added

- Every report names the Git LFS pointers an import carries: `Git LFS pointers: P path(s) in the
  history, T at the branch and tag tips; the files they name were not read, imported or verified` (RFC
  023). The artifact is unchanged.
- `brygge_ir::lfs::is_pointer`, `ContentStore::is_lfs_pointer`, and `honesty`'s two sentence functions.

### Changed

- `verify` now states, when the history holds them, the submodule and Git LFS pointer sentences that `decode` and
  `inspect` state, and in machine output the same versioned blocks. Since 0.10.0 it did not state the submodule
  sentence, so a reader of `corresponds` could take it to cover the submodules' own repositories.

### Fixed

- Published pages that had stopped being true are corrected:
  - the README and the `brygge-decode-git` page listed submodules as refused (carried since 0.10.0);
  - the `brygge` page described encoding as plugins only (`encode git` is built in since 0.8.0);
  - the `brygge-ir` page and the book named contract 0.2.0 or 0.3.0 (0.4.0 since 0.10.0);
  - the `brygge-decode-cvs` page omitted the `reconstruct-refs-trunk-collision` refusal (since 0.8.0).

  Each decoder's table of refused shapes, in its crate page and in its guide, is now checked against the code
  in CI.

### Breaking

- Library only: `brygge_ir::honesty::FidelityReport` gains `lfs_pointer_paths` and `lfs_pointer_at_tips`,
  and is now `#[non_exhaustive]`, so later fields are not breaking.
- Machine output: `encode_git_version` is 3. `encode git`'s sidecar report gains `encode_git.lfs_pointers.paths`
  and `encode_git.lfs_pointers.at_tips`. 0.10.0 added `encode_git.submodules.*` without bumping it; this bump
  covers both.

## [0.11.0] — 2026-12-01

**Long runs.** A long `decode`, `encode git`, `transform` or `verify --against-source` can now be stopped
cleanly: after Ctrl-C, `kill -9` or the out-of-memory killer, none of brygge's temporary files are left behind,
and one sentence says what was removed. A stop that ends every brygge process at once, such as a power loss, is
named by the next run in the same directory, never deleted. When stderr is a terminal, a progress line shows
how far each long phase has come, and `decode` notes each kind of loss as it first meets it. The final report
is unchanged, and remains the authority. Nothing that reads brygge's output changes: artifacts, reports, machine
output and exit codes are as in 0.10.0, and the IR contract stays 0.4.0. Install with `cargo install --locked
brygge`, or download a binary from the GitHub release.

The detailed changes that made up 0.11.0 follow.

### Added

- A clean stop for `decode`, `encode git`, `transform` and `verify --against-source`: however brygge ends, its
  temporary files and `encode git`'s partial repository are removed, and one sentence on stderr says what was
  removed and what was not. A stop that no program can catch is named on the next run in that directory, and
  never deleted (RFC 022 D-1 to D-4).
- A progress line on stderr, only when stderr is a terminal: decoding, writing the artifact, `encode git`'s
  import and its check, `transform`'s check, and `verify --against-source`'s re-decode (D-5).
- `decode` notes each kind of loss once, as it first meets it: `note: loss boundary: <label> (details in the
  final report)` (D-6a).
- Library API, additive: `brygge_ir::progress` (`Event`, `Tick`, `Phase`, `Sink`), also re-exported at the
  crate root; `IrBuilder::set_progress`, `progress` and `note_loss`; `decode_with_progress` in each decoder
  crate; `brygge_ir::transform::check_with_progress`. Every existing function is unchanged.

### Changed

- Each of those four commands starts one helper process, its watchdog, which ends with brygge. It is an
  internal entry, not a command, and refuses to run on its own.
- The exit status of a stopped run is documented: the operating system's own (130 after Ctrl-C and 143 after
  SIGTERM on Unix). `40` stays reserved and unused (D-7).

## [0.10.0] — 2026-11-27

**Git submodules.** brygge now decodes Git repositories that contain submodules, which it refused until
this release. Each submodule is carried as exactly what Git records, its path and the commit it pins in
another repository, and its own repository is never read, imported or verified: every report says so
wherever a submodule appears. `brygge encode git` writes each one back as a submodule, and checks it
against the artifact. Artifacts are now written as IR contract 0.4.0, which brygge 0.9.0 and earlier
cannot read. Every existing atom keeps its id, and this build still reads 0.2.0 and 0.3.0 artifacts.
Install with `cargo install --locked brygge`, or download a binary from the GitHub release.

The detailed changes that made up 0.10.0 follow.

### Added

- Git repositories with submodules decode: each submodule is carried as a pinned reference (its path
  and the commit it pins), and its own repository is never read, imported or verified. `encode git`
  writes it back as a submodule (RFC 021).

### Changed

- The Git floor no longer refuses `submodule`.

### Breaking

- Artifacts are written as IR contract 0.4.0 (RFC 021): an entry's content is a blob or a submodule.
  brygge 0.9.0 and earlier cannot read them; this build reads 0.2.0, 0.3.0 and 0.4.0.
- `brygge_ir::PathOp`'s `blob` and `mode` move into `content: Content`, which is `Content::Blob { blob,
  mode }` or `Content::Submodule { commit }`. A match on `PathOp::Add { blob, mode, .. }` becomes
  `PathOp::Add { content: Content::Blob { blob, mode }, .. }`, with the `Submodule` case handled
  explicitly — every encoder and transform plugin must decide how to handle one.
- New machine-output keys: `decode_submodules_version=1` governs `decode.submodules.paths` and
  `decode.submodules.at_tips` (also printed by `inspect`); `atom.N.submodule_ops` is new under
  `inspect --atoms`; `encode_git.submodules.paths` and `encode_git.submodules.at_tips` are new under
  the unchanged `encode_git_version=2`.

## [0.9.0] — 2026-11-26

**Subversion at real size and shape.** brygge's Subversion decoder now shares unchanged directories
between revisions, so a branch or tag copy costs almost nothing: memory follows the size of the history,
not the number of tags times the number of files. On codeblocks (6,221 revisions), a decode is 9.5× to
25.5× faster and needs about a quarter of the memory, and a history with thousands of tags now decodes,
where 0.8.1 refused it. The new options `--layout-trunk`, `--layout-branches` and `--layout-tags` set the
Subversion layout, each changing only its own directory, and `--layout-trunk .` decodes a repository with
no trunk/branches/tags layout as one line, so it too can be encoded to Git. Every existing artifact is
byte-identical. Install with `cargo install --locked brygge`, or download a binary from the GitHub
release.

The detailed changes that made up 0.9.0 follow.

### Added

- `decode svn --layout-trunk`, `--layout-branches` and `--layout-tags` set the Subversion layout for
  `--reconstruct-refs` and `--branch-lines`, each changing only its own container. `--layout-trunk .`
  decodes a repository with no layout as one line, so it can be encoded to Git (RFC 020).

### Changed

- The Subversion decoder shares unchanged directories between revisions: a branch or tag copy no longer
  copies the tree, so memory follows the size of the history, not the number of tags times the number of
  files. Every artifact is byte-identical.

### Breaking

- The ceiling `max_retained_entries` is replaced by `max_tree_nodes` (its message and exit code are as
  before).
- `decode svn --reconstruct-refs`/`--branch-lines`'s machine output gains a new, independently-versioned
  section: `decode_svn_layout_version=1`, `decode.svn.layout.trunk`, `.branches` and `.tags` (the last two
  absent for the whole-repository form). Absent from every other decode, which is unchanged.

## [0.8.1] — 2026-11-25

**A security patch: decoding is bounded against amplifying inputs.** A small Git repository whose trees reuse
one subtree, or a small Subversion dump with many directory copies, could make `decode` use memory out of all
proportion to its size: about 4 GB from a 0.5 MB dump. The fault was present since 0.1.0, and affects
availability only: never a wrong or a corrupt result. 0.8.1 refuses such inputs with a resource limit
(exit 20), through four declared ceilings. Real repositories are unaffected: the whole test corpus decodes
byte-identically to 0.8.0. Install with `cargo install --locked brygge`, or download a binary from the GitHub
release.

The detailed changes that made up 0.8.1 follow.

### Security

- Decoding is bounded against amplifying inputs. A small Git repository whose trees reuse one subtree,
  or a small Subversion dump with many directory copies, could make `decode` use memory out of all
  proportion to its size (about 4 GB from a 0.5 MB dump), present since 0.1.0. Such inputs are now
  refused with a resource limit (exit 20). Real repositories are unaffected: the whole test corpus
  decodes byte-identically.

## [0.8.0] — 2026-11-24

**Git as a target.** brygge now writes Git repositories. `brygge encode git` turns an artifact into a new bare
Git repository, and before handing it over, decodes the result with brygge's own Git decoder and checks every
commit against the artifact. Every commit names brygge, its source and the artifact in `Brygge-` trailers, so
the result never reads as the source's own history. For Subversion, `decode svn --branch-lines` gives each
branch and tag its own line of history with its own files; for CVS, `--reconstruct-refs` now includes the
main line as the branch `trunk`; and `brygge transform authors` maps Subversion and CVS user names to Git
identities. This release also fixes two released faults: a Subversion revision that copied a directory and
restated files inside it wrote an artifact that its own `verify` rejected, and a transform that changed a
copied-from commit was refused. Install with `cargo install --locked brygge`, or download a binary from the
GitHub release.

The detailed changes that made up 0.8.0 follow.

### Added

- `brygge encode git`: a supported encoder that writes a new bare Git repository from an artifact, every
  commit labelled with `Brygge-` trailers (RFC 019).
- `encode git` checks its result against the artifact before writing it, and `verify --against-target
  git` checks a kept repository the same way (RFC 019).
- `brygge transform authors`: a built-in transform that maps source identities to Git identities from a
  map file, recorded as a transform step, and `brygge inspect --authors`, which writes the starting map
  (RFC 019).
- `decode svn --branch-lines`: each branch and tag becomes its own line of history, with its own files
  at the root of its tree, as a marked derivation. Deleted branches keep their history under
  `refs/brygge/other/` in Git (RFC 019 Amendment A).

### Fixed

- `brygge_ir::transform::Edit` (0.7.0 and 0.7.1): a transform that changed an atom with a later copy from
  it was refused at `finish`, with "copy … names from_atom … which was not already added". Nothing wrong
  was ever written; such a transform now succeeds.
- `brygge_ir`'s builder refuses a repeated copy record, so an artifact its reader would reject can no
  longer be written.
- `decode svn`: a revision that copied a directory and also restated files inside it as copies wrote an
  artifact that its own `verify` rejected (`internal: fail`). Such a repository now decodes and
  verifies; decode it again. A file replaced inside a copied directory no longer also claims the
  directory's copy.

### Changed

- CVS: with `--reconstruct-refs`, the main line is a derived branch ref, `trunk`, so every reconstructed
  changeset is reachable from a ref. An artifact that an earlier brygge decoded with `--reconstruct-refs`
  now verifies as `not-checked` against its source, because a re-decode carries the new ref. Decode again
  to verify it. A change to a decoder's floor no longer stops an earlier artifact from verifying against
  its source.
- `decode svn --branch-lines` on a repository with no `trunk`/`branches`/`tags` layout at all now refuses
  (exit 20), instead of silently writing an artifact with no atoms. Decode without `--branch-lines`
  instead; the whole-tree result is still faithful (RFC 019 Amendment A).

### Breaking

- `examples/encode-git` is removed, and a `brygge-encode-git` plugin is no longer run: `git` is now a
  reserved, built-in `encode` target (RFC 019).
- `authors` is now a reserved, built-in `transform` target: a `brygge-transform-authors` plugin on
  `PATH` is no longer run and is shown as shadowed by `transform --list` (RFC 019). `examples/transform-authors`
  stays the plugin reference example, under its own name.
- `brygge_decode_git::Options` has a new field, `carry_extra_namespaces`. Build it with
  `..Options::default()`.

### Security

- `faster-hex` 0.10.1, for RUSTSEC-2026-0306 (an informational, unsound-class advisory, reached only
  through `gix-hash`).

## [0.7.1] — 2026-11-21

**A patch for Rust 1.100 and the AUR.** Rust 1.100 changed where cargo writes test executables, and brygge's
plugin tests stopped finding the binaries they run. The `brygge` AUR package runs those tests when it builds, so
installing `brygge` 0.7.0-1 from the AUR fails on Rust 1.100. 0.7.1 fixes the tests, and its AUR packages
(0.7.1-1) build again. `brygge-bin`'s package metadata now names the aarch64 binary for aarch64. The binary that
package installed was always the right one. brygge's behaviour, its artifacts and its output are unchanged.
Install with `cargo install --locked brygge`, or download a binary from the GitHub release.

The detailed changes that made up 0.7.1 follow.

### Fixed

- **The plugin integration tests failed to find their sibling binaries on Rust 1.100,** which moved cargo's test
  executable layout and removed the `deps/` folder they were found by stepping past. They now derive the binary
  directory from `CARGO_BIN_EXE_brygge`'s own parent, which cargo guarantees regardless of version.
- **`brygge-bin`'s published `.SRCINFO` named the x86_64 tarball on its `source_aarch64` line,** because `$CARCH`
  in a per-architecture source array is always evaluated on the x86_64 runner that renders it. Both lines now
  name their architecture literally. The binary a build actually installed was always the right one; only the
  metadata a tool reading `.SRCINFO` without building would see was wrong.
- **The AUR build container could not reach the `.SRCINFO` check that catches the issue above,** because the
  workflows mounted only one script file into it. They now mount the whole `tools/` directory read-only, so a
  sibling script is always reachable.

### Changed

- **The AUR and crates.io package descriptions** follow the README's new opening: what brygge carries, and
  between what systems.
- **`homepage` is removed from every crate's metadata** (redundant with `repository`, which Rust 1.100 now
  warns about).
- **The README, the book and `HANDOFF.md` open with brygge's two halves, decode and encode,** rather than
  decode alone.
- **`rustix` 1.1.6** (RUSTSEC-2026-0486, unsound extended-attribute functions). Neither brygge nor its
  dependencies call them, so brygge was not affected.

## [0.7.0] — 2026-10-30

**Contract 0.3.0: compact artifacts, and transforms that record themselves.** Artifacts are compressed, and
4.6× to 7.5× smaller on the measured repositories. Their digest is taken over the uncompressed content, so it
does not depend on how they were compressed. `brygge transform <name>` runs an external transform plugin (for
example an author mapping) and checks its output against its input: every change marked, every removal
recorded, nothing invented. If any check fails, nothing is written. `verify --against-source` traces a
transformed artifact back to its source. brygge still reads artifacts of contract 0.2.0. **Breaking:** brygge
0.6.0 and earlier cannot read the new artifacts, and `brygge-ir`'s API changes (below). Install with `cargo
install --locked brygge`, or download a binary from the GitHub release.

The detailed changes that made up 0.7.0 follow.

### Added

- `brygge_ir::artifact::store_order`: the blob order that reads each compressed frame once.
- IR contract 0.3.0 can record transforms (programs that turn one artifact into another): a
  chain of records, each citing the digest of the artifact it read; a `Transformed` status that keeps the
  status before it; and a `Transform` loss. `inspect` shows the chain; `verify --against-source` checks its
  root against the source (`root-corresponds`). brygge itself writes no transformed artifact yet (RFC 018).
- `brygge_ir::artifact::digest_of`: an IR's digest, without writing it.
- `brygge transform <name> <artifact> --out <file>`: runs an external transform plugin,
  `brygge-transform-<name>`, found on `PATH` only. brygge verifies the input artifact first, refuses one
  with two atoms sharing the same source identity, and checks the plugin's own output for honesty
  (`brygge_ir::transform::check`) before accepting it — any failure leaves `--out` untouched. `brygge
  transform --list` shows the plugins found (RFC 018 D-6).
- `brygge_ir::transform`: `check`, the honesty rule an output must pass to be accepted as a
  transform of an input (every change marked, every removal recorded, nothing invented); and `Edit`, the
  sanctioned way to build one, which computes every mark from the difference with the input and passes
  `check` by construction (RFC 018 D-6).
- `examples/transform-authors`: an unsupported example transform rewriting author/committer
  identities through a mailmap-style map file. It is not part of brygge, and is never released (RFC 018
  D-6).

### Changed

- brygge still reads contract 0.2.0 artifacts (`inspect`, `verify`, `encode`), and writes only
  0.3.0. `inspect` shows the artifact's own contract version.
- `decode` compresses on up to 8 threads, and uses about 100 MiB more memory than 0.6.0 for
  it. The amount does not grow with the repository. A decode takes about 1.5× as long.
- IR contract 0.3.0: `ChangedPart::Parents` joins the atom vocabulary
  (removing an atom rewires its children's parents to its own, in order, without duplicates); a
  `Transform`-class drop's `what` now follows a fixed grammar (`atom <id>`, `op <id> <path>`, `copy <id>
  <to>`, `ref <kind> <name>`), checked at decode time (RFC 018 D-6).
- `verify --against-source` on an artifact made by another brygge version re-derives it under that
  artifact's versions. An identical history gives `corresponds`, with a note. A different one gives
  `not-checked`, with the version to re-run with, never `does-not-correspond`. Before, every artifact
  from an earlier version was reported as not corresponding.

### Breaking

- Artifacts are IR contract 0.3.0: compressed, with blobs grouped by path (4.6× to 7.5×
  smaller on the measured repositories — eza, TortoiseHg, fish-shell — most for histories of small files).
  brygge 0.6.0 and earlier cannot read them. The artifact digest is now taken over the uncompressed
  content, so it does not depend on how the artifact was compressed (RFC 018).
- `brygge-ir`: `version::CURRENT` is 0.3.0; `artifact::Decoded` gains `contract`; `brygge-ir`
  depends on `miniz_oxide`.

## [0.6.0] — 2026-10-29

**Extensibility: build your own encoder on brygge's IR, and run it as `brygge encode <target>`.** A new guide
shows how to write an encoder for any target system from a brygge artifact alone, and the honesty rules it
must keep: every value it supplies or alters is marked, and brygge's derivations are carried or disclosed.
`brygge encode <target> <artifact>` runs an external plugin, `brygge-encode-<target>`, found on `PATH` only.
brygge verifies the artifact first, refuses to hand on one that fails, and says plainly that the plugin is
not part of brygge. An unsupported example encoder from the IR to Git, through `git fast-import`, is in the
repository (`examples/encode-git`); it is never released. brygge itself supports no third-party encoder.
**Breaking, for the library only:** `brygge-ir`'s `artifact::Decoded` gains `digest`. Install with
`cargo install --locked brygge`, or download a binary from the GitHub release.

The detailed changes that made up 0.6.0 follow.

### Added

- An encoder author's guide (`docs/src/reference/writing-an-encoder.md`): how to build an encoder for
  any target on the IR alone, and the honesty rules it must keep (RFC 017).
- `examples/encode-git`: an unsupported example encoder from the IR to Git, through `git fast-import`. It
  is not part of brygge, and is never released (RFC 017).
- `brygge encode <target> <artifact>`: runs an external encoder plugin, `brygge-encode-<target>`, found
  on `PATH` only. brygge verifies the artifact first, refuses to run the plugin if it fails, and labels
  the plugin as not part of brygge. `brygge encode --list` shows the plugins found (RFC 017).

### Changed

- `encode prikk` is reserved for the built-in prikk encoder, and still reports that it is not available
  yet.

### Breaking

- `brygge-ir`: `artifact::Decoded` gains `digest`, the artifact digest the reader verified.

## [0.5.0] — 2026-10-21

**Scale at real size: brygge now decodes and verifies large repositories in a fraction of the memory.**
File content is kept on disk while decoding, and artifacts are written and read as a stream, so memory
follows a repository's history rather than its content. For fish-shell (23,496 commits), `brygge decode`
fell from about 18.7 GiB to about 410 MiB, and `brygge verify` from about 9.1 GiB to about 64 MiB.
Artifacts are byte-identical to 0.4.0's. Decoding now needs free disk space of about the artifact's size,
in the output's directory or in `--spill-dir`. **Also:** Arch Linux packages on the AUR, `brygge` (built
from source) and `brygge-bin` (the release's binary), published by the release workflow. **Breaking, for
the library only:** `brygge-ir`'s blob access is owned and fallible. Install with
`cargo install --locked brygge`, from the AUR, or download a binary from the GitHub release.

The detailed changes that made up 0.5.0 follow.

### Added

- `brygge-ir`: `artifact::write_to`, a streaming artifact writer; `to_bytes` is built on it.
- `brygge-ir`: `ContentStore::spilling`, a disk-backed content store for decoding at scale without
  holding every blob in memory at once (RFC 015 D-3).
- `brygge-ir`: a `Storage` type (`Memory` or `Spill`), and each decoder's `decode_with_storage`, so a
  caller chooses where a decode's content lives; `decode` stays the one-line, memory-backed shorthand.
  The choice never changes the output, so it is never recorded in the IR or its provenance (RFC 015 D-3).
- `brygge decode --spill-dir <DIR>`: where to keep file content on disk while decoding, instead of in
  memory. `decode` always spills; the default is the output artifact's own directory. The option never
  changes the artifact.
- `brygge-ir`: `artifact::read_from`/`from_file`, a streaming artifact reader (RFC 015 D-4); `brygge
  verify --spill-dir <DIR>`, the same rule as `decode`'s own, for `--against-source`'s re-decode.
- Arch Linux packages: `brygge` (built from source) and `brygge-bin` (the release's attested binary) on
  the AUR, published by the release workflow after each release (RFC 016).

### Changed

- **`brygge decode` no longer holds extra copies of the content while finishing and writing an
  artifact: the peak falls from about 4× the content to about 1× (fish-shell: 18.7 → about 4.9 GiB).**
  Artifacts are byte-identical.
- **`brygge decode` keeps file content on disk while decoding, not in memory: the peak is now about the
  metadata, not the content (fish-shell: 4.9 GiB → about 410 MiB; TortoiseHg: 1.8 GiB → about 172 MiB).**
  CVS no longer holds every revision's content through changeset reconstruction (`cvs-revs`: 3.3× →
  about 1.3× content). Artifacts are byte-identical.
- **`brygge verify` and `inspect` read an artifact in one streaming pass, holding only the metadata and
  an index, instead of loading the whole artifact and a second copy of every blob into memory
  (fish-shell `verify`/`inspect`: about 9.1 GiB → about 64 MiB; `verify --against-source`: about 14.0
  GiB → about 472 MiB; TortoiseHg: about 3.3 GiB → about 45 MiB, about 5.1 GiB → about 201 MiB
  against-source).** Every blob read later is re-checked against its content address. The verdicts are
  unchanged.

### Breaking

- **`brygge-ir`: `ContentStore::get`, `IrBuilder::add_blob` and `IrBuilder::blob` now return
  `Result<...>` instead of panicking or borrowing, and `get`/`ids` give owned bytes instead of a
  borrowed slice** — a disk-backed store (RFC 015 D-3) can fail to read or write, and cannot hand out a
  reference into a file. `ContentStore::iter_sorted` is replaced by `ids`, which yields ids only; read
  each blob's bytes with a separate `get` call. `Ir` and `Decoded` no longer implement `Clone` (a
  file-backed `ContentStore` may hold an open file handle).

## [0.4.0] — 2026-10-20

**Hardening: brygge's parsers are now tested against malformed input, and proven on real
repositories.** Mutation tests feed every parser of untrusted bytes, the IR artifact reader and
`verify`'s checks with deliberately malformed variants of real inputs, aimed at sizes, counts and
ceilings: a quick round on every push, and a deep round under a memory cap whenever parser code or a
dependency changes. They found five defects in the CVS reader, present since 0.1.0. The worst let a
32-byte crafted `,v` file hang `brygge decode cvs` indefinitely. All five are fixed. brygge also decodes
and verifies pinned public repositories of every source kind, and refuses by name one that holds a Git
submodule; the results are in `tools/bench/README.md`. **Also:** RCS edit scripts that no tool writes
are refused, and `brygge … | head` no longer panics. **To note:** a large repository needs memory of
about 2–4× its content (fish-shell, 23,496 commits: about 9.6 GiB). Reducing that is the next release's
theme. Install with `cargo install --locked brygge`, or download a binary from the GitHub release.

**Correction (2026-10-21):** the memory figure above understated a full decode. The 9.6 GiB was the decoding
step alone. The `brygge decode` that users run, which also writes the artifact, peaked at about **18.7 GiB**
for fish-shell, about 4× its content. Work for the next release reduces this (RFC 015, measured in
`tools/bench/README.md`).

The detailed changes that made up 0.4.0 follow.

### Added

- **Mutation tests for every parser that reads untrusted bytes, including the IR artifact reader**: a
  quick depth in every test run, and a deep depth under a memory cap whenever parser code or
  `Cargo.lock` changes, and at each release cut (RFC 014). No change to the published crates.
- **Real-world validation: brygge decodes and verifies pinned public repositories of each source kind**
  (`tools/corpus/`); the results and history shapes are in `tools/bench/README.md` (RFC 014 D-4).

### Changed

- The scheduled advisory check is renamed **Advisory watch** (`advisory-watch.yml`) and documented as
  brygge's only scheduled job, the one poll of an external source; all other work is triggered (RFC 014
  D-7).

### Fixed

- **`brygge … | head` (or any reader that stops early) no longer panics with "Broken pipe"**: brygge stops
  writing and exits with the command's own status. Other output errors are reported and exit `1`.
- **A CVS `,v` file truncated right after an unterminated `symbols` or `branches` list no longer hangs
  `brygge decode cvs` indefinitely**: refused at once, found by RFC 014's mutation tests.
- **A crafted ed-script line number or line count in a CVS `,v` file's delta text no longer makes
  decoding spin for minutes, or pre-allocate memory sized by that untrusted field**: both are now bounded
  by the file's own size, closing a class the same shape as RUSTSEC-2026-0344.
- **A malformed CVS revision number (neither a trunk number nor a reachable branch revision) no longer
  panics**: refused with a typed error.
- **A crafted cyclic revision chain in a CVS `,v` file no longer costs up to a million steps per lookup**:
  every delta-chain walk is now bounded by the file's own revision count.
- **CVS: an RCS edit script whose commands are out of order, overlap, reach past the end of the previous
  revision, or add zero lines is refused.** No tool writes such a script. CVS itself refuses commands past
  the end; for the others it defines nothing (CVS 1.11 refuses out-of-order commands by unsigned wraparound
  and mishandles a zero-count add, and CVS 1.12 returns an artifact of its reverse traversal or skips the
  add), so brygge no longer turns such a file into arbitrary content.

## [0.3.1] — 2026-10-17

**Security: a crafted Mercurial repository could exhaust brygge's memory.** In every release from 0.1.0
to 0.3.0, a zstd-compressed revlog chunk of a few tens of kilobytes could make brygge allocate gigabytes
and fail (RUSTSEC-2026-0344, in `ruzstd` before 0.9.1). It is a denial of service only, with no memory
corruption, and it needs a hostile repository. 0.3.1 upgrades `ruzstd` and bounds every zstd block and
window before allocation. **Upgrade if you decode Mercurial repositories you do not control.** The
minimum supported Rust version rises from 1.85 to 1.87, which the fix requires; the prebuilt binaries are
unaffected. Decoding is otherwise unchanged. Install with `cargo install --locked brygge`, or download a
binary from the GitHub release.

The detailed changes that made up 0.3.1 follow.

### Security

- **A crafted Mercurial zstd-compressed revlog chunk could exhaust memory** (RUSTSEC-2026-0344 in `ruzstd`
  before 0.9.1; present in every brygge release, 0.1.0–0.3.0). A compressed block's decoded size was never
  bounded before `ruzstd` 0.9.1, so a stored chunk of a few tens of kilobytes (60 KB in brygge's
  reproduction) could make the decoder allocate gigabytes (2.6 GB) inside a single read, before brygge's
  own ceiling ever got a chance to run. `ruzstd` is upgraded to ≥ 0.9.1, which bounds every block against
  the format's own 128 KiB cap; the zstd frame's window is also now capped explicitly at brygge's own
  revision-size ceiling, refused before any window buffer is allocated. Denial of service only; no memory
  corruption. The zlib path was never affected.

### Changed

- **MSRV raised from 1.85 to 1.87**, forced by the security fix above: `ruzstd`'s only patched line
  (≥ 0.9.1) declares `rust-version = "1.87"`, and no earlier line carries the fix.

## [0.3.0] — 2026-09-25

**Source reach: brygge now reads Subversion, Mercurial and CVS history it used to refuse or leave out.**
Subversion delta dumps are read, including every `svnrdump` dump, so a remote repository can be imported: dump
it yourself with `svnrdump`, then decode the file. The fulltext, `--deltas` and `svnrdump` dumps of one
repository give byte-identical artifacts, and every checksum a dump states is checked. Mercurial repositories
with very long paths, Windows-reserved names or directories named `*.i`/`*.d` are read with Mercurial's own
store encoding. With `--reconstruct-refs`, CVS branch history is imported, nested branches included: each
branch's tree equals `cvs checkout -r <branch>`, and its branch point is marked as brygge's judgment.
**Two fixes for every earlier release:** an artifact from a CVS repository with branch revisions, or from a
Mercurial repository with a named branch of several heads, failed its own `verify` (exit 50). Earlier
artifacts of the first kind are valid and now verify; those of the second kind must be decoded again.
**To note:** CVS artifacts made with `--reconstruct-refs` from repositories with branches change; the atom
ids of Mercurial changesets on named branches change; SVN dump checksums are now checked and one node's
text is limited to 1 GiB. One new dependency: `md-5`. Install with `cargo install --locked brygge`, or
download a binary from the GitHub release.

The detailed changes that made up 0.3.0 follow.

### Added

- **Subversion delta dumps** (0.3.0, RFC 013 D-2). `svnadmin dump --deltas` and every `svnrdump dump` are read
  (svndiff version 0, and property deltas that delete properties), so the `remote-source` remedy
  (`svnrdump dump <url> > repo.dump`) now works. The fulltext dump, the `--deltas` dump and the `svnrdump` dump of
  one repository give **byte-identical artifacts**. svndiff versions 1 (zlib) and 2 (lz4) are refused by name; an
  incremental delta dump (a delta whose base is not in the dump) is a read error naming the path. brygge itself
  still never runs `svnrdump` and never touches the network.
- **`brygge-ir`: `IrBuilder::blob`**, a read accessor over the blobs already added, so a decoder whose next
  change is a delta against content it has added keeps no second copy. No contract change.
- **CVS branch history, with `--reconstruct-refs`** (0.3.0, RFC 013 D-3). Each named branch cut from the main
  line is a ref with its own changesets, clustered from that branch's revisions. Its parent is the earliest
  main-line changeset after which the most files were at their branch point; when the files were tagged at
  different moments the parent is approximate and flagged (`ConventionViolation`, exit `30`). A branch of
  only some files gets a `branch-point:<name>` atom (`Derived(ReconstructedBranch)`) so that its tree equals
  `cvs checkout -r <branch>`, and a branch cut from a `cvs import` (a vendor revision that is still the default)
  is a main-line branch too. **A branch cut from a branch revision hangs from that branch** (a nested branch), and a
  symbol cut from several lines (a mixed working copy) takes the line holding most of its branch points as its
  parent, approximate and flagged. No merges are inferred. A branch whose parent line is not imported (an unnamed
  branch, a vendor branch that is no longer the default) and vendor revisions after the vendor branch was cleared
  are counted as drops, not imported. Reconstructing a nested branch stays linear: each line is walked once.
  `tools/bench` gains `cvs-branches` and `cvs-branches-plain`.
- **Mercurial: paths stored under hashed `dh/` names (very long paths) are read, not refused** (0.3.0, RFC 013 D-1).
  The store path encoding is now Mercurial's own `_hybridencode`, complete, and each filelog's index and data
  files are opened by their own encoded names (a hashed name embeds the SHA-1 of its own path).

### Fixed

- **A source path that does not exist is reported as `source not found: <path>` for every source kind**; `decode
  svn` no longer runs `svnadmin` on it (it reported `svnadmin: Can't open file '<path>/format'`). A remote source
  keeps its refusal, and an SVN path that is neither a file nor a directory (a FIFO, a socket) is refused before it
  is read. `verify --against-source <missing>` says the same in its `not-checked` detail.
- **Subversion: setting or clearing `svn:special` without a text change** kept the file's old content, so the
  `link ` prefix was neither taken off nor put back. The content now follows the flag, in fulltext and delta
  dumps alike. Only a repository that hits it changes.
- **Mercurial: a named branch with several heads gave an artifact that failed its own `verify` (exit 50).** It
  had one ref per head, and the contract allows one ref per `(name, kind)`. There is now **one ref per named
  branch, at Mercurial's branch tip** (`branchmap.branchtip`, what `hg update <branch>` checks out): the
  tipmost open head among the published changesets, or, when every head is closed, the tipmost head.
- **An artifact containing both kinds of flag, or drops of different classes (for example any CVS repository with
  branch revisions), failed its own `verify` integrity check (exit 50)**, because the reader compared names
  instead of the specified variant order. The reader now follows the specification (`ir-artifact-format.md` §6).
  Artifacts that failed only for this reason are valid and now verify. The byte format and the contract version
  (0.2.0) are unchanged.
- **Mercurial: paths with a Windows-reserved component (`aux`, `con`, `com1`, ...), a directory named `*.i`, `*.d`
  or `*.hg`, or a directory ending in `.` or a space are read.** They failed before, because the encoding was
  incomplete. A `fncache` repository without `dotencode` is read with the right encoding, too.

### Breaking

- **CVS: an artifact made with `--reconstruct-refs` from a repository with branches changes.** It now has the
  branches' refs and atoms, and the `CVS branch symbols not reconstructed` and `CVS branch revisions not
  imported` drops no longer count what is imported. The drop-reason text changes, too (it no longer says the
  import is "planned"). Without `--reconstruct-refs` the main line is the same as before; only that reason text
  differs.

### Changed

- **Subversion: every checksum a dump states is verified**, on every node, fulltext nodes included
  (`Text-content-md5`/`-sha1`, `Text-delta-base-*`, `Text-copy-source-*`): a mismatch is a read error naming the
  path and the header. It is a consistency check, not authenticity. MD5 is `md-5` (RustCrypto, one new crate);
  SHA-1 is `sha1-checked`, already in the lock file. **One SVN node's text is ceilinged at 1 GiB**, and the
  text every delta reconstructs at the dump ceiling (8 GiB).
- **Mercurial: the `branch` extra is carried, as stored** (Mercurial writes it only on changesets not on
  `default`), in stored order like every other extra. Every changeset's branch, and so every head of every
  branch, is derivable from the atoms. The atom ids of changesets on named branches change (v0).
- **Mercurial: a `store` repository without `fncache` (before Mercurial 1.1, 2008) is refused by name**
  (`store-without-fncache`, exit 20), where it was assumed to have one. A non-inline revlog whose data file is absent
  while its index needs data is a read error naming the file.

## [0.2.0] — 2026-09-24

**Scale: long Git and CVS histories no longer cost memory or time out of proportion to their size.**
For a Git history of 20,000 commits over a 500-file tree, brygge now uses about 12 times less memory (the
saving grows with the tree's size). A CVS decode of 20 files of 5,000 revisions each, which took 15 to 18
minutes, now takes about 2.4 seconds. In the measured scenarios (`tools/bench`), the Git
and CVS decoders' costs now grow with the history (at most n log n), no longer with its square or with
history × tree size. **Decoding is unchanged:** the same input gives the same artifact, apart from the
brygge and decoder versions its provenance records and one CVS drop-reason text that no longer names a
version. Also: a closed CVS read race (Unix and Windows), a release workflow that cannot report success
without releasing, and faster CI. Install with `cargo install --locked brygge`, or download a binary from
the GitHub release.

The detailed changes that made up 0.2.0 follow.

### Added

- **`tools/bench` measures the three remaining scale targets, and records a baseline on 0.1.1** (0.2.0 batch A;
  dev-only, not published, not run in CI). New scenarios: `git-commits` (a fixed tree, then many commits: the Git
  snapshot cache), `git-content`, `cvs-revs` (long trunk delta chains: CVS reconstruction), and `svn-dump` (a
  content-heavy dump). Each is deterministic and checks that the decode reproduces the generator's atoms, blobs,
  content bytes (and, for `cvs-revs`, every revision's text). Only the decode is timed, and its peak memory is
  measured from a reset mark. The baseline tables are in `tools/bench/README.md`. No decoder code changed.

### Fixed

- **The release workflow no longer reports success without releasing.** A dispatch with the binaries off skipped
  the check of what was published and the GitHub release, and the run still ended green; those jobs now run,
  and a final job fails any run in which the release was not made.
- **`RR-cvs-read-toctou` is closed** (0.2.0 batch C). The CVS reader examines each entry without following
  links, then opens the `,v` file by path; a link swapped in between was followed. The opened file must now be the
  file the walk saw (same device and inode on Unix; on Windows a file that is opened without following a link and
  is neither a symlink nor a reparse point), otherwise the read fails with "<path> changed while being read".
  A repository that is not changing decodes byte for byte as before.
- **A GitHub release is marked "Latest" only when it is the highest version.** Releasing an older tag (0.1.0
  after 0.1.1) had made it "Latest"; `tools/release-latest.sh` now decides, comparing versions as numbers, and
  the workflow passes its answer to `gh release create --latest`.

### Changed

- **Less memory for long Git histories** (0.2.0, RFC 010 increment 5). The Git decoder no longer keeps a snapshot of
  every commit's tree: it drops each once the last commit that needs it has been processed. Decoding 20,000 commits
  over a 500-file tree used 1.16 GiB and now uses about 99 MiB (12 times less); the peak per commit fell from about 59
  KiB to about 5 KiB. The output is unchanged, byte for byte.
- **Much less time for long CVS histories** (0.2.0, RFC 010 increment 3). The CVS decoder reconstructs every revision of
  a file in one pass down its delta chain, instead of walking from the head once per revision. 20 files of 5,000
  revisions each took 18 minutes and now take about 6 seconds, with 3% less memory. The output is unchanged, byte for
  byte, and a malformed file gets the same error as before.
- **Faster changeset confidence for long CVS histories** (0.2.0, RFC 010 increment 3b). The overlap count behind each
  changeset's confidence is answered from a per-path index instead of a scan of every changeset. At 100,000 revisions the
  clustering takes 0.49 s instead of 4.0 s, and the whole decode of 20 files of 5,000 revisions takes about 2.4 s. Every
  confidence is unchanged and the output is byte for byte the same.
- **The CVS drop reason no longer names a version** (0.2.0 batch C). In a CVS artifact with branch revisions, the
  reason text of the dropped-branch records is now "brygge imports the CVS main line only; branch history is
  planned for a later release (0.3.0). Keep the source repository." (it began "brygge 0.1.0 imports ..."). Only
  that text changes; nothing else in any artifact does.
- **CI caches the pinned mdBook binary** (0.2.0 batch C), so the book check and the deploy no longer compile
  mdBook on every run. Changing the pinned version in `tools/install-mdbook.sh` invalidates the cache.
- **A release no longer waits for a manual approval in GitHub.** The owner's go-ahead, given before the
  architect pushes the tag, is the authorization, and the tag starts the publication. The `release`
  environment stays, without a reviewer: it still limits publishing to `main` and release tags, and it
  scopes crates.io trusted publishing. (0.1.1 was released with the approval gate, which then proved too
  costly per release for v0.)

## [0.1.1] — 2026-09-24

**Windows support, and releases cut by an owner-approved workflow.** brygge 0.1.0 could not be built on
Windows; 0.1.1 builds and is tested there, as on Linux (x86_64 and arm64) and macOS (Apple Silicon). From
0.1.1 on, every release ships prebuilt binaries for those four platforms, with checksums and
build-provenance attestations. Decoding is unchanged on every platform 0.1.0 supported: the same input
gives the same artifact, apart from the brygge and decoder versions its provenance records. Install with
`cargo install --locked brygge`, or download a binary from the GitHub release.

The detailed changes that made up 0.1.1 follow.

### Windows support, CI on every platform, and an owner-approved release workflow (RFC 012)

#### Fixed

- **brygge now builds and runs on Windows.** 0.1.0 could not be built there: the CVS decoder used a Unix-only
  path API. Paths are now read through `OsStr::as_encoded_bytes`, so a Windows name that is not valid Unicode
  (an unpaired surrogate) is refused as `non-utf8-path`, exactly as a non-UTF-8 Unix name is. Nothing changes on
  Unix: every input decodes to the same bytes as before.

#### Added

- **CI proves every supported platform:** fmt, clippy `-D warnings` and test run on Linux x86_64, Linux arm64,
  macOS (Apple Silicon) and Windows, on stable; the MSRV (1.85) run, the supply-chain checks and the link
  check stay on Linux. The Mercurial and Subversion suites run where `hg` and `svnadmin` are installed (Linux
  x86_64) and skip elsewhere. Tests that need the Unix file API are `cfg(unix)`; read confinement is now
  tested on Windows too (file and directory symlinks, and directory junctions, are refused in the CVS
  scanner; a redirected `.git`, `objects`, `objects/info` or `objects/pack` is refused in Git).
- **A release workflow** (`.github/workflows/release.yml`): a pushed tag `X.Y.Z` is verified (annotated, on
  `main`, equal to the workspace version, one CHANGELOG heading), gated by the same jobs as CI, built for four
  platforms, and then, on the owner's approval of the `release` environment in GitHub, published to crates.io
  by trusted publishing (no stored secret), installed and smoke-tested from crates.io, compared byte for
  byte with the tag, and released on GitHub with checksums and build-provenance attestations. It is safe to
  re-run. The procedure and the one-time setup are in `docs/src/development/releasing.md`.
- **Release tools** in `tools/`, each with tests (`tools/test-release-tools.sh`, run by CI):
  `release-notes.sh`, `check-release-tag.sh`, `check-release-absent.sh`, `crate-published.sh`,
  `publish-crates.sh`, `check-published.sh` and `smoke-test.sh`. `check-published.sh` and
  `release-notes.sh` also serve the manual fallback.
- **A weekly `cargo audit`** against a fresh advisory database (`security-audit.yml`).
- A `.gitattributes`: test data is never line-ending converted; shell scripts and Rust sources keep LF.
- **The documentation is published as a book at <https://prikk-vcs.github.io/brygge/>, built with mdBook from `docs/src/` on every change to `main`.**
  CI builds the same book, with the same pinned mdBook, on every branch push and pull request, and a warning
  fails the build (`tools/build-book.sh`). `tools/check-links.sh` also refuses a relative link from a page of
  the book to a file outside `docs/src/`, which would be a 404 on the site.

#### Changed

- CI's actions are on their current majors (`actions/checkout` v7, off Node.js 20), and its workflow
  permissions are `contents: read`. Nothing in CI depended on `ubuntu-latest` being Ubuntu 24.
- CI runs on branch pushes and pull requests only; a release tag is gated by the run the release workflow
  calls, not by a second, duplicate run. Test steps run with `--no-fail-fast`.
- The x86_64 Linux binary is built on `ubuntu-24.04`, not `ubuntu-latest`, so a runner-image change cannot
  silently raise the glibc version it needs.
- Two tests that need a file name that is not valid UTF-8 do not run on macOS, whose file systems (APFS,
  HFS+) cannot hold such a name; the escaping they check stays tested on every platform.
- Released tags are protected by a governance rule, not a GitHub ruleset.

## [0.1.0] — 2026-09-24

**The first release.** brygge carries version-control history out of Git, Mercurial, Subversion and CVS
into an intermediate representation (IR) that belongs to no system. The IR is ready for a target's
importer, and it is honest about what the source stated, what brygge derived, and what was not carried.

- **Three commands:**
  - `decode <git|hg|svn|cvs> <source> --out <artifact>`;
  - `inspect <artifact>`;
  - `verify <artifact> [--against-source <source>]`.

  Each has human and versioned machine output (`docs/src/reference/machine-output.md`), and exit codes
  that carry the outcome class.
- **IR contract 0.2.0,** a published, strict, integrity-checked binary format that can evolve safely
  (`docs/src/reference/ir-artifact-format.md`).
- **Faithful by construction:**
  - text is carried as bytes;
  - only claims the source stated are made;
  - source ids are verified against their content;
  - derived results (inferred renames, CVS changesets, SVN branches) are marked as brygge's judgment;
  - everything not carried is recorded, or refused with a named reason.
- **Per source** (user guides in `docs/src/guide/`):
  - **Git** (pure Rust): full history of branches and tags; signatures, extra headers and annotated tags
    carried.
  - **Mercurial** (pure Rust): the published view, the same changesets `hg clone` shares; recorded renames
    and copies with their true source; extras.
  - **Subversion:** from a dumpfile, or via `svnadmin dump`; branches and tags reconstructed on request.
  - **CVS:** the main line, reconstructed into changesets with a recorded confidence.
- **Not in 0.1.0:**
  - CVS branch history, SVN delta dumps and Mercurial hashed long paths (0.3.0);
  - SHA-256 Git repositories;
  - streaming for very large repositories (memory is bounded by ceilings, not streamed; 0.2.0);
  - progress and cancellation;
  - the prikk encoder (it waits on prikk's import foundations).
- **Install:** `cargo install --locked brygge` (Rust 1.85+). `svnadmin` is needed only for decoding a live
  SVN repository.
- **Security model:** `docs/src/brygge-03-threat-model-v0.1.md` (v0.3).

The detailed changes that made up 0.1.0 follow, newest first, grouped by the commit that made them.
Before 0.1.0 nothing was released, so every **Breaking** mark below is relative to the unreleased
development state, not to an earlier release.


### 0.1.0 release preparation, part 2: a green CI on the MSRV, two honesty gaps, a clean machine output

#### Changed

- **Breaking (machine output):** keys are dot-separated `snake_case` segments and values are `kebab-case`, so
  keys that embed a label change (`derived.inferred-rename` → `derived.inferred_rename`, and every
  `dropped.*`/`flagged.*`; `verify.check.source-invariants` → `verify.check.source_invariants`,
  `verify.check.loss-boundary` → `verify.check.loss_boundary`). `atoms` is printed once. `atom.N.message` is
  the raw bytes percent-encoded once (a consumer can decode non-UTF-8 exactly). A check's explanation is
  `verify.check.<name>.detail`, the source comparison's is `verify.against_source.detail`, and its note is
  `verify.against_source.note`. A check that could not run is `not-checked` (was `n/a`). Fields skipped from a
  newer contract are visible as `skipped_non_critical_fields` (and `verify.skipped_non_critical_fields`). An
  `Other(name)` status or kind prints the label `other` with a companion `…_other` key. Versions:
  `report_version` 3, `inspect_version` 4, `verify_version` 4. Exit codes are unchanged.
- **Breaking:** `--infer-renames` with `hg` is now a usage error (exit 2): Mercurial records its renames, so
  nothing is inferred, and hg artifacts no longer record `infer_renames`, `rename_algorithm` or
  `rename_threshold` in their params. `--help` says `--infer-renames (git)`.
- Subversion: a non-UTF-8 `svn:author` or `svn:log` is now carried byte-exact instead of being dropped without
  a record.
- Mercurial: the obsolescence-marker file is read through a bounded reader (no check-then-read), and
  `.hg/bookmarks` is parsed once, strictly and bounded, instead of twice.
- The CI build on the declared MSRV (1.85) works again: `Cargo.lock` holds the transitive `human_format` at
  1.1.0 (1.2.1 does not build on 1.85). Lock-only; no new crate. Six test-code clippy findings that only 1.85
  reports are fixed.

#### Added

- The local gate list gains the MSRV run (`cargo +1.85 clippy` and `cargo +1.85 test`), and every report
  states CI's result for the pushed commit.

### 0.1.0 release preparation: verified Mercurial nodes, one floor vocabulary, plain-language text

#### Changed

- **Breaking:** floor features are now identifiers (lowercase kebab-case), and the same concept has the same
  identifier in every decoder (`non-utf8-path` in Git, hg and CVS; `remote-source` in SVN and CVS). Refusals
  and `params["floor"]` use them, so **`params["floor"]` changes in every Git, hg and SVN artifact**.
  Renamed: Git `replace-ref`, `shallow-clone`, `object-alternates`, `redirected-git-directory`,
  `non-utf8-ref-name`, `non-utf8-commit-header-name`, `sha256-object-format`; hg `censored-revision`,
  `unfinished-merge`, `non-utf8-extra-key`; SVN `svn-externals`. Each decoder's README has a Floor table.
- **Breaking:** artifact text (drop and flag reasons, refusal messages) and `--help` no longer carry internal
  RFC/requirement numbers or stale phrases, so the reasons in artifacts change. `--help`'s vocabulary now
  lists **flagged**.
- **Breaking (repositories with a secret root):** the Mercurial `repo_id` is now the smallest root node among
  the *published* changesets, not among all changesets, so it equals the identity of an `hg clone` of the
  repository and every identifier that reaches the artifact comes from a changeset that was read and verified.
  A repository whose smallest-node root is secret gets a different `repo_id`; other repositories are unchanged.
- Mercurial: a non-UTF-8 manifest path is now a refusal (exit 20, bytes shown as `\xNN`) instead of a read
  error, matching Git and CVS. Subversion keeps a read error (a dumpstream's paths are UTF-8 by definition)
  and now shows the bytes as `\xNN`.
- The output artifact's temporary file is created exclusively: a file or symlink already at that path makes
  the write fail and is never followed, truncated or removed.

#### Added

- Mercurial: every revision brygge reads (changelog, manifest, filelog) is checked against its node with
  Mercurial's own revision hash (collision-detecting SHA-1), so a crafted store cannot present content under
  a node it does not hash to. Revisions whose stored text is not the hashed text (ellipsis, external
  storage) and unknown revision flags are refused by name. Adds a dependency edge to `sha1-checked`, already
  in the lock file through `gix`; no new crate.
- CI runs the documentation link check.

### Hardening: overflow checks stay on in release builds

#### Changed

- `[profile.release]` sets `overflow-checks = true`. A wrap of an integer that reaches a claim (found in
  the CVS date parser during review) would otherwise be silent in release builds; with checks on, any
  such wrap becomes a panic, which the decoder panic boundary turns into a typed failure (exit 1), never
  a false value.

### IR contract re-cut to 0.2.0

#### Changed

- **Breaking:** the IR contract is re-cut from the frozen 1.0.0 to **`0.2.0`** (RFC 011): tagged records
  with a critical bit replace the positional codec, a strict canonical form is enforced on read, and the
  integrity digest covers the stored bytes directly (never a re-encoding). **Pre-release artifacts must
  be re-decoded** — a format-1 artifact is refused with a clear message (`Error::PreReleaseArtifact`),
  its metadata never parsed.
- The model gains `Text` (byte-exact, not assumed UTF-8) and `Time` (with an optional source UTC
  offset); `RenameHint` is renamed `CopyRecord` and gains `from_atom`, so a copy names the exact earlier
  atom it came from; `PathOp` gains `Replace`; `Flag`/`FlagKind` replace the magic-string exit-30
  detection (`LAYOUT_UNMATCHED`/`UNDER_FLOOR`, removed); `Signature` and `Extra` carry opaque
  source-specific data by label; `RefRecord` gains an optional `Annotation`. `ImportProvenance` loses
  `import_time`.
- `from_bytes` now returns `Decoded { ir, skipped_non_critical_fields }`, surfacing how many fields from
  a newer contract minor were skipped (always non-critical, so never able to change what the artifact
  claims).
- The fidelity report is v2 (`REPORT_VERSION = 2`): `refused` is replaced with `flagged`, populated from
  `ir.flags`.
- SVN copies now resolve the **correct** source revision as `from_atom` (previously not representable);
  Git/hg/CVS carry message and identity text as raw bytes (no lossy UTF-8 conversion).
- The CLI: `verify`'s verdict is three-valued (`pass`/`fail`/`incomplete` — a requested
  `--against-source` that could not be checked no longer reports `PASS` while exiting non-zero);
  `inspect --atoms` shows copies (marking moves), flags, signatures and extras; machine formats bump to
  `inspect_version=3`/`verify_version=3`.

#### Added

- The published IR wire-format reference, `docs/src/reference/ir-artifact-format.md` (`PU-3`): every
  primitive, canonical rule, the container layout and read order, every record's field table, and an
  annotated, byte-verified worked example.
- A required-test suite in `brygge-ir`: round-trip coverage for every record/enum/variant; one test per
  canonical rule in RFC 011 §2.2/§2.5; unknown-field handling (critical and non-critical); the version
  gate (pre-release, wrong minor, accepted patch bump); digest tamper detection per container section; an
  `AtomId` compatibility vector; and a panic-freedom sweep over every truncation and single-byte mutation
  of a valid artifact.

### CVS decoder corrections: main line only, honest clustering, content-derived identity

#### Changed

- **Breaking (artifact contents change):** brygge now imports a CVS repository's **main line only**
  (owner ruling D-2): the trunk, plus — while a vendor branch is set — that branch's own revisions (what
  a plain `cvs checkout` actually yields). Every other revision is a branch revision: excluded, and
  recorded in a single drop record with its count, never silently landing in a replayed main-line tree
  (CR-01). Branch symbols (tags naming a branch, not a revision) are likewise not reconstructed, and are
  counted in their own drop record — including a **vendor** branch's own symbol, which RCS stores as a
  literal odd-length number rather than the usual magic form, and which now correctly counts as a branch
  rather than an unresolvable tag (review 008 R-2). A **tag** that names no main-line revision at all
  (common once main-line-only import excludes what it pointed at) is counted in its own drop record too,
  never silently skipped (review 008 R-1). See `docs/src/guide/cvs.md` for what this means for a
  migration.
- **Clustering is now deterministic and trustworthy (CR-08.2):** revisions are grouped by `(author,
  log)` first, then split by time window and by at-most-one-revision-per-path — replacing the old
  sequential greedy pass, which could fragment an interleaved author's own commits. Confidence now also
  accounts for how much a cluster's paths overlap other nearby clusters (rule `span-overlap-v1`), not
  just its own time span; all of its date/window arithmetic saturates rather than wrapping on an extreme
  input (review 008 R-3). A rare inter-cluster date-skew artifact that would place a later-numbered
  revision before an earlier one is repaired by splitting it into its own changeset, counted
  (`order_splits`). Every `ReconstructedChangeset` derivation now carries `confidence_rule` and
  `date_rule`, both of which `verify`'s `derivations` check requires from this point on (review 008 R-8).
- **`repo_id` is now a content-derived fingerprint (CR-08.1)**, not the operator's filesystem path: a
  SHA-256 over every file's lowest-numbered trunk revision (path, revision, date, author), in path order
  — not necessarily `1.1`, since a file need not start there (review 008 R-6). The same repository
  decoded from two different locations now gives byte-identical artifacts. A repository with no trunk
  revision anywhere is refused (`Error::Read("no main-line revisions")`) rather than fingerprinted as an
  empty hash.
- **No committer or commit time the source never stated (CR-04):** only `author`/`author_time` are
  carried (the one-claim rule); `author_time.offset_minutes` is always `Some(0)` (RCS dates are UTC). An
  unparseable date, or a year outside `1970..=9999`, is now a read error rather than a fabricated `1970`
  claim (review 008 R-3). The author login is now carried as the source's exact bytes, never converted
  lossily (review 008 R-4).
- **Repository-shape refusals added (CR-08.3/8.4/CR-03):** the same path present in both `Attic/` and
  live, a symlink anywhere under the repository root, and a non-UTF-8 path component (shown as `\xNN`,
  never converted lossily) are now refused rather than silently mishandled. Two more join them: a
  non-UTF-8 symbol name (review 008 R-4), and a file whose default branch is set but which also has
  trunk revisions after that branch's branch point — an ambiguous main line brygge refuses to guess
  (review 008 R-5) — as does a present-but-unparseable `branch` admin field, now a read error instead of
  a silent "no vendor branch".
- The faithfulness statement printed before every CVS run now states the main-line-only limitation.

### Mercurial decoder corrections: the published view, true copy sources, claims and extras

#### Changed

- **Breaking (artifact contents change):** brygge now imports a Mercurial repository's **published
  view** (owner ruling D-4, revised) — exactly what `hg clone` would transfer. Secret/archived/internal
  changesets (phase `>= 2`) are excluded; obsolete (rewritten or pruned) changesets are excluded unless
  they are an ancestor of something non-obsolete or pinned (a bookmark target, a working-directory
  parent, or a local tag — `.hgtags` does **not** pin, correcting the handoff's first draft). Both
  exclusions are counted in the loss boundary, never silent. A repository with an unresolved merge in
  progress is refused (floor feature `unfinished merge`) rather than guessed at.
- A stated copy's `from_atom` now names its **true** source changeset (RFC 011 D-6), resolved by: p1,
  else p2, else the copy's own filelog linkrev (if published and an ancestor), else a bounded
  first-parent ancestry walk — never placed on a guess. A copy that cannot be placed this way is omitted
  and counted (`copy sources not resolvable (N)`); a copy stated on a path that already existed (a
  modify, not an add) is counted separately, since the IR's copy model has no home for it.
- **One-claim rule:** `committer`/`commit_time` are no longer copied from `user`/`date` — they are always
  absent (hg states only one identity/time per changeset).
- The timezone offset now converts correctly (`offset_minutes = -(tz / 60)`, hg's seconds-west
  convention); an offset that does not divide evenly into minutes is counted
  (`unrepresentable timezone offsets (N)`) rather than silently dropped.
- Every changelog extra except `branch` is now carried as a labelled `Extra` (notably `close`, meaning a
  closed branch), decoded byte-exact per Mercurial's own escaping — but stricter: an escape, a duplicate
  key, or an entry with no `:` that `hg` itself could never have written is refused, not guessed. A
  non-UTF-8 extras key is a floor refusal.
- Bookmarks naming an unimported changeset are now counted, never skipped silently.
- The obsstore reader's `usingsha256` flag bit is corrected to `2` (was `1 << 8`), matching
  `obsutil.py`'s definition (`bumpedfix = 1`, `usingsha256 = 2`).

### SVN decoder corrections: symlinks, replacements, live refs, layout honesty, source form

#### Changed

- **Breaking (artifact contents change):**
  - **`PathOp::Replace` is now produced** (CR-07.2, RFC 011 D-7): an `svn rm`+`svn add` (or a `replace`
    node) at one path in one revision is carried as a stated replacement, even when the content is
    identical, instead of being folded into `Modify`.
  - **Reconstructed refs now name only live history** (CR-07.3): with `--reconstruct-refs`, a branch or
    tag root is emitted only if at least one file still lives under it in the final tree. A deleted or
    moved-away root is not emitted; it is counted (`deleted or moved branches/tags not represented (N)`).
    A moved root appears only under its new name.
  - **A repository that only partly follows the trunk/branches/tags convention is now flagged**
    (CR-07.5): paths outside every recognized root are counted and raise a `ConventionViolation` `Flag`
    (CLI exit 30) — but only when the layout was found at all; a flat repository still raises just the
    one whole-layout-not-found flag, never both.
  - **The source form is now recorded**: `source_form` (`dumpfile` or `svnadmin-dump`) and, for a live
    decode, `svnadmin_version`, both in provenance params. `verify --against-source` reports
    `not-checked` (never a false mismatch) when the given source's form differs from what was recorded,
    and ignores an `svnadmin` version difference alone when comparing two `svnadmin-dump` decodes.
  - **No committer or commit time the source never stated (CR-04):** only `author`/`author_time` are
    carried (the one-claim rule); `author_time.offset_minutes` is always `Some(0)` (`svn:date` is UTC).
    An unparseable `svn:date` is counted, never guessed.
- **Fixed a content-corruption bug (CR-07.1):** a symlink retargeted in a revision with no property block
  of its own (properties inherited implicitly, as SVN itself behaves) previously stored the raw
  `link <target>` text as file content instead of the bare target.
- **Fixed an honesty gap (CR-07.4):** every added *or replaced* directory that ends up with no file under
  it after the revision is now counted as an empty directory; before, only `add`-kind directories were
  checked, so a replaced empty directory could be silently dropped with no record.

### Git decoder corrections batch 2: verified history, verified tag chains, encodings, timezones, extras, annotations

#### Changed

- **Breaking (a real integrity gap closed):** history is now walked with the on-disk `commit-graph`
  cache disabled (`.use_commit_graph(false)`) and every commit's parents are read from its own verified
  content; a verified commit whose parent the walk did not otherwise reach is refused
  (`Error::Read("history walk disagrees with commit content")`) rather than silently treated as a root.
  A crafted `objects/info/commit-graph` could previously drop or fabricate a parent — truncating or
  altering the imported history — even though every individual object was already re-hashed against its
  id. `RR-git-object-id-unverified` and `RR-git-loose-object-symlink` close.
- **Breaking:** a tag of a tag is now peeled and verified all the way to its final target,
  bounded by a new `max_tag_chain` ceiling (default 32). Every intermediate tag object is counted
  (`nested tag objects not carried (N)`) rather than silently followed without verification.
- **Breaking:** `params["floor"]` gains `SHA-256 object format`, refusing (rather than misreading) a
  repository using `extensions.objectFormat = sha256`, which this build's `gix` dependency cannot read
  or verify (only `sha1` is enabled).
- **Breaking:** annotated tags are now carried (`RefRecord.annotation`: tagger, time, message), and the
  old "annotated tag tagger and message" drop record is gone — a repository whose only recorded loss was
  annotated tags now exits `0`. `gpgsig`/`gpgsig-sha256` are carried as labelled `Signature`s; every
  other commit header (including `mergetag`, unfolded byte-exact) is carried as a labelled `Extra`.
- **Breaking:** the commit `encoding` header, when present and valid UTF-8, is carried on the message's
  `Text.encoding` only (never also as an `Extra`); an undecodable `encoding` value is counted
  (`undecodable encoding headers (N)`), never silently dropped or misapplied.
- **Breaking:** author/committer/tagger timezone offsets are parsed strictly (`+HHMM`/`-HHMM`, `MM < 60`)
  — never gix's lenient parser, which silently defaults to `+0000`. A malformed offset is absent and
  counted (`unparseable author/committer/tagger timezone offsets (N)`), never fabricated; the same
  applies to a tagger's own time now, not just the author's and committer's.
- A non-UTF-8 commit header **name** is a new floor refusal, `non-UTF-8 commit header name` — labels are
  text.
- The "commits reachable only from dropped refs (count unavailable)" record's reason is now the fixed
  text `"a commit in dropped-only history could not be read"`; the decoder no longer writes to the
  process's stderr (it was the only decoder in the workspace that did, bypassing the CLI's
  neutralization).

### `97b0b03` — Project hygiene: enforced isolation, declared floors, narrow APIs, accurate docs

#### Added

- `tools/check-ir-isolation.sh` and `crates/brygge-ir/allowed-dependencies.txt`: `brygge-ir`'s dependency
  isolation is now a CI-enforced, tested property, not merely an asserted one (RFC 009 D-7, CR-12.1).
- Each decoder declares its floor (the list of refused features) in one private `floor` module, matching
  what its refusals actually use, and records it in every artifact's provenance as `params["floor"]`, so a
  reviewer reads which floor applied from the artifact itself (CR-12.2, PR-5). RFCs 004–007 amended with
  one sentence recording this.
- `CHANGELOG.md` (this file).

#### Changed

- Owner-authorized the 0.1.0 correction-cycle release plan, after the architect's intake review found
  defects in correctness, honesty and contract evolution that must be fixed before a first release
  (`420b88d`).
- Each decoder crate's public API is narrowed to what a caller needs: `decode`, `Options`, `Error`,
  `decoder_version` (all four); `Source` (SVN, CVS); `LayoutPolicy` (SVN) (CR-20). Mercurial's `revlog`
  and `requires` modules, CVS's `rcsfile` re-export, and SVN's `dump` module are now crate-private; each
  crate's `DECODER` constant is no longer public, matching Git's and Mercurial's existing convention.
- Documentation accuracy pass (CR-14): fixed two relative links left broken by the `HANDOFF.md`/
  `GOVERNANCE.md` move (`74dc0eb`); rewrote the Mercurial decoder's README and crate doc (no longer
  "foundation increment" — it is built); replaced `rfcs/README.md`'s long state prose with a
  state-grouped index table (Accepted · Done · Proposed · Archive) per RFC 000's own recommendation;
  corrected `GOVERNANCE.md`'s C-4b description (a C surface may also be isolated to a subprocess, not
  only a dedicated FFI crate, threat model v0.2); corrected `HANDOFF.md`'s delivery-status wording
  ("built, not yet released", not "delivered") and its stale threat-model-residual list (`RR-svn-svnadmin`
  and `RR-svn-svnadmin-version` were already folded into `brygge-03` v0.2; only `RR-cvs-reconstruction`
  remains outstanding).

### `8afc316` — Input ceilings that actually bound, and the hg format gate

#### Added

- Resource ceilings — blob/dumpstream/RCS-file size, commit count, path length, tree depth, and
  decompressed-revision size — are now checked **before** the memory they protect is allocated, in all
  four decoders; a hit is a typed refusal (CLI exit 20) with a unit-bearing message
  (`refused: <what> exceeds brygge's ceiling (<value> <unit>)`), never an OOM, a stack overflow, or a hang
  (RFC 010 D-4, CR-10/CR-17).

#### Changed

- Git: `walk_tree` is now iterative (an explicit stack) instead of recursive, so an attacker-chosen tree
  depth can no longer overflow the process stack — the one path CR-16's panic boundary could not help.
- Mercurial: the format gate now distinguishes a missing `.hg/requires` file from any other read error (a
  permission bit no longer silently disables the gate); a path needing the hashed `dh/` store encoding and
  non-UTF-8 changeset metadata are now refusals (CLI exit 20) rather than read failures (exit 1) (CR-15).
- **Mercurial `repo_id` is now the smallest root changeset node (Git parity), not revision 0.**
  Mercurial numbers revisions by local pull order, not content, so two clones of a repository with more
  than one history root, pulled in different orders, previously got different `repo_id`s; they now match.
  This only changes output for a multi-root repository (rare); a single-root repository's `repo_id` is
  unaffected, since revision 0 was already the unique root and the minimum.
- Subversion: `svnadmin dump`'s stdout and stderr are now drained concurrently on separate threads, so a
  full pipe on either stream cannot deadlock or starve the child process.

#### Fixed

- Mercurial: revlog decompression (zlib and zstd) and `mpatch` delta application are now bounded against a
  decompression bomb (a small stored chunk that inflates to an enormous text); every reconstructed
  revision's length is independently checked against its index entry, a mismatch being a malformed-store
  error, never a ceiling (CR-17).

### `416a6ca` — Git decoder corrections batch 1: history scope, repository shape, path integrity

#### Fixed

- Git: history import is now scoped to carried refs only (non-symbolic `refs/heads/*` and `refs/tags/*`);
  a commit reachable only from a dropped namespace (`refs/remotes/*`, `refs/notes/*`, `refs/stash`, …) is
  never imported (CR-05).
- Git: a repository using object alternates, a redirected git directory (a `gitdir:` file or a
  `commondir`), or containing a symlinked `.git` entry, `objects`, `objects/info`, `objects/pack`, or pack
  file is now refused rather than silently read from outside the given repository (CR-11, owner ruling
  D-3(ii)).
- Git: a non-UTF-8 path or ref name is now refused — with every invalid byte escaped as `\xNN`, never
  substituted — rather than converted lossily (CR-03, owner ruling D-3(i)).
- Git: a `refs/heads/*` or `refs/tags/*` ref that peels to a tree or blob (not a commit) is now recorded
  as a drop rather than silently skipped; a ref whose target is missing entirely is now a hard read error,
  a broken-repository signal (CR-06).

### `e087651` — 0.1.0 batch 1: the three-verb CLI surface and honest verification

#### Changed

- **Breaking: the CLI surface is replaced** with three verbs — `decode`, `inspect`, `verify` — and
  positional-noun arguments; the previous invocation forms are now usage errors (exit 2).
- `verify --against-source` now reports a third outcome, `not-checked`, for a source that could not be
  re-decoded (a wrong path, an unreadable source, a refusal) or has no decoder — previously reported as a
  mismatch (`does not correspond`), which read as possible tampering when nothing was actually compared.

#### Added

- Every `verify` check that can actually fail: structure, replay, derivations, source-invariants,
  provenance, and the loss boundary (internal), reported separately from `--against-source` correspondence
  — the two claims are never merged.
- Atomic artifact writes: a failing `decode` leaves an existing artifact untouched and no temporary file
  behind.
- Output neutralization (CR-19): every string that can originate in a source repository is routed through
  a fixed escaping layer before it reaches stdout or stderr, closing a terminal/log-injection surface —
  including bidi and invisible-format control points, line/paragraph separators, and ANSI escapes.
- A faithfulness statement, printed before every `decode`/`verify` run regardless of outcome (VF-5).
- Bounded replay during `verify`: peak memory and clone count are tracked directly (a reference-counted
  first-parent tree, taken rather than cloned at the last reference), not inferred from RSS.

### `20f43f9` — RFC 004: fix CR-16, `decode git` panics on symbolic refs

#### Fixed

- Git: `decode git` no longer panics on a repository carrying a symbolic ref under `refs/` — the shape
  every ordinary `git clone` creates (`refs/remotes/origin/HEAD`). The symbolic ref contributes no walk
  tip and is not carried as a ref (the IR has no alias concept); its target, if any, is a distinct ref
  carried or dropped on its own merits.
- An unparseable author/committer time now becomes an absent claim, never fabricated as `0` or salvaged
  from a malformed token (NG-5).

#### Added

- A panic boundary around every decoder invocation (`guard_decoder`): an unexpected panic inside a decoder
  or a decoder dependency is now a typed runtime failure (exit 1), never an unclassified process abort.
