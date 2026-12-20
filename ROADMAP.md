# brygge — Roadmap

How brygge gets from a design set to a dependable migration tool. This is a **direction with
milestones**, not a dated schedule: work ships when it is correct, tested, and honest. Requirement and
design ids (e.g. `PR-4`, `IX-06`, `HO-1`, `INV-2`) refer to the design set in
[`docs/src/`](docs/src/) (`brygge-01` requirements, `brygge-02` external design, `brygge-03` threat
model). The governing upstream is prikk **RFC 113** (the import contract; accepted, owner-ruled
2026-09-13).

> **Status (2026-12-20): brygge 0.14.1 is released, Installs without a warning** (a patch on
> 0.14.0), after 0.14.0 (The same bytes, sooner, RFC 025), 0.13.2 (encode git writes what brygge
> decided, a patch on 0.13.1), 0.13.1 (The same memory for older artifacts, a patch on 0.13.0),
> 0.13.0 (Read what Git reads, RFC 024), 0.12.0 (Nothing unsaid, RFC 023), 0.11.0 (Long runs, RFC
> 022), 0.10.0 (Git submodules, RFC 021), 0.9.0 (Subversion at real size and shape, RFC 020), 0.8.1
> (a security patch on 0.8.0, amplification bounds), 0.8.0 (Git as a target, RFC 019 and Amendment
> A), 0.7.1 (Rust 1.100 and the AUR), 0.7.0 (Contract 0.3.0), 0.6.0 (Extensibility), 0.5.0 (Scale
> at real size), 0.4.0 (Hardening), 0.3.1 (Security), 0.3.0 (Source reach), 0.2.0 (Scale), 0.1.1
> (Windows, and release automation) and 0.1.0 (the first release).
> All four sources (Git, hg, SVN, CVS) decode into the IR (contract 0.2.0, RFC 011); artifacts are
> written as contract 0.4.0, and brygge still reads 0.2.0 and 0.3.0 (see `CHANGELOG.md`). `brygge encode
> git` writes a new bare Git repository from an artifact, checked against it before it is handed over.
> A Git submodule is carried as a pinned reference (its path and the commit id it pins), never its own
> repository, and `encode git` writes it back; every report says so. A long `decode`, `encode git`,
> `transform` or `verify --against-source` stops cleanly, leaving nothing behind, and reports progress
> on a terminal. Every report names the Git LFS pointers it carries, and says the files they name were
> not read. A Git repository is read only as Git itself would read it, or refused by name. Next: **to be
> planned**. brygge is
> in **v0 development**: breaking changes made to
> improve or fix it are acceptable, and are stated in the release notes. Track B (encode → prikk):
> **prikk decides, brygge informs proactively**. brygge sends its import requirements to prikk; the encoder
> is built once prikk's import foundations exist (see Track B). For the invariants, the architecture and
> how to build, read [`HANDOFF.md`](docs/src/development/handoffs/HANDOFF.md).

## Guiding rules (constant across the roadmap)

- **Design before implementation.** Requirements → external design → threat model → **RFC + handoff** →
  implementation → tests → example. Never inverted. (Owner's standing directive.)
- **The owner's design philosophy decides close calls:** *finally clean, safe and secure, robust and
  sophisticated design*. APIs and the user experience must not let anyone be confused or misunderstand:
  one name per concept, nothing silently ignored, approximated or implied.
- **Two tracks, deliberately decoupled.** The **decode → IR (intermediate representation) track** depends
  only on the (decades-stable) source systems and on nothing in prikk, so it is what brygge stabilizes
  first (PU-6). The **encode-to-prikk track** follows prikk; it never blocks the first track.
- **prikk decides; brygge informs, proactively.** prikk is the primary project and owns its import
  contract. brygge knows an importer's requirements best, so it **proactively** sends prikk its
  requirements (with rationale and evidence) and its questions, whenever they are needed.
  - It states needs, constraints and, where useful, options with trade-offs.
  - It never presses prikk to design in the direction brygge would like, never presents a brygge design as
    prikk's, and never ships anything that could set a precedent for prikk (prikk RFC 113 §6).
  - brygge then conforms to what prikk decides.
  - Letters are sent only with the owner's authorization.
- **Honesty is a security property, not a feature** (INV-1). No milestone ships a surface that could
  read as native/verified imported history.
- **Carry the weight at the boundary** (INV-4/INV-5). Heavy decoder deps stay isolated behind the
  decoder crates; brygge output is consumable/checkable with only the target's own surface.
- **The difficulty gradient is the build order** (requirements §7): Git → Mercurial → SVN → CVS, each
  de-risking the IR before the next stresses it.

---

## Track A — decode → IR (stabilize the first half)

The near-term product. Complete and useful with no encoder and no prikk (PU-1).

### Phase A0 — Foundations (the IR and the tool spine) — built
The substrate every decoder and encoder shares.
- The **IR internal representation** satisfying `IR-1…IR-6` / `IX-01…07`: faithfulness-with-provenance,
  per-atom epistemic status, opaque source ids first-class, the loss boundary, encoder-agnostic,
  versioned (RFC 001).
- The **honesty machinery** (RFC 002): derived-vs-stated marking, loss-boundary recording, and the
  fidelity summary **recoverable from the objects** (HO-1/HO-2/HO-4, FS-02).
- **Determinism, the IR artifact format, versioning, and an integrity digest** (RFC 003): `VF-1`,
  `IX-07`, and the tamper-detectability the threat model needs (C-3b).
- The **dependency-surface & supply-chain policy** (RFC 009): `gix` vs `libgit2`, FFI isolation,
  `cargo-deny`/`cargo-audit` gates (INV-4).
- The **tool spine**: the command surface (CL-*), machine-readable output (CL-07), outcome-class exit
  codes (CL-08).

### Phase A1 — Git decoder — built (M1)
- Content, ancestry and messages as claims (PR-1/2/3); commit SHAs and signatures preserved opaquely
  (PR-4); inferred renames marked derived with their parameters (HO-1); against-source verification
  (VF-2); the owner-ratified floor (FA-3).

### Phase A2 — Mercurial decoder — built (M2)
- Validates the IR's cross-source claim (IX-06) with a source that often **states** renames (SRC-H2).
  Named branches vs bookmarks, phases, obsmarkers handled per SRC-H3.

### Phase A3 — SVN decoder — built (M3)
- Branch identity reconstructed by convention as **derived** records (SRC-S1); mergeinfo
  dropped-with-record, never promoted (SRC-S2).

### Phase A4 — CVS decoder (honest, lossy, labelled) — built (M4)
- Changeset reconstruction by clustering, every changeset marked derived (SRC-C1/C2); the surface states
  **before running** that a VF-2-faithful import is not achievable (SRC-C3/FS-06).

## Track B — encode → target (prikk decides, brygge informs)

The owner's rulings of 2026-09-23 replace the earlier B0 "interim proposal" plan. An interim, prikk-shaped
format from brygge would be built to be thrown away, and it could set a precedent for prikk's own import
design (prikk RFC 113 §6).

### Phase B0 — requirements to prikk (proactive, no code) — letter 001 sent 2026-09-23, answered
- **prikk letter 004 (2026-10-15)** withdrew the hours figure, and gave release-build `seal`
  measurements (see the B1 risk below). brygge's reply 003 (the figure removed; a read-back; prikk's offer to measure a shape accepted
  for when its import work is scheduled) was authorized by the owner the same day.
- **Letter 001** (an importer's requirements and questions) was sent with the owner's authorization. prikk
  answered the same day (its replies 001 and 002).
- **What prikk has settled, and brygge builds to:**
  - **Derived marks live at the operation**, in the object the importer writes (RFC 113 §4.2).
  - **The importer is prikk's own import command, run by an adopted maintainer.** brygge's encoder
    produces unsigned material and **never touches signing** (a prikk architect ruling from §4.3/§4.4
    and brygge's no-key constraint).
  - **prikk re-checks its floor at admission, always.** brygge's pre-flight is a convenience for users,
    never an authority.
  - **Source times and author names are claims carried in the import statement.** A prikk patch has no
    author-name field, and no object's own timestamp carries a source time.
  - **An import attestation pins `created_at` to the zero sentinel, and its whole payload is
    identity-bearing,** so re-imports reproduce ids (brygge's UD-4, ruled by prikk).
  - **Personal data:** identities are carried as-is; pseudonymisation is a later owner decision on the
    target side.
  - **Git submodules (brygge letter 008, sent 2026-11-26):** contract 0.4.0 (brygge 0.10.0) carries a submodule as a
    pinned reference (its path and the commit it pins), never its repository. brygge's prikk encoder will refuse one by
    name until prikk decides. The letter informs, and asks nothing.
  - **Git LFS pointers (brygge letter 009, sent 2026-12-03):** brygge 0.12.0 names them in every report; the
    IR is unchanged, a pointer being an ordinary blob. brygge's prikk encoder will carry the pointer text with that
    statement unless prikk decides otherwise. The letter informs, and asks nothing.
  - **Path rules (prikk 0.57.0; brygge letter 007, prikk reply 006, 2026-11-14):** non-ASCII names in NFC
    only, a frozen table of refused characters, and one canonical caseless key per path; `seal` refuses a
    state holding two paths with one key, and `verify` warns only when a *tip* holds one. **brygge's
    pre-flight calls prikk's own functions** (`canonical_caseless_key`, `first_refused_character`,
    `non_nfc_spelling` in `prikk-object`), never a mirror, with `prikk-object` pinned to the version of the
    `prikk` that will admit the import. They are public items of a v0 crate, not yet a promised interface,
    so the pin is exact. The dependency enters only the encoder crate, under RFC 009's review.
- **Direction, still owed by prikk's foundations design:**
  - provenance per import, with per-atom source identifiers inside it (a prikk format change);
  - the floor published in a checkable form;
  - how non-UTF-8 author text is carried (silent transcoding is ruled out);
  - where imported **messages** go: a prikk patch has a message field, so the choice is that field
    (where valid UTF-8), the import statement, or both. It is not yet ruled (prikk reply 003);
  - how `NodeId`s are authored from brygge's evidence. prikk will send that rule to brygge before
    implementing it.
  - how an import meets a **past state whose paths collide** under the caseless key: refused, carried,
    or renamed with a recorded loss. brygge measured eza (14 of 3,499 commits) and fish-shell (6 of 23,576),
    both with clean tips; prikk recorded it on its import row and will ask for Mercurial, Subversion and
    CVS figures when the design opens.

### Phase B1 — the prikk encoder (RFC 008)
- **Starts** once prikk's architect has accepted the RFC 113 foundations design (after the owner schedules
  prikk's import theme, prikk ROADMAP theme 17).
- brygge's RFC 008 then **conforms** to that design. It produces unsigned material for prikk's import
  command, and it enforces prikk's floor as a pre-flight that reports every refusal before anything is
  written.
- Gaps found while conforming go back to prikk as further letters (requirements or questions), never as
  a proposed prikk design.
- **Risk — feasibility at scale (open, prikk-side; restated per prikk letter 004, 2026-10-15).**
  - **prikk's earlier hours projection is withdrawn** (it came from an unoptimized build). brygge sized
    nothing against it.
  - **What prikk measured instead, in release builds** (its RFC 139 profile `prikk-self`, three histories
    built block by block, medians):
    - **before (0.47.0):** one `seal` at depth 1,024 took 4.5–5.0 s and about 1.8 GiB, growing with depth,
      because `seal` walked the whole ancestor lineage;
    - **since 0.48.0 (2026-09-30):** `seal`, `merge` and `sync seal` start from the nearest
      maintainer-signed checkpoint (every 64th block) and fold at most 63 blocks. At depth 1,024, an
      ordinary `seal` takes 0.12 s and about 30 MiB, and a checkpoint-writing `seal` 1.8 s. Building to
      1,024 took 279 s, against 1,947 s before;
    - **it is not flat:** at depth 2,048 an ordinary `seal` averaged 1.7 s, and building took 1,308 s. The
      fold and the checkpoint write grow with the **tree's size**, not with depth.
  - **When the full walk still happens:** a checkpoint no adopted maintainer signed, or one more than 63
    blocks back, is not used; and the first `seal` after an upgrade walks the whole history once.
  - **Deepest measured: 2,048 sealed blocks.** prikk does not estimate beyond it, and real migrations are
    10⁴–10⁶ commits. prikk has not re-measured on 0.52.0, which did not change how `seal` derives its
    state.
  - **What decides a deep import now:** the number of blocks it writes, and the per-seal cost at that
    depth, which grows with the tree's size.
    - **Batching** atoms into fewer, larger blocks still divides the number of seals. The batching policy
      is prikk's foundations decision. brygge's IR keeps atom boundaries, so either policy can be encoded.
    - **Memory** is no longer the first limit at measured depths.
  - **Also paid by an import:** `commit` baseline reconstruction (prikk RFC 136 increment 2c; letter 004
    does not restate its status).
  - **brygge's plan:** size nothing beyond what prikk has measured. prikk offers to measure a shape brygge
    describes: commits, files per commit, atoms per block. brygge can supply measured shapes of real
    repositories from its IR when prikk's import work is scheduled.

### Phase B2 — a second target encoder: Git (the owner, 2026-11-14) — **built (0.8.0)**
- **The target:** Git, officially supported, so Subversion → Git and CVS → Git migrations go through brygge,
  with every derivation and every loss still recorded. It ranks **below prikk**: B1 always comes first, and
  B2 is scheduled only while B1 waits on prikk.
- **Proves PU-3:** a non-prikk target's encoder written against the IR alone, with no brygge change.
- **Starts from** `examples/encode-git` (IR → a `git fast-import` stream). It is an unsupported example today;
  supporting it officially is a decision for its own RFC.
- **The RFC settles, before any code:**
  - a built-in `encode git`, or a supported plugin;
  - where the derived marks and the recorded losses go in Git (trailers, notes, a report beside the
    repository), so that the result never reads as the source's own record (INV-1);
  - deterministic output: the same artifact gives the same commit ids;
  - how the result is checked against the artifact.
- **Optionally later:** a snapshot target, to prove the IR privileges no identity model (IX-05).

---

## Release plan (authorized by the owner 2026-09-23)

| Release | Theme | Scope | Entry | Exit (in addition to the gate suite) |
|---|---|---|---|---|
| **0.1.0** — first published release (**released 2026-09-24**) | **Honest decode** | The intake review's correction set: the `verify --internal` checks, CVS mainline-only with its user guidance, text/path integrity, non-history exclusion, resource bounds, output neutralization, the three-verb CLI (`decode`/`inspect`/`verify`), the narrowed public API; **RFC 011 (the IR contract re-cut)**; per-source user guides (the published VF-5 statements); threat model v0.3; `CHANGELOG.md` | The owner's rulings on the intake review (done 2026-09-23) | Every correction closed with its tests; RFCs 001–007 and 009 moved to `done/` as "Implemented (0.1.0)"; release notes; the owner authorizes the cut |
| **0.1.1** — patch (**2026-09-24**) | **Windows, and release automation** | 0.1.0 did not build on Windows; CI proves Linux (x86_64, arm64), macOS and Windows; releases are cut by the owner-approved workflow of RFC 012, with prebuilt binaries | 0.1.0 released | Four platforms green; the first release cut by `release.yml` |
| **0.2.0** (**released 2026-09-24**) | **Scale** | Batch A: bench scenarios for Git, CVS delta chains and large SVN dumps, and a baseline on 0.1.1. Batch B, ranked by the batch A baseline: RFC 010 increments 5 (Git snapshot retention bound: 11.7× lower peak at 20k commits), 3 (CVS trunk reconstruction in one pass: 197× faster at 5k revisions per file) and 3b (CVS clustering overlap, which increment 3 revealed); increment 2 (SVN dumpstream iterator) and increment 4 (streaming writer) deferred by measurement, since every peak now tracks the IR itself (a constant multiple of content, or about 5 KiB per atom for history-heavy repositories). Batch C: maintenance (the version-free CVS reason, closing `RR-cvs-read-toctou`, an mdBook CI cache) | 0.1.1 released | Before/after measurements recorded per increment; byte-identical output for every decoder except the intended CVS reason text; four platforms green |
| **0.3.0** (**released 2026-09-25**) | **Source reach** | hg store path encoding completed (hashed `dh/` long paths, reserved names, `.i`/`.d` directories); SVN delta dumps (svndiff0 from `svnadmin --deltas` and `svnrdump`, with property deltas; closes `RR-svn-special-toggle`); CVS branch history (with `--reconstruct-refs`, nested branches included); the IR reader's canonical-order fix and one ref per Mercurial named branch (both fix every earlier release); CVS adaptive clustering windows deferred (OQ-3); CVS vendor branches after clearing deferred (OQ-6) | 0.2.0 released; per-item RFC amendment and security review | Each lifted limit has fixtures against real tools |
| **0.3.1** — patch (**released 2026-10-17**) | **Security** | RUSTSEC-2026-0344 (`ruzstd` 0.9.1; zstd blocks and windows bounded before allocation); MSRV 1.87 | 0.3.0 released | The supply-chain gate green; the threat model v0.7 |
| **0.4.0** (**released 2026-10-20**) | **Hardening** | Mutation tests of every untrusted parser and the IR artifact reader, on stable Rust with no new dependency or feature: quick in every test run; deep, under a memory cap, when parser code or `Cargo.lock` changes and at each release cut; real-world validation on public repositories of each source kind (results and import shapes recorded); the broken-pipe fix | 0.3.1 released; RFC 014 accepted | Every mutation module passes at both depths; the deep job proven on a parser change; the corpus results recorded |
| **0.5.0** (**released 2026-10-21**) | **Scale at real size**, and **the AUR** | Measure first (where a real decode's peak goes); a streaming artifact writer; a disk-backed content store during decoding (`--spill-dir` to place it); a streaming reader for `verify`/`inspect`; **RFC 016:** `brygge` and `brygge-bin` published to the AUR by the release workflow, built and checked in an Arch container first. Peak memory tracks the history's metadata, not its total content; artifacts byte-identical (the format is unchanged) | 0.4.0 released; RFC 015 accepted | fish-shell and TortoiseHg decode and verify on an ordinary machine; byte-identity on every fixture, the bench and the real corpus |
| **0.6.0** (**released 2026-10-29**) | **Extensibility** | The IR as the official extension point: an encoder author's guide, and an **unsupported**, labelled reference encoder from IR to Git (`git fast-import`); external encoder plugins, `brygge encode <target>` → `brygge-encode-<target>` on `PATH`, with the artifact verified first and honest labelling (this amends the external design's CL-03) | 0.5.0 released | The reference encoder round-trips a Git fixture (differences only where the IR records a loss); plugin discovery and refusals tested |
| **0.7.0** (**released 2026-10-30**) | **Contract 0.3.0: compact artifacts and honest transforms** | A compressed blob encoding with a pinned, deterministic codec (RFC 015 OQ-1), and transforms (middlewares) that record themselves (a transform chain, and a `Transformed` derivation kind; RFC 017 D-4). **One contract change for both;** prikk's view asked by letter | Its RFC opens when 0.5.0 is released, or earlier if prikk's import design needs smaller artifacts | Defined by its RFC |
| **0.7.1** — patch (**released 2026-11-21**) | **Rust 1.100 and the AUR** | the test-harness fix, the AUR `.SRCINFO` architectures | 0.7.0 released | CI green on Rust 1.100; the AUR packaging job green; the threat model re-verified for 0.7.1 |
| **0.8.0** (**released 2026-11-24**) | **Git as a target** | RFC 019: `brygge encode git`, a supported encoder that writes a bare Git repository from an artifact, every commit labelled with `Brygge-` trailers, then checked against the artifact by brygge's own Git decoder; a supported authors map (`brygge transform authors`); Subversion branch lines (`decode svn --branch-lines`, RFC 019 Amendment A); the CVS `trunk` main line; `faster-hex` 0.10.1 (RUSTSEC-2026-0306); two released faults fixed (a Subversion copy-record duplicate, and an `Edit` transform refusal) | RFC 019 accepted (2026-11-21); B1 still waiting on prikk | Subversion, CVS, Mercurial and Git → Git on the real corpus, each passing the check; deterministic commit ids; the threat model updated |
| **0.8.1** — patch (**released 2026-11-25**) | **Security: amplification bounds** | four declared ceilings (tree entries, copy expansion, retained snapshots, artifact operations) | 0.8.0 released | the corpus byte-identical; the threat model v0.13 |
| **0.9.0** (**released 2026-11-26**) | **Subversion at real size and shape** | RFC 020: the Subversion tree shares unchanged directories, so memory follows the history's size, not tags × files (the 0.8.1 ceilings stop mattering for real repositories); `--layout-trunk`, `--layout-branches`, `--layout-tags`, including `--layout-trunk .` for a repository with no layout | RFC 020 accepted (2026-11-25); B1 still waiting on prikk | every decode byte-identical to 0.8.1; the N-tags benchmark linear in N; codeblocks' peak against 0.8.1's; a layout-less repository encoded to Git; the threat model updated |
| **0.10.0** (**released 2026-11-27**) | **Git submodules** | RFC 021: a Git submodule is carried as a pinned reference (its path and the commit id it pins), never its own repository; contract 0.4.0 (an entry's content is a blob or a submodule); `encode git` writes it back; every report says the submodules' repositories were not read, imported or verified | RFC 021 accepted (2026-11-26); letter 008 to prikk sent before release; B1 still waiting on prikk | jq decodes, verifies against its source and encodes to Git with its submodule at the same path and commit; every other corpus entry the same history as 0.9.0; the threat model updated |
| **0.11.0** (**released 2026-12-01**) | **Long runs: progress, and a clean stop** | RFC 022 (OP-02, OP-03): a stop removes what brygge made (its temporary artifact, `encode git`'s partial repository and its `git` child) and says so in one sentence; a stop no program can catch is named on the next run; progress on a terminal only, with the running honesty counts; `std` only, no `unsafe`, no new dependency | RFC 022 accepted (2026-11-28) | proved on Linux, macOS and Windows in CI before the rest is built; nothing left after a stop; every normal output, exit code and artifact unchanged |
| **0.12.0** (**released 2026-12-03**) | **Nothing unsaid** | RFC 023: every report, `verify` included, names the Git LFS pointers an import carries and says the files they name were not read, imported or verified, as for submodules; no contract or artifact change. Batch B: every published page re-read and corrected, each decoder's table of refused shapes checked against the code in CI | RFC 023 accepted (2026-12-02); letter 009 to prikk authorized | every corpus artifact byte-identical to 0.11.0's; one public Git LFS repository decoded, verified against its source and encoded to Git; the threat model updated |
| **0.13.0** (**released 2026-12-04**) | **Read what Git reads** | RFC 024: before reading a Git repository, brygge applies Git's own repository format rule, and reads what Git would read or refuses it by name (exit 20): refs or objects kept elsewhere (a security fix: a `refStorage` path gave a false `corresponds`), reftable, an unknown extension, a format version other than 0 or 1, a partial clone missing objects; no floor, contract or artifact change | theme, class and reftable ruled by the owner (2026-12-03); RFC 024 accepted (2026-12-03) | every corpus artifact byte-identical to 0.12.0's; review 239's six repositories refused by name, the refStorage-path one never `corresponds`; the threat model updated |
| **0.13.1** — patch (**released 2026-12-06**) | **The same memory for older artifacts** | `verify --against-source` on an artifact from an earlier brygge version keeps file content on disk; since 0.7.0 it held all of it in memory (tortoisehg-thg about 1.8 GB, fish-shell stopped at 8 GiB); `Edit::finish` states its memory cost | 0.13.0 released; the owner's authorization (2026-12-05) | the cross-version check within 5% of the same-version one on eza, tortoisehg-thg and fish-shell; the corpus byte-identical at the same stamp; the threat model v0.19 |
| **0.13.2** — patch (**released 2026-12-07**) | **encode git writes what brygge decided** | `encode git` names its repository on every `git` call and writes SHA-1 with `files` refs itself, so Git 3.0's announced defaults (`safe.bareRepository=explicit`, reftable, SHA-256) cannot break it or change its result; `verify --against-target` names the repository the same way; a `HEAD` Git cannot read is reported as Git said | 0.13.1 released; the owner's authorization (2026-12-06) | a test under simulated Git 3.0 defaults on every push; a real Git 2.56.1 built with `WITH_BREAKING_CHANGES`, once; every result byte-identical at the same stamp; the threat model v0.20 |
| **0.14.0** (**released 2026-12-20**) | **The same bytes, sooner** | RFC 025: `decode hg` keeps the last changelog and manifest revision it rebuilt, as Mercurial does; `verify`, `decode git`'s file reads and the artifact writer run on up to 8 threads through one ordered, bounded pattern (`brygge_ir::parallel`, `std` only); each stage's added memory a stated constant; no option, dependency or `unsafe`; fixes `encode git --out` with a relative path (broken in 0.13.2) | the owner's question on performance (2026-12-06); the measurement P0; RFC 025 accepted (2026-12-07) | each batch at least 10% faster on its target, or dropped (the writer: no slowdown); every result byte-identical with 1 and 8 threads, and to 0.13.2's at the same stamp; the threat model v0.21; `encode git` and `verify --against-target` with relative paths, tested on every platform |
| **0.14.1** — patch (**released 2026-12-20**) | **Installs without a warning** | `Cargo.lock` names `serde`, `serde_core` and `serde_derive` 1.0.230; 1.0.229, yanked by its authors on 2026-12-08, made `cargo install --locked brygge` print three warnings; brygge never builds serde, so its binary is byte-identical apart from the version | 0.14.0 released; the owner's authorization (2026-12-20) | the same binary before and after the lock change; `cargo audit` shows only the nine `heapless` warnings; installing the published crate prints no `yanked` warning; the threat model re-verified |
| **B0** | **Requirements to prikk** | Letter 001: an importer's requirements and questions (no code) | RFC 011 accepted | **Done 2026-09-23:** sent and answered (see Track B0) |
| **B1** | **prikk encoder** | RFC 008, conforming to prikk's import foundations | prikk's foundations accepted (see Track B) | Per RFC 008 |
| **1.0.0** | — | The owner's decision alone. Its criteria are to be restated when 1.0 is discussed (the former "prikk proposal encoder (B0)" criterion was withdrawn with B0) | — | — |

**0.1.0 also includes the hg *published view*:** secret and hidden changesets are excluded by brygge
itself, and counted in the report, rather than refused (owner ruling D-4, 2026-09-23).

## Milestones (built before 0.1.0; released in 0.1.0)

| Milestone | Contents | Status |
|---|---|---|
| **M0** | Foundations: IR contract, honesty machinery, determinism + integrity, dependency policy + supply-chain gates, tool spine | built |
| **M1** | Git decoder + inspect + verify (internal & against-source) | built |
| **M2** | Mercurial decoder; IR cross-source claim validated | built |
| **M3** | SVN decoder | built |
| **M4** | CVS decoder (lossy, labelled) | built |
| **IR contract** | A pre-release freeze at 1.0.0 (2026-09-08), re-cut by RFC 011 (owner ruling D-1, 2026-09-23) and released as contract **0.2.0** | released in 0.1.0 |

The **IR contract version (IX-07) is a first-class compatibility promise, separate from the tool
version**: a consumer (a foreign encoder, an inspector) pins the IR contract, not the brygge binary.

---

## Release cycles

- **v0 policy (owner, 2026-09-23).** brygge has never been in production use. Until 1.0, breaking changes
  made to improve or fix it are acceptable, and are stated in the release notes.
- **One minor per theme.** Patch releases for fixes that change no scope. Each release has entry and exit
  criteria. The architect reports readiness with a release recommendation; **the owner authorizes every
  cut, tag and publication.**
- **The IR contract has its own version, carried in every artifact.** How it evolves (tagged fields with
  a critical bit: an unknown critical field is refused, an unknown non-critical field is skipped and
  reported) is specified by RFC 011.
- **Security releases are out-of-band.** A dependency advisory (`cargo-audit`/`cargo-deny`, C-4d) or a
  threat-model control failure triggers a prompt patch release. The threat model is revisited per the
  project rule: a release touching a new parser, a new dependency, or an untrusted-input path **updates**
  `brygge-03`; others **re-verify** it.
- **Tags are bare versions (no `v`)** and gates are CI-enforced. Tagging and publishing are
  **authorized by the owner and executed by the architect**, never by the implementer (see
  [`GOVERNANCE.md`](docs/src/development/handoffs/GOVERNANCE.md), "Cutting a release").
- **What "done" means for a release:**
  - the gates are green (fmt · clippy `-D warnings` · test · **supply-chain gates**);
  - the fidelity/honesty surfaces are present and unsuppressible (INV-1);
  - for any release touching untrusted input or dependencies, the threat model is updated;
  - RFCs shipped in the release move to `done/`.

---

## Dependencies on prikk (do not block Track A)

Re-verified against prikk 0.46.0 on 2026-09-23:

- **Ruled by prikk's owner, 2026-09-13 (RFC 113 §4.3–§4.5):**
  - OQ-1 — the importer signs the import declaration;
  - OQ-2/UD-3 — only an adopted maintainer seals imported history;
  - OQ-3 for Git — refuse, never approximate.
- **Met:** UD-5, format stability (prikk RFC 114) and sync.
- **Ruled by prikk's architect, 2026-09-23 (reply to brygge letter 001):**
  - UD-4: an import attestation's `created_at` is the zero sentinel, and its payload is wholly
    identity-bearing;
  - the importer is prikk's own import command, run by an adopted maintainer.
- **Still unbuilt in prikk:**
  - UD-1: an import-shaped `Attestation`, with the direction set to provenance per import, a prikk format
    change;
  - UD-2: an authorized `Import` block kind.
- **Letter 008 (2026-11-26) sent:** contract 0.4.0 (0.10.0) carries Git submodules as pinned references;
  RFC 113 OQ-3 for Git is unchanged, and brygge's own prikk encoder refuses a submodule by name until
  prikk decides otherwise. Informs only; asks nothing that needs an answer before prikk's import work is
  scheduled.
- **prikk's import theme (theme 17) is unscheduled.** brygge informs it proactively (Track B0); the
  encoder waits for it (Track B1).

`brygge-01` §11 records this state (updated in the 0.1.0 documentation sweep).
