#!/usr/bin/env python3
"""How long an app's launch waits while other clients ask the runner for the
tree.

  read-back-measure-launch-behind-a-tree.py run
  read-back-measure-launch-behind-a-tree.py judge <launches.jsonl> [<runner log>]

The runner answers one request at a time, so the read-back of a launch may
queue behind a tree that XCUITest is slow to give. Launches in turn: one
with nobody else asking, one while ASKERS clients ask for `GET /tree` again
and again. Each is a flow's `launchApp` that ends the app first; kept are
how long it took, whether it was read back, and how long each tree took.
A launch beside trees counts only when one that the runner was working on
was in flight at some moment of it.

From the runner's log the longest stay in each XCUITest step is taken, which
names the step the queue stood behind.

The runner may also give up its read at its own bound (BOUND_S) and say so
(BOUND_SAID): that launch ends well and unread. Each launch beside trees is
one of these, held against the slowest quiet one:
  waited             it took over BOUND_S + OVER_S longer, however it ended
  cut-off            it was ended before that by this script's own time
  failed             it ended otherwise than well
  answered-at-bound  unread, in the runner's words for its bound
  unread-otherwise   unread, in other words
  read-late          read back over OVER_S later, which a runner with the
                     bound and one without it both do
  did-not-wait       read back within OVER_S
The verdict is the first of them that any launch is, a cut-off one aside: it
says nothing, and is only counted.

Exits: 0 measured, whichever way; 4 not measured. Needs SMIX, OUT, DEVICE, PORT, APP; RUNNER_LOG.
"""

import json
import os
import re
import sys
import threading

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from read_back_device import act, asked, seconds_left  # noqa: E402
from read_back_rounds import keep, load1, now_ms, out_path, reading, rows_of  # noqa: E402

LAUNCHES = "launches.jsonl"
MOST = int(os.environ.get("LAUNCH_TREE_ROUNDS", "12"))
ASKERS = int(os.environ.get("LAUNCH_TREE_ASKERS", "2"))
OVER_S = 5
# the runner answers a launch read by then, whatever holds XCUITest (APP_LAUNCHED_MS of route_limits.rs)
BOUND_S = 7
BOUND_SAID = f"XCUITest did not say within the runner's {BOUND_S} s"
WAITED, CUT_OFF, DID_NOT_WAIT = "waited", "cut-off", "did-not-wait"
ENDS = (WAITED, CUT_OFF, "failed", "answered-at-bound", "unread-otherwise", "read-late", DID_NOT_WAIT)
STEP = re.compile(r"^\s*t =\s+([0-9.]+)s\s+(.*)")


class Askers:
    """clients that ask for the tree until told to stop; `trees` holds (start, end, status) of each"""

    def __init__(self, tag: str):
        self.tag, self.trees, self.stop = tag, [], threading.Event()
        self.threads = [threading.Thread(target=self.ask, args=(i,)) for i in range(ASKERS)]
        for t in self.threads:
            t.start()

    def ask(self, i: int) -> None:
        n = 0
        while not self.stop.is_set():
            n += 1
            began = now_ms()
            status, _ = asked(f"{self.tag}-asker{i}-{n:03d}", "/tree", secs=90)
            self.trees.append((began, now_ms(), status))

    def close(self) -> list:
        self.stop.set()
        for t in self.threads:
            t.join()
        return sorted(self.trees)


def find(said, key: str):
    """the first value under `key` anywhere in the answer"""
    if isinstance(said, dict):
        if key in said:
            return said[key]
        said = list(said.values())
    if isinstance(said, list):
        return next((x for x in (find(v, key) for v in said) if x is not None), None)
    return None


def one_launch(n: int, beside: bool, path: str) -> dict:
    tag = f"l{n:02d}-{'trees' if beside else 'quiet'}"
    askers = Askers(tag) if beside else None
    try:
        if askers:
            askers.stop.wait(1)
        a = act(tag, 180, "run", path, "--no-launch")
    finally:
        trees = askers.close() if askers else []
    during = [t for t in trees if t[0] < a.end_ms and t[1] > a.start_ms]
    # one refused at once kept nobody waiting
    refused = [t for t in during if t[2] != 200 and t[1] - t[0] < OVER_S * 1000]
    during = [t for t in during if t not in refused]
    row = {"n": n, "beside": beside, "exit": a.rc, "took_ms": a.took_ms, "load1": load1(), "verified": find(a.said, "verified"), "read": find(a.said, "readOutcome"),
           "why": str(find(a.said, "why") or a.last_words)[:400], "trees": len(during), "trees_unanswered": sum(t[2] != 200 for t in during), "trees_refused": len(refused),
           "slowest_tree_ms": max((t[1] - t[0] for t in during), default=None)}
    keep(LAUNCHES, row)
    reading("launch-behind-a-tree " + " ".join(f"{k}={v!r}" if k == "why" else f"{k}={v}" for k, v in row.items()))
    return row


def run() -> int:
    path = out_path("launch.yaml")
    with open(path, "w") as f:
        f.write(f"appId: {os.environ['APP']}\n---\n- launchApp: {{ stopApp: true }}\n")
    longest = 0
    for n in range(1, MOST + 1):
        if seconds_left() < max(longest * 1.2, 30):
            reading(f"launch-behind-a-tree stopped=time launches_done={n - 1}")
            break
        began = now_ms()
        one_launch(n, n % 2 == 0, path)
        longest = max(longest, (now_ms() - began) / 1000)
    rc, lines = judge(rows_of(out_path(LAUNCHES)), os.environ.get("RUNNER_LOG"))
    print("\n".join(lines), flush=True)
    return rc


def stays(path) -> list:
    """(seconds, the step, its `t`) of the longest stays between two of XCUITest's own lines; None without the log"""
    try:
        with open(path or "", errors="replace") as f:
            steps = [(float(m.group(1)), m.group(2).strip()) for m in map(STEP.match, f) if m]
    except OSError:
        return None
    # the clock starts again with each test the runner begins
    gaps = [(b[0] - a[0], a[1][:120], a[0]) for a, b in zip(steps, steps[1:]) if b[0] >= a[0]]
    return sorted(gaps, reverse=True)[:5]


def end_of(row: dict, slow: int) -> str:
    """which of ENDS a launch beside trees is, `slow` being the slowest quiet one"""
    over = row["took_ms"] - slow
    if over > (BOUND_S + OVER_S) * 1000:
        return WAITED
    if row["exit"] == "timeout":
        return CUT_OFF
    if row["exit"] != 0:
        return "failed"
    if row["verified"] is not True:
        return "answered-at-bound" if BOUND_SAID in row["why"] else "unread-otherwise"
    return "read-late" if over > OVER_S * 1000 else DID_NOT_WAIT


def judge(rows: list, log=None) -> tuple:
    lines = []
    for secs, step, at in stays(log) or []:
        lines.append(f"MEASURE launch-behind-a-tree stay_s={secs:.1f} at_t={at:.2f} step={step!r}")
    quiet = [r for r in rows if not r["beside"] and r["exit"] == 0 and r["verified"] is True]
    beside = [r for r in rows if r["beside"] and r["trees"]]
    slow = max((r["took_ms"] for r in quiet), default=0)
    ends = [end_of(r, slow) for r in beside]
    verdict = next((e for e in ENDS if e != CUT_OFF and e in ends), None)
    if not quiet or verdict is None:
        return 4, [*lines, f"MEASURE-END kind=measure-launch-behind-a-tree verdict=not-measured quiet_read_back={len(quiet)} beside_trees={len(beside)} cut_off={ends.count(CUT_OFF)}"]
    lines.append(f"MEASURE-END kind=measure-launch-behind-a-tree verdict={verdict} beside={len(beside)} " + " ".join(f"{e.replace('-', '_')}={ends.count(e)}" for e in ENDS)
                 + f" slowest_quiet_ms={slow} slowest_beside_ms={max(r['took_ms'] for r in beside)} slowest_tree_ms={max(r['slowest_tree_ms'] for r in beside)}"
                 f" runner_log={'unread' if stays(log) is None else 'read'}")
    return 0, lines


if __name__ == "__main__":
    if sys.argv[1:] == ["run"]:
        sys.exit(run())
    if len(sys.argv) in (3, 4) and sys.argv[1] == "judge":
        status_, said_ = judge(rows_of(sys.argv[2]), *sys.argv[3:])
        print("\n".join(said_))
        sys.exit(status_)
    sys.exit(__doc__)
