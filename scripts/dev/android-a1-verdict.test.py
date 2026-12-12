#!/usr/bin/env python3
"""Can A1 go red on each thing it is there to catch?

A1 runs on a device, so the judgement it makes from the wire log is
driven here from stand-in rows: one green run per case, and per case the
row that the defect it guards would write. `--force-key-events` once made
the Android driver skip looking for a named field and type into whatever
held focus; A1c is the one that sees that again, and only from a run
whose typing step itself ran: a run stopped at an earlier step sends no
typing request either and would otherwise read as a pass. A1a sees the flag not
reaching the runner, A1b sees the mode sent without the flag.
"""

import json
import os
import subprocess
import sys
import tempfile

# everything this script makes goes under one directory, removed when it ends
SCRATCH = tempfile.TemporaryDirectory(prefix="smix-android-a1-verdict-test-")

HERE = os.path.dirname(os.path.abspath(__file__))
VERDICT = os.path.join(os.path.dirname(HERE), "release", "android-a1-verdict.py")
ABSENT_FLOW = os.path.join(os.path.dirname(HERE), "release", "android-behaviour", "named-field-absent.yaml")


def row(path, mode=None):
    return {"method": "POST", "path": path, "request_headers": {"Input-Dispatch-Mode": mode}}


TAP = row("/tap-at-norm-coord")
TREE = row("/tree?hollow=@probe")
# steps 1-2 of the absent-field flow: a look and a tap, then a look for the
# search field
STEPS_1_2 = [TREE, TAP, TREE]

# the stderr of an absent-field run, as `smix run` writes it: the typing
# step starts (its line names the field) and fails as not found
TYPING_FAILED = """STEP 1: tapOn
STEP 1: tapOn → ok (412 ms)
STEP 2: extendedWaitUntil (timeout 8000ms)
STEP 2: extendedWaitUntil → ok (380 ms)
STEP 3: inputText into Some(Selector { id: Some("smix-c4-no-such-field") }) (13 chars)
STEP 3: inputText → FAILED (5012 ms)
ELEMENT_NOT_FOUND: no element matches the selector
"""
# the run stopped at step 1 as not found; the typing step never started
STEP_1_NOT_FOUND = """STEP 1: tapOn
STEP 1: tapOn → FAILED (5012 ms)
ELEMENT_NOT_FOUND: no element matches id=search_action_bar
"""
# the typing step ran and failed, but not as not found
TYPING_TIMED_OUT = TYPING_FAILED.replace("ELEMENT_NOT_FOUND: no element matches the selector", "TIMEOUT")


def run(rows, case, earlier=(), log=TYPING_FAILED):
    with tempfile.NamedTemporaryFile("w", suffix=".jsonl", delete=False, dir=SCRATCH.name) as f:
        for r in list(earlier) + list(rows):
            f.write(json.dumps(r) + "\n")
        path = f.name
    argv = [sys.executable, VERDICT, path, str(len(earlier)), case]
    if case == "absent-field":
        with tempfile.NamedTemporaryFile("w", suffix=".log", delete=False, dir=SCRATCH.name) as f:
            f.write(log)
        argv += [f.name, ABSENT_FLOW]
    done = subprocess.run(argv, capture_output=True, text=True)
    return done.returncode, done.stdout + done.stderr


# (name, rows, case, earlier rows, exit code, words the answer must hold[, run log])
CASES = [
    ("A1a green", [TREE, TAP, row("/input-text", "key-events")], "with-flag", [], 0, "key-events"),
    ("A1a red: the flag did not reach the runner", [TREE, TAP, row("/input-text")], "with-flag", [], 1, "not 'key-events'"),
    ("A1a red: two typing requests", [row("/input-text", "key-events")] * 2, "with-flag", [], 1, "2 /input-text"),
    ("A1b green", [TREE, TAP, row("/input-text")], "without-flag", [], 0, "None"),
    ("A1b red: the mode sent without the flag", [TREE, row("/input-text", "key-events")], "without-flag", [], 1, "without the flag"),
    ("A1c green", STEPS_1_2 + [TREE, TREE], "absent-field", [], 0, "0 requests"),
    ("A1c red: typed where focus was", STEPS_1_2 + [row("/input-text", "key-events")], "absent-field", [], 1, "1 request(s)"),
    ("A1c red: looked, then typed anyway", STEPS_1_2 + [TREE, row("/clear-text"), row("/input-text", "key-events")], "absent-field", [], 1, "2 request(s)"),
    ("A1c red: no look at all", [row("/input-text", "key-events")], "absent-field", [], 1, "never looked"),
    ("A1c red: nothing of this run reached the recorder", [], "absent-field", [TREE], 1, "proves nothing"),
    ("A1c red: step 1 failed as ELEMENT_NOT_FOUND, no inputText reached", [TREE], "absent-field", [], 1, "cannot judge: the typing step did not run", STEP_1_NOT_FOUND),
    ("A1c red: the typing step failed, not as not found", STEPS_1_2 + [TREE], "absent-field", [], 1, "not as ELEMENT_NOT_FOUND", TYPING_TIMED_OUT),
    ("earlier runs are not this run's", STEPS_1_2 + [TREE], "absent-field", [row("/input-text", "key-events")], 0, "0 requests"),
    ("a half-written row", [], "with-flag", [], 1, "not a recorded request"),
]


def main() -> int:
    failures = []
    for name, rows, case, earlier, want, words, *log in CASES:
        if name == "a half-written row":
            with tempfile.NamedTemporaryFile("w", suffix=".jsonl", delete=False, dir=SCRATCH.name) as f:
                f.write('{"method": "POST", "pa\n')
            done = subprocess.run([sys.executable, VERDICT, f.name, "0", case], capture_output=True, text=True)
            code, said = done.returncode, done.stdout + done.stderr
        else:
            code, said = run(rows, case, earlier, *log)
        if code != want or words not in said or "Traceback" in said:
            failures.append(f"{name}: exit {code} (want {want}), said {said.strip()!r}")
    for f in failures:
        print(f"android-a1-verdict.test: {f}", file=sys.stderr)
    print(f"android-a1-verdict.test: {len(CASES) - len(failures)}/{len(CASES)} cases")
    return 1 if failures or len(CASES) != 14 else 0


if __name__ == "__main__":
    sys.exit(main())
