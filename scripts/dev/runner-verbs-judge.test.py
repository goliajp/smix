#!/usr/bin/env python3
"""The judge of the runner's verbs passes a run that went right and no other.

For each session: all right, each step answered wrongly, each step without its
answer, each step's command failed. The judge has to name that step and no
other, but for one held against the step that is missing.
"""

import copy
import json
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
JUDGE = os.path.join(HERE, "runner-verbs-judge.py")

DONE = {"ok": True, "verified": True, "why": None}
NOT_READ = {"ok": True, "verified": False, "why": "it was not read"}
APPS = ["dev.smix.SmixRunner", "dev.smix.SmixRunnerUITests.xctrunner"]


def cycle(was, now, **more):
    return {**DONE, "before": {"startedAtMs": was}, "after": {"startedAtMs": now}, **more}


# session -> step -> (what a run gone right says, [(what is wrong, words the judge has to say)])
STEPS = {
    "android-family": {
        "up": (DONE, [(NOT_READ, "it was not read")]),
        "cycle": (cycle(1000, 2000), [
            (cycle(1000, 1000), "no later start"), (cycle(None, 2000), "no later start"),
            (cycle(1000, 2000, verified=False, why="silent"), "silent")]),
        "tap": ({"ok": True}, [({"tapped": True}, "is not ok"), ({"ok": False, "message": "no such element"}, "no such element")]),
        "ended": ({"pidBefore": "71", "pidAfter": None}, [
            ({"pidBefore": "71", "pidAfter": "71"}, "still there"),
            ({"pidBefore": "71"}, "was not read"), ({"pidAfter": None}, "no process before"),
            ({"pidBefore": None, "pidAfter": None}, "no process before")]),
        "back": ({"answers": True, "startedAtMs": 3000, "afterS": 40}, [
            ({"startedAtMs": 3000}, "nothing answers /health"), ({"answers": True}, "start None"),
            ({"answers": False, "startedAtMs": None, "afterS": 90}, "nothing answers /health 90 s"),
            ({"answers": True, "startedAtMs": 2000, "afterS": 1}, "had started at 2000")]),
        "supervisor": ({"cycles": 1}, [({}, "None times"), ({"cycles": 0}, "0 times"), ({"cycles": 2}, "2 times")]),
        "down": (DONE, [(NOT_READ, "it was not read")]),
    },
    "ios-uninstall": {
        "up": (DONE, [(NOT_READ, "it was not read")]),
        "installed": ({"listed": 9, "apps": APPS}, [({"listed": 9}, "not both installed"), ({"listed": 9, "apps": APPS[:1]}, "not both installed")]),
        "uninstall": (DONE, [(NOT_READ, "it was not read")]),
        "gone": ({"listed": 7, "apps": []}, [
            ({"listed": 8, "apps": APPS[1:]}, "still installed"), ({"listed": 0, "apps": []}, "listed no app at all"),
            ({"listed": 7}, "was not read"), ({"apps": []}, "listed no app at all")]),
    },
    "capsule-record": {
        "up": (DONE, [(NOT_READ, "it was not read")]),
        "recorded": ({"record": True, "checkout": []}, [
            ({"record": False, "checkout": []}, "no record"), ({"record": True}, "was not read"),
            ({"checkout": []}, "no record"),
            ({"record": True, "checkout": [".smix/kv/a"]}, "the checkout changed")]),
        "down": (DONE, [(NOT_READ, "it was not read")]),
        "unrecorded": ({"record": False, "checkout": []}, [
            ({"record": True, "checkout": []}, "still has a record"), ({"record": False}, "was not read"),
            ({"checkout": []}, "still has a record"),
            ({"record": False, "checkout": [".smix/kv/a"]}, "the checkout changed")]),
    },
}

fails = judged = 0


def check(good, what):
    global fails, judged
    judged += 1
    if not good:
        fails += 1
        print(f"  FAIL {what}")


def ran(session, rows, more=""):
    with tempfile.TemporaryDirectory() as d:
        said = os.path.join(d, "said.jsonl")
        with open(said, "w") as f:
            f.writelines(json.dumps(r) + "\n" for r in rows)
            f.write(more)
        out = subprocess.run([sys.executable, JUDGE, session, said], capture_output=True, text=True)
    return out.returncode, out.stdout + out.stderr


def right(session):
    return [{"step": s, "exit": 0, "said": copy.deepcopy(said)} for s, (said, _) in STEPS[session].items()]


def named(said, step, why):
    return any(line.startswith(f"  WRONG {step}: ") and why in line for line in said.splitlines())


for session, steps in STEPS.items():
    code, said = ran(session, right(session))
    check(code == 0 and said.count("  ok    ") == len(steps), f"{session}: all right: {code} {said}")
    for i, (step, (_, spoiled)) in enumerate(steps.items()):
        for wrong, why in spoiled:
            rows = right(session)
            rows[i]["said"] = wrong
            code, said = ran(session, rows)
            check(code == 1 and named(said, step, why) and said.count("WRONG") == 1, f"{session}: {step} says {wrong}: {code} {said}")
        rows = right(session)
        del rows[i]
        code, said = ran(session, rows)
        check(code == 1 and named(said, step, "no answer"), f"{session}: {step} has no answer: {code} {said}")
        rows = right(session)
        rows[i]["said"] = None
        code, said = ran(session, rows)
        check(code == 1 and named(said, step, "no answer"), f"{session}: {step} said nothing: {code} {said}")
        rows = right(session)
        rows[i]["exit"] = 1
        code, said = ran(session, rows)
        check(code == 1 and named(said, step, "exit 1") and said.count("WRONG") == 1, f"{session}: {step} failed: {code} {said}")
        code, said = ran(session, right(session) + [right(session)[i]])
        check(code == 1 and named(said, step, "written down 2 times"), f"{session}: {step} twice: {code} {said}")
    code, said = ran(session, right(session), "not a step\n")
    check(code == 1 and "is no step" in said, f"{session}: a line that is no step: {code} {said}")
    code, said = ran(session, [])
    check(code == 1 and said.count("no answer") == len(steps), f"{session}: nothing at all: {code} {said}")

gone = subprocess.run([sys.executable, JUDGE, "ios-uninstall", "/nonexistent/steps"], capture_output=True, text=True)
check(gone.returncode == 2, f"a file that was not written: {gone.returncode}")
print(f"runner-verbs-judge: {judged} checks over {len(STEPS)} sessions, {fails} failed")
sys.exit(1 if fails else 0)
