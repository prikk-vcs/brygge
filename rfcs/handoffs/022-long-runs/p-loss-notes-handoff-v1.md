# Handoff — RFC 022 batch P, step 3: loss notes (D-6a), and two labels (request 100)

**Governing:**
- RFC 022 refinement D-6a (owner-confirmed, 2026-11-30);
- reviews 216, 219, 220 and 221;
- HANDOFF §6a and §7.

**This handoff is the whole design.** Anything it does not settle is a "stop and ask" (§6a).

**The branch:** continue on `prove/p-progress`, rebased onto `main`.

## 1. `brygge_ir::progress`: one event type

```rust
#[non_exhaustive]
pub enum Event {
    Progress(Tick),
    Loss(&'static str),   // a loss label, a code constant (§3)
}
pub type Sink = Box<dyn FnMut(&Event)>;
```

- **`Tick`** keeps `phase`, `done` and `total`. **Remove `dropped` and `flagged`.** `Tick::new(phase, done, total)`
  stays.
- **`Sink` changes from `FnMut(&Tick)` to `FnMut(&Event)`** everywhere it is used:
  - `decode_with_progress`;
  - `check_with_progress`;
  - `encode_git/`'s internal callbacks, which become `Option<&mut dyn FnMut(&Event)>`.

## 2. `IrBuilder`

- **`progress(phase, done, total)`** sends `Event::Progress`.
- **New: `note_loss(&mut self, label: &'static str)`.**
  - It sends `Event::Loss(label)` the first time each label is noted in this builder, and never again for that
    label.
  - With no sink set, it does nothing and keeps no state.
  - Keep the labels already sent in a `Vec<&'static str>`, compared by value.
- **Remove `add_drop`.** Every drop it carried goes back into its decoder's `set_loss` call, exactly as on `main`
  before batch P. Compare each decoder's drop code with `a6b4fd5`: the drops must be the same records, built the
  same way.
- **`set_loss`'s documentation** returns to its 0.10.0 text.
- **No change to `add_flag`.**

## 3. The labels, one per kind of loss noted

**Which kinds get a note:** exactly the kinds of loss that a decoder decides **inside a loop that calls
`builder.progress`**. From request 099's own list (confirm each against the code, and list them in the request):
- **git:** unparseable times; unparseable timezone offsets; undecodable encodings;
- **hg:** unresolved copies; copies onto an existing path; unrepresentable offsets;
- **SVN spine:** `svn:mergeinfo`; the working-copy hints; custom properties; empty directories; unparseable dates;
- **`--branch-lines`:** the same five, plus paths outside the layout, plus revisions with no branch change;
- **CVS** (corrected in review 222; "two" was the architect's miscount): the kinds `BranchStats::count_excluded`
  counts inside the per-file loop. Without `--reconstruct-refs`: branch revisions not imported. With it: revisions
  on unnamed branches, and vendor-branch revisions. The blocked and missing-point kinds are decided before the
  loop, so they get no note.

**How each label is made:**
- **one `const <NAME>_LABEL: &str` per kind,** in that decoder;
- **the record is built from it:**
  - a counted kind: `format!("{LABEL} ({n})")`. The CVS form with two numbers is `format!("{LABEL} ({b} branches,
    {r} revisions)")`;
  - a kind whose `what` is fixed: `LABEL.to_string()`;
  - **a kind whose `what` carries repository data** (`--branch-lines`' `r<N> <path>`): the label is the constant
    text of its `reason`, `"outside the trunk/branches/tags layout"`, and the `reason` is built from it, unchanged
    byte for byte.
- **Every label must be byte-identical to text the record already holds today.** No record's wording changes.
- **Where the note is sent:** at the line where the decoder first counts or pushes that kind inside its loop, call
  `builder.note_loss(LABEL)`. Calling it on every occurrence is fine: the builder sends it once.

## 4. The CLI

**`crate::progress::sink(label: &'static str, notes: Notes)`,** with `enum Notes { Show, Hide }`:
- **`decode`** uses `Notes::Show`;
- **`verify`'s re-decode, `encode git`'s check and import, and `transform check`** use `Notes::Hide`, so loss events
  are ignored.

**A note on a terminal:**
- the printer clears the progress line;
- it writes `note: loss boundary: <label> (details in the final report)`, followed by a newline;
- **it is never truncated** (it is not rewritten in place);
- **it is not throttled.** The next `Progress` event redraws the line as usual.

**`render`:** remove its `so_far` parameter and the `(so far: …)` text.

**The two labels from 220:**
- `encode git`'s check re-decode: `check, reading`;
- its comparison: `check, comparing`.

## 5. Tests (level 1 unless said)

- **`note_loss`:**
  - it sends a label once, however often it is called;
  - two labels are each sent once;
  - with no sink, nothing is sent.
- **Per decoder:**
  - each kind's record contains its label, in `what` or in `reason` as §3 says;
  - **the records are byte-identical to `a6b4fd5`'s,** checked by the existing fixtures' tests, which must pass
    unchanged.
- **The CLI:**
  - the note's exact text;
  - a note clears a visible progress line first;
  - `Notes::Hide` prints nothing for a loss event.
- **By hand:** extend `tools/watchdog-terminal-proof.py` with one SVN dump that holds `svn:mergeinfo`. The note must
  appear once, on its own line, then the line moves, then the report.

## 6. How it runs, and the request

- **The runs:** HANDOFF §7a's second row (nothing new spawns or deletes), so local runs are fine. HANDOFF §7's local
  list, once.
- **The request** is `.git-exclude/review-requests/100-p-loss-notes.md`, kept short:
  - the labels list, with file:line for each label and each `note_loss` call;
  - CI;
  - the terminal-proof output;
  - the local runs.
