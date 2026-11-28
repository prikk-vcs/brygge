# Handoff — RFC 022 batch P, step 1: the progress design note (request 098). Read only, no code

**Governing:** RFC 022 D-5 (progress, OP-02) and D-6 (honesty while the run goes, OP-03); reviews 209 and 214.

## Why a note comes first

**Two facts in the code make D-5 and D-6 a public-API decision, not an implementation detail:**
- **Every decoder builds its IR inside its own crate** (`IrBuilder::with_storage`, in `brygge-decode-{git,hg,svn,cvs}`).
  The CLI cannot see the counts grow without a new way in. `brygge-ir` and the decoders are published crates.
- **Drops are recorded once, at the end** (`IrBuilder::set_loss`, a whole `LossBoundary`). A running "3 dropped"
  would read 0 until the end. That implies something untrue, which the owner's philosophy rules out.

**So, before any code:** a short note, which the architect reviews, picks from, and records in RFC 022.

## The questions (answer each with file:line evidence, by reading only)

1. **Per decoder:**
   - where its main loop is (commits, changesets, revisions, or CVS clusters);
   - whether the **total** is known before the loop, and from what;
   - when it is known, if only later.
2. **Per decoder:**
   - where each drop and each flag is decided;
   - whether it could be recorded as it happens instead of in one `set_loss` at the end, and what that changes.
   - **The artifact must stay byte-identical.** The order of drops in `LossBoundary` is canonical, so recording them
     earlier must not change what is written.
3. **The CLI's phases after decoding:** writing the artifact; `encode git`'s import and its check (G2); `verify
   --against-source`'s re-decode and comparison; `transform`. For each: what can be counted, and against what total.
4. **The options for the new way in,** each with the exact public-API change and who must change:
   - **(i)** an observer carried by `Storage` (today an enum: is changing it a breaking change?);
   - **(ii)** a parameter of each decoder's `decode_with_storage`;
   - **(iii)** a field in each decoder's options struct;
   - **(iv)** anything better you find.

   For each: is it breaking, can it be added without `unsafe` or a new dependency, does it keep `brygge-ir`'s
   closure unchanged (INV-4), and does a library user who wants no progress pay nothing?
5. **The cost:** what one progress update costs per atom (it is checked at most ten times a second, D-5), and how
   you would prove a decode's time unchanged on the corpus. That proof runs at release preparation only, with
   `--no-cpu-cap` (HANDOFF §7).

## The first commit of batch P (now)

214's carried fix, alone: retry the copied binary's spawn **only** on `ErrorKind::ExecutableFileBusy`, at most 20
times, 50 ms apart. Its comment states the real cause (214). Push it to `prove/p-progress`, and let CI prove it.

## Request

- **File** `.git-exclude/review-requests/098-p-progress-design.md`: the answers, with evidence, and **your
  recommendation among the options, with its reasons.** Keep it to what the architect needs to decide.
- **Nothing heavy runs locally for the note:** reading only, and `git grep`.
- **After the architect's ruling,** step 2's handoff follows.
