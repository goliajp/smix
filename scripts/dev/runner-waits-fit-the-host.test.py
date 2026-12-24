#!/usr/bin/env python3
"""What `runner-waits-fit-the-host.py` must answer. Each case copies the
real files, changes one thing, and the gate must name it; the unchanged
copy must be clean. A swipe limit that is not measured yet is red in the
real files, so the copy is given one."""

from __future__ import annotations

import os
import re
import shutil
import subprocess
import sys
import tempfile
from _runner_sources import swift_sources

# everything this script makes goes under one directory, removed when it ends
SCRATCH = tempfile.TemporaryDirectory(prefix="smix-runner-waits-fit-the-host-test-")

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
GATE = os.path.join(ROOT, "scripts", "dev", "runner-waits-fit-the-host.py")

TABLE = "crates/smix-runner-client/src/route_limits.rs"
IOS_DIR = "swift-bridge/Sources/SmixRunnerCore"
ANDROID_DIR = "android-runner/app/src/androidTest/kotlin/dev/smix/runner"
ANDROID = ANDROID_DIR + "/SmixHttpServer.kt"
KEYBOARD = ANDROID_DIR + "/KeyboardRoutes.kt"
DISMISSAL = "android-runner/app/src/main/kotlin/dev/smix/runner/KeyboardDismissal.kt"
ORIENTATION = ANDROID_DIR + "/OrientationRoutes.kt"
TIMELINE = "swift-bridge/Sources/SmixRunnerCore/TouchTimeline.swift"
BURST = "android-runner/app/src/main/kotlin/dev/smix/runner/TapBurst.kt"
HOST_DIR = "crates/smix-runner-client/src"
ANDROID_MAIN = "android-runner/app/src/main/kotlin/dev/smix/runner"
LIMITS = ANDROID_MAIN + "/RouteLimits.kt"
STAYS = ANDROID_MAIN + "/StaysRule.kt"
TAP_BY_ID = ANDROID_MAIN + "/TapById.kt"
SCROLL = IOS_DIR + "/ScrollIntoView.swift"
LOOK = IOS_DIR + "/TargetLook.swift"
PAST_BOUND = IOS_DIR + "/PastBound.swift"
LAUNCHED = IOS_DIR + "/AppLaunchedRoute.swift"
WAITS = HOST_DIR + "/route_limits/waits.rs"

SWIPES = "public static let limitMs: Int = "

# (name, file, old, new, what the verdict must mention)
RED = [
    ("the runner says more than the table",
     IOS_DIR, "// LONGEST WAIT /back: 20500 ms", "// LONGEST WAIT /back: 30500 ms",
     "/back: ios says 30500"),
    ("the table says less than the runner",
     TABLE, 'r("/back", ms(20_500), ms(3_500), true)', 'r("/back", ms(0), ms(3_500), true)',
     "/back: ios says 20500 and"),
    ("a route with no statement",
     ANDROID, "// LONGEST WAIT /clear-text:", "// nothing to say about /clear-text:",
     "android: /clear-text is registered and states no longest wait"),
    ("a statement for a route nobody registers",
     ANDROID, "// LONGEST WAIT /windows: 0 ms", "// LONGEST WAIT /windows: 0 ms\n                // LONGEST WAIT /ghost: 0 ms",
     "which it does not register"),
    ("a route the table does not have",
     TABLE, '    r("/windows", NONE, ms(0), false),\n', "",
     "/windows is registered and missing"),
    ("the runner answers a launch read later than the table says",
     LAUNCHED, "answerWithinMs: Int = 7000", "answerWithinMs: Int = 40000",
     "has answerWithinMs = 40000 and " + TABLE + " has APP_LAUNCHED_MS = 7000"),
    ("the runner's bound of a launch read is not a number",
     LAUNCHED, "answerWithinMs: Int = 7000", "answerWithinMs: Int = 7 * 1000",
     "launch read: answerWithinMs of " + LAUNCHED + " could not be read"),
    ("a whole look for a launched app ends past the answer",
     LAUNCHED, "lookForMs: Int = 5000", "lookForMs: Int = 6500",
     "a whole look may end 7000 ms after the request"),
    ("a table row for a route the runner does not register",
     TABLE, 'r("/display", NONE, ms(0), false)', 'r("/display", ms(0), ms(0), false)',
     "/display is listed for ios"),
    ("a request-set route sent with the plain wait",
     "crates/smix-runner-client/src/hide_keyboard.rs", ".json_post_within(", ".json_post(",
     "/hide-keyboard: its wait is set by the request"),
    ("a protected input route sent with the plain wait",
     "crates/smix-runner-client/src/input_text.rs", ".json_post_within_recorded(", ".json_post(",
     "/input-text: its wait is set by the request"),
    ("a fixed route turned into a request-set one the host does not size",
     TABLE, 'r("/swipe-once", ms(0), ms(500), true)', 'r("/swipe-once", ms(0), REQ, true)',
     "/swipe-once: android says 500 and"),
    ("the host assumes another burst interval",
     TIMELINE, "defaultIntervalMs: Int = 80", "defaultIntervalMs: Int = 120",
     "burst interval: the host assumes 80 ms and iOS TouchTimeline uses 120 ms"),
    ("the host calls a route the table does not have",
     "crates/smix-runner-client/src/hide_keyboard.rs", '"/hide-keyboard",\n', '"/hide-keyboard-now",\n',
     "the host calls /hide-keyboard-now"),
    ("a route that states its wait twice",
     IOS_DIR, "// LONGEST WAIT /tree: 8000 ms", "// LONGEST WAIT /tree: 8000 ms\n    // LONGEST WAIT /tree: 8000 ms",
     "/tree states its longest wait twice"),
    ("the iOS server keeps FlyingFox's own limit",
     IOS_DIR, "handlerTimeoutSeconds: TimeInterval = 600", "handlerTimeoutSeconds: TimeInterval = 15",
     "the iOS server lets a handler run 15 s"),
    ("a reading that finds no routes",
     ANDROID, 'uri == "', 'path == "',
     "unrecognized Android dispatch branch"),
    ("a table whose rows cannot be read",
     TABLE, '    r("/', '    row("/',
     "is registered and missing from"),
    ("a handler whose function is gone",
     KEYBOARD, "fun SmixHttpServer.serveHideKeyboard(): Response {", "fun SmixHttpServer.serveHideKeyboardGone(): Response {",
     "expected one serveHideKeyboard, found 0"),
    ("an Android poll the table allows no look past",
     TABLE, 'r("/hide-keyboard", REQ, ms(2_500), true).looks(1)', 'r("/hide-keyboard", REQ, ms(6_500), true)',
     "/hide-keyboard: the android handler reaches 1 poll(s) and"),
    ("a look that takes longer than the runner says",
     TABLE, "ANDROID_LOOK_MS: u64 = 4_000", "ANDROID_LOOK_MS: u64 = 3_000",
     "/clear-text: android says 31000 and"),
    ("the runner keeps to another limit than the table",
     LIMITS, 'const val DELETE_KEYS_MS = 2_500L', 'const val DELETE_KEYS_MS = 2_000L',
     "/clear-text: " + LIMITS + " keeps to 30000 ms"),
    ("a route that keeps a clock with no limit",
     LIMITS, '        "/foreground" to 7_500L,\n', "",
     "android: /foreground keeps a clock and"),
    ("a reading that finds no polls",
     DISMISSAL, "Poll.untilItStays", "Poll.waitItStays",
     "/hide-keyboard: the android handler reaches 0 poll(s) and"),
    ("a route that comes to wait for its state to stay, still allowed one look",
     STAYS, "const val FOREGROUND_STAYS_MS = 0", "const val FOREGROUND_STAYS_MS = 500",
     "/foreground: the android handler reaches 2 poll(s) and"),
    ("a poll that waits for a state to stay, read as no poll",
     ORIENTATION, "Poll.untilItStays", "Poll.waitItStays",
     "/set-orientation: the android handler reaches 0 poll(s) and"),
    # the parts of /clear-text's wait: a part changed on one side is named
    # as the part and moves that side's total
    ("a part of the host's clear-text wait that the runner does not share",
     TABLE, "ANDROID_DELETE_KEYS_MS: u64 = 2_500", "ANDROID_DELETE_KEYS_MS: u64 = 2_000",
     ("clear-text parts: " + TABLE + " has ANDROID_DELETE_KEYS_MS = 2000 and " + LIMITS + " has DELETE_KEYS_MS = 2500",
      "/clear-text: android says 31000 and " + TABLE + " says 30000")),
    ("a part of the runner's clear-text limit that the host does not share",
     LIMITS, "const val CLEAR_RUNS = 2L", "const val CLEAR_RUNS = 1L",
     ("clear-text parts: " + TABLE + " has CLEAR_RUNS = 2 and " + LIMITS + " has CLEAR_RUNS = 1",
      "/clear-text: " + LIMITS + " keeps to 28500 ms")),
    ("the keys of a clear that the runner's limit leaves out",
     LIMITS, "FOCUS_SETTLE_MS + CLEAR_KEYS_MS +", "FOCUS_SETTLE_MS +",
     "/clear-text: " + LIMITS + " keeps to 21000 ms"),
    ("the keys of a clear, longer on one side",
     LIMITS, "const val CLEAR_KEYS_MS = 4 * 2_500L", "const val CLEAR_KEYS_MS = 2 * 2_500L",
     "clear-text parts: " + TABLE + " has ANDROID_CLEAR_KEYS_MS = 10000 and " + LIMITS + " has CLEAR_KEYS_MS = 5000"),
    ("a table row whose wait names nothing defined",
     TABLE, "ms(CLEAR_TEXT_OWN_MS)", "ms(NOT_A_NAME)",
     TABLE + " could not be read"),
    ("a part the runner no longer names",
     LIMITS, "    const val LOOK_MS = 4_000L\n", "",
     "clear-text parts: LOOK_MS is missing from " + LIMITS),
    ("a tap sent with the plain wait",
     "crates/smix-runner-client/src/client/touch.rs", '.json_post_within("/tap-by-id"', '.json_post("/tap-by-id"',
     "/tap-by-id: its wait is set by the request"),
    ("a pause of the Android tap by id that the host does not count",
     TAP_BY_ID, "PAUSE_MS = 75L", "PAUSE_MS = 175L",
     "tap parts: " + LIMITS + " adds "),
    ("a tap by id whose looking is not found behind its object's name",
     TAP_BY_ID, "Poll.until(", "Poll.waits(",
     "/tap-by-id: the android handler reaches 0 poll(s) and"),
    ("an Android tap by id whose limit is written another way",
     LIMITS, "fun tapById(boundMs: Long): Long = boundMs +", "fun tapById(boundMs: Long): Long = more(boundMs) +",
     "tapById could not be read"),
    ("swipes into view with no limit",
     SCROLL, SWIPES + "42_000", "public static let limitMs: Int? = nil",
     "tap parts: limitMs of " + SCROLL + " is not set (nil)"),
    ("a limit of the swipes into view that nobody measured",
     TABLE, "pub const SCROLL_INTO_VIEW_MS", "/// NOT MEASURED: a placeholder\n/// for now.\npub const SCROLL_INTO_VIEW_MS",
     "tap parts: SCROLL_INTO_VIEW_MS of " + TABLE + " is marked NOT MEASURED"),
    ("swipes into view that go on for twice what is read first",
     SCROLL, SWIPES + "42_000", SWIPES + "42_000 * 2",
     "tap parts: limitMs of " + SCROLL + " could not be read"),
    ("swipes into view that go on longer than the host allows",
     SCROLL, SWIPES + "42_000", SWIPES + "43_000",
     "has limitMs = 43000 and " + TABLE + " has SCROLL_INTO_VIEW_MS = 42000"),
    ("a settle after the swipes longer than the host allows",
     SCROLL, "settleMs: Int = 2000", "settleMs: Int = 2500",
     "has settleMs = 2500 and " + TABLE + " has SCROLL_SETTLE_MS = 2000"),
    ("an iOS cut past a tap by id's bound longer than the host's number",
     PAST_BOUND, "static let pastBoundMs: Int = ", "static let pastBoundMs: Int = 1",
     "and " + TABLE + " has IOS_TAP_BY_ID_PAST_BOUND_MS = "),
    ("an iOS cut past a tap by id's bound written another way",
     PAST_BOUND, "static let pastBoundMs: Int = ", "static let pastBoundMs: Int = 2 * ",
     "tap parts: pastBoundMs of " + PAST_BOUND + " could not be read"),
    ("a host that does not wait by the iOS cut",
     WAITS, "IOS_TAP_BY_ID_PAST_BOUND_MS.max(ANDROID_TAP_AFTER_POLL_MS)", "ANDROID_TAP_AFTER_POLL_MS",
     "does not wait by IOS_TAP_BY_ID_PAST_BOUND_MS"),
    ("more room for the press than the host's wait holds",
     TABLE, "pub const IOS_TAP_BY_ID_PRESS_ROOM_MS: u64 = XCUI_STALL_MS;",
     "pub const IOS_TAP_BY_ID_PRESS_ROOM_MS: u64 = XCUI_STALL_MS + 60_000;",
     "and its press for IOS_TAP_BY_ID_PRESS_ROOM_MS = 96000"),
    ("a longer wait for a button when no bound is sent",
     LOOK, "unboundedButtonMs: Int = 2000", "unboundedButtonMs: Int = 2500",
     "has unboundedButtonMs + unboundedAnyMs = 5500 and " + TABLE),
    ("a longer wait for any element when no bound is sent",
     LOOK, "unboundedAnyMs: Int = 3000", "unboundedAnyMs: Int = 3600",
     "has unboundedButtonMs + unboundedAnyMs = 5600 and " + TABLE),
    ("a longer wait of /tap when no bound is sent",
     LOOK, "unboundedTapMs: Int = 3000", "unboundedTapMs: Int = 3500",
     "has unboundedTapMs = 3500 and " + TABLE + " has TAP_LOOK_WITHOUT_A_BOUND = 3000"),
    ("an Android tap by id that looks longer without a bound than the host waits",
     TAP_BY_ID, "LOOK_BOUND_MS = 1_500L", "LOOK_BOUND_MS = 5_500L",
     "looks for 5500 ms without a bound and " + TABLE),
]

WINDOWS = ('                // LONGEST WAIT /windows: 0 ms\n'
           '                uri == "/windows" && session.method == Method.GET -> serveWindows()\n')
# (name, the registration's new home or None, the exit wanted, what it must say)
MOVES = [
    ("a route and its statement left in a disconnected file",
     ANDROID_DIR + "/Moved.kt", 1, "/windows is listed for android"),
    ("a route and its statement deleted", None, 1, "/windows is listed for android"),
]

# Changes that must be made together so that only one check is left to
# name them: the table, the runner's statement and its limit all agree on a
# total that leaves out a look.
TOGETHER = [
    ("a route that drops a look it still makes",
     [(TABLE, 'ms(CLEAR_TEXT_OWN_MS), false).looks(2)', 'ms(CLEAR_TEXT_OWN_MS), false).looks(1)'),
      (ANDROID, "// LONGEST WAIT /clear-text: 31000 ms", "// LONGEST WAIT /clear-text: 27000 ms"),
      (LIMITS, '+ 2 * LOOK_MS', '+ 1 * LOOK_MS')],
     "/clear-text: the android handler reaches 2 poll(s) and"),
    ("a wait for a state to stay counted as one look past its budget",
     [(TABLE, 'r("/set-orientation", ms(3_000), ms(6_300), true).looks(2)', 'r("/set-orientation", ms(3_000), ms(6_300), true).looks(1)'),
      (ANDROID, "// LONGEST WAIT /set-orientation: 14300 ms", "// LONGEST WAIT /set-orientation: 10300 ms"),
      (LIMITS, '"/set-orientation" to 14_300L', '"/set-orientation" to 10_300L')],
     "/set-orientation: the android handler reaches 2 poll(s) and"),
]

# A `#[cfg(test)]` item above the code read: what follows it is still production.
TEST_ITEM_FIRST = [
    ("table rows after a test module declaration are read",
     [(TABLE, "use Longest::{FromRequest as Req, Ms};\n",
       "#[cfg(test)]\nmod t;\nuse Longest::{FromRequest as Req, Ms};\n")], 0, None),
    ("a host call after a test function is read",
     [("crates/smix-runner-client/src/hide_keyboard.rs", "use std::time::Duration;\n",
       "#[cfg(test)]\nfn f() {}\nuse std::time::Duration;\n"),
      ("crates/smix-runner-client/src/hide_keyboard.rs", ".json_post_within(", ".json_post(")],
     1, "/hide-keyboard: its wait is set by the request"),
    # `(file, "->", new path)` moves the file: a host module split into a subdirectory is still read
    ("a host call in a module under a subdirectory",
     [("crates/smix-runner-client/src/hide_keyboard.rs", ".json_post_within(", ".json_post("),
      ("crates/smix-runner-client/src/hide_keyboard.rs", "->", "crates/smix-runner-client/src/client/x.rs")],
     1, "/hide-keyboard: its wait is set by the request"),
]

# Cases whose change is every occurrence rather than the first.
EVERY = {"a reading that finds no routes", "a table whose rows cannot be read", "a reading that finds no polls"}

problems: list[str] = []


def measured(root: str) -> None:
    """Give the copy a swipe limit of 42 s on both sides, whatever it has, and
    the iOS cut past a tap by id's bound that follows from it."""
    for rel, changes in (
        (SCROLL, [(re.escape(SWIPES) + r"[^\n]*", SWIPES + "42_000")]),
        (PAST_BOUND, [(r"(static let pastBoundMs: Int = )[^\n]*", r"\g<1>47416")]),
        (TABLE, [(r"(SCROLL_INTO_VIEW_MS: u64 = )[^;]+;", r"\g<1>42_000;"), (r"NOT MEASURED", "Measured")]),
    ):
        path = os.path.join(root, rel)
        text = open(path).read()
        for old, new in changes:
            text, n = re.subn(old, new, text)
            if n != 1 and old != "NOT MEASURED":
                problems.append(f"the swipe limit of {rel} is written another way: {old!r} occurs {n} times")
        open(path, "w").write(text)


def tree() -> str:
    t = tempfile.mkdtemp(dir=SCRATCH.name)
    os.makedirs(os.path.dirname(os.path.join(t, TABLE)), exist_ok=True)
    shutil.copy(os.path.join(ROOT, TABLE), os.path.join(t, TABLE))
    for d in (IOS_DIR, ANDROID_DIR, ANDROID_MAIN):
        shutil.copytree(os.path.join(ROOT, d), os.path.join(t, d))
    shutil.copytree(os.path.join(ROOT, HOST_DIR), os.path.join(t, HOST_DIR), dirs_exist_ok=True)
    measured(t)
    return t


def run(root: str) -> tuple[int, str]:
    p = subprocess.run([sys.executable, GATE, "--root", root], capture_output=True, text=True)
    return p.returncode, p.stdout + p.stderr


root = tree()
rc, out = run(root)
if rc != 0:
    problems.append(f"the unchanged files should be clean:\n{out}")
shutil.rmtree(root)

for name, edits, must in [(n, [(r, o, w)], m) for n, r, o, w, m in RED] + TOGETHER:
    root = tree()
    missing = []
    for rel, old, new in edits:
        path = os.path.join(root, rel)
        if rel == IOS_DIR:
            hits = [p for p in swift_sources(path) for _ in range(p.read_text().count(old))]
            if len(hits) != 1:
                missing.append(f"{old!r} occurs {len(hits)} times in {rel}")
                continue
            path = hits[0]
        text = open(path).read()
        if old not in text:
            missing.append(f"{old!r} is not in {rel}")
            continue
        open(path, "w").write(text.replace(old, new) if name in EVERY else text.replace(old, new, 1))
    if missing:
        problems.append(f"{name}: the case no longer applies — {'; '.join(missing)}")
        shutil.rmtree(root)
        continue
    rc, out = run(root)
    if rc != 1:
        problems.append(f"{name}: exit {rc}, wanted 1:\n{out}")
    elif "Traceback" in out:
        problems.append(f"{name}: red by crash, not by verdict:\n{out}")
    elif any(m not in out for m in (must if isinstance(must, tuple) else (must,))):
        problems.append(f"{name}: red, but not for this — wanted {must!r}:\n{out}")
    shutil.rmtree(root)

for name, home, want, must in MOVES:
    root = tree()
    path = os.path.join(root, ANDROID)
    text = open(path).read()
    if WINDOWS not in text:
        problems.append(f"{name}: the case no longer applies — the /windows registration moved")
        continue
    open(path, "w").write(text.replace(WINDOWS, ""))
    if home:
        open(os.path.join(root, home), "w").write(WINDOWS)
    rc, out = run(root)
    if rc != want or "Traceback" in out or (must and must not in out):
        problems.append(f"{name}: exit {rc}, wanted {want}" + (f" naming {must!r}" if must else "") + f":\n{out}")
    shutil.rmtree(root)

for name, edits, want, must in TEST_ITEM_FIRST:
    root = tree()
    for rel, old, new in edits:
        path = os.path.join(root, rel)
        if old == "->":
            os.makedirs(os.path.dirname(os.path.join(root, new)), exist_ok=True)
            os.rename(path, os.path.join(root, new))
            continue
        text = open(path).read()
        if old not in text:
            problems.append(f"{name}: the case no longer applies — {old!r} is not in {rel}")
        open(path, "w").write(text.replace(old, new, 1))
    rc, out = run(root)
    if rc != want or "Traceback" in out or (must and must not in out):
        problems.append(f"{name}: exit {rc}, wanted {want}" + (f" naming {must!r}" if must else "") + f":\n{out}")
    shutil.rmtree(root)

# the gate itself with one pair of the clear-text parts dropped: it reads
# five pairs and must say so
PAIR = '    ("ANDROID_LOOK_MS", "LOOK_MS"),\n'
gate_text = open(GATE).read()
if gate_text.count(PAIR) != 1:
    problems.append("a dropped clear-text pair: the case no longer applies — the LOOK_MS pair moved")
else:
    root = tree()
    dropped = os.path.join(root, "gate.py")
    open(dropped, "w").write(gate_text.replace(PAIR, ""))
    env = dict(os.environ, PYTHONPATH=os.path.dirname(GATE))
    p = subprocess.run([sys.executable, dropped, "--root", root], capture_output=True, text=True, env=env)
    out = p.stdout + p.stderr
    if p.returncode != 1 or "Traceback" in out or "clear-text parts: 5 pairs compared, wanted 6" not in out:
        problems.append(f"a dropped clear-text pair: exit {p.returncode}, wanted 1 naming 5 of 6 pairs:\n{out}")
    shutil.rmtree(root)

if problems:
    print("runner-waits-fit-the-host.test: FAIL")
    for p in problems:
        print(f"  - {p}")
    sys.exit(1)
print(f"runner-waits-fit-the-host.test: clean — the real files with a swipe limit pass and {len(RED) + len(TOGETHER) + len(MOVES) + len(TEST_ITEM_FIRST) + 1} changes are each judged")
