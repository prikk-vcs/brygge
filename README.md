# brygge

**brygge carries version-control history from one system to another.** It **decodes** a Git, Mercurial,
Subversion or CVS repository into one portable, verifiable file, an **IR artifact**, that belongs to no system, and
**encodes** that artifact into a target system.

- **Why it exists:** moving history between systems tends to blur fact and guesswork. A migration that hides what it
  guessed cannot be trusted later.
- **Its role:** the bridge between two systems, with the IR artifact as the one handover point, so any source can
  reach any target.
  - **Decoding** is complete for all four sources.
  - **Encoding:** prikk is the first target, through a built-in encoder that follows prikk's own import design
    (planned). brygge also writes Git repositories, through its own built-in encoder (`brygge encode git`,
    RFC 019). For other targets, external encoder plugins do it, labelled as not part of brygge.
- **What it does:** it records what the source **stated**, marks what it had to **derive**, and records what it
  could not carry, all inside the artifact. `inspect` shows them, and `verify` checks them, alone or against the
  source. Transform plugins can change an artifact on the way, but only by recording every change. brygge reads
  untrusted repositories, uses no network, and writes only where you tell it.
- **A typical day:** you are leaving CVS. `brygge decode cvs` turns the repository into an artifact.
  `brygge inspect` shows which changesets it had to reconstruct. `brygge verify --against-source` confirms that the
  artifact still matches the repository. Then `brygge encode <target>` hands it to the new system.

**The name:** *brygge* is Norwegian for *wharf*, where cargo is unloaded from one ship, counted, labelled, and loaded
onto the next. brygge does the same for history: every crate that arrived damaged is written down, and every one it
had to repack is marked as repacked. No ship leaves with a crate it cannot account for.

## Install

```sh
cargo install --locked brygge
```

On Arch Linux, from the AUR: `brygge` (built from source) or `brygge-bin` (the release's binary).

brygge needs Rust 1.87 or later to build. `--locked` builds the exact dependency set brygge was
tested with; without it, cargo may pick newer dependencies that need a newer Rust. Decoding a live
Subversion repository also needs `svnadmin` on your `PATH`; decoding a dumpfile needs nothing else.
Prebuilt binaries for Linux (x86_64, arm64), macOS (Apple Silicon) and Windows (x86_64) are attached to every
[GitHub release](https://github.com/prikk-vcs/brygge/releases) from 0.1.1 on, with checksums and build-provenance
attestations; `docs/src/development/releasing.md` shows how to check one.

## Vocabulary

**artifact** the IR file `decode` writes · **source** the repository or dumpfile read · **stated** the
source's own record · **derived** brygge's judgment, marked as such · **dropped** not carried, and
recorded · **flagged** carried, but recorded as needing your attention · **refused** the whole import
declined, so no artifact is written · **Unverifiable** imported
authorship cannot be checked — a property of the claim, not a pending check.

## 30-second start

```sh
# Decode a source repository into an IR artifact (--out is required):
brygge decode git  /path/to/repo            --out out.ir     # or hg | svn | cvs
brygge decode svn  /path/to/repo-or-dumpfile --out out.ir --reconstruct-refs
brygge decode cvs  /path/to/cvsroot/module   --out out.ir

# Read what you got:
brygge inspect out.ir            # the fidelity report (below)
brygge inspect out.ir --atoms    # + atoms, their status, source ids, the loss boundary

# Check it:
brygge verify out.ir                                   # the honesty checks; no source needed
brygge verify out.ir --against-source /path/to/repo     # + re-derive and compare

# Run an external encoder plugin on it (see below):
brygge encode <target> out.ir -- [plugin arguments]
brygge encode --list
```

Add `--format machine` to any of these for stable, line-oriented output a script or CI can read.

## Reading the fidelity report

This is the one skill worth learning, because it is how you know a migration is safe. Every `decode` and
`inspect` prints it:

```
fidelity report (v3) — what brygge imported, and how much is the source's own record
vs brygge's judgment. Authorship is Unverifiable (carried as the source claimed it; no target can verify it).

  preserved: 128 atom(s), 3 ref(s), 512 blob(s), 1048576 content byte(s)
  derived:   brygge's judgment, not the source's fact — a later brygge version could differ; ...
    reconstructed-changeset: 128
  not history (no content or claim lost): 3
  dropped (recorded loss):
    advisory-unreliable: 2
  flagged:   recorded, and why this import needs your attention:
    below-confidence-floor: 4
```

- **preserved** — carried faithfully, as the source recorded it.
- **derived** — brygge's *judgment*, not the source's fact (an inferred rename, a reconstructed CVS
  changeset, a convention-guessed SVN branch). A different brygge version might judge differently, so it is
  marked *in the object* — `inspect --atoms` shows exactly where. **If this section is non-empty, part of
  your import is brygge's interpretation, and you should know which part.**
- **not history** — ordinary storage layout brygge doesn't carry (packfiles, the working copy, reflogs):
  nothing was lost, so this is one line, not a list to worry about.
- **dropped (recorded loss)** — things not carried, but *recorded here*, never silently lost (advisory data
  like SVN `svn:mergeinfo`; working-copy transforms like keyword expansion).
- **flagged** — carried, but recorded as needing your attention (an SVN layout brygge could not follow,
  CVS changesets below the confidence floor). A flagged import exits `30`.
- **Authorship is always `Unverifiable`.** brygge faithfully carries who the source *claimed* authored
  something; it never asserts that claim was verified by anyone.

## What each source can and cannot promise (before you run)

Faithfulness means something different per source, so brygge tells you up front, before decoding starts.
Each source has a user guide with the details, including what it refuses and what you can do about it:

- **Git** ([guide](docs/src/guide/git.md)) — a real history graph from branches and tags, every object
  verified against its id. Renames are *inferred* only with `--infer-renames`, and are then marked
  `derived`. A submodule is carried as the path and commit it pins; its own repository is not read. A Git
  LFS pointer is carried as the pointer; the file it names is not read. Replace refs, grafts and shallow
  clones are among the shapes refused, and so is a repository format brygge does not read, such as
  reftable refs or a partial clone missing objects.
- **Mercurial** ([guide](docs/src/guide/hg.md)) — what the repository would publish (the changesets
  `hg clone` shares), every revision verified against its node. Renames and copies the source recorded
  come through as *stated*, not guessed. Subrepositories, largefiles, lfs and censored revisions are among
  the shapes refused.
- **Subversion** ([guide](docs/src/guide/svn.md)) — atomic revisions import as a stated spine. **Branches and
  tags are directory *convention***, so reconstructing them (opt-in, `--reconstruct-refs`) is `derived`.
  `svn:externals` is refused; `svn:mergeinfo` is dropped-with-record, never a merge parent.
- **CVS** ([guide](docs/src/guide/cvs.md)) — **there is no atomic commit**, so brygge *reconstructs*
  changesets by clustering per-file revisions. **Every CVS changeset is therefore `derived`**: a labelled
  reconstruction, not the source's record. Content and per-file history are faithful; a low-confidence
  reconstruction is flagged or refused. Branch history is imported with `--reconstruct-refs` (each branch's tree equals `cvs checkout -r`, its branch point marked as brygge's judgment); without it, the **main line** only. For CVS,
  `verify --against-source` checks *per-file content and deterministic reproduction*, **not** changeset
  correspondence, because there is no source changeset to check against.

## Exit codes (for scripts and CI)

`0` clean · `10` recorded loss (advisory/other drops) · `20` refused: a floor feature, an unsupported
format, or a resource ceiling · `30` flagged: a convention/confidence line was crossed (an SVN layout brygge
could not follow, or a CVS reconstruction below the floor) · `50` a `verify` check failed · `1` a runtime
failure (unreadable input, I/O, an internal decoder fault), or a `verify` whose requested source comparison
could not run (`incomplete`) · `2` a usage error (bad arguments, an option given to a source kind it does
not apply to). The machine output is specified in
[`docs/src/reference/machine-output.md`](docs/src/reference/machine-output.md).

## Going deeper

- **The documentation site:** <https://prikk-vcs.github.io/brygge/>, the same pages as `docs/src/`, built as a
  searchable book.
- **Design set:** `docs/src/brygge-01-requirements-spec` (what brygge must do), `-02-external-design` (its
  surface), `-03-threat-model` (what it defends and how). brygge parses untrusted input; the threat model
  is a first-class deliverable.
- **Reference:** the IR artifact format ([`docs/src/reference/ir-artifact-format.md`](docs/src/reference/ir-artifact-format.md),
  contract 0.4.0; brygge still reads 0.2.0 and 0.3.0) and the machine output ([`docs/src/reference/machine-output.md`](docs/src/reference/machine-output.md)).
- **Decisions:** `rfcs/`, one RFC per design decision; [`rfcs/README.md`](rfcs/README.md) indexes them by
  state.
- **Changes:** [`CHANGELOG.md`](CHANGELOG.md).
- **Contributing / maintaining:** start at
  [`HANDOFF.md`](docs/src/development/handoffs/HANDOFF.md) (status, invariants, architecture, the
  backlog, and how to build and gate), then
  [`GOVERNANCE.md`](docs/src/development/handoffs/GOVERNANCE.md) (who decides what) and
  [`ROADMAP.md`](ROADMAP.md).
- **`encode git` is brygge's own encoder.** For any other target, `encode <target>` runs an external encoder
  plugin (`brygge-encode-<target>`, found on `PATH`), labelled as not part of brygge; see
  [`docs/src/reference/writing-an-encoder.md`](docs/src/reference/writing-an-encoder.md) if you want to build
  one. `encode prikk` is reserved for the built-in prikk encoder (RFC 008), which still waits on prikk's import
  foundations (`ROADMAP.md`, Track B).
- **`transform` runs external transform plugins the same way** (`brygge-transform-<name>`, found on
  `PATH`), checking the plugin's own output for honesty before accepting it — see
  [`docs/src/reference/writing-a-transform.md`](docs/src/reference/writing-a-transform.md) if you want to
  build one.
