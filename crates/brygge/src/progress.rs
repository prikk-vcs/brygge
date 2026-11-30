//! The progress line (RFC 022 D-5/D-6, refined D-5a/D-6a): a single line, rewritten in place on stderr,
//! shown only when stderr is a terminal (checked once, by each caller, before decoding or its own loop
//! starts — never here). This module holds what every such line shares: the thousands-grouped number
//! formatting, the fixed 79-column cap (`std` cannot read a real terminal's width without `unsafe` — RFC
//! 022 D-5a §6), the `\r`-based rewrite-in-place with no escape codes, and the at-most-10-times-a-second
//! throttle (D-5a §4).
//!
//! [`sink`] builds the one [`brygge_ir::progress::Sink`] every `Event`-driven phase in this crate uses
//! (RFC 022 D-6a: one sink, one event type, `Progress` and `Loss` both) — `decode`/`verify
//! --against-source`'s re-decode (library-driven, a decoder's own `decode_with_progress`), `encode
//! git`'s import and check, and `transform`'s check (all three crate-private, not decoder-driven, each
//! building its own [`brygge_ir::progress::Event::Progress`] with [`brygge_ir::progress::Tick::new`]
//! since `Tick` is `#[non_exhaustive]`; none of these three ever builds an
//! [`brygge_ir::progress::Event::Loss`] — no loss concept applies to them). `encode_git/`'s own
//! functions live in a module `tools/check-ir-isolation.sh` restricts to `brygge_ir` and `std` alone —
//! `brygge_ir::progress::Event` stays inside that closure, so they take a plain
//! `Option<&mut dyn FnMut(&Event)>`, not the owned [`brygge_ir::progress::Sink`] itself, built by
//! [`sink`] and handed in from `commands.rs`, outside `encode_git/`, every time. [`byte_sink`] is the
//! one phase that is not `Event`-driven at all — the artifact write, which counts bytes, not atoms — built
//! directly over [`Throttle`]/[`Printer`]/[`render`], "without the library" (D-5a §5), since there is no
//! `Phase` for "bytes written".

use std::time::Instant;

use brygge_ir::progress::{Event, Phase};

/// Whether [`sink`]'s closure renders a loss note (RFC 022 D-6a) when it is handed an
/// [`brygge_ir::progress::Event::Loss`] — `decode`'s own command-line text, so users see the terminal,
/// not the format a decoder internally uses (`decode`/`verify`/`check`/…).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Notes {
    /// Clear the progress line and write the note (`decode`).
    Show,
    /// Ignore the event entirely (every other command: `verify --against-source`'s re-decode, `encode
    /// git`'s check and import, `transform check` — review 219: "a note during `verify
    /// --against-source` or `encode git`'s check would read as if writing").
    Hide,
}

/// RFC 022 D-5a §6: at most this many columns, so the line never wraps. Fixed, not detected: `std`
/// cannot read the real terminal width without `unsafe`, which this workspace forbids entirely.
const MAX_COLUMNS: usize = 79;

/// RFC 022 D-5a §4: at most this many lines are actually formatted and written per second: the expensive
/// part (format + write) is gated behind this, so a decoder's own `IrBuilder::progress` call costs one
/// dynamic call and a counter the rest of the time.
const MAX_TICKS_PER_SECOND: u32 = 10;

/// Render `n` with a comma every three digits from the right (`12345` -> `"12,345"`), matching review
/// 215's own example exactly. `std` has no thousands-grouping formatter of its own (and the project owns
/// no numeric-formatting dependency for it — `human_format`, already in the tree, is for byte sizes, not
/// plain counts), so this is a small, direct implementation.
fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let bytes = digits.as_bytes();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(*b as char);
    }
    out
}

/// Truncate `s` to at most `max_chars` **characters** (not bytes), appending `…` in place of whatever
/// was cut, so the result is never longer than `max_chars`. `max_chars == 0` gives the empty string, not
/// a bare `…` (which would itself be one character too many).
fn truncate_to(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    if max_chars == 0 {
        return String::new();
    }
    let mut out: String = s.chars().take(max_chars - 1).collect();
    out.push('…');
    out
}

/// One progress line's content, before it is framed with `\r` for the terminal (RFC 022 D-5a §6,
/// D-6a: `Tick` no longer carries running drop/flag counts, so this no longer renders a `(so far: …)`
/// clause at all):
/// - `before` is the phase's own label and leading words (e.g. `"decode: "`, `"encode-git: writing atom
///   "`) — truncated with `…` first if the line would otherwise exceed [`MAX_COLUMNS`] (`before` is "the
///   phase text" D-5a's truncation rule names: the free-form, source-chosen part, never the numbers);
/// - `done`/`total` are rendered comma-grouped, `"{done} of {total}"` or bare `{done}` when `total` is
///   `None` (D-5: "where there is no total, the count alone") — never truncated;
/// - `after` is any trailing unit word right next to the numbers (e.g. `" commits"`, `" MB"`, or `""`) —
///   also never truncated, so a number and its own unit always stay together.
pub fn render(before: &str, done: u64, total: Option<u64>, after: &str) -> String {
    let numbers = match total {
        Some(total) => format!("{} of {}", grouped(done), grouped(total)),
        None => grouped(done),
    };
    let reserved = numbers.chars().count() + after.chars().count();
    let before_budget = MAX_COLUMNS.saturating_sub(reserved);
    let before = truncate_to(before, before_budget);
    format!("{before}{numbers}{after}")
}

/// Rewrites one line in place on a terminal, with no escape codes (RFC 022 D-5a §6): `\r`, the new text,
/// padded with spaces to at least the previous line's printed width (so a shorter new line leaves no
/// stale characters visible), then `\r` again, so the cursor sits at column 0 for the next rewrite, the
/// final [`clear`](Self::clear), or whatever other stderr output comes next.
#[derive(Debug, Default)]
pub struct Printer {
    last_width: usize,
}

impl Printer {
    /// A printer that has not written anything yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Rewrite the line to read `text`, over any writer (so this is testable against a `Vec<u8>`, with
    /// no real terminal needed).
    pub fn write(&mut self, w: &mut impl std::io::Write, text: &str) -> std::io::Result<()> {
        let width = text.chars().count();
        write!(w, "\r{text}")?;
        if width < self.last_width {
            write!(w, "{}", " ".repeat(self.last_width - width))?;
        }
        write!(w, "\r")?;
        self.last_width = width;
        Ok(())
    }

    /// Clear the line (RFC 022 D-5a §6: "before any other stderr output occurs and before the final
    /// report"): pad over the last printed width with spaces, then `\r`, so nothing of the line remains
    /// visible. A no-op (writes nothing) if nothing has been printed yet.
    pub fn clear(&mut self, w: &mut impl std::io::Write) -> std::io::Result<()> {
        if self.last_width > 0 {
            write!(w, "\r{}\r", " ".repeat(self.last_width))?;
            self.last_width = 0;
        }
        Ok(())
    }
}

/// At most [`MAX_TICKS_PER_SECOND`] of these pass (RFC 022 D-5a §4), over an injected clock (milliseconds
/// since whatever epoch the caller chooses — the same injected-clock convention `watchdog.rs`'s
/// `stops_changing` uses for its own throttling), so this is testable with no real `sleep`/
/// `Instant::now()`. The very first tick is always allowed (there is nothing to throttle against yet),
/// and the final tick (100%, or an explicit [`force`](Self::force)) should bypass this entirely — a
/// caller checks that itself, since only it knows when its loop has actually finished.
#[derive(Debug)]
pub struct Throttle {
    interval_ms: u64,
    last_shown_ms: Option<u64>,
}

impl Throttle {
    /// A throttle that allows at most `per_second` calls through (`per_second == 0` is treated as `1`:
    /// there is no sense in a throttle that allows nothing at all through, ever).
    #[must_use]
    pub fn new(per_second: u32) -> Self {
        Self {
            interval_ms: 1000 / u64::from(per_second.max(1)),
            last_shown_ms: None,
        }
    }

    /// Whether a tick at `now_ms` should actually be shown: the first call always is; afterward, only
    /// once at least `interval_ms` has passed since the last one that was.
    pub fn allow(&mut self, now_ms: u64) -> bool {
        match self.last_shown_ms {
            Some(last) if now_ms.saturating_sub(last) < self.interval_ms => false,
            _ => {
                self.last_shown_ms = Some(now_ms);
                true
            }
        }
    }
}

/// The source's own word for what its loop counts (RFC 022 D-5a: "each decoder states only its own
/// loop's position, in its source's own word"), rendered as the progress line's trailing unit.
fn phase_word(phase: Phase) -> &'static str {
    match phase {
        Phase::Commits => "commits",
        Phase::Changesets => "changesets",
        Phase::Revisions => "revisions",
        Phase::Files => "files",
        Phase::Atoms => "atoms",
        // RFC 022 D-5a adds no `Phase` variant beyond the four above; `Tick`/`Phase` are
        // `#[non_exhaustive]` so a future one does not break this build — shown plainly rather than
        // refused, since this is a progress line, not a place that can fail a decode.
        _ => "units",
    }
}

/// Build the one [`brygge_ir::progress::Sink`] every `Event`-driven progress line in this crate uses
/// (RFC 022 D-6a, replacing review 218's `Tick`-only sink): `label` is the command's own word
/// (`"decode"`, `"verify"`, `"check, reading"`, `"check, comparing"`, `"encode git"`, `"transform
/// check"`). An [`Event::Progress`] tick is throttled to [`MAX_TICKS_PER_SECOND`] over the real clock,
/// formatted with [`render`], and written with [`Printer`] through [`crate::output::stderr_raw`] — the
/// one way this crate ever writes a progress line. An [`Event::Loss`] is handled per `notes`: shown
/// (clearing the progress line first, then a plain scrolling line, never throttled or truncated) or
/// ignored entirely. The caller (`commands.rs`) checks `std::io::stderr().is_terminal()` itself, once,
/// before deciding whether to call this at all; this function does not check it again.
pub fn sink(label: &'static str, notes: Notes) -> brygge_ir::progress::Sink {
    let start = Instant::now();
    let mut throttle = Throttle::new(MAX_TICKS_PER_SECOND);
    let mut printer = Printer::new();
    Box::new(move |event: &Event| {
        match event {
            Event::Progress(tick) => {
                let now_ms = u64::try_from(Instant::now().duration_since(start).as_millis())
                    .unwrap_or(u64::MAX);
                // The last tick (done == total, when a total is known at all) is always shown, never
                // dropped by the throttle: a run short enough to finish inside one throttle interval
                // must still show progress at all, and the line must not freeze one tick short of
                // "done" forever.
                let is_last = tick.total == Some(tick.done);
                if !is_last && !throttle.allow(now_ms) {
                    return;
                }
                let line = render(
                    &format!("{label}: "),
                    tick.done,
                    tick.total,
                    &format!(" {}", phase_word(tick.phase)),
                );
                let mut buf: Vec<u8> = Vec::new();
                if printer.write(&mut buf, &line).is_ok() {
                    crate::output::stderr_raw(&String::from_utf8_lossy(&buf));
                }
            }
            Event::Loss(note_label) => {
                // RFC 022 D-6a: not throttled (always shown), never truncated (a real, scrolling line,
                // never rewritten with `\r`) — the opposite of a `Progress` tick in every one of those
                // respects. `Notes::Hide` ignores it entirely.
                if notes != Notes::Show {
                    return;
                }
                let mut buf: Vec<u8> = Vec::new();
                // Clear whatever progress line is currently shown first, so the note is never appended
                // mid-line — `Printer::clear` also resets `last_width` to 0, so the next `Progress`
                // tick starts clean.
                let _ = printer.clear(&mut buf);
                buf.extend_from_slice(
                    format!("note: loss boundary: {note_label} (details in the final report)\n")
                        .as_bytes(),
                );
                crate::output::stderr_raw(&String::from_utf8_lossy(&buf));
            }
            // `Event` is `#[non_exhaustive]`: a later variant does not fail this build, but it is
            // ignored here, silently, until this match is updated to wire it in explicitly.
            _ => {}
        }
    })
}

/// Clear whatever a [`sink`]- or [`byte_sink`]-driven line left on the terminal (RFC 022 D-5a §6: "before
/// any other stderr output occurs and before the final report"). Each one's own [`Printer`] is private to
/// its closure, so the caller cannot reach it directly — instead, this builds a fresh one primed to believe
/// the **maximum** width any line this module can render could possibly have reached ([`MAX_COLUMNS`])
/// and calls [`Printer::clear`] on it, which is always safe: clearing more columns than were actually
/// printed just overwrites terminal cells that were already blank.
pub fn clear_progress_line() {
    let mut printer = Printer {
        last_width: MAX_COLUMNS,
    };
    let mut buf: Vec<u8> = Vec::new();
    if printer.clear(&mut buf).is_ok() {
        crate::output::stderr_raw(&String::from_utf8_lossy(&buf));
    }
}

/// Builds a throttled, rendered progress callback for the one CLI phase that is not `Event`-driven at
/// all (RFC 022 D-5a, F-3; review 218, batch P P-1): `run_decode`'s own artifact-write byte count, which
/// has no `Phase` to report against (there is no total in this unit — review 098 Q3). The same
/// `Throttle`/`Printer`/`render` [`sink`] uses, but driven directly by a running byte count instead of
/// an [`brygge_ir::progress::Event`] — completely unaffected by RFC 022 D-6a (it was never `Tick`/
/// `Event`-shaped to begin with). `before`/`after` are exactly [`render`]'s own; `total` is always
/// `None` (never "not yet computed" — this phase has no total in this unit at all). The final call
/// this crate makes to the returned closure is not distinguished from any other: unlike [`sink`], there
/// is no "done" value to compare against a total, so every call is subject to the throttle equally —
/// `run_decode` itself still gets one last, un-throttled render of the true final count, since it reads
/// it straight from the file's own length after the write finishes, never through this closure.
pub(crate) fn byte_sink(before: &'static str, after: &'static str) -> impl FnMut(u64) {
    let start = Instant::now();
    let mut throttle = Throttle::new(MAX_TICKS_PER_SECOND);
    let mut printer = Printer::new();
    move |done: u64| {
        let now_ms =
            u64::try_from(Instant::now().duration_since(start).as_millis()).unwrap_or(u64::MAX);
        if !throttle.allow(now_ms) {
            return;
        }
        let line = render(before, done, None, after);
        let mut buf: Vec<u8> = Vec::new();
        if printer.write(&mut buf, &line).is_ok() {
            crate::output::stderr_raw(&String::from_utf8_lossy(&buf));
        }
    }
}

/// A `Write`+`Seek` adapter that tracks the high-water mark of the stream position reached so far,
/// delegating every write and seek unchanged to `inner`, and — when `on_progress` is given — calls it
/// with the new high-water mark whenever a write pushes it forward (RFC 022 D-5a, F-3: `run_decode`'s own
/// artifact-write phase, the one way it observes `brygge_ir::artifact::write_to`'s progress, since that
/// function takes any `Write + Seek` and has no progress hook of its own — review 098 Q3: there is no
/// total in the same unit as the final byte count, so this is a bare, ever-growing count, never "of N").
///
/// Tracking the *high-water mark*, not simply the sum of bytes passed to `write`, matters because
/// `write_to` seeks back once, near the very end, to patch a fixed-offset digest placeholder it wrote
/// first — without this, that patch (a write at an *earlier* position) would read as new progress past
/// the file's real, already-reached length. A seek alone (no write) never calls `on_progress`: only a
/// write that extends the high-water mark is "progress" in the sense this line reports.
pub(crate) struct CountingWriter<W, F> {
    inner: W,
    pos: u64,
    max_pos: u64,
    on_progress: Option<F>,
}

impl<W, F: FnMut(u64)> CountingWriter<W, F> {
    /// Wraps `inner`, starting at position 0 (the caller must not have written to it yet) — `run_decode`
    /// always wraps a freshly created temp file, so this is never violated in practice; a wrapper handed
    /// something already partway through would simply under-report until its own writes catch the real
    /// position up, never panic or miscount afterward.
    pub(crate) fn new(inner: W, on_progress: Option<F>) -> Self {
        Self {
            inner,
            pos: 0,
            max_pos: 0,
            on_progress,
        }
    }

    /// The wrapped writer, for a caller that still needs it directly (e.g. `run_decode`'s own
    /// `File::metadata` call, through one more [`std::io::BufWriter::get_ref`]-style hop).
    pub(crate) fn get_ref(&self) -> &W {
        &self.inner
    }
}

impl<W: std::io::Write, F: FnMut(u64)> std::io::Write for CountingWriter<W, F> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.pos += n as u64;
        if self.pos > self.max_pos {
            self.max_pos = self.pos;
            if let Some(cb) = &mut self.on_progress {
                cb(self.max_pos);
            }
        }
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

impl<W: std::io::Seek, F> std::io::Seek for CountingWriter<W, F> {
    fn seek(&mut self, pos: std::io::SeekFrom) -> std::io::Result<u64> {
        let new_pos = self.inner.seek(pos)?;
        self.pos = new_pos;
        Ok(new_pos)
    }
}

#[cfg(test)]
mod tests;
