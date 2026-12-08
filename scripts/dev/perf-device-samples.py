#!/usr/bin/env python3
"""Save the measured rounds and metadata from perf-baseline-on-temp-devices.sh."""
import hashlib
import json
import os
from pathlib import Path
import platform
import sys
import tempfile


def check_idle(name, idle, floor, during_floor):
    samples = idle["samples"]
    phases = [s["phase"] for s in samples]
    if len(phases) < 2 or phases[0] != "before" or phases[-1] != "after" or any(p != "during" for p in phases[1:-1]):
        raise ValueError(f"{name}: idle samples are not one before, those during, one after: {phases}")
    values = [s["idle"] for s in samples]
    # a nan or an infinity is outside the range too
    if any(type(x) not in (int, float) or not 0 <= x <= 100 for x in values):
        raise ValueError(f"{name}: an idle sample is missing or not a percentage: {values}")
    secs, period = idle["round_seconds"], idle["period_seconds"]
    if type(secs) is not int or type(period) is not int or secs < 0 or period < 1:
        raise ValueError(f"{name}: the round was not timed: {secs} s, a sample every {period} s")
    if len(samples) == 2 and secs > period:
        raise ValueError(f"{name}: no idle sample during a round of {secs} s, one is due every {period} s")
    if values[0] < floor or values[-1] < floor:
        raise ValueError(f"{name}: idle before or after the round under the floor of {floor}: {values}")
    if any(x < during_floor for x in values[1:-1]):
        raise ValueError(f"{name}: idle during the round under the during floor of {during_floor}: {values}")


def check_round(name, rows, reps, idle, floor, during_floor):
    check_idle(name, idle, floor, during_floor)
    expected = {(f"{name}.{action}", i) for action in ("tap", "tree", "flow5") for i in range(1, reps + 1)}
    if any(type(row["iteration"]) is not int for row in rows):
        raise ValueError(f"{name}: invalid iteration number")
    actual = {(row["label"], row["iteration"]) for row in rows}
    if reps < 1 or len(rows) != len(actual) or actual != expected:
        raise ValueError(f"{name}: missing, unexpected or duplicate sample iteration")
    for row in rows:
        if any(type(row[key]) is not int or row[key] < 0 for key in ("wall", "total", "untracked")):
            raise ValueError(f"{row['label']}: missing or invalid timing")
        if not row["spans"] or not all(type(v) is int and v >= 0 for v in row["spans"].values()):
            raise ValueError(f"{row['label']}: missing or invalid span measurements")


def read_idle(path):
    """The lines scripts/lib/idle-gate.sh writes for one round."""
    idle = {"samples": [], "round_seconds": None, "period_seconds": None}
    for line in path.read_text().splitlines():
        kind, a, b = line.split()
        if kind == "round":
            idle["round_seconds"], idle["period_seconds"] = int(a), int(b)
        else:
            a, b = (None if x == "-" else float(x) for x in (a, b))
            idle["samples"].append({"phase": kind, "idle": a, "load1": b})
    return idle


def measured(work, name, device, image, reps, floor, during_floor):
    idle = read_idle(work / f"{name}.idle")
    rows = [json.loads(line) for line in (work / f"{name}.jsonl").read_text().splitlines()]
    check_round(name, rows, reps, idle, floor, during_floor)
    return dict(device=device, image=image, load1_before=idle["samples"][0]["load1"],
                load1_after=idle["samples"][-1]["load1"], idle=idle, samples=rows)


def main(work, dest, binary, reps, ios, runtime, android, image, floor, during_ios, during_android):
    work, dest = Path(work), Path(dest)
    reps, floor = int(reps), float(floor)
    during = {"ios": float(during_ios), "android": float(during_android)}
    evidence = {"machine": platform.node(), "cli_sha256": hashlib.sha256(Path(binary).read_bytes()).hexdigest(),
                "idle_floor": floor, "idle_floor_during": during,
                "ios": measured(work, "ios", ios, runtime, reps, floor, during["ios"]),
                "android": measured(work, "android", android, image, reps, floor, during["android"])}
    dest.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile("w", dir=dest.parent, delete=False) as f:
        json.dump(evidence, f, indent=2)
        f.write("\n")
    os.replace(f.name, dest)


if __name__ == "__main__":
    main(*sys.argv[1:])
