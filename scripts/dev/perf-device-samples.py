#!/usr/bin/env python3
"""Save the measured rounds and metadata from perf-baseline-on-temp-devices.sh."""
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import sys
import tempfile


def check_round(name, rows, reps, loads, ceiling):
    if len(loads) != 2 or any(type(x) not in (int, float) or not math.isfinite(x) or not 0 <= x <= ceiling for x in loads):
        raise ValueError(f"{name}: load outside the measurement budget: {loads}")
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


def measured(work, name, device, image, reps, ceiling):
    loads = [float(x) for x in (work / f"{name}.load1").read_text().split()]
    rows = [json.loads(line) for line in (work / f"{name}.jsonl").read_text().splitlines()]
    check_round(name, rows, reps, loads, ceiling)
    return dict(device=device, image=image, load1_before=loads[0], load1_after=loads[1], samples=rows)


def main(work, dest, binary, reps, ios, runtime, android, image, ceiling):
    work, dest = Path(work), Path(dest)
    evidence = {"machine": platform.node(), "cli_sha256": hashlib.sha256(Path(binary).read_bytes()).hexdigest(),
                "load_ceiling": float(ceiling),
                "ios": measured(work, "ios", ios, runtime, int(reps), float(ceiling)),
                "android": measured(work, "android", android, image, int(reps), float(ceiling))}
    dest.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile("w", dir=dest.parent, delete=False) as f:
        json.dump(evidence, f, indent=2)
        f.write("\n")
    os.replace(f.name, dest)


if __name__ == "__main__":
    main(*sys.argv[1:])
