#!/usr/bin/env python3
"""Whether a touch aimed at an element that another view of its window lies
over is refused, and one nothing takes from it lands.

  read-back-covered-sibling.py run
  read-back-covered-sibling.py judge <steps.jsonl>

On the fixture's SiblingActivity: `sibling_covered` under a view that takes
every touch, asked for with a tap, a double tap and a long press: each must
fail with NOT_VISIBLE and no counter may change. `sibling_shaded` under a
view that takes none: a tap lands. After `sibling_uncover` the first one is
tapped again and lands. On InteropActivity a Compose button drawn over a
hosted View, and the View beside it, each take their own tap.

Read and not judged: what `sim screenshot --window` answers here, and how
many elements of a Compose screen the runner gives a drawing order.

Exits: 0 every step held; 3 one did not; 4 a step or the counters around it
were not read. Needs SMIX, OUT, DEVICE, PORT, AVD, APP.
"""

import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from read_back_device import act, asked, guest, node_of, seconds_left, tree, until, walk, words_of  # noqa: E402
from read_back_rounds import keep, out_path, reading, rows_of  # noqa: E402

STEPS = "steps.jsonl"
SIBLING, INTEROP = ".SiblingActivity", ".InteropActivity"
COUNTERS = ("sibling_covered_count", "sibling_shaded_count", "sibling_cover_count", "interop_card_count")
SEEN_S = float(os.environ.get("COVERED_SEEN_S", "4"))
# (name, screen, how, the element, the counter's words after it; None: refused and nothing counted)
PLAN = (("covered-tap", SIBLING, "tap", "sibling_covered", None),
        ("covered-double-tap", SIBLING, "double", "sibling_covered", None),
        ("covered-long-press", SIBLING, "long", "sibling_covered", None),
        ("shaded-tap", SIBLING, "tap", "sibling_shaded", ("sibling_shaded_count", "shaded 1")),
        ("uncover", SIBLING, "tap", "sibling_uncover", ("cover", "gone")),
        ("uncovered-tap", SIBLING, "tap", "sibling_covered", ("sibling_covered_count", "covered 1")),
        ("overlay-tap", INTEROP, "tap", "interop_overlay", ("interop_card_count", "card 0 overlay 1")),
        ("player-tap", INTEROP, "tap", "fixture_interop_player", ("interop_card_count", "card 1 overlay 1")))


def state_of(root: dict) -> dict:
    """{} when the tree was not read"""
    if not root:
        return {}
    said = {c: words_of(node_of(root, c)) for c in COUNTERS if node_of(root, c)}
    if "sibling_covered_count" in said:
        said["cover"] = "there" if node_of(root, "sibling_cover") else "gone"
    return said


def touch(name: str, how: str, ident: str):
    if how == "double":
        path = out_path(f"{name}.yaml")
        with open(path, "w") as f:
            f.write(f"appId: {os.environ['APP']}\n---\n- doubleTapOn: {{ id: {ident} }}\n")
        return act(name, 120, "run", path, "--no-launch")
    if how == "long":
        return act(name, 90, "long-press", f"id:{ident}", "--duration-ms", "1000")
    return act(name, 90, "tap", f"id:{ident}")


def run() -> int:
    screen = ""
    for name, of, how, ident, want in PLAN:
        if seconds_left() < 30:
            reading(f"covered-sibling stopped=time before={name}")
            break
        if of != screen:
            guest(f"{name}-screen", 40, "shell", f"am start -W -S -n {os.environ['APP']}/{of}")
            until(f"{name}-opened", 15, state_of)
            screen = of
        before = state_of(tree(f"{name}-before"))
        a = touch(name, how, ident)
        if want:
            root = until(f"{name}-after", SEEN_S, lambda r, w=want: state_of(r).get(w[0]) == w[1])[1]
        else:  # a touch that did go down is counted within a second
            until(f"{name}-after", 1, lambda r: False)
            root = tree(f"{name}-after-last")
        words = (json.dumps(a.said, ensure_ascii=False) if a.said else a.out) + a.err
        row = {"step": name, "exit": a.rc, "words": words[:3000], "before": before, "after": state_of(root)}
        keep(STEPS, row)
        reading(f"covered-sibling step={name} exit={a.rc} before={before} after={row['after']} said={words[:400]!r}")
    beside()
    rc, lines = judge(rows_of(out_path(STEPS)))
    print("\n".join(lines), flush=True)
    return rc


def beside() -> None:
    """what is read and not judged"""
    status, said = asked("compose-tree", "/tree")
    nodes = list(walk(said.get("root", said))) if said else []
    reading(f"compose-drawing-order status={status} source={said.get('source')} elements={len(nodes)} with_an_order={sum('drawingOrder' in n for n in nodes)}")
    a = act("window-picture", 60, "sim", "screenshot", out_path("window.png"), "--window", "--app", os.environ["APP"])
    reading(f"window-picture exit={a.rc} said={(a.out + a.err)[:600]!r}")


def held(row: dict, want) -> tuple:
    """(holds | wrong | unread, why)"""
    if not row["before"] or not row["after"] or row["exit"] == "timeout":
        return "unread", "the counters or the answer were not read"
    if want is None:
        if row["exit"] == 0:
            return "wrong", "answered ok for an element another view takes the touches of"
        if row["before"] != row["after"]:
            return "wrong", f"refused, and the counters went from {row['before']} to {row['after']}"
        return ("holds", "") if "NOT_VISIBLE" in row["words"] else ("wrong", f"failed for another reason: {row['words'][:300]!r}")
    if row["exit"] != 0:
        return "wrong", f"refused: {row['words'][:300]!r}"
    if row["after"].get(want[0]) != want[1]:
        return "wrong", f"answered ok and {want[0]} reads {row['after'].get(want[0])!r}, not {want[1]!r}"
    return "holds", ""


def judge(rows: list) -> tuple:
    by, lines, count = {r["step"]: r for r in rows}, [], {}
    for name, _, _, _, want in PLAN:
        what, why = held(by[name], want) if name in by else ("unread", "not sent")
        count[what] = count.get(what, 0) + 1
        lines.append(f"MEASURE-STEP {what} covered-sibling step={name}{': ' + why if why else ''}")
    verdict = "not-as-said" if count.get("wrong") else "not-measured" if count.get("unread") else "as-said"
    lines.append(f"MEASURE-END kind=covered-sibling verdict={verdict} " + " ".join(f"{k}={count.get(k, 0)}" for k in ("holds", "wrong", "unread")))
    return {"as-said": 0, "not-as-said": 3, "not-measured": 4}[verdict], lines


if __name__ == "__main__":
    if sys.argv[1:] == ["run"]:
        sys.exit(run())
    if len(sys.argv) == 3 and sys.argv[1] == "judge":
        status_, said_ = judge(rows_of(sys.argv[2]))
        print("\n".join(said_))
        sys.exit(status_)
    sys.exit(__doc__)
