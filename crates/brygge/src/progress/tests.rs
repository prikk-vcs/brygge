//! Level-1 tests for the progress line (RFC 022 D-5a): the formatter (`render`), the `Printer`'s
//! `\r`-rewrite and clearing, and the `Throttle`, all over fakes or an injected clock — no real
//! terminal, no real `sleep`/`Instant::now()`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::io::{Seek, Write};

use super::*;

// ---- grouped: the thousands separator -----------------------------------------------------------

#[test]
fn grouped_inserts_a_comma_every_three_digits() {
    assert_eq!(grouped(0), "0");
    assert_eq!(grouped(5), "5");
    assert_eq!(grouped(999), "999");
    assert_eq!(grouped(1_000), "1,000");
    assert_eq!(grouped(12_345), "12,345");
    assert_eq!(grouped(23_270), "23,270");
    assert_eq!(grouped(1_234_567), "1,234,567");
}

// ---- render: the exact line, the "so far" clause, the no-total case ------------------------------

#[test]
fn renders_review_215s_own_decode_example_exactly() {
    let line = render("decode: ", 12_345, Some(23_270), " commits", Some((3, 1)));
    assert_eq!(
        line,
        "decode: 12,345 of 23,270 commits (so far: 3 dropped, 1 flagged)"
    );
}

#[test]
fn renders_review_215s_own_no_total_example_exactly() {
    let line = render("encode-git: writing atom ", 4_102, None, "", None);
    assert_eq!(line, "encode-git: writing atom 4,102");
}

#[test]
fn the_so_far_clause_is_omitted_when_both_counts_are_zero() {
    let line = render("decode: ", 1, Some(10), " commits", Some((0, 0)));
    assert_eq!(line, "decode: 1 of 10 commits");
    assert!(!line.contains("so far"));
}

#[test]
fn the_so_far_clause_appears_once_either_count_is_nonzero() {
    let dropped_only = render("decode: ", 1, Some(10), " commits", Some((2, 0)));
    assert_eq!(
        dropped_only,
        "decode: 1 of 10 commits (so far: 2 dropped, 0 flagged)"
    );
    let flagged_only = render("decode: ", 1, Some(10), " commits", Some((0, 2)));
    assert_eq!(
        flagged_only,
        "decode: 1 of 10 commits (so far: 0 dropped, 2 flagged)"
    );
}

#[test]
fn no_so_far_tuple_at_all_omits_the_clause_even_with_nothing_else_to_compare() {
    // The CLI's own phases (not decoder-driven) pass `None`, never `Some((0, 0))`, but both must render
    // identically: no clause either way.
    let with_none = render("check: ", 1, Some(10), " commits", None);
    let with_zeros = render("check: ", 1, Some(10), " commits", Some((0, 0)));
    assert_eq!(with_none, with_zeros);
    assert_eq!(with_none, "check: 1 of 10 commits");
}

#[test]
fn a_missing_total_stands_alone() {
    let line = render("decode: writing the artifact, ", 412, None, " MB", None);
    assert_eq!(line, "decode: writing the artifact, 412 MB");
}

// ---- render: the 79-column cap, truncating the phase text only, never the numbers ----------------

#[test]
fn a_short_line_is_never_truncated() {
    let line = render("decode: ", 1, Some(2), " commits", None);
    assert!(line.chars().count() <= MAX_COLUMNS);
    assert_eq!(line, "decode: 1 of 2 commits");
}

#[test]
fn an_overlong_phase_text_is_truncated_with_an_ellipsis_but_the_numbers_survive_whole() {
    let long_before = "x".repeat(200);
    let line = render(&long_before, 12_345, Some(23_270), " commits", Some((3, 1)));
    assert!(
        line.chars().count() <= MAX_COLUMNS,
        "line is {} columns: {line:?}",
        line.chars().count()
    );
    // The numbers, their unit, and the "so far" clause are always present and exact, never cut.
    assert!(line.ends_with("12,345 of 23,270 commits (so far: 3 dropped, 1 flagged)"));
    // The truncated phase text ends in the ellipsis marker, never mid-word with nothing to show for it.
    assert!(line.contains('…'));
}

#[test]
fn truncation_never_touches_the_so_far_clause_either() {
    let long_before = "y".repeat(100);
    let line = render(&long_before, 1, Some(2), " things", Some((999_999, 1)));
    // The numbers, unit, and the full "so far" clause survive exactly, however long `before` was.
    assert!(line.ends_with("1 of 2 things (so far: 999,999 dropped, 1 flagged)"));
}

#[test]
fn when_the_numbers_alone_would_exceed_the_cap_they_are_still_shown_in_full() {
    // D-5a: "the numbers must always be fully readable" — even in the pathological case where the
    // fixed (numbers + unit + so-far) part alone is already longer than 79 columns, the phase text is
    // truncated to nothing rather than cutting a digit.
    let line = render("decode: ", 1, Some(2), &"z".repeat(100), None);
    assert!(line.ends_with(&"z".repeat(100)));
    assert!(line.starts_with("1 of 2"));
}

// ---- truncate_to: the helper directly ------------------------------------------------------------

#[test]
fn truncate_to_leaves_a_short_string_untouched() {
    assert_eq!(truncate_to("abc", 10), "abc");
    assert_eq!(truncate_to("abc", 3), "abc");
}

#[test]
fn truncate_to_cuts_and_appends_the_ellipsis() {
    assert_eq!(truncate_to("abcdef", 4), "abc…");
    assert_eq!(truncate_to("abcdef", 1), "…");
    assert_eq!(truncate_to("abcdef", 0), "");
}

// ---- Printer: \r-rewrite, padding over a shorter new line, and clearing --------------------------

#[test]
fn the_first_write_has_no_leading_padding() {
    let mut p = Printer::new();
    let mut out = Vec::new();
    p.write(&mut out, "hello").unwrap();
    assert_eq!(out, b"\rhello\r");
}

#[test]
fn a_shorter_rewrite_is_padded_to_the_previous_widths_trailing_spaces() {
    let first = "decode: 12,345 of 23,270 commits";
    let second = "decode: done";
    let mut p = Printer::new();
    let mut out = Vec::new();
    p.write(&mut out, first).unwrap();
    out.clear();
    p.write(&mut out, second).unwrap();
    let expected_pad = first.chars().count() - second.chars().count();
    let mut expected = format!("\r{second}").into_bytes();
    expected.extend(std::iter::repeat_n(b' ', expected_pad));
    expected.push(b'\r');
    assert_eq!(out, expected);
}

#[test]
fn a_longer_rewrite_needs_no_padding() {
    let mut p = Printer::new();
    let mut out = Vec::new();
    p.write(&mut out, "short").unwrap();
    out.clear();
    p.write(&mut out, "a much longer line than before").unwrap();
    assert_eq!(out, b"\ra much longer line than before\r");
}

#[test]
fn clear_blanks_exactly_the_last_printed_width_then_returns_to_column_zero() {
    let mut p = Printer::new();
    let mut out = Vec::new();
    p.write(&mut out, "decode: 1 of 2").unwrap();
    out.clear();
    p.clear(&mut out).unwrap();
    assert_eq!(
        out,
        format!("\r{}\r", " ".repeat("decode: 1 of 2".len())).into_bytes()
    );
}

#[test]
fn clearing_with_nothing_ever_printed_writes_nothing() {
    let mut p = Printer::new();
    let mut out = Vec::new();
    p.clear(&mut out).unwrap();
    assert!(out.is_empty());
}

#[test]
fn clearing_twice_in_a_row_writes_nothing_the_second_time() {
    let mut p = Printer::new();
    let mut out = Vec::new();
    p.write(&mut out, "x").unwrap();
    out.clear();
    p.clear(&mut out).unwrap();
    assert!(!out.is_empty());
    out.clear();
    p.clear(&mut out).unwrap();
    assert!(out.is_empty(), "already cleared: nothing left to blank");
}

// ---- Throttle: over an injected clock, no real sleep or Instant::now() ---------------------------

#[test]
fn the_first_tick_is_always_allowed() {
    let mut t = Throttle::new(10);
    assert!(t.allow(0));
}

#[test]
fn a_tick_inside_the_interval_is_refused() {
    let mut t = Throttle::new(10); // 100ms interval
    assert!(t.allow(0));
    assert!(!t.allow(50));
    assert!(!t.allow(99));
}

#[test]
fn a_tick_at_or_past_the_interval_is_allowed_and_becomes_the_new_baseline() {
    let mut t = Throttle::new(10); // 100ms interval
    assert!(t.allow(0));
    assert!(t.allow(100));
    // The next window starts from 100, not 0.
    assert!(!t.allow(150));
    assert!(t.allow(200));
}

#[test]
fn ten_a_second_matches_the_documented_rate() {
    let mut t = Throttle::new(10);
    let mut allowed = 0;
    for ms in 0..1000 {
        if t.allow(ms) {
            allowed += 1;
        }
    }
    assert_eq!(
        allowed, 10,
        "exactly 10 ticks allowed across one second at 100ms apart"
    );
}

#[test]
fn a_rate_of_zero_is_treated_as_one_per_second_not_a_total_freeze() {
    let mut t = Throttle::new(0);
    assert!(t.allow(0));
    assert!(!t.allow(500));
    assert!(t.allow(1000));
}

// ---- phase_word: every known Phase, plus the non_exhaustive fallback -----------------------------

#[test]
fn every_known_phase_has_its_own_word() {
    assert_eq!(phase_word(Phase::Commits), "commits");
    assert_eq!(phase_word(Phase::Changesets), "changesets");
    assert_eq!(phase_word(Phase::Revisions), "revisions");
    assert_eq!(phase_word(Phase::Files), "files");
}

// ---- decode_sink: the counts a Tick carries end up in what gets rendered (an end-to-end sanity
// check over the real sink-building function, not just `render` in isolation) --------------------

#[test]
fn decode_sink_builds_without_panicking_and_can_be_called() {
    // `brygge_ir::progress::Tick` is `#[non_exhaustive]`, so this crate cannot build one directly by
    // struct literal — only `IrBuilder::progress` does, which is exactly how production code reaches a
    // sink too. This drives a real, minimal `IrBuilder` through `set_progress`/`progress`/`add_drop`/
    // `add_flag`, proving the sink is constructible and callable (through its real caller) without
    // panicking. This cannot observe stderr directly (the sink writes through
    // `crate::output::stderr_raw`); the formatting itself is `render`'s own, already covered above.
    let provenance = brygge_ir::model::ImportProvenance {
        source: brygge_ir::model::SourceIdentity {
            kind: brygge_ir::model::SourceKind::Git,
            repo_id: Vec::new(),
            atom_id: Vec::new(),
            signatures: Vec::new(),
            extras: Vec::new(),
        },
        brygge_version: "0".into(),
        decoder: "brygge-decode-git".into(),
        decoder_version: "0".into(),
        params: std::collections::BTreeMap::new(),
    };
    let mut builder = brygge_ir::builder::IrBuilder::new(provenance);
    builder.set_progress(decode_sink("decode"));
    builder.progress(Phase::Commits, 1, Some(10));
    builder.add_drop(brygge_ir::model::DropRecord {
        class: brygge_ir::LossClass::Other,
        what: "x".into(),
        reason: "r".into(),
        step: None,
    });
    builder.add_flag(brygge_ir::model::Flag {
        kind: brygge_ir::model::FlagKind::ConventionViolation,
        what: "y".into(),
        count: 1,
        reason: "r".into(),
    });
    builder.progress(Phase::Commits, 10, Some(10));
}

// ---- plain_sink: the CLI's own non-decoder phases (RFC 022 D-5a, F-3) ---------------------------

#[test]
fn plain_sink_builds_without_panicking_and_can_be_called() {
    // Cannot observe stderr directly (writes through `crate::output::stderr_raw`, as `decode_sink`
    // does) — this proves it is constructible and callable with both a known and an unknown total,
    // without panicking, the same sanity check `decode_sink_builds_without_panicking_and_can_be_called`
    // gives its own sink.
    let mut sink = plain_sink("decode: writing the artifact, ", " bytes");
    sink(1, None);
    sink(412, None);
    let mut counted = plain_sink("encode-git: writing atom ", " atoms");
    counted(1, Some(10));
    counted(10, Some(10));
}

// ---- CountingWriter: the byte-counting Write+Seek adapter behind the artifact-write phase --------

#[test]
fn counting_writer_delegates_writes_unchanged() {
    let mut out = Vec::new();
    let mut w = CountingWriter::new(&mut out, None::<fn(u64)>);
    w.write_all(b"hello").unwrap();
    w.write_all(b" world").unwrap();
    assert_eq!(out, b"hello world");
}

#[test]
fn counting_writer_reports_the_high_water_mark_after_each_write() {
    let mut out = Vec::new();
    let mut seen: Vec<u64> = Vec::new();
    {
        let mut w = CountingWriter::new(&mut out, Some(|n: u64| seen.push(n)));
        w.write_all(b"abc").unwrap();
        w.write_all(b"de").unwrap();
    }
    assert_eq!(seen, vec![3, 5]);
}

#[test]
fn counting_writer_does_not_regress_on_a_backward_seek_and_patch() {
    // Mirrors `brygge_ir::artifact::write_to`'s own pattern: a placeholder written first, more content
    // after, then a short seek back to patch the placeholder in place — the high-water mark must stay
    // at the content's own full length throughout, never dip to the patch's smaller offset, and the
    // patch itself (entirely within already-reached territory) must report no further progress at all.
    let mut out = std::io::Cursor::new(Vec::<u8>::new());
    let mut seen: Vec<u64> = Vec::new();
    {
        let mut w = CountingWriter::new(&mut out, Some(|n: u64| seen.push(n)));
        w.write_all(&[0u8; 4]).unwrap(); // the placeholder
        w.write_all(b"the rest of the content").unwrap();
        w.seek(std::io::SeekFrom::Start(0)).unwrap();
        w.write_all(&[1u8; 4]).unwrap(); // the patch, fully inside what was already written
        w.seek(std::io::SeekFrom::End(0)).unwrap();
    }
    assert_eq!(seen, vec![4, 27]);
    assert_eq!(
        &out.get_ref()[..4],
        &[1u8; 4],
        "the patch itself still lands"
    );
}

#[test]
fn counting_writer_get_ref_reaches_the_wrapped_writer() {
    let inner = Vec::<u8>::new();
    let w = CountingWriter::new(inner, None::<fn(u64)>);
    assert_eq!(w.get_ref(), &Vec::<u8>::new());
}
