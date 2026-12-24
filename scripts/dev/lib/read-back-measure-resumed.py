#!/usr/bin/env python3
"""How one API level writes the resumed activity, in the two states smix
reads it in.

  read-back-measure-resumed.py run <api level>
  read-back-measure-resumed.py judge <api level> <states.jsonl>

The fixture in front, then the screen turned off with `sim lock`: in each,
the `ResumedActivity:` lines of `dumpsys activity activities` as printed and
what `smix sim frontmost` says at that moment. With the fixture in front the
line must be there, name the fixture, and smix must name it too. With the
screen off nothing is judged: the line and the answer are the reading.

Exits: 0 the first state was read as it is; 3 it was not; 4 not measured, a
device of another level among the reasons. Needs SMIX, OUT, DEVICE, AVD, APP.
"""

import json
import os
import re
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from read_back_device import guest, on  # noqa: E402
from read_back_rounds import keep, out_path, reading, rows_of  # noqa: E402

STATES = "states.jsonl"


def state(name: str, setup) -> dict:
    a = guest(f"{name}-dump", 30, "shell", "dumpsys activity activities")
    lines = [x.strip() for x in a.out.splitlines() if "ResumedActivity" in x]
    f = on(f"{name}-frontmost", 30, "sim", "frontmost")
    power = guest(f"{name}-power", 15, "shell", "dumpsys power | grep -m1 mWakefulness=")
    row = {"state": name, "setup": setup, "dump": a.rc, "dump_bytes": len(a.out), "lines": lines, "frontmost": f.rc, "said": f.said or f.last_words, "power": power.out.strip()}
    keep(STATES, row)
    for line in lines or ["(no line)"]:
        reading(f"resumed state={name} line={line!r}")
    reading(f"resumed state={name} setup={setup} frontmost={f.rc} said={json.dumps(row['said'])[:400]} power={row['power']}")
    return row


def in_front(app: str) -> bool:
    end = time.time() + 20
    while time.time() < end:
        a = guest("front-wait", 15, "shell", "dumpsys window | grep -m1 mCurrentFocus")
        if f"{app}/" in a.out:
            return True
        time.sleep(0.5)
    return False


def run(level: str) -> int:
    app = os.environ["APP"]
    sdk = guest("sdk", 10, "shell", "getprop ro.build.version.sdk; getprop ro.build.version.release; getprop ro.build.fingerprint").out.split("\n")
    keep(STATES, {"state": "level", "sdk": sdk[0].strip(), "app": app})
    reading(f"resumed sdk={sdk[0].strip()} {' '.join(x.strip() for x in sdk[1:])}")
    if sdk[0].strip() == level:
        launch = on("launch", 90, "sim", "launch", "--app", app).rc
        state("front", launch if in_front(app) else "the window manager never named the fixture")
        lock = on("lock", 60, "sim", "lock").rc
        time.sleep(2)
        state("locked", lock)
        on("wake", 60, "sim", "wake")
    rc, lines = judge(level, rows_of(out_path(STATES)))
    print("\n".join(lines), flush=True)
    return rc


def judge(level: str, rows: list) -> tuple:
    by = {r["state"]: r for r in rows}
    front, locked, app = by.get("front"), by.get("locked"), by.get("level", {}).get("app", "")

    def end(rc, verdict, why=""):
        return rc, [f"MEASURE-END kind=measure-resumed api={level} verdict={verdict}{' ' + why if why else ''}"]
    if by.get("level", {}).get("sdk") != level:
        return end(4, "not-measured", f"the device is API {by.get('level', {}).get('sdk') or 'unread'}")
    if not front or front["setup"] != 0 or front["dump"] != 0 or not front["dump_bytes"]:
        return end(4, "not-measured", f"the fixture was not in front or the dump was not read: {front and (front['setup'], front['dump'])}")
    if not locked or locked["dump"] != 0 or not locked["dump_bytes"] or "Awake" in locked["power"]:
        return end(4, "not-measured", f"the state with the screen off was not read: {locked and locked['power']}")
    line = next((x for x in front["lines"] if x.startswith("ResumedActivity:")), "")
    if not re.search(rf"\bu\d+ {re.escape(app)}/\S+", line):
        return end(3, "line-not-as-smix-reads-it", f"front={front['lines']}")
    if front["frontmost"] != 0 or app not in json.dumps(front["said"]):
        return end(3, "smix-named-another", f"front={line!r} said={json.dumps(front['said'])[:300]}")
    return end(0, "read", f"front={line!r} locked={locked['lines']} locked_said={json.dumps(locked['said'])[:300]}")


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "run":
        sys.exit(run(sys.argv[2]))
    if len(sys.argv) == 4 and sys.argv[1] == "judge":
        status_, said_ = judge(sys.argv[2], rows_of(sys.argv[3]))
        print("\n".join(said_))
        sys.exit(status_)
    sys.exit(__doc__)
