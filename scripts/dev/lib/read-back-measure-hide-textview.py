#!/usr/bin/env python3
"""What `hide-keyboard` does while a multi-line text view has the focus.

  read-back-measure-hide-textview.py run [before|after]
  read-back-measure-hide-textview.py judge <rounds.jsonl> [before|after]

A round: the fixture opened with `-long-area`, a tap on `long_area`, then
the control: the keyboard is on the screen and the runner's snapshot says
`long_area` has the focus. Then `hide-keyboard`, whose refusal names every
way it tried and what its own query found holding the focus, and the screen
again. Which of these the round came to:
  nothing-found   the query `hasKeyboardFocus == true` found no element
  no-scroller     it found one, and nothing that scrolls was found around
                  it, so no drag was tried
  drag-failed     it found one, a drag was tried, the keyboard is still up
  text-changed    the command says the text is another one, or the trees
                  before and after differ in it, wherever the keyboard is
  went-away       the keyboard left the screen and the text is as it was

`before` records which; `after` also asks that it went away every time.
Exits: 0 measured (and for `after` gone every time); 3 `after` and it did
not go; 4 no round whose control held, or rounds that differ. Needs SMIX,
OUT, DEVICE, PORT, APP.
"""

import json
import os
import re
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from read_back_device import act, asked, minimized_setting, node_of, on, seconds_left, shown_kinds, tree, until  # noqa: E402
from read_back_rounds import keep, out_path, reading, rows_of  # noqa: E402

ROUNDS, AREA = "rounds.jsonl", "long_area"
KEYBOARD, SCROLLERS = 19, {46: "scrollView", 26: "table", 32: "collectionView"}
MOST = int(os.environ.get("HIDE_TEXTVIEW_ROUNDS", "3"))


def screen(root: dict) -> dict:
    """the parts of a tree this is about; None: the tree was not read"""
    area = node_of(root, AREA) if root else None
    if not root:
        return {"keyboard": None, "area": None, "text": None, "scrollers": None}
    inside = [f"{SCROLLERS[n['elementTypeRaw']]}{'' if holds(n, area) else ' (not around it)'}" for n in shown_kinds(root, *SCROLLERS)]
    return {"keyboard": bool(shown_kinds(root, KEYBOARD)), "area": bool(area), "text": area.get("value") if area else None, "scrollers": inside}


def holds(n: dict, area) -> bool:
    return any(c is area for c in walk_in(n)) if area else False


def walk_in(n: dict):
    for c in n.get("children") or []:
        yield c
        yield from walk_in(c)


def focused(tag: str) -> tuple:
    """(whether the runner said, the id it names)"""
    status, said = asked(tag, "/keyboard-state")
    if status != 200 or said.get("focusRead") is not True:
        return False, None
    who = said.get("focused")
    return True, (who.get("identifier") or who.get("label") or "?") if isinstance(who, dict) else who


def one_round(n: int) -> dict:
    tag, row = f"r{n}", {"n": n, "minimized_before": minimized_setting(f"r{n}-minimized-0")}
    on(f"{tag}-end", 60, "sim", "terminate", "--app", os.environ["APP"])
    row["launch"] = on(f"{tag}-launch", 90, "sim", "launch", "--app", os.environ["APP"], "--", "-long-area").rc
    until(f"{tag}-opened", 20, lambda r: node_of(r, AREA))
    row["tap"] = act(f"{tag}-tap", 60, "tap", f"id:{AREA}").rc
    _, root = until(f"{tag}-up", 10, lambda r: shown_kinds(r, KEYBOARD))
    row["before"] = screen(root)
    row["focus_read"], row["focused"] = focused(f"{tag}-focus-0")
    a = act(f"{tag}-hide", 90, "hide-keyboard")
    row.update(exit=a.rc, took_ms=a.took_ms, said=(json.dumps(a.said, ensure_ascii=False) if a.said else a.out) + a.err)
    row["after"] = screen(tree(f"{tag}-after"))
    row["focus_after"] = focused(f"{tag}-focus-1")[1]
    row["minimized_after"] = minimized_setting(f"{tag}-minimized-1")
    return row


def came_to(row: dict) -> tuple:
    """(one of the five, or `unjudged`; the words that say why)"""
    if row["before"]["keyboard"] is not True:
        return "unjudged", f"the keyboard was not on the screen before (keyboard setting {row['minimized_before']})"
    if row["focused"] != AREA:
        return "unjudged", f"the runner's snapshot says the focus is on {row['focused']}"
    if "keyboard_text_changed" in row["said"]:
        return "text-changed", row["said"][:300]
    texts = [row[at].get("text") for at in ("before", "after")]
    if None not in texts and texts[0] != texts[1]:
        return "text-changed", f"and the command did not say so: {row['said'][:300]!r}"
    if row["after"]["keyboard"] is None:
        return "unjudged", "the screen after was not read"
    if row["after"]["keyboard"] is False:
        by = re.search(r"dismissed by ([^\"\\]+)", row["said"])
        return "went-away", f"by {by.group(1).strip() if by else 'unsaid'}"
    if "nothing reports keyboard focus" in row["said"]:
        return "nothing-found", ""
    if f"focus: {AREA}" not in row["said"]:
        return "unjudged", f"the keyboard stayed and the answer names no focus: {row['said'][:300]!r}"
    if "drag" in row["said"].split("focus:")[0]:
        return "drag-failed", ""
    return "no-scroller", f"scroll views on the screen: {row['before']['scrollers']}"


def judge(rows: list, mode: str = "before") -> tuple:
    lines, seen = [], []
    for r in rows:
        what, why = came_to(r)
        lines.append(f"MEASURE{'-UNJUDGED' if what == 'unjudged' else ''} hide-textview round={r['n']} {what}{': ' + why if why else ''}")
        if what != "unjudged":
            seen.append(what)
    kinds = sorted(set(seen))
    rc = 4 if len(kinds) != 1 else 3 if mode == "after" and kinds != ["went-away"] else 0
    lines.append(f"MEASURE-END kind=measure-hide-textview-{mode} verdict={kinds[0] if len(kinds) == 1 else 'not-measured'} rounds={len(seen)}/{len(rows)} "
                 f"seen={','.join(kinds) or '-'}")
    return rc, lines


def run(mode: str) -> int:
    longest = 0.0
    for n in range(1, MOST + 1):
        if seconds_left() < max(longest * 1.2, 60):
            reading(f"hide-textview stopped=time rounds_done={n - 1}")
            break
        began = time.time()
        row = one_round(n)
        longest = max(longest, time.time() - began)
        keep(ROUNDS, row)
        reading("hide-textview " + " ".join(f"{k}={row[k]!r}" for k in ("n", "launch", "tap", "before", "focused", "exit", "took_ms", "after", "focus_after", "minimized_before", "minimized_after")))
        reading(f"hide-textview-said n={n} {row['said'][:900]!r}")
    rc, lines = judge(rows_of(out_path(ROUNDS)), mode)
    print("\n".join(lines), flush=True)
    return rc


if __name__ == "__main__":
    if sys.argv[1:2] == ["run"] and (sys.argv[2:] or ["before"])[0] in ("before", "after"):
        sys.exit(run((sys.argv[2:] or ["before"])[0]))
    if sys.argv[1:2] == ["judge"] and len(sys.argv) in (3, 4):
        status_, said_ = judge(rows_of(sys.argv[2]), *sys.argv[3:])
        print("\n".join(said_))
        sys.exit(status_)
    sys.exit(__doc__)
