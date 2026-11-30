#!/usr/bin/env python3
"""RFC 022 §1's hand-run terminal proof (handoff `w0-platform-proof-handoff-v2.md` §1, "Level 2, by hand,
on Linux, after CI is green"): a real Ctrl-C and a real Ctrl-Z, delivered through an actual pseudo-terminal
under an *interactive* `bash` with job control on — exactly as review 200's prototype did, so the same
clause-by-clause table can be reproduced here, committed, and re-run by hand rather than only described.

This is **not** a CI test, and it is not run by `cargo test` or `tools/contained-test.sh`: it is a manual,
by-hand proof, run once on Linux after CI is green on `prove/w0-watchdog` (HANDOFF §7a: this is spawning
code, so it is proven in CI first). Running it before then would start the real watchdog outside CI, which
the batch's own rules forbid.

Usage:
    tools/watchdog-terminal-proof.py [path-to-brygge-binary]

Default binary path: target/debug/brygge (built with a plain `cargo build`, which this script does not do
itself — build first).

What it drives, one pseudo-terminal session per row, each against a freshly built SVN dump fixture:
    1. a real Ctrl-C while the artifact is being written;
    2. a real Ctrl-Z while the artifact is being written, confirming the *process itself* is stopped (`T`
       in `ps`, not just its terminal job), then `fg` resumes it to a normal finish;
    3. `kill -9` of the decode process itself (not through the pty — a real external kill, review 200's
       "the lifeline could not do this");
    4. a normal, uninterrupted finish, confirming the watchdog prints nothing at all;
    5. RFC 022 D-5a (batch P, review 215): the progress line actually moves (rewritten in place with
       `\r`, never scrolled with newlines) and is cleared — no stale text left behind — before the
       stderr sentence and the stdout report that follow a normal finish;
    6. RFC 022 D-6a (request 100): a decode whose history sets `svn:mergeinfo` partway through notes it
       exactly once, on its own real scrolling line (never rewritten with `\r`), with the progress line
       still moving both before and after the note, and the final stdout report following normally.
    7. RFC 022 D-5a §7: `kill -9` while a progress line is on screen, confirming the watchdog's own
       "interrupted" sentence starts on its own fresh line, never appended to the leftover progress line
       the kill left behind.

Each row prints what it observed, verbatim, never only "it worked".
"""

import os
import pty
import re
import selectors
import signal
import struct
import subprocess
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DEFAULT_BIN = os.path.join(ROOT, "target", "debug", "brygge")


def svn_props(pairs):
    buf = b""
    for k, v in pairs:
        buf += f"K {len(k)}\n{k}\nV {len(v)}\n{v}\n".encode()
    buf += b"PROPS-END\n"
    return buf


def svn_dump_fixture(file_count=20, file_size=4 * 1024 * 1024, seed=b"watchdog-terminal-proof"):
    """A hand-built SVN dumpstream (never `svnadmin`): `file_count` files of `file_size` pseudo-random
    bytes each under trunk/, large enough that the artifact write visibly takes a few seconds — long
    enough for a human to send Ctrl-C/Ctrl-Z while it is in progress."""
    buf = bytearray()
    buf += b"SVN-fs-dump-format-version: 2\n\n"
    buf += b"UUID: 00000000-0000-0000-0000-000000000000\n\n"
    r0 = svn_props([])
    buf += f"Revision-number: 0\nProp-content-length: {len(r0)}\nContent-length: {len(r0)}\n\n".encode()
    buf += r0
    buf += b"\n"
    for d in ("trunk", "branches", "tags"):
        buf += (
            f"Node-path: {d}\nNode-kind: dir\nNode-action: add\nProp-content-length: 10\n"
            f"Content-length: 10\n\nPROPS-END\n\n"
        ).encode()
    r1 = svn_props(
        [
            ("svn:author", "watchdog-terminal-proof"),
            ("svn:date", "2024-01-01T00:00:00.000000Z"),
            ("svn:log", "add large files"),
        ]
    )
    buf += f"Revision-number: 1\nProp-content-length: {len(r1)}\nContent-length: {len(r1)}\n\n".encode()
    buf += r1
    buf += b"\n"
    for i in range(file_count):
        content = os.urandom(file_size)
        header = (
            f"Node-path: trunk/f{i}.bin\nNode-kind: file\nNode-action: add\n"
            f"Prop-content-length: 10\nText-content-length: {len(content)}\n"
            f"Content-length: {10 + len(content)}\n\nPROPS-END\n"
        ).encode()
        buf += header
        buf += content
        buf += b"\n\n"
    return bytes(buf)


def svn_dump_many_revisions_fixture(revision_count=120, file_size=1024 * 1024, mergeinfo_rev=None):
    """RFC 022 D-5a: unlike `svn_dump_fixture` (one revision, many large files — built so the final
    *artifact write* takes visible time), this fixture's content is spread across many small revisions,
    each rewriting one file — so the *decode's own main per-revision loop* takes visible time, long
    enough for a human (or this script) to actually see the progress line move through several distinct
    counts before the run finishes.

    `mergeinfo_rev` (RFC 022 D-6a, request 100): when given, that one revision (1..=revision_count) also
    sets a real `svn:mergeinfo` property on `trunk` — a plain property-change node, no text content —
    so a decode of this dump notes the `svn:mergeinfo` loss boundary once, mid-run, with ordinary
    progress both before and after it."""
    buf = bytearray()
    buf += b"SVN-fs-dump-format-version: 2\n\n"
    buf += b"UUID: 00000000-0000-0000-0000-000000000000\n\n"
    r0 = svn_props([])
    buf += f"Revision-number: 0\nProp-content-length: {len(r0)}\nContent-length: {len(r0)}\n\n".encode()
    buf += r0
    buf += b"\n"
    buf += (
        b"Node-path: trunk\nNode-kind: dir\nNode-action: add\nProp-content-length: 10\n"
        b"Content-length: 10\n\nPROPS-END\n\n"
    )
    for rev in range(1, revision_count + 1):
        props = svn_props(
            [
                ("svn:author", "watchdog-terminal-proof"),
                ("svn:date", "2024-01-01T00:00:00.000000Z"),
                ("svn:log", f"revision {rev}"),
            ]
        )
        buf += (
            f"Revision-number: {rev}\nProp-content-length: {len(props)}"
            f"\nContent-length: {len(props)}\n\n"
        ).encode()
        buf += props
        buf += b"\n"
        content = os.urandom(file_size)
        action = "add" if rev == 1 else "change"
        header = (
            f"Node-path: trunk/f.bin\nNode-kind: file\nNode-action: {action}\n"
            f"Prop-content-length: 10\nText-content-length: {len(content)}\n"
            f"Content-length: {10 + len(content)}\n\nPROPS-END\n"
        ).encode()
        buf += header
        buf += content
        buf += b"\n\n"
        if mergeinfo_rev == rev:
            mergeinfo_props = svn_props([("svn:mergeinfo", "/branches/other:1-5")])
            buf += (
                f"Node-path: trunk\nNode-kind: dir\nNode-action: change\n"
                f"Prop-content-length: {len(mergeinfo_props)}\n"
                f"Content-length: {len(mergeinfo_props)}\n\n"
            ).encode()
            buf += mergeinfo_props
            buf += b"\n"
    return bytes(buf)


class PtySession:
    """One pseudo-terminal running an interactive `bash -i`, so Ctrl-C and Ctrl-Z are delivered exactly as
    a real terminal would: to the foreground process group, under real job control — not simulated by a
    library calling `kill` on our behalf."""

    def __init__(self):
        self.pid, self.master_fd = pty.fork()
        if self.pid == 0:
            # Child: an interactive shell, forced interactive with `-i` regardless of the pty's other
            # heuristics, so job control (`set -m`) is on exactly as it would be for a real user.
            os.environ["PS1"] = "proof$ "
            os.execvp("bash", ["bash", "--norc", "--noprofile", "-i"])
            os._exit(127)  # unreachable unless exec itself fails
        self.buffer = b""
        self.sel = selectors.DefaultSelector()
        self.sel.register(self.master_fd, selectors.EVENT_READ)

    def send(self, s):
        os.write(self.master_fd, s.encode())

    def drain(self, timeout=0.5):
        """Read whatever the pty has to offer right now, appending it to the running transcript."""
        deadline = time.monotonic() + timeout
        read_any = False
        while time.monotonic() < deadline:
            events = self.sel.select(timeout=max(0.0, deadline - time.monotonic()))
            if not events:
                break
            try:
                chunk = os.read(self.master_fd, 65536)
            except OSError:
                break
            if not chunk:
                break
            self.buffer += chunk
            read_any = True
        return read_any

    def wait_for(self, predicate, timeout, poll_interval=0.1):
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            self.drain(poll_interval)
            if predicate():
                return True
        return False

    def shell_pid(self):
        return self.pid

    def close(self):
        try:
            os.kill(self.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        try:
            os.waitpid(self.pid, 0)
        except ChildProcessError:
            pass
        try:
            os.close(self.master_fd)
        except OSError:
            pass


def direct_child_pid(shell_pid):
    """The pid of `shell_pid`'s own direct child (the `brygge` process the shell launched), via
    `pgrep -P`, the same selection review 200 settled on after `pgrep brygge` first matched unrelated
    processes."""
    try:
        out = subprocess.run(
            ["pgrep", "-P", str(shell_pid)], capture_output=True, text=True, check=False
        )
    except FileNotFoundError:
        return None
    pids = [int(p) for p in out.stdout.split() if p.strip()]
    return pids[0] if pids else None


def process_state(pid):
    try:
        out = subprocess.run(
            ["ps", "-o", "stat=", "-p", str(pid)], capture_output=True, text=True, check=False
        )
    except FileNotFoundError:
        return None
    s = out.stdout.strip()
    return s or None


def process_alive(pid):
    try:
        os.kill(pid, 0)
    except OSError:
        return False
    return True


def report(title, transcript, extra_lines=()):
    print(f"\n==== {title} ====")
    for line in extra_lines:
        print(line)
    print("---- raw pty transcript ----")
    sys.stdout.write(transcript.decode(errors="replace"))
    if not transcript.endswith(b"\n"):
        sys.stdout.write("\n")
    print("---- end transcript ----")


def run_scenario_ctrl_c(brygge_bin, workdir):
    dump = os.path.join(workdir, "ctrlc.svndump")
    with open(dump, "wb") as f:
        f.write(svn_dump_fixture())
    out = os.path.join(workdir, "ctrlc-a.ir")

    s = PtySession()
    s.wait_for(lambda: b"proof$" in s.buffer, timeout=5)
    s.send(f"cd {workdir}\n")
    s.drain(0.3)
    s.send(f"{brygge_bin} decode svn {dump} --out {out}\n")

    def tmp_exists():
        return any(name.startswith(".ctrlc-a.ir.brygge-tmp-") for name in os.listdir(workdir))

    appeared = s.wait_for(tmp_exists, timeout=30)
    time.sleep(0.2)
    s.send("\x03")  # a real Ctrl-C, through the pty, to the foreground process group
    gone = s.wait_for(lambda: not tmp_exists(), timeout=10)
    s.drain(1.0)
    extra = [
        f"temp artifact appeared before Ctrl-C: {appeared}",
        f"temp artifact gone after Ctrl-C: {gone}",
        f"artifact {out} exists after Ctrl-C: {os.path.exists(out)}",
    ]
    report("Ctrl-C while writing", s.buffer, extra)
    s.close()


def run_scenario_ctrl_z(brygge_bin, workdir):
    dump = os.path.join(workdir, "ctrlz.svndump")
    with open(dump, "wb") as f:
        f.write(svn_dump_fixture())
    out = os.path.join(workdir, "ctrlz-a.ir")

    s = PtySession()
    s.wait_for(lambda: b"proof$" in s.buffer, timeout=5)
    s.send(f"cd {workdir}\n")
    s.drain(0.3)
    s.send(f"{brygge_bin} decode svn {dump} --out {out}\n")

    def tmp_exists():
        return any(name.startswith(".ctrlz-a.ir.brygge-tmp-") for name in os.listdir(workdir))

    appeared = s.wait_for(tmp_exists, timeout=30)
    child_pid = direct_child_pid(s.shell_pid())
    s.send("\x1a")  # a real Ctrl-Z
    time.sleep(0.5)
    s.drain(0.5)
    state_after_ctrl_z = process_state(child_pid) if child_pid else None
    still_registered = tmp_exists()
    s.send("fg\n")
    finished = s.wait_for(lambda: not tmp_exists(), timeout=30)
    s.drain(1.0)
    extra = [
        f"temp artifact appeared before Ctrl-Z: {appeared}",
        f"decode process pid: {child_pid}",
        f"process state right after Ctrl-Z (ps -o stat=): {state_after_ctrl_z!r} "
        "('T'/'T+' means truly stopped, not merely backgrounded)",
        f"temp artifact still present right after Ctrl-Z (the work did not keep going): {still_registered}",
        f"after `fg`, the run finished and the temp artifact is gone: {finished}",
        f"final artifact {out} exists: {os.path.exists(out)}",
    ]
    report("Ctrl-Z, then fg", s.buffer, extra)
    s.close()


def run_scenario_kill9(brygge_bin, workdir):
    dump = os.path.join(workdir, "kill9.svndump")
    with open(dump, "wb") as f:
        f.write(svn_dump_fixture())
    out = os.path.join(workdir, "kill9-a.ir")

    s = PtySession()
    s.wait_for(lambda: b"proof$" in s.buffer, timeout=5)
    s.send(f"cd {workdir}\n")
    s.drain(0.3)
    s.send(f"{brygge_bin} decode svn {dump} --out {out}\n")

    def tmp_exists():
        return any(name.startswith(".kill9-a.ir.brygge-tmp-") for name in os.listdir(workdir))

    appeared = s.wait_for(tmp_exists, timeout=30)
    child_pid = direct_child_pid(s.shell_pid())
    killed = False
    if child_pid:
        os.kill(child_pid, signal.SIGKILL)  # a real external kill -9, never through the pty
        killed = True
    gone = s.wait_for(lambda: not tmp_exists(), timeout=10)
    s.drain(1.0)
    extra = [
        f"temp artifact appeared before kill -9: {appeared}",
        f"decode process pid: {child_pid}, SIGKILL sent: {killed}",
        f"temp artifact gone after kill -9: {gone}",
        f"artifact {out} exists after kill -9: {os.path.exists(out)}",
    ]
    report("kill -9 of the decode process itself", s.buffer, extra)
    s.close()


def run_scenario_normal(brygge_bin, workdir):
    dump = os.path.join(workdir, "normal.svndump")
    with open(dump, "wb") as f:
        f.write(svn_dump_fixture(file_count=1, file_size=64 * 1024))  # small: finishes quickly
    out = os.path.join(workdir, "normal-a.ir")

    s = PtySession()
    s.wait_for(lambda: b"proof$" in s.buffer, timeout=5)
    s.send(f"cd {workdir}\n")
    s.drain(0.3)
    s.send(f"{brygge_bin} decode svn {dump} --out {out}; echo DONE:$?\n")
    finished = s.wait_for(lambda: b"DONE:" in s.buffer, timeout=30)
    s.drain(0.5)
    extra = [
        f"ran to completion: {finished}",
        f"artifact {out} exists: {os.path.exists(out)}",
        "expected: no 'interrupted' line anywhere above — the watchdog prints nothing on a normal finish",
    ]
    report("a normal, uninterrupted finish", s.buffer, extra)
    s.close()


def run_scenario_progress_line_moves_and_is_cleared(brygge_bin, workdir):
    """RFC 022 D-5a: on a real terminal, the progress line is rewritten in place with `\\r` (never
    scrolled with newlines), visibly advances as the decode's own main loop runs, and is cleared — no
    stale text left behind — before the final stderr sentence and the stdout report that follow."""
    dump = os.path.join(workdir, "progress.svndump")
    with open(dump, "wb") as f:
        f.write(svn_dump_many_revisions_fixture())
    out = os.path.join(workdir, "progress-a.ir")

    s = PtySession()
    s.wait_for(lambda: b"proof$" in s.buffer, timeout=5)
    s.send(f"cd {workdir}\n")
    s.drain(0.3)
    s.send(f"{brygge_bin} decode svn {dump} --out {out}; echo DONE:$?\n")
    # `b"DONE:"` alone would also match the pty's own local echo of the typed command line (which
    # contains the literal text `DONE:$?`, unexpanded) — almost immediately, long before the command
    # has actually run. `DONE:` followed by a digit can only be the real, expanded exit status.
    finished = s.wait_for(lambda: re.search(rb"DONE:[0-9]", s.buffer) is not None, timeout=120)
    s.drain(0.5)
    transcript = s.buffer

    occurrences = [
        (m.start(), int(m.group(1).replace(b",", b"")))
        for m in re.finditer(rb"decode: ([0-9,]+) of ([0-9,]+) revisions", transcript)
    ]
    distinct_counts = sorted({n for _, n in occurrences})
    moved = len(distinct_counts) >= 3
    no_newline_between = all(
        b"\n" not in transcript[a:b] for (a, _), (b, _) in zip(occurrences, occurrences[1:])
    )
    # A clearing sequence: `\r`, a run of spaces at least as wide as a real progress line, `\r` again —
    # searched for anywhere from the last progress occurrence onward (before the report/sentence that
    # follows it).
    cleared = False
    if occurrences:
        tail = transcript[occurrences[-1][0] :]
        cleared = bool(re.search(rb"\r {10,}\r", tail))
    cr_count = transcript.count(b"\r")

    extra = [
        f"decode ran to completion: {finished}",
        f"progress occurrences seen: {len(occurrences)}",
        f"distinct progress counts observed: {distinct_counts[:10]}"
        f"{'...' if len(distinct_counts) > 10 else ''}",
        f"the line moved (>= 3 distinct counts seen): {moved}",
        "consecutive progress updates share one line, no newline between them (rewritten with CR, "
        f"never scrolled): {no_newline_between}",
        f"carriage returns observed in the transcript: {cr_count}",
        f"the line was cleared (a run of spaces between two CRs) before the next output: {cleared}",
        f"artifact {out} exists: {os.path.exists(out)}",
    ]
    report("the progress line moves and is cleared before the report", transcript, extra)
    s.close()


def run_scenario_loss_note_mid_progress(brygge_bin, workdir):
    """RFC 022 D-6a (request 100): a decode whose history sets `svn:mergeinfo` partway through must show
    the note exactly once, on its own real (scrolling) line, with the progress line still moving both
    before and after it, and the final stdout report following normally."""
    revision_count = 120
    mergeinfo_rev = revision_count // 2
    dump = os.path.join(workdir, "mergeinfo-note.svndump")
    with open(dump, "wb") as f:
        f.write(
            svn_dump_many_revisions_fixture(
                revision_count=revision_count, mergeinfo_rev=mergeinfo_rev
            )
        )
    out = os.path.join(workdir, "mergeinfo-note-a.ir")

    s = PtySession()
    s.wait_for(lambda: b"proof$" in s.buffer, timeout=5)
    s.send(f"cd {workdir}\n")
    s.drain(0.3)
    s.send(f"{brygge_bin} decode svn {dump} --out {out}; echo DONE:$?\n")
    finished = s.wait_for(lambda: re.search(rb"DONE:[0-9]", s.buffer) is not None, timeout=120)
    s.drain(0.5)
    transcript = s.buffer

    note_text = b"note: loss boundary: svn:mergeinfo (details in the final report)"
    note_occurrences = [m.start() for m in re.finditer(re.escape(note_text), transcript)]
    note_count = len(note_occurrences)
    note_on_its_own_line = False
    note_ends_with_newline = False
    if note_occurrences:
        start = note_occurrences[0]
        end = start + len(note_text)
        # Immediately before the note: a clearing sequence (`\r`, spaces, `\r`), never mid-line text.
        before = transcript[max(0, start - 200) : start]
        note_on_its_own_line = bool(re.search(rb"\r {2,}\r\Z", before))
        # A real pty, in cooked mode, translates the note's own trailing `\n` to `\r\n` on the way out
        # (`OPOST`/`ONLCR`) — the note is still a genuine scrolling line (never a bare `\r` rewrite), so
        # this checks for the newline, tolerant of that translation.
        tail = transcript[end : end + 2]
        note_ends_with_newline = tail.startswith(b"\n") or tail.startswith(b"\r\n")

    occurrences = [
        (m.start(), int(m.group(1).replace(b",", b"")))
        for m in re.finditer(rb"decode: ([0-9,]+) of ([0-9,]+) revisions", transcript)
    ]
    before_note = [n for pos, n in occurrences if not note_occurrences or pos < note_occurrences[0]]
    after_note = [n for pos, n in occurrences if note_occurrences and pos > note_occurrences[0]]
    progress_before = len({n for n in before_note}) >= 2
    progress_after = len({n for n in after_note}) >= 2

    # `decode`'s own human-readable report, printed to stdout once the decode finishes (exit code 10,
    # `exit::RECORDED_LOSS`, since this fixture's `svn:mergeinfo` is a genuine recorded drop — a
    # non-zero but entirely expected exit, not a failure).
    report_follows = finished and b"fidelity report (v3)" in transcript

    extra = [
        f"decode ran to completion: {finished}",
        f"the note text appeared this many times: {note_count} (expected: 1 — noted once per label)",
        f"the note sits on its own line, preceded by a clearing sequence: {note_on_its_own_line}",
        f"the note ends with a real newline, never a bare CR: {note_ends_with_newline}",
        f"distinct progress counts seen before the note: {sorted(set(before_note))[:10]}",
        f"distinct progress counts seen after the note: {sorted(set(after_note))[:10]}",
        f"the progress line kept moving before the note: {progress_before}",
        f"the progress line kept moving after the note: {progress_after}",
        f"the final stdout report followed ('fidelity report (v3)' seen after the run finished): "
        f"{report_follows}",
        f"artifact {out} exists: {os.path.exists(out)}",
    ]
    report(
        "a loss note appears once mid-run, on its own line, with progress moving on both sides",
        transcript,
        extra,
    )
    s.close()


def run_scenario_kill9_during_progress_line(brygge_bin, workdir):
    """RFC 022 D-5a §7: `kill -9` the decode process while its progress line is actually on screen (not
    through the pty — a real external kill, as `run_scenario_kill9` already does for D-3's own cleanup
    proof).

    What this can actually observe, given today's wiring (important to state plainly, not just "it
    worked"): `decode`'s progress line only ever appears *before* `atomic_write` registers the output
    artifact with the watchdog (the whole decode finishes, and this run's own progress line is already
    cleared, before any path is registered at all) — so a kill landing while the line is still on screen
    always lands before anything is registered. By D-1 ("on a normal end, nothing is registered and the
    watchdog exits silently" — the same holds for a kill with nothing registered yet, [`sentence`]'s own
    callers are both conditioned on `removed`/`not_removed` being non-empty), the correct, honest
    observation here is that the watchdog prints **nothing at all**, not that its sentence lands on a
    fresh line — there is no sentence to place. The fresh-line fix itself (the `ensure_fresh_line`
    closure in `watchdog.rs::run_watchdog_loop`) stays a defensive property for whichever future phase
    first registers a path *while* showing its own progress line (`encode git`'s fast-import write is
    the likely first one) — this script cannot exercise that overlap until such a phase exists."""
    dump = os.path.join(workdir, "kill9-progress.svndump")
    with open(dump, "wb") as f:
        f.write(svn_dump_many_revisions_fixture())
    out = os.path.join(workdir, "kill9-progress-a.ir")

    s = PtySession()
    s.wait_for(lambda: b"proof$" in s.buffer, timeout=5)
    s.send(f"cd {workdir}\n")
    s.drain(0.3)
    s.send(f"{brygge_bin} decode svn {dump} --out {out}\n")

    progress_seen = s.wait_for(lambda: b"decode: " in s.buffer, timeout=30)
    child_pid = direct_child_pid(s.shell_pid())
    killed = False
    if child_pid:
        os.kill(child_pid, signal.SIGKILL)  # a real external kill -9, never through the pty
        killed = True
    # Nothing is expected to appear; this just gives the watchdog a fair window to print something if it
    # were going to, before concluding it did not.
    time.sleep(2.0)
    s.drain(2.0)
    transcript = s.buffer
    tmp_registered = any(
        name.startswith(".kill9-progress-a.ir.brygge-tmp-") for name in os.listdir(workdir)
    )
    extra = [
        f"a progress line was visible before kill -9: {progress_seen}",
        f"decode process pid: {child_pid}, SIGKILL sent: {killed}",
        f"a temp artifact was ever registered (expected: False — killed before atomic_write ran): "
        f"{tmp_registered}",
        f"the watchdog printed an 'interrupted' sentence (expected: False, per D-1, since nothing was "
        f"ever registered): {b'interrupted:' in transcript}",
    ]
    report("kill -9 during a visible progress line (nothing registered yet: silence is correct)", transcript, extra)
    s.close()


def main():
    brygge_bin = sys.argv[1] if len(sys.argv) > 1 else DEFAULT_BIN
    if not os.path.exists(brygge_bin):
        print(f"error: {brygge_bin} does not exist; build it first (cargo build)", file=sys.stderr)
        return 1
    brygge_bin = os.path.abspath(brygge_bin)

    workdir = os.path.join(
        "/tmp", f"brygge-watchdog-terminal-proof-{os.getpid()}-{int(time.time())}"
    )
    os.makedirs(workdir, exist_ok=True)
    print(f"working directory: {workdir}")
    print(f"brygge binary: {brygge_bin}")
    try:
        run_scenario_ctrl_c(brygge_bin, workdir)
        run_scenario_ctrl_z(brygge_bin, workdir)
        run_scenario_kill9(brygge_bin, workdir)
        run_scenario_normal(brygge_bin, workdir)
        run_scenario_progress_line_moves_and_is_cleared(brygge_bin, workdir)
        run_scenario_loss_note_mid_progress(brygge_bin, workdir)
        run_scenario_kill9_during_progress_line(brygge_bin, workdir)
    finally:
        import shutil

        shutil.rmtree(workdir, ignore_errors=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
