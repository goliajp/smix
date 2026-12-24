#!/usr/bin/env python3
"""A foldable simulator folded, opened and turned, each held against what
devicectl reads of its screens.

  read-back-fold-and-turn.py run
  read-back-fold-and-turn.py judge <steps.jsonl>

`sim posture closed`, `sim posture open`, then `sim orientation
landscapeLeft` and `landscapeRight`, and last the device is put back closed
and portrait. An opened foldable cannot face landscape left: that step holds
when it is refused by name and the device reads as before. Every other step
holds when smix says `verified: true` and devicectl reads the same: for a
posture which screen is lit, for a turn the orientation.

Exits: 0 every step held; 3 one did not; 4 a step or devicectl's reading of
it was not obtained. Needs SMIX, OUT, DEVICE and PORT (the runner).
"""

import json
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from read_back_device import act, bound, device, on, seconds_left, why_of  # noqa: E402
from read_back_rounds import ask, keep, out_path, reading, rows_of  # noqa: E402

STEPS = "steps.jsonl"
# (name, the words, what devicectl must read: lit panel, facing), None where the step does not say
PLAN = (("closed", ("sim", "posture", "closed"), "outer", None),
        ("open", ("sim", "posture", "open"), "inner", None),
        ("landscape-left", ("sim", "orientation", "landscapeLeft"), "inner", "refused"),
        ("landscape-right", ("sim", "orientation", "landscapeRight"), "inner", "landscapeRight"),
        ("back-closed", ("sim", "posture", "closed"), "outer", None),
        ("back-portrait", ("sim", "orientation", "portrait"), "outer", "portrait"))


def displays(tag: str) -> dict:
    """devicectl's own reading: which panel is lit and the way the device faces; {} when it was not read"""
    path = out_path(f"{tag}.json")
    a = ask(tag, bound(40), ["xcrun", "devicectl", "device", "info", "displays", "--device", device(), "--json-output", path])
    try:
        with open(path) as f:
            said = json.load(f)["result"]
    except (OSError, ValueError, KeyError):
        return {}
    lit = [d for d in said.get("displays", []) if d.get("active")]
    if a.rc != 0 or len(lit) != 1:
        return {}
    return {"panel": "outer" if lit[0].get("primary") else "inner", "facing": (said.get("orientation") or {}).get("currentDeviceOrientation"), "raw": said}


def run() -> int:
    keep(STEPS, {"step": "start", "read": displays("start-displays")})
    longest = 0.0
    for name, words, _, _ in PLAN:
        # time for the step and for devicectl's reading of it
        if seconds_left() < max(longest * 1.25, 30):
            reading(f"fold-and-turn stopped=time before={name}")
            break
        began = time.time()
        a = (act if words[1] == "orientation" else on)(name, 90, *words)
        row = {"step": name, "exit": a.rc, "took_ms": a.took_ms, "verified": a.said.get("verified"), **why_of(a), "read": displays(f"{name}-displays")}
        longest = max(longest, time.time() - began)
        keep(STEPS, row)
        reading(f"fold-and-turn step={name} exit={a.rc} took_ms={a.took_ms} verified={row['verified']} panel={row['read'].get('panel')} "
                f"facing={row['read'].get('facing')} said={(a.out + a.err)[:500]!r}")
    rc, lines = judge(rows_of(out_path(STEPS)))
    print("\n".join(lines), flush=True)
    return rc


def held(row: dict, before: dict, panel: str, facing) -> tuple:
    """(holds | wrong | unread, why)"""
    if not row["read"] or not before:
        return "unread", "devicectl's reading of the screens was not obtained"
    if row["exit"] == "timeout":
        return "unread", "smix did not answer in its time"
    if facing == "refused":
        same = (row["read"]["panel"], row["read"]["facing"]) == (before["panel"], before["facing"])
        named = row["exit"] not in (0, "timeout") and "cannot face that way" in (row["words"] or "")
        return ("holds", "") if same and named else ("wrong", f"exit {row['exit']}, {row['words']!r}, facing {before['facing']} -> {row['read']['facing']}")
    if row["exit"] != 0 or row["verified"] is not True:
        return "wrong", f"exit {row['exit']} verified={row['verified']} {row['words']!r}"
    if row["read"]["panel"] != panel:
        return "wrong", f"smix says it was read and devicectl reads the {row['read']['panel']} screen lit"
    if facing and row["read"]["facing"] != facing:
        return "wrong", f"smix says it was read and devicectl reads {row['read']['facing']}"
    return "holds", ""


def judge(rows: list) -> tuple:
    by, lines, count, before = {r["step"]: r for r in rows}, [], {}, {}
    before = by.get("start", {}).get("read", {})
    for name, _, panel, facing in PLAN:
        what, why = held(by[name], before, panel, facing) if name in by else ("unread", "not sent")
        count[what] = count.get(what, 0) + 1
        lines.append(f"MEASURE-STEP {what} fold-and-turn step={name}{': ' + why if why else ''}")
        before = by.get(name, {}).get("read", {})
    verdict = "not-as-said" if count.get("wrong") else "not-measured" if count.get("unread") else "as-said"
    lines.append(f"MEASURE-END kind=fold-and-turn verdict={verdict} " + " ".join(f"{k}={count.get(k, 0)}" for k in ("holds", "wrong", "unread")))
    return {"as-said": 0, "not-as-said": 3, "not-measured": 4}[verdict], lines


if __name__ == "__main__":
    if sys.argv[1:] == ["run"]:
        sys.exit(run())
    if len(sys.argv) == 3 and sys.argv[1] == "judge":
        status_, said_ = judge(rows_of(sys.argv[2]))
        print("\n".join(said_))
        sys.exit(status_)
    sys.exit(__doc__)
