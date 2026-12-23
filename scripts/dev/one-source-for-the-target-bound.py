#!/usr/bin/env python3
"""How long an element is looked for has one source: `TargetLook::USUAL_MS`.

Every place that waits the usual time for an element reads it from
`smix_driver::TargetLook` (`USUAL_MS`, `usual()`). A second literal of the
same number beside a wait drifts the day the first one changes, and nothing
else notices: a flow would wait 5 s while `tap` waits 8.

Read from the tracked `.rs` files under `crates/*/src`, three shapes of 5 s:
every line with `from_secs(5)`, `from_millis(5000)`, `from_millis(5_000)` or
`5000u64`, wherever it stands; every line with a bare `5000` / `5_000` that
has a word of waiting (wait, timeout, within, deadline, bound, look, appear,
retry, until, budget, poll) on it, on one of the three lines above it or on
the line below; and every `5s` / `5 s` / `5 seconds` in a string given to a
`description`, `help`, `long_help`, `about` or `long_about` (an MCP tool's
description, a clap help). Each must be one of PLACES, which says why that
number is not a copy of the target bound; each entry of PLACES must match
exactly as many lines as it is listed, and their number is exactly COUNT. A
new line is red until it reads the authority or is listed here with its
reason; an entry that no longer matches is red until it is removed, so the
list keeps saying what the tree holds.

`TRANSPORT_RETRY_FOR` is how long a read is asked again after a transport
error, also 5 s and not the target bound. Every code line that reads it is
one of READS, and the listed waits for a target read `TargetLook` on the
line READS names, so a wait for a target that goes back to the retry span
is red.

    python3 scripts/dev/one-source-for-the-target-bound.py
"""

import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

# a duration of 5 s in code: listed wherever it stands, near a wait or not
DURATION = re.compile(r"from_secs\(5\)|from_millis\(5_?000\)|(?<![\w.])5_?000u64\b")
# a bare number: only beside a word of waiting, else every byte count matches
BARE = re.compile(r"(?<![\w.])5_?000(?![\w.])")
WAITING = re.compile(r"wait|timeout|within|deadline|bound|look|appear|retry|until|budget|poll",
                     re.I)
ABOVE, BELOW = 3, 1
# a help or tool description that says 5 s in words
HELP_STRING = re.compile(r"\b(?:description|help|long_help|about|long_about)\s*=\s*(r#*)?\"")
PROSE = re.compile(r"(?<![\w.])5 ?s(?:ec(?:ond)?s?)?\b")
RETRY = "TRANSPORT_RETRY_FOR"

# (file, text on the line, why that number is not the target bound)
COUNT = 53

PLACES = [
    ("crates/smix-driver/src/target_look.rs", "pub const USUAL_MS: u64 = 5000;",
     "the authority itself"),
    ("crates/smix-driver/src/lib.rs", "const TRANSPORT_RETRY_FOR: Duration",
     "how long find's and perceived_with_retry's reads are asked again after a transport "
     "error, not how long a target is looked for"),
    ("crates/smix-adapter-maestro/src/parser/steps/app.rs", "//       timeoutMs: 5000",
     "resetAppData's wait for the app to come back, documented"),
    ("crates/smix-adapter-maestro/src/parser/steps/app.rs", "timeout_ms: 5000,",
     "resetAppData's wait for the app to come back"),
    ("crates/smix-adapter-maestro/src/parser/steps/app.rs", '"timeoutMs")?.unwrap_or(5000)',
     "resetAppData's wait for the app to come back"),
    ("crates/smix-adapter-maestro/src/step_args/app.rs", "Default 5000 at the parser layer",
     "resetAppData's wait, documented"),
    ("crates/smix-adapter-maestro/src/parser/steps/assert.rs",
     "waitForAnimationToEnd: { timeout: 5000 }", "an example of maestro's spelling"),
    ("crates/smix-adapter-maestro/src/step.rs", "waitForAnimationToEnd: { timeout: 5000 }",
     "an example of maestro's spelling"),
    ("crates/smix-adapter-maestro/src/step_args/assertions.rs",
     "waitForAnimationToEnd: { timeout: 5000 }", "an example of maestro's spelling"),
    ("crates/smix-adb/src/accessibility.rs", "let deadline = std::time::Instant::now()",
     "how long touch exploration takes to switch, a device setting"),
    ("crates/smix-authoring-propose/src/lib.rs", '\\"timeout_ms\\": 5000',
     "an example step in a prompt"),
    ("crates/smix-capsule/src/reconcile/process.rs", "if exited_within(proc.pid, Duration::from_secs(5)",
     "how long a signalled port forward takes to exit"),
    ("crates/smix-capsule/src/reconcile/supervisor.rs", "if exited_within(proc.pid, Duration::from_secs(5)",
     "how long a signalled supervisor takes to exit"),
    ("crates/smix-capsule/src/runner/health.rs", "const SESSION_PROBE_TIMEOUT",
     "how long a runner session probe may stay silent"),
    ("crates/smix-capsule/src/runner/ios_down.rs", "Deadline::after(std::time::Duration::from_secs(5))",
     "how long a signalled supervisor takes to exit"),
    ("crates/smix-capsule/src/runner/ios_down/tests/refusals.rs", "Deadline::after(std::time::Duration::from_secs(5))",
     "how long a teardown fixture waits to read its child's identity after exec"),
    ("crates/smix-capsule/src/runner/serving.rs", "pub const SOFT_CYCLE_GRACE",
     "how long an iOS runner restarting in place waits for the requests it is still answering; "
     "a test holds it to the runner's own restartGraceSeconds"),
    ("crates/smix-capsule/src/runner_stop.rs", "if gone_within(pid, Duration::from_secs(5)",
     "how long a signalled runner takes to exit"),
    ("crates/smix-cli/src/act.rs", "--timeout-ms 5000",
     "an example command line in the module docs"),
    ("crates/smix-cli/src/emulator_away/end.rs", "const KILL_WAIT: Duration",
     "how long a killed emulator takes to exit"),
    ("crates/smix-cli/src/emulator_away/end.rs", "gone_within(&children, Duration::from_secs(5))",
     "a test: how long killed children take to exit"),
    ("crates/smix-cli/src/fill_secret/selector_flags.rs",
     'rewrite(argv("smix wait-for --role button --timeout-ms 5000"))',
     "a test of the argument rewrite: the number is only text"),
    ("crates/smix-cli/src/fill_secret/selector_flags.rs",
     'argv("smix wait-for role:button --timeout-ms 5000")',
     "a test of the argument rewrite: the number is only text"),
    ("crates/smix-cli/src/lock_cmd.rs", "let deadline = Instant::now() + Duration::from_secs(5);",
     "how long an Android screen takes to report it is asleep"),
    ("crates/smix-cli/src/notification_cmd/android.rs", "let opened = until(Duration::from_secs(5)",
     "how long an opened notification takes to report it opened"),
    ("crates/smix-fixture/src/ts_reader_tests.rs", "timeoutMs: 5000",
     "a test: a fixture file's own timeout, read as text"),
    ("crates/smix-lease/src/query.rs", 'assert!(t.elapsed() < Duration::from_secs(5), "{:?}"',
     "a test: a query that gave up did so well before a 5 s child ended (first of two)"),
    ("crates/smix-lease/src/query.rs", 'assert!(t.elapsed() < Duration::from_secs(5), "{:?}"',
     "a test: a query that gave up did so well before a 5 s child ended (second of two)"),
    ("crates/smix-adb/src/binary.rs", "began.elapsed() < Duration::from_secs(5),",
     "a test: a refused adb check gave up well before 5 s"),
    ("crates/smix-adb/src/avd_name.rs", "pub const AVD_NAME_BOUND: Duration",
     "how long an emulator's console is given to name its AVD"),
    ("crates/smix-adb/src/listing.rs", "pub const SHELL_READ_BOUND: Duration",
     "how long a device's shell is given to answer one question of a listing"),
    ("crates/smix-adb/src/bounded.rs", "began.elapsed() < Duration::from_secs(5),",
     "a test: a call ended at its 300 ms limit came back well before 5 s"),
    ("crates/smix-runner-client/src/client/transport/tests.rs",
     "std::thread::sleep(Duration::from_secs(5));",
     "a test: how long a runner that never answers keeps the connection open"),
    ("crates/smix-runner-client/src/unanswered.rs", "std::thread::sleep(Duration::from_secs(5));",
     "a test: how long a runner that never answers keeps the connection open (first of two)"),
    ("crates/smix-runner-client/src/unanswered.rs", "std::thread::sleep(Duration::from_secs(5));",
     "a test: how long a runner that never answers keeps the connection open (second of two)"),
    ("crates/smix-capsule/src/android_app_window/tests.rs", "const LONG: Duration = Duration::from_secs(5);",
     "a test: the app window wait's bound in its own cases"),
    ("crates/smix-cli/src/capsule/capture_http.rs", "Duration::from_secs(5),",
     "how long a TCP connect to the capture server may take"),
    ("crates/smix-driver/src/poll.rs", "let mut s = Stillness::new(Some(Duration::from_secs(5)));",
     "a test: how long a screen must stay still, first case"),
    ("crates/smix-driver/src/poll.rs", "let mut s = Stillness::new(Some(Duration::from_secs(5)));",
     "a test: how long a screen must stay still, second case"),
    ("crates/smix-metro-log/src/subscriber.rs", "let backoff = Duration::from_secs(5);",
     "how long Metro's log socket waits before reconnecting"),
    ("crates/smix-sim-health/src/lib.rs", "health_stale: Duration::from_secs(5),",
     "how old a health reading may be before it is called stale"),
    ("crates/smix-simctl/src/posture/turn.rs", 'r.note(Duration::from_millis(5000), Some("portrait"));',
     "a test: a reading taken at 5.0 s"),
    ("crates/smix-runner-client/src/route_limits.rs", 'r("/app/launched", ms(5_000)',
     "the runner's own wait for an app to run in the foreground"),
    ("crates/smix-sdk/src/lib.rs", 'app.wait_for(&text("Login"), Duration::from_secs(5))',
     "an example in the crate docs, with a bound the caller chose"),
    ("crates/smix-server/src/capture/hls.rs", "tokio::time::timeout(Duration::from_secs(5)",
     "how long a capture process takes to print its header"),
    ("crates/smix-simctl/src/keyboard.rs", "let deadline = std::time::Instant::now()",
     "how long a simulator takes to report it is locked"),
    ("crates/smix-simctl/src/surface_capture.rs", "tokio::time::timeout(Duration::from_secs(5)",
     "how long a capture process takes to print its header"),
    ("crates/smix-usbmux/src/forward/tests.rs", "s.set_read_timeout(Some(std::time::Duration::from_secs(5)))",
     "a socket read timeout on a forwarded connection (first of three)"),
    ("crates/smix-usbmux/src/forward/tests.rs", "s.set_read_timeout(Some(std::time::Duration::from_secs(5)))",
     "a socket read timeout on a forwarded connection (second of three)"),
    ("crates/smix-usbmux/src/forward/tests.rs", "s.set_read_timeout(Some(std::time::Duration::from_secs(5)))",
     "a socket read timeout on a forwarded connection (third of three)"),
    ("crates/smix-metro-log/src/process/tests.rs", "const HUNG_AFTER: Duration = Duration::from_secs(5);",
     "a test: how long a program or a stop may take before it counts as hung"),
    ("crates/smix-adapter-maestro/src/entry/run/sources.rs", "const HUNG_AFTER: Duration = Duration::from_secs(5);",
     "a test: how long a stop of the log sources may take before it counts as hung"),
    ("crates/smix-sdk/src/app/lifecycle_read/tests/ios.rs",
     'seen: (Duration::from_secs(5), said("not-running", None)),',
     "a test: when a stand-in XCUITest answers, well after the app's process is gone"),
]

# (file, text on the line, what it reads, why): every code read of
# TRANSPORT_RETRY_FOR, and the waits for a target that must read TargetLook
READS = [
    ("crates/smix-driver/src/ios_driver/read.rs", "let timeout = TRANSPORT_RETRY_FOR;", RETRY,
     "find's /find and /tree reads asked again after a transport error"),
    ("crates/smix-driver/src/ios_driver/read.rs", "let timeout = TRANSPORT_RETRY_FOR;", RETRY,
     "perceived_with_retry's /tree read asked again after a transport error"),
]


def tracked():
    out = subprocess.run(["git", "ls-files", "crates/*/src/*.rs"], cwd=ROOT,
                         capture_output=True, text=True, check=True).stdout
    return [f for f in out.splitlines() if f]


def help_strings(text):
    """(line number, body) of every string given to a help or description."""
    found = []
    for m in HELP_STRING.finditer(text):
        hashes = m.group(1)[1:] if m.group(1) else None
        i, body = m.end(), []
        while i < len(text):
            c = text[i]
            if hashes is None and c == "\\":
                body.append(text[i:i + 2])
                i += 2
                continue
            if c == '"' and (hashes is None or text.startswith(hashes, i + 1)):
                break
            body.append(c)
            i += 1
        found.append((text.count("\n", 0, m.start()) + 1, "".join(body)))
    return found


def hits(files):
    """(file, line number, line) for every 5 s the tree states."""
    found = []
    for rel in files:
        with open(os.path.join(ROOT, rel), encoding="utf-8") as f:
            text = f.read()
        lines = text.split("\n")
        for i, line in enumerate(lines):
            near = "\n".join(lines[max(0, i - ABOVE):i + BELOW + 1])
            if DURATION.search(line) or (BARE.search(line) and WAITING.search(near)):
                found.append((rel, i + 1, line.strip()))
        for line_no, body in help_strings(text):
            for m in PROSE.finditer(body):
                found.append((rel, line_no, body[max(0, m.start() - 40):m.end() + 10].strip()))
    return found


def retry_reads(files):
    """(file, line number, line) for every code line that reads the retry span."""
    found = []
    for rel in files:
        with open(os.path.join(ROOT, rel), encoding="utf-8") as f:
            lines = f.read().split("\n")
        for i, line in enumerate(lines):
            code = line.strip()
            if RETRY in code and not code.startswith("//") and f"const {RETRY}" not in code:
                found.append((rel, i + 1, code))
    return found


def matched(table, found, kind, where, problems):
    """Each entry of `table` matches as many lines of `found` as it is listed."""
    wanted = {}
    for rel, text, *_ in table:
        wanted[(rel, text)] = wanted.get((rel, text), 0) + 1
    for (rel, text), n in wanted.items():
        got = [h for h in found if h[0] == rel and text in h[2]]
        if len(got) != n:
            problems.append(f"{rel}: {n} listed {kind} with {text!r}, {len(got)} line(s) "
                            f"match — fix the entry in {where} or remove it")
    return wanted


def judge(files):
    found = hits(files)
    problems = []
    wanted = matched(PLACES, found, "place(s)", "PLACES", problems)
    for rel, line_no, line in found:
        if not any(rel == r and t in line for r, t in wanted):
            problems.append(f"{rel}:{line_no}: `{line}` — a wait of the usual bound reads "
                            f"smix_driver::TargetLook (USUAL_MS, usual()); any other 5 s "
                            f"goes into PLACES with its reason")
    if len(PLACES) != COUNT:
        problems.append(f"PLACES has {len(PLACES)} entries, COUNT says {COUNT}")
    if len(found) != COUNT:
        problems.append(f"{len(found)} line(s) found, COUNT says {COUNT}")
    retries = retry_reads(files)
    read_by = [(rel, text, why) for rel, text, which, why in READS if which == RETRY]
    listed = matched(read_by, retries, f"read(s) of {RETRY}", "READS", problems)
    for rel, line_no, line in retries:
        if not any(rel == r and t in line for r, t in listed):
            problems.append(f"{rel}:{line_no}: `{line}` — {RETRY} is how long a read is asked "
                            f"again after a transport error; a wait for a target reads "
                            f"TargetLook::usual(), anything else goes into READS with its reason")
    looks = [(rel, text, why) for rel, text, which, why in READS if which == "TargetLook"]
    every_line = []
    for rel in {r for r, *_ in looks}:
        path = os.path.join(ROOT, rel)
        if os.path.isfile(path):
            with open(path, encoding="utf-8") as f:
                every_line += [(rel, i + 1, ln.strip()) for i, ln in enumerate(f)]
    matched(looks, every_line, "read(s) of TargetLook", "READS", problems)
    return found, problems


def main():
    files = tracked()
    if not files:
        print("one-source-for-the-target-bound: no .rs file under crates/*/src — "
              "this is reading air, not a pass")
        return 1
    found, problems = judge(files)
    if problems:
        print("one-source-for-the-target-bound: FAIL")
        for p in problems:
            print(f"  - {p}")
        return 1
    print(f"one-source-for-the-target-bound: clean — {len(found)} lines stating 5 s, each "
          f"listed with its reason, and {len(READS)} listed reads, in {len(files)} files")
    return 0


if __name__ == "__main__":
    sys.exit(main())
