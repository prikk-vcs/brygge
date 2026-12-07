# brygge RFCs

Design decisions for brygge are recorded as RFCs, following the ecosystem's **five-folder lifecycle**
(the same one prikk and stikk use; the canonical policy is `done/000-rfc-lifecycle-policy.md`).

> New to brygge? Start at [`../docs/src/development/handoffs/HANDOFF.md`](../docs/src/development/handoffs/HANDOFF.md)
> for the whole map; this file is the authoritative record of RFC **state** (the folder an RFC lives in is
> the source of truth).

```
proposed/   a decision drafted for review, not yet settled
accepted/   settled — an implementer may build against it (each gets a handoff under handoffs/NNN-slug/)
done/       shipped — kept forever, never deleted
archive/    withdrawn or superseded, kept for the record
```

An RFC moves `proposed → accepted` when its design is settled and the owner has approved any decision
that is the owner's (see `GOVERNANCE.md`); `accepted → done` when the work ships. Every accepted RFC
gets a **program-design handoff** under `rfcs/handoffs/NNN-slug/` before implementation.

**The upstream contract is prikk RFC 113** (*History import foundations*), which lives in the prikk
repository, not here. brygge's RFCs realize the *decoder/IR/encoder* side of that contract; RFC 113
§4a's owner-open questions (OQ-1…OQ-3) were **ruled 2026-09-13** — see `ROADMAP.md`'s Track B for what
gates brygge's encode-to-prikk work now (prikk's own foundations being accepted).

## RFC index (planned)

Numbering is brygge's own. **Track A** (decode → IR) depends on nothing in prikk and is buildable now;
**Track B** (encode → prikk) past a reviewable proposal is gated on prikk's own foundations being
accepted (the owner's OQ-1…OQ-3 are already ruled; see `ROADMAP.md` Track B). Build order follows the
difficulty gradient (requirements §7).

| RFC | Scope | Track / Phase | Gate |
|---|---|---|---|
| **001** | **IR foundations & obligations** — the intermediate representation satisfying `IR-1…IR-6` / `IX-01…07`: faithfulness-with-provenance, per-atom epistemic status, opaque source ids, the loss boundary, encoder-agnostic, versioned | A0 | none — **first** |
| **002** | **Honesty & provenance machinery** — derived-vs-stated marking, loss-boundary recording, the fidelity summary recoverable from the objects (HO-1/2/4, FS-02) | A0 | none |
| **003** | **Determinism, IR artifact format & versioning, integrity digest** — VF-1, IX-07, tamper-detectability (C-3b) | A0 | none |
| **009** | **Dependency-surface & supply-chain policy** — `gix` vs `libgit2`, FFI isolation, `cargo-deny`/`cargo-audit` gates (INV-4/INV-5) — *security-foundational, brought early* | A0 | none — **early** |
| **004** | **Git decoder** — identity inference (renames marked derived), the floor mechanism | A1 | decode: none · floor contents: OQ-3 |
| **005** | **Mercurial decoder** — stated renames (SRC-H2); named-branch/bookmark/phase/obsmarker handling | A2 | decode: none · floor contents: OQ-3 |
| **006** | **Subversion decoder** — branch reconstruction by convention (derived), mergeinfo discipline | A3 | decode: none · floor contents: OQ-3 |
| **007** | **CVS decoder** — changeset reconstruction, lossy-but-labelled verdict (SRC-C3) | A4 | decode: none · floor contents: OQ-3 |
| **008** | **prikk encoder** — reserved; conforms to prikk's import foundations once they exist (ROADMAP Track B1) | B1 | prikk theme 17 |
| **011** | **IR contract re-cut** — tagged records with a critical bit, a strict canonical form, typed flags, copies with their source point, text as bytes, carried extras (owner ruling D-1) | 0.1.0 | accepted; OQ-A ruled (`0.2.0`) |

The list will grow (a second-target encoder RFC to prove PU-3; further sources under "etc."). Each RFC
is written by the architect and reviewed/approved per `GOVERNANCE.md`.

## State

**brygge 0.13.2 is released (2026-12-07), the second patch on 0.13.0, Read what Git reads (2026-12-04). Artifacts are still IR contract `0.4.0`; brygge
still reads contracts `0.2.0` and `0.3.0`.** Since 0.1.0 (2026-09-24), all four
sources on the gradient
decode into the IR (contract `0.2.0`, RFC 011; its artifacts are now written as contract `0.4.0`, RFC
021). The RFCs that 0.1.0 implements
are in `done/`.
RFC 010 is done: increment 1 shipped in 0.1.0, increments 3, 3b and 5 in 0.2.0, and the need behind increments
2 and 4 was met by RFC 015 (0.5.0) and RFC 020 (0.9.0). RFC 012 (Release automation) is done in 0.1.1.
RFC 013 (Source reach) is done in 0.3.0. RFC 014 (Hardening)
is done in 0.4.0. RFC 015 (Scale at real size) and RFC 016 (Arch Linux packaging) are done in 0.5.0.
RFC 017 (Extensibility) is done: Parts A and B in 0.6.0, Part C in 0.7.0, as designed by RFC 018. RFC 018
(Contract 0.3.0: compact artifacts, and transforms that record themselves) is done in 0.7.0. RFC 019
(Git as a target, with Amendment A, Subversion branch lines) is done in 0.8.0. RFC 020 (Subversion at
real size and shape: the shared tree, the ceilings re-expressed, the layout options) is done in 0.9.0.
RFC 021 (Git submodules, carried as pinned references; contract 0.4.0's identity rule) is done in
0.10.0. RFC 022 (Long runs: a clean stop by a silent watchdog, and progress on a terminal) is done in
0.11.0. RFC 023 (Git LFS pointers, named) is done in 0.12.0. RFC 024 (Read what Git reads) is done in 0.13.0. RFC 025 (The same bytes, sooner) is accepted for 0.14.0. Per the lifecycle policy, **the folder an RFC lives in is the source of truth for its state**. This
table is the index the policy asks each project to keep, grouped by state as RFC 000 recommends. Update it
in the same commit that moves an RFC between folders.

### Accepted

| RFC | Scope | Handoff(s) |
|---|---|---|
| [025](accepted/025-the-same-bytes-sooner.md) | The same bytes, sooner (0.14.0): `decode hg` keeps the last revision it rebuilt, as Mercurial does; one bounded, ordered, parallel pattern (`brygge_ir::parallel`, `std` only) for reading artifacts, reading Git file contents and compressing; every output, refusal and first failure unchanged, byte for byte | `handoffs/025-the-same-bytes-sooner/` |

### Done

| RFC | Scope | Handoff(s) |
|---|---|---|
| [000](done/000-rfc-lifecycle-policy.md) | RFC lifecycle policy: brygge uses the **5-folder variant** (`proposed → accepted → done`, plus `archive/` and optional `draft/`) | — |
| [001](done/001-ir-foundations.md) | IR foundations & obligations. Implemented (0.1.0) | `handoffs/001-ir-foundations/` |
| [002](done/002-honesty-and-provenance-machinery.md) | Honesty & provenance machinery. Implemented (0.1.0) | (folded into 001's handoff) |
| [003](done/003-determinism-format-and-versioning.md) | Determinism, IR artifact format & versioning, integrity digest. Implemented (0.1.0), as re-cut by RFC 011 | (folded into 001's handoff) |
| [004](done/004-git-decoder.md) | Git decoder. Implemented (0.1.0) | `handoffs/004-git-decoder/` |
| [005](done/005-mercurial-decoder.md) | Mercurial decoder. Implemented (0.1.0) | `handoffs/005-mercurial-decoder/` |
| [006](done/006-subversion-decoder.md) | Subversion decoder. Implemented (0.1.0) | `handoffs/006-subversion-decoder/` |
| [007](done/007-cvs-decoder.md) | CVS decoder. Implemented (0.1.0) | `handoffs/007-cvs-decoder/` |
| [009](done/009-dependency-surface-and-supply-chain-policy.md) | Dependency-surface & supply-chain policy. Implemented (0.1.0) | `handoffs/009-dependency-surface-and-supply-chain-policy/` |
| [010](done/010-bounded-memory-and-streaming.md) | Bounded memory & streaming: increment 1 shipped in 0.1.0, increments 3, 3b and 5 in 0.2.0; increments 2 and 4 not built, their need met by RFC 015 (0.5.0) and RFC 020 (0.9.0). Done (2026-12-02) | `handoffs/010-bounded-memory-and-streaming/` |
| [011](done/011-ir-contract-recut.md) | IR contract re-cut before the first release (supersedes parts of 001/002/003; contract `0.2.0`). Implemented (0.1.0) | `handoffs/011-ir-contract-recut/` |
| [012](done/012-release-automation.md) | Release automation: CI on Linux, macOS and Windows; tag-triggered, owner-approved publication (crates.io trusted publishing); binaries with provenance; GitHub release from the CHANGELOG. Implemented in 0.1.1, the first release cut by `release.yml`. Done (2026-12-02) | `handoffs/012-release-automation/` |
| [013](done/013-source-reach.md) | Source reach (0.3.0): hashed Mercurial store paths, SVN delta dumps (svndiff0), CVS branch history | `handoffs/013-source-reach/` |
| [014](done/014-hardening.md) | Hardening (0.4.0): mutation tests of every untrusted parser on stable Rust (quick in every test run, deep on parser or dependency changes and at each cut, under a memory cap); real-world validation on public repositories | `handoffs/014-hardening/` |
| [015](done/015-scale-at-real-size.md) | Scale at real size (0.5.0): a streaming artifact writer, a disk-backed content store (with `--spill-dir`), a streaming reader; peak memory tracks metadata, not total content; artifacts byte-identical | `handoffs/015-scale-at-real-size/` |
| [016](done/016-arch-linux-packaging.md) | Arch Linux packaging (0.5.0): `brygge` (source) and `brygge-bin` on the AUR, rendered, built and checked in an Arch container, and pushed by `release.yml` | `handoffs/016-arch-linux-packaging/` |
| [017](done/017-extensibility.md) | Extensibility: the IR as the extension point (an encoder guide, an unsupported reference IR → Git encoder), external encoder plugins (`brygge encode <target>`), and honest transforms with the next contract revision. Parts A and B done in 0.6.0; Part C done in 0.7.0, as designed by RFC 018 | `handoffs/017-extensibility/` |
| [018](done/018-contract-0.3.0.md) | Contract 0.3.0 (0.7.0): compact artifacts (DEFLATE frames, blobs grouped by path, the digest over the logical content) and transforms that record themselves (a chain, a `Transformed` status, `brygge transform` with brygge's output check); reads 0.2.0 artifacts. Done in 0.7.0 | `handoffs/018-contract-0.3.0/` |
| [019](done/019-git-target.md) | Git as a target (0.8.0): `brygge encode git`, checked against the artifact; `verify --against-target git`; `brygge transform authors`; Subversion `--branch-lines` and the CVS `trunk` main line (Amendment A). Done in 0.8.0 | `handoffs/019-git-target/` |
| [020](done/020-subversion-at-real-size-and-shape.md) | Subversion at real size and shape (0.9.0): the decoder's tree shares unchanged directories between revisions, so a copy costs O(depth), not O(files); the ceiling `max_retained_entries` is replaced by `max_tree_nodes`; `--layout-trunk`/`--layout-branches`/`--layout-tags` name a non-standard layout, each changing only its own container. Done in 0.9.0 | `handoffs/020-subversion-at-real-size-and-shape/` |
| [021](done/021-git-submodules.md) | Git submodules, carried as pinned references (0.10.0, contract 0.4.0): the Git floor's `submodule` item removed under conditions A and B; the submodules' own repositories never read; the identity rule (a contract may add fields, but never re-encode an existing one). Done in 0.10.0 | `handoffs/021-git-submodules/` |
| [022](done/022-long-runs.md) | Long runs (0.11.0): progress on a terminal, and a clean stop (OP-02, OP-03), by a silent watchdog that removes what brygge made, with `std` only, no `unsafe` and no new dependency. Done in 0.11.0 | `handoffs/022-long-runs/` |
| [023](done/023-git-lfs-pointers-named.md) | Git LFS pointers, named (0.12.0, "Nothing unsaid"): carried unchanged, and every report names them and says the files they name were not read, imported or verified; no contract, artifact or floor change. Done in 0.12.0 | `handoffs/023-git-lfs-pointers/` |
| [024](done/024-read-what-git-reads.md) | Read what Git reads (0.13.0): Git's own repository format rule applied before reading; a format brygge does not read (reftable, refs or objects kept elsewhere, an unknown extension, a partial clone missing objects) refused by name, exit 20; no contract, artifact or floor change. Done in 0.13.0 | `handoffs/024-read-what-git-reads/` |

### Proposed

None currently.

### Archive

None currently.

### Reserved / upcoming

- **008 — prikk encoder.** Reserved (not yet written); conforms to prikk's import foundations once they
  exist (ROADMAP Track B1, gated on prikk's own foundations being accepted — the owner's OQ-1…OQ-3 are
  already ruled).
