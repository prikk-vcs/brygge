# Handoff — RFC 022 batch P, step 2: progress and honesty while the run goes (request 099)

**Governing:**
- RFC 022 D-5, D-6, and refinement D-5a;
- **review 215, which is the design: build exactly that;**
- HANDOFF §7 and §7a.

**The branch:** continue on `prove/p-progress`, from `main` at `da56ffc` or later.

## Order of work

1. **`brygge_ir::progress`, and the builder's `set_progress`, `progress` and `add_drop`.** Add level-1 tests, and the
   hand-written `Debug`.
2. **Each decoder:**
   - add `decode_with_progress`;
   - make one `progress` call per loop iteration;
   - move the drops it decides during the loop onto `add_drop`.
   - **List in the request** the drops that stay at the end, per decoder.
3. **The CLI:**
   - the terminal check, made once;
   - the sink with its 10-a-second throttle;
   - the formatter;
   - the clearing before other stderr and before the report;
   - its own phases.
4. **The watchdog's new line** on a terminal.
5. **Extend `tools/watchdog-terminal-proof.py`** (215 "How it is proven"), and report its output.

## How it runs

- **This batch spawns nothing new and deletes nothing new,** so it is HANDOFF §7a's second row: local runs are fine,
  always through `tools/contained.sh`.
- **The terminal proof runs inside its own scope,** as before.
- **The proof of identical artifacts against 0.10.0, and the cost measurement, wait for release preparation** (215).
  Today's suite, with non-terminal stderr, must stay as it is.

## Request

**File** `.git-exclude/review-requests/099-p-progress.md`, kept short:
- the drops left at the end;
- the API added, exactly;
- CI;
- the terminal-proof output;
- the list of what ran locally.
