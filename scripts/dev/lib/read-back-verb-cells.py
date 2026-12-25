#!/usr/bin/env python3
"""Each cell of the verb table held against one device.

  read-back-verb-cells.py run <ios|android|tvos|watchos>
  read-back-verb-cells.py judge <ios|android|tvos|watchos> <cells.jsonl> [<capability-matrix.md>]

Every verb of the table is sent twice where it can be: as the runner's own
route, whose raw answer is kept, and as the smix command (or a flow's step
where no command is that verb alone). The fixture's own counters and the
place of its list are read before and after.

`works` holds when both answered ok and the part of the screen that shows
the verb changed. Where the fixture cannot show it, the cell is counted
`only_ok`: an answer is not a proof. `refused` holds when the command failed
with the table's own words, the route did not say ok, and nothing on the
screen changed. A cell that needs what this device has not is listed apart.

Exits: 0 every cell measured and as the table says; 3 a cell is not as the
table says; 4 a cell was not measured. Needs SMIX, OUT, DEVICE, PORT, APP;
for android AVD and ADB too. The app is up and its runner answers.
"""

import json
import os
import re
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from read_back_device import act, asked, guest, minimized_setting, node_of, on, seconds_left, tree, until, walk, words_of  # noqa: E402
from read_back_rounds import keep, now_ms, out_path, reading, rows_of  # noqa: E402
from read_back_verb_acts import ACTS, NOT_THERE  # noqa: E402
from read_back_verb_table import PAGE, plain, verb_table  # noqa: E402

CELLS = "cells.jsonl"
SEEN_S = float(os.environ.get("VERB_CELLS_SEEN_S", "5"))
STILL_S = float(os.environ.get("VERB_CELLS_STILL_S", "1"))
COUNTERS = ("fixture-doubletap", "fixture-longpress-count", "fixture-icon-count", "desk_hover_state", "desk_button", "desk_keys", "desk_window", "desk_drag", "press_counts",
            "tv-count", "watch-count")
FIELDS = ("fixture-input", "fixture_text_input")
# the route's word and the command's: the app has no window of its own to measure
NO_WINDOW = ("not_a_desktop_window", "rather than sitting in a desktop window")
ROW = re.compile(r"(?:fixture-row-|scroll_row_|watch-row-)\d+$")


def state_of(root: dict) -> dict:
    """what the fixture shows of what was done to it; {} when the tree was not read"""
    if not root:
        return {}
    state = {i: words_of(node_of(root, i)) for i in COUNTERS if node_of(root, i)}
    state.update({i: (node_of(root, i).get("value") or words_of(node_of(root, i))) for i in FIELDS if node_of(root, i)})
    height = (root.get("bounds") or {}).get("h") or 0
    rows = [(n["bounds"]["y"], n["identifier"].split("/")[-1]) for n in walk(root)
            if ROW.search(n.get("identifier") or "") and n.get("bounds") and 0 <= n["bounds"]["y"] < height]
    if rows:
        y, name = min(rows)
        state["row"] = f"{name}@{y:.0f}"
    focus = [n.get("identifier") for n in walk(root) if n.get("hasFocus") and (n.get("identifier") or "").startswith("tv-")]
    if focus:
        state["focus"] = focus[-1]
    return {"screen": "read", **state}


def shown(state: dict, act_) -> str:
    return " / ".join(state.get(k, "") for k in act_.shows.split("+"))


def fill_in(x):
    """{app} and {out} in a command's words or a body"""
    if isinstance(x, str):
        return x.replace("{app}", os.environ["APP"]).replace("{out}", os.environ["OUT"])
    return {k: fill_in(v) for k, v in x.items()} if isinstance(x, dict) else x


def aimed(route: str, body: dict, ident: str, root: dict, down: float = 0.5) -> dict:
    body = {k: fill_in(v) for k, v in body.items()}
    node = node_of(root, ident) if ident and root else None
    if node:
        b, whole = node["bounds"], root["bounds"]
        nx, ny = (b["x"] + b["w"] / 2) / whole["w"], (b["y"] + b["h"] * down) / whole["h"]
        body.update({"fromNx": nx, "fromNy": ny} if route.startswith("/drag") else {"nx": nx, "ny": ny})
    return body


def fresh(tag: str) -> object:
    on(f"{tag}-end", 60, "sim", "terminate", "--app", os.environ["APP"])
    return on(f"{tag}-launch", 90, "sim", "launch", "--app", os.environ["APP"]).rc


def prepared(tag: str, act_, screen: str) -> tuple:
    """(the screen the verb is sent to, what of its preparation failed or empty)"""
    if act_.screen and act_.screen != screen:
        a = guest(f"{tag}-screen", 40, "shell", f"am start -W -S -n {os.environ['APP']}/{act_.screen}")
        if a.rc != 0 or not until(f"{tag}-screen-tree", 15, lambda r: len(state_of(r)) > 1)[0]:
            return "", f"{act_.screen} did not come up"
    for i, words in enumerate(act_.first):
        if words == ("!fresh",):
            rc = fresh(f"{tag}-first-{i}")
        else:
            rc = (on if words[0] == "sim" else act)(f"{tag}-first-{i}", 60, *words).rc
        if rc != 0:
            return "", f"{' '.join(words)} ended {rc}"
    return act_.screen or screen, ""


def sent(tag: str, act_, via: str, what, unprepared: str) -> dict:
    """one asking: the answer, and the screen's state on both sides of it"""
    root = tree(f"{tag}-before")
    before = state_of(root)
    if not unprepared and via == "raw" and act_.at and not node_of(root, act_.at):
        unprepared = f"{act_.at} is not on the screen"
    row = {"verb": act_.verb, "via": via, "at_ms": now_ms(), "unprepared": unprepared}
    if via == "raw":
        route, body = what
        body = aimed(route, body, act_.at, root, act_.down)
        status, said = asked(tag, route, body)
        row.update(route=route, body=body, status=status, answer=said, ok=status == 200 and said.get("ok") is not False and said.get("found") is not False and len(said.get("places") or [0]) == act_.times)
    else:
        if via == "flow":
            path = out_path(f"{tag}.yaml")
            with open(path, "w") as f:
                f.write(f"appId: {os.environ['APP']}\n---\n{what}\n")
            a = act(tag, 120, "run", path, "--no-launch")
        else:
            words = [fill_in(w) for w in what]
            a = act(tag, 90, *words)
            if act_.verb == "press_key_combo" and "fixture-input" in act_.shows:
                act(f"{tag}-delete", 60, "press-key", "delete")
        # `find` ends 0 for an element that is not there too
        row.update(exit=a.rc, ok=a.rc == 0 and (via != "cli" or what[0] != "find" or a.said.get("exists") is True), words=(json.dumps(a.said, ensure_ascii=False) if a.said else a.out)[:4000] + a.err[-1500:])
    if act_.shows:
        after = until(f"{tag}-after", SEEN_S, lambda r: saw(act_, before, state_of(r)) and state_of(r))
        after = after[0] or state_of(after[1])
    else:
        time.sleep(STILL_S)
        after = state_of(tree(f"{tag}-after"))
    return {**row, "shows": act_.shows, "needs": act_.needs, "before": before, "after": after, "saw": saw(act_, before, after) if act_.shows else None}


def saw(act_, before: dict, after: dict) -> bool:
    if not before or not after or shown(after, act_) == shown(before, act_):
        return False
    return act_.wants is None or bool(act_.wants(after))


def ocr_control(system: str) -> None:
    """a text that is on no screen: a reader that finds it finds anything"""
    status, said = asked("ocr-control", "/find-text-by-ocr", {"text": NOT_THERE, "locales": ["en"], "recognition_level": "accurate"})
    keep(CELLS, {"verb": "find_text_by_ocr", "via": "control", "status": status, "answer": said, "found": said.get("found")})
    reading(f"verb-cells system={system} verb=find_text_by_ocr via=control status={status} found={said.get('found')}")


def refused_tap(system: str, act_) -> None:
    """a tap on a text that is on the screen more than once touches none of them and says how many there are"""
    a = act("ocr-tap", 60, "tap", *act_.cli[1:], "--timeout-ms", "1000")
    words = (json.dumps(a.said, ensure_ascii=False) if a.said else a.out)[:4000] + a.err[-1500:]
    named = a.rc == 1 and "AMBIGUOUS" in words and f"in {act_.times} places" in words
    keep(CELLS, {"verb": act_.verb, "via": "refused-tap", "exit": a.rc, "words": words, "named": named})
    reading(f"verb-cells system={system} verb={act_.verb} via=refused-tap exit={a.rc} named={named} said={words[:300]!r}")


def run(system: str) -> int:
    was = {}
    if system == "ios":  # a hardware key is said to turn the keyboard setting on: it is read around the presses
        was = {"minimized": minimized_setting("minimized-0"), "connected": connected("connected-0")}
    every_act(system)
    if was:
        reading(f"keyboard-setting before={was['minimized']} after={minimized_setting('minimized-1')} hardware_keyboard_before={was['connected']}")
        if was["connected"] is not None:
            on("connected-back", 60, "sim", "settings", f"hardware-keyboard={'on' if was['connected'] else 'off'}")
    rc, lines = judge(system, rows_of(out_path(CELLS)))
    print("\n".join(lines), flush=True)
    return rc


def connected(tag: str):
    """None: not read, and then nothing is put back"""
    said = asked(tag, "/keyboard-state")[1].get("hardwareKeyboard")
    return None if said is None else said == "connected"


def every_act(system: str) -> None:
    screen = ""
    for n, act_ in enumerate(ACTS[system]()):
        if seconds_left() < 45:
            reading(f"verb-cells stopped=time before={act_.verb}")
            break
        tag = f"{n:02d}-{act_.verb}"
        screen, unprepared = prepared(tag, act_, screen)
        asks = [("raw", r) for r in act_.raw] + ([("cli", act_.cli)] if act_.cli else []) + ([("flow", act_.flow)] if act_.flow else [])
        for i, (via, what) in enumerate(asks):
            row = sent(f"{tag}-{via}-{i}", act_, via, what, unprepared)
            keep(CELLS, row)
            said = json.dumps(row["answer"]) if via == "raw" else row["words"]
            reading(f"verb-cells system={system} verb={act_.verb} via={via} ok={row['ok']} {'status=' + str(row['status']) if via == 'raw' else 'exit=' + str(row['exit'])} "
                    f"shows={act_.shows or '-'} saw={row['saw']} before={shown(row['before'], act_)!r} after={shown(row['after'], act_)!r} said={said[:300]!r}")
        if act_.verb == "find_text_by_ocr" and act_.shows == "" and row["ok"]:
            if act_.times == 1:
                ocr_control(system)
            else:
                refused_tap(system, act_)


def cell_of(cell: str, why: str, rows: list) -> tuple:
    """(what the cell came to, the words that say why): holds, only_ok, wrong, needs, unread, unmeasured"""
    asks = [r for r in rows if r["via"] not in ("control", "refused-tap")]
    if not asks:
        return "unmeasured", "nothing was sent"
    unprepared = [r for r in asks if r.get("unprepared")]
    if unprepared:
        return "unread", f"not prepared: {unprepared[0]['unprepared']}"
    unread = [r for r in asks if not r["before"] or not r["after"] or r.get("status") == 0 or r.get("exit") == "timeout"]
    if unread:
        return "unread", f"via {unread[0]['via']}: the screen or the answer was not read"
    if cell.startswith("refused"):
        for r in asks:
            if r["ok"]:
                return "wrong", f"the table refuses it and {r['via']} answered ok"
            if r["before"] != r["after"]:
                return "wrong", f"the table refuses it and after {r['via']} the screen went from {r['before']} to {r['after']}"
            if r["via"] != "raw" and plain(why) not in plain(r["words"]):
                return "wrong", f"{r['via']} failed without the table's words: {r['words'][:300]!r}"
        return "holds", ""
    refused = [r for r in asks if not r["ok"]]
    if refused:
        said = refused[0].get("words") or json.dumps(refused[0].get("answer"))
        if refused[0]["needs"] and any(x in said for x in NO_WINDOW):
            return "needs", f"{refused[0]['needs']}: {said[:300]!r}"
        return "wrong", f"the table says it works and {refused[0]['via']} answered {said[:300]!r}"
    controls = [r for r in rows if r["via"] == "control"]
    if any(r["status"] != 200 or r["found"] is None for r in controls):
        return "unread", "whether a text on no screen is found was not read"
    if any(r["found"] for r in controls):
        return "wrong", "a text on no screen was found as well"
    taps = [r for r in rows if r["via"] == "refused-tap"]
    if any(r["exit"] == "timeout" for r in taps):
        return "unread", "a tap on a text that is there twice did not end"
    if any(not r["named"] for r in taps):
        return "wrong", f"a tap on a text that is there twice did not refuse and name the places: {taps[0]['words'][:300]!r}"
    blind = [r for r in asks if r["shows"] and not r["saw"]]
    if blind:
        r = blind[0]
        return "wrong", f"{r['via']} answered ok and the app saw nothing: {r['shows']} went from {r['before']} to {r['after']}"
    return ("holds", "") if asks[0]["shows"] or controls else ("only_ok", "the fixture has nothing that shows it")


def judge(system: str, rows: list, page: str = PAGE) -> tuple:
    cells, why = verb_table(page)
    lines, count = [], {}
    for (verb, of), cell in cells.items():
        if of != system:
            continue
        what, words = cell_of(cell, why.get((verb, of), ""), [r for r in rows if r["verb"] == verb]) if cell != "unknown" else ("unknown", "the table says unknown")
        count[what] = count.get(what, 0) + 1
        lines.append(f"MEASURE-CELL {what} system={system} verb={verb} table={cell!r}{' ' + words if words else ''}")
    missed = count.get("unread", 0) + count.get("unmeasured", 0)
    verdict = "not-as-the-table" if count.get("wrong") else "not-measured" if missed or not count else "as-the-table"
    lines.append(f"MEASURE-END kind=verb-cells system={system} verdict={verdict} " + " ".join(
        f"{k}={count.get(k, 0)}" for k in ("holds", "only_ok", "needs", "wrong", "unread", "unmeasured", "unknown")))
    return {"as-the-table": 0, "not-as-the-table": 3, "not-measured": 4}[verdict], lines


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "run" and sys.argv[2] in ACTS:
        sys.exit(run(sys.argv[2]))
    if len(sys.argv) in (4, 5) and sys.argv[1] == "judge" and sys.argv[2] in ACTS:
        status, said_ = judge(sys.argv[2], rows_of(sys.argv[3]), *sys.argv[4:])
        print("\n".join(said_))
        sys.exit(status)
    sys.exit(__doc__)
