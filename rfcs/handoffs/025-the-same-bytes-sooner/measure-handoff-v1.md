# 0.14.0 — The same bytes, sooner: P0, where the time goes (measurement only, v1)

**For:** the dev team. **From:** the architect, 2026-12-06.

**Authorized:** by the owner, 2026-12-06 ("Authorized. Proceed."). **Scope:** review 258 §5, and record 259.

**When:** after the 0.13.2 cut is released, not before. One batch at a time, on a quiet machine.

**What this is:**
- **The question:** where each command's time goes, in enough detail for RFC 025 to choose, or decline, each of
  review 258 §3's candidates.
- **What P0 does not change:**
  - no product code;
  - no dependency;
  - no committed script;
  - nothing users see.
- **What P0 does not decide:**
  - **The dev team reports facts only:** tables, figures and quoted tool output.
  - **No recommendation and no judgment of a candidate.** The design is RFC 025's, and mine.

**The rules:**
- **HANDOFF §7 and §7a govern every run:**
  - each measurement once, through `tools/contained.sh --no-cpu-cap`;
  - review 234's load rule: `uptime` before each run; a reading of 16 or more means that run is repeated once;
    after two confounded readings, report both and go on.
- **Any step this does not settle: stop and ask.**
- **The branch:** `prove/p0-where-the-time-goes`, for the one README commit. Nothing reaches `main` before my
  Approved.
- **The request:** 111. 0.13.2's cut is 110.

## Step 0 — the profiler (the owner installs it; the dev team installs nothing)

- **`perf` is not installed.** The owner installs it from the distribution: CachyOS/Arch `extra/perf`, which
  matches the running kernel.
- **`kernel.perf_event_paranoid` is `2` on this machine.** That allows sampling one's own processes in user space,
  which is all P0 needs.
  - **Never change it.**
  - If `perf record` refuses, stop and ask.

## Step 1 — the profiling build, proved to write the same bytes

- **Build `main` at the 0.13.2 release commit** with this command, as it is:

  ```
  CARGO_TARGET_DIR=target/profiling CARGO_PROFILE_RELEASE_DEBUG=line-tables-only \
    tools/contained.sh -- cargo build --release --locked -p brygge
  ```

  - **What it changes:** debug line tables only. It changes no optimisation setting.
  - **What it leaves alone:** `Cargo.toml` and `target/release`.
- **Check that it writes the same bytes:**
  - decode jq plain with this build and with `target/release/brygge` of the same commit;
  - `cmp` the two artifacts;
  - **any difference: stop.**

## Step 2 — six profiles

Each command runs under `perf record -F 499 --call-graph dwarf,16384 -o <scratch>/<name>.data`, inside
`contained.sh --no-cpu-cap`.
- **Before each run:** `uptime`.
- **Timing:** wall, user and sys time come from the same `os.wait4` method as `release-corpus.py`, run as a separate,
  un-profiled run of the same command right before.
- **Why a separate run:** the timed figures do not include perf's own overhead.

| Name | Command |
|---|---|
| `git-fish` | `decode git fixtures/corpus/git/fish-shell --out <scratch>` |
| `git-fish-renames` | `decode git … fish-shell --infer-renames --out <scratch>` |
| `hg-thg` | `decode hg fixtures/corpus/hg/tortoisehg-thg --out <scratch>` |
| `verify-fish` | `verify <git-fish's artifact>` |
| `verify-thg` | `verify <hg-thg's artifact>` |
| `encode-fish` | `encode git <git-fish's artifact> --out <scratch>` (`perf` follows the `git` children, by default) |

**`perf` data and artifacts stay in the scratch directory.** They are never committed, and are deleted once the
request is filed.

## Step 3 — what to report, for each profile

1. **Timing:** wall, user+sys, and cores used on average (CPU ÷ wall).
2. **The main thread against the rest:**
   - `perf report --no-children --sort tid`: the sample share of the main thread, of brygge's own worker threads,
     and of `git` children (the `encode-fish` profile only).
   - Convert each share to seconds with the sampling rate.
3. **The top 25 functions by self time on the main thread:**
   - **the command:** `perf report --no-children --tid <main> --sort dso,symbol`, plus `--stdio`;
   - **the content:** quoted as printed, trimmed to the 25 rows.
4. **Main-thread self time grouped into these phases,** with each symbol assigned by its crate or module path,
   exactly by this table.

   | Phase | Symbols |
   |---|---|
   | inflate | `miniz_oxide::inflate`, `flate2`, `zlib_rs`, `ruzstd` decoding, and `gix_features::zlib` |
   | delta | `gix_pack` delta and cache code (`gix_pack::cache`, `gix_pack::data::…::delta`, `apply`) |
   | object-id check | `sha1_checked`, `sha1dc`, `sha1_smol`, `sha1`, `gix_hash` hashing |
   | content hash | `sha2` (SHA-256), wherever it is called from on the main thread |
   | tree and diff | `gix_object` tree and commit parsing, `gix_diff`, `imara_diff`, and `gix_traverse` |
   | rename inference | brygge functions under `rename`/`similar` in `brygge_decode_git` |
   | revlog | `brygge_decode_hg` revlog, delta and node code |
   | IR build | `brygge_ir::builder`, `canon`, `model`, and the content store |
   | artifact write | `brygge_ir::artifact` on the main thread (serial framing, digest) |
   | memory | `memcpy`, `memmove`, `malloc`, `free`, `realloc` and allocator symbols |
   | other | everything else, with its top five symbols named |

   **A symbol the table does not place goes in "other",** named. Never guess its phase.
5. **The worker threads:** their total time, and their top five symbols (expected: deflate). Report what they are.

## Step 4 — the record

- **`tools/bench/README.md` gets a new section, "Where the time goes (0.14.0 P0, request 111)",** holding:
  - the machine line;
  - the commit;
  - the exact `perf` and build commands;
  - the load readings;
  - step 3's tables for all six profiles.
- **Commit it on the branch** with the message: `P0: where the time goes, measured (no code change)`. Push for CI.

## Step 5 — the request

**File `.git-exclude/review-requests/111-p0-where-the-time-goes.md`,** with:
- step 1's `cmp` result;
- every `uptime` reading;
- step 3's tables;
- the branch's CI run id.
