#!/usr/bin/env python3
"""The judge of an MCP session passes a session that went right and no other.

Each session of the table is written out as the driver would have left it, all
right. Then one thing is made wrong at a time: every step answers an error,
every step is left without its answer, every look is not made or says the
opposite, and the count is off. The judge has to name that step.
"""

import copy
import errno
import json
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import _mcp_looks  # noqa: E402
from _mcp_sessions import SESSIONS, filled, id_of  # noqa: E402

JUDGE = os.path.join(HERE, "mcp-session-judge.py")
SCRATCH = tempfile.TemporaryDirectory(prefix="smix-mcp-session-judge-")
CTX = {"device": "device-of-the-test", "port": 28111, "bundle": "com.example.app",
       "ios": "0A000000-0000-4000-8000-0000000007A1", "ios_port": 22111, "ios_bundle": "com.example.ios"}
CALLS = {"android": 17, "ios": 17, "android-short": 6, "ios-short": 5, "ios-clear": 5, "android-idle": 4, "android-off": 2, "same-screen": 7, "moves": 3}

fails = 0
judged = 0


def check(ok, what):
    global fails, judged
    judged += 1
    if not ok:
        fails += 1
        print(f"  FAIL {what}")


SCREEN = {"rawType": "root", "bounds": {"x": 0, "y": 0, "w": 1, "h": 1}, "children": [
    {"rawType": "row", "identifier": f"r{i}", "bounds": {"x": 0, "y": i, "w": 1, "h": 1}, "children": []}
    for i in range(6)]}
HOLDER = {"pid": 4242, "cmd": "smix-mcp", "alive": True}


def good_reads(step):
    """(before, after) of each look `step` has, as a session gone right reads."""
    bundle = CTX["bundle"]
    tops = {"a_1": 100, "a_2": 200}
    free, driven = {"refused": True, "heldBy": None}, {"refused": False, "heldBy": HOLDER}
    first, second = {"ios": driven, "android": free}, {"ios": free, "android": driven}
    by_check = {
        "port_let_go": {"port": ({"refused": False}, {"refused": True})},
        "keyboard_left": {"keyboard": ({"up": True}, {"up": False})},
        "back_to_main": {"front": ({"front": bundle + "/.CodeActivity"}, {"front": bundle + "/.MainActivity"})},
        "rows_moved_up": {"rows": ({"tops": tops}, {"tops": {k: v - 50 for k, v in tops.items()}})},
        "a_whole_png": {"png": ({"unread": "no such file"}, {"signature": True, "ended": True, "bytes": 90000})},
        "another_app_in_front": {"front": ({"front": bundle + "/.A"}, {"front": "com.example.browser/.B"})},
        "planted_file_gone": {"planted": ({"there": True}, {"there": False}),
                              "front": ({"front": "com.example.browser/.B"}, {"front": bundle + "/.MainActivity"})},
        "container_file_gone": {"container": ({"there": True}, {"there": False})},
        "held": {"holder": ({"heldBy": HOLDER},) * 2, "port": ({"refused": False},) * 2},
        "given_back": {"holder": ({"heldBy": None},) * 2, "port": ({"refused": True},) * 2},
        "same_tree": {"tree": ({"root": cli_tree()},) * 2},
        "same_find": {"find": ({"exists": step.args.get("id") != "no_such_row"},) * 2},
        "first_let_go": {"both": (first, second)},
        "second_let_go": {"both": (second, {"ios": free, "android": free})},
        None: {"both": ({"ios": free, "android": free}, first)} if step.looks else {},
    }
    return by_check[step.check]


def cli_tree():
    """The same screen with what only the command line asks for."""
    tree = copy.deepcopy(SCREEN)
    tree["children"][0]["touchBounds"] = {"x": 0, "y": 0, "w": 2, "h": 2}
    return tree


def good_reply(step, msg_id):
    says = " ".join(filled(step.says, CTX)) or "done"
    if step.refused:
        return {"jsonrpc": "2.0", "id": msg_id, "error": {"code": -32602, "message": says}}
    text = says
    if step.is_text is not None:
        text = step.is_text
    if step.check == "same_find":
        text = json.dumps(step.args.get("id") != "no_such_row")
    if step.check == "same_tree":
        text = json.dumps(SCREEN)
    if step.lists:
        text = json.dumps([{"udid": "another", "usable": False}, {"udid": CTX["device"], "usable": True}])
    result = {"content": [{"type": "text", "text": text}]}
    if step.verified is not None:
        result["structuredContent"] = {"ok": True, "verified": step.verified}
    return {"jsonrpc": "2.0", "id": msg_id, "result": result}


def error(msg_id, says="the device went away"):
    return {"jsonrpc": "2.0", "id": msg_id, "error": {"code": -32603, "message": says}}


class Session:
    """What the driver leaves of a session that went right, to be spoiled."""

    def __init__(self, name):
        self.name, self.steps = name, SESSIONS[name]
        tools = sorted({s.tool for s in self.steps})
        self.out = {1: {"jsonrpc": "2.0", "id": 1, "result": {}},
                    2: {"jsonrpc": "2.0", "id": 2, "result": {"tools": [{"name": t} for t in tools]}}}
        self.looks = []
        self.more = []
        for i, step in enumerate(self.steps):
            self.out[id_of(i)] = good_reply(step, id_of(i))
            reads = good_reads(step)
            for look in step.looks:
                kind = look.partition(":")[0]
                for when, read in zip(("before", "after"), reads[kind]):
                    self.looks.append({"id": id_of(i), "look": look, "when": when, "read": read})

    def judged(self, *flags, calls=None):
        work = tempfile.mkdtemp(dir=SCRATCH.name)
        with open(os.path.join(work, "out.jsonl"), "w") as f:
            f.writelines(json.dumps(m) + "\n" for m in self.out.values())
            f.writelines(line + "\n" for line in self.more)
        with open(os.path.join(work, "looks.jsonl"), "w") as f:
            f.writelines(json.dumps(r) + "\n" for r in self.looks)
        ran = subprocess.run(
            [sys.executable, JUDGE, self.name, work, "--calls", str(calls or CALLS[self.name]), *flags,
             *(f"{k}={v}" for k, v in CTX.items())], capture_output=True, text=True)
        return ran.returncode, ran.stdout + ran.stderr


def names(said, index, step, why):
    return any(line.startswith(f"  WRONG step {index + 1}, {step.tool}: ") and why in line for line in said.splitlines())


def a_session_and_each_way_it_goes_wrong(name):
    code, said = Session(name).judged()
    check(code == 0, f"{name}: all right, exit {code}: {said}")
    check(said.count("  ok    ") == CALLS[name], f"{name}: not every step is named as right: {said}")
    for i, step in enumerate(SESSIONS[name]):
        # a refusal in other words for a step that is to be refused
        spoiled = Session(name)
        spoiled.out[id_of(i)] = error(id_of(i))
        code, said = spoiled.judged()
        why = "does not say" if step.refused else "answered an error: the device went away"
        check(code == 1 and names(said, i, step, why), f"{name}: an error in step {i + 1} is not named ({code}): {said}")
        check(said.count("  WRONG ") == 1, f"{name}: one wrong step makes others wrong: {said}")

        spoiled = Session(name)
        del spoiled.out[id_of(i)]
        code, said = spoiled.judged()
        check(code == 1 and names(said, i, step, "no answer"),
              f"{name}: a step {i + 1} without an answer is not named ({code}): {said}")

        spoiled = Session(name)
        spoiled.more = [json.dumps(spoiled.out[id_of(i)])]
        code, said = spoiled.judged()
        check(code == 1 and names(said, i, step, "answered 2 times"), f"{name}: step {i + 1} answered twice: {said}")

        if step.verified is not None:
            spoiled = Session(name)
            spoiled.out[id_of(i)]["result"]["structuredContent"]["verified"] = not step.verified
            code, said = spoiled.judged()
            check(code == 1 and names(said, i, step, "was to say verified"), f"{name}: step {i + 1} verified flipped: {said}")
        if not step.refused and (step.says or step.is_text is not None):
            spoiled = Session(name)
            spoiled.out[id_of(i)]["result"]["content"][0]["text"] = "something else"
            code, said = spoiled.judged()
            why = "answered 'something else'" if step.is_text is not None else "does not say"
            check(code == 1 and names(said, i, step, why), f"{name}: step {i + 1} in other words: {said}")
        if step.refused:
            spoiled = Session(name)
            spoiled.out[id_of(i)] = {"jsonrpc": "2.0", "id": id_of(i), "result": {"content": [{"type": "text", "text": "ok"}]}}
            code, said = spoiled.judged()
            check(code == 1 and names(said, i, step, "was to be refused"), f"{name}: step {i + 1} let through: {said}")


def a_look_that_was_not_made_is_no_pass(name):
    looked = 0
    for i, step in enumerate(SESSIONS[name]):
        for look in step.looks:
            for when in ("before", "after"):
                spoiled = Session(name)
                spoiled.looks = [r for r in spoiled.looks if (r["id"], r["look"], r["when"]) != (id_of(i), look, when)]
                code, said = spoiled.judged()
                check(code == 1 and names(said, i, step, "was not read"), f"{name}: step {i + 1} {look} {when} gone: {said}")
                looked += 1
        for row in Session(name).looks:
            if row["id"] == id_of(i) and row["when"] == "after":
                spoiled = Session(name)
                next(r for r in spoiled.looks if r == row)["read"] = {"unread": "adb is gone"}
                code, said = spoiled.judged()
                check(code == 1 and names(said, i, step, "adb is gone"), f"{name}: step {i + 1} unread look: {said}")
    return looked


def with_reads(name, check_name, kind, before=None, after=None):
    """The session with one check's readings replaced, and that step."""
    spoiled = Session(name)
    index, step = next((i, s) for i, s in enumerate(spoiled.steps) if s.check == check_name)
    for row in spoiled.looks:
        if row["id"] == id_of(index) and row["look"].partition(":")[0] == kind:
            given = before if row["when"] == "before" else after
            if given is not None:
                row["read"] = given
    return spoiled, index, step


def every_check_can_go_red():
    app = CTX["bundle"]

    def both(read):
        return {"ios": read, "android": read}

    rows = [
        ("android", "port_let_go", "port", None, {"refused": False}, "still takes a connection"),
        ("android", "port_let_go", "port", {"refused": True}, None, "nothing was let go"),
        ("android", "keyboard_left", "keyboard", None, {"up": True}, "still in the tree"),
        ("ios", "keyboard_left", "keyboard", {"up": False}, None, "none was put away"),
        ("android", "back_to_main", "front", None, {"front": app + "/.CodeActivity"}, "is in front after back"),
        ("android", "back_to_main", "front", {"front": app + "/.MainActivity"}, None, "not the screen the tap opened"),
        ("ios", "rows_moved_up", "rows", None, {"tops": {"a_1": 100, "a_2": 200}}, "2 of 2 rows did not move up"),
        ("android", "rows_moved_up", "rows", None, {"tops": {}}, "no row is in both trees"),
        ("android", "a_whole_png", "png", None, {"signature": True, "ended": False, "bytes": 90000}, "no whole PNG"),
        ("android", "another_app_in_front", "front", None, {"front": app + "/.A"}, "is in front after the URL"),
        ("android", "planted_file_gone", "planted", None, {"there": True}, "is still there"),
        ("android", "planted_file_gone", "planted", {"there": False}, None, "none was cleared"),
        ("android", "planted_file_gone", "front", None, {"front": "com.example.launcher/.L"}, "not the app started again"),
        ("ios-clear", "container_file_gone", "container", None, {"there": True}, "still in its container"),
        ("ios-clear", "container_file_gone", "container", {"there": False}, None, "none was cleared"),
        ("android-idle", "held", "holder", None, {"heldBy": None}, "nobody holds"),
        ("android-idle", "held", "port", None, {"refused": True}, "is refused while"),
        ("android-idle", "given_back", "holder", {"heldBy": HOLDER}, None, "is still held"),
        ("android-idle", "given_back", "port", {"refused": False}, None, "still takes a connection"),
        ("moves", "first_let_go", "both", None, both({"refused": False, "heldBy": None}), "still takes a connection on port 22111"),
        ("moves", "first_let_go", "both", None, both({"refused": True, "heldBy": HOLDER}), "still held by the server, pid 4242"),
        ("moves", "first_let_go", "both", both({"refused": False, "heldBy": None}), None, "nothing was let go"),
        ("moves", "second_let_go", "both", None, both({"refused": False, "heldBy": None}), "still takes a connection on port 28111"),
        ("same-screen", "same_find", "find", {"exists": False}, {"exists": False}, "the tool says true"),
    ]
    for name, check_name, kind, before, after, why in rows:
        spoiled, index, step = with_reads(name, check_name, kind, before, after)
        code, said = spoiled.judged()
        check(code == 1 and names(said, index, step, why), f"{name}: {check_name} does not go red on {why!r}: {said}")
    seen = {row[1] for row in rows} | {"same_tree"}
    used = {s.check for steps in SESSIONS.values() for s in steps if s.check}
    check(seen == used, f"checks with no red here: {sorted(used - seen)}; not in a session: {sorted(seen - used)}")


def two_trees_are_the_same_or_the_screen_moved():
    other = cli_tree()
    other["children"][2]["identifier"] = "elsewhere"
    spoiled, index, step = with_reads("same-screen", "same_tree", "tree", {"root": other}, {"root": other})
    code, said = spoiled.judged()
    check(code == 1 and names(said, index, step, "root.children[2].identifier"), f"a tree that differs: {code} {said}")
    spoiled, _, _ = with_reads("same-screen", "same_tree", "tree", {"root": other}, None)
    code, said = spoiled.judged()
    check(code == 0, f"the tree read after the call is the tool's: {code} {said}")
    third = copy.deepcopy(other)
    third["children"][3]["identifier"] = "moved again"
    spoiled, _, _ = with_reads("same-screen", "same_tree", "tree", {"root": other}, {"root": third})
    code, said = spoiled.judged()
    check(code == 2 and "cannot judge" in said, f"a screen that moved is judged: {code} {said}")
    spoiled.out[id_of(0)] = error(id_of(0))
    code, said = spoiled.judged()
    check(code == 1 and "cannot judge" in said, f"a screen that moved hides a step that failed: {code} {said}")
    empty = {"rawType": "root", "children": []}
    spoiled, index, step = with_reads("same-screen", "same_tree", "tree", {"root": empty}, {"root": empty})
    spoiled.out[id_of(index)]["result"]["content"][0]["text"] = json.dumps(empty)
    code, said = spoiled.judged()
    check(code == 1 and names(said, index, step, "that is no screen"), f"two empty trees are the same: {code} {said}")


def the_count_is_held_to_both_ends():
    code, said = Session("android").judged(calls=16)
    check(code == 1 and "17 calls, and 16 were expected" in said, f"another count: {code} {said}")
    more = Session("android")
    more.more = [json.dumps({"jsonrpc": "2.0", "id": 99, "result": {"content": []}})]
    code, said = more.judged()
    check(code == 1 and "id 99" in said, f"an answer nobody asked for: {code} {said}")
    cut = Session("android")
    cut.more = ['{"jsonrpc": "2.0", "id"']
    code, said = cut.judged()
    check(code == 1 and "is not a message" in said, f"a line cut short: {code} {said}")
    empty = Session("android")
    empty.out, empty.looks = {}, []
    code, said = empty.judged()
    check(code == 1 and said.count("no answer") == 19, f"nothing answered at all: {code} {said}")
    gone = Session("android")
    gone.out[2]["result"]["tools"] = [t for t in gone.out[2]["result"]["tools"] if t["name"] != "smix_double_tap"]
    code, said = gone.judged()
    check(code == 1 and "does not offer smix_double_tap" in said, f"a tool not offered: {code} {said}")
    off = Session("android")
    off.out[id_of(0)]["result"]["content"][0]["text"] = json.dumps(
        [{"udid": CTX["device"], "usable": False, "why": "smix did not start it"}])
    code, said = off.judged()
    check(code == 1 and "smix did not start it" in said, f"a device that is not usable: {code} {said}")
    off.out[id_of(0)]["result"]["content"][0]["text"] = "[]"
    code, said = off.judged()
    check(code == 1 and "0 times" in said, f"a device that is not listed: {code} {said}")


def a_lease_another_process_took_is_let_go():
    after = {"ios": {"refused": True, "heldBy": {**HOLDER, "pid": 77}}, "android": {"refused": False, "heldBy": HOLDER}}
    spoiled, _, _ = with_reads("moves", "first_let_go", "both", None, after)
    code, said = spoiled.judged()
    check(code == 0, f"the first device under another holder: {code} {said}")


def a_port_is_let_go_only_when_it_refuses():
    check(_mcp_looks.port_said(0) == {"refused": False}, "an open port")
    check(_mcp_looks.port_said(errno.ECONNREFUSED) == {"refused": True}, "a port that refuses")
    for code in (errno.EAGAIN, errno.ETIMEDOUT, errno.EHOSTUNREACH):
        try:
            said = _mcp_looks.port_said(code)
        except OSError:
            said = None
        check(said is None, f"{errno.errorcode[code]} is a reading: {said}")


def a_window_that_comes_late_is_waited_for():
    late = ["app/.A", "app/.A", "null", "Splash Screen browser", "browser/.B", "other/.C"]
    windows = iter(late)
    looks = _mcp_looks.Looks({"device": "none"}, "none", "none")
    looks._adb = lambda *_: f"  mCurrentFocus=Window{{1 u0 {next(windows)}}}\n"
    check(looks.take("front:moved") == {"front": "app/.A"}, "the look before the call")
    check(looks.take("front:moved") == {"front": "browser/.B"}, "the first other window")
    check(looks.take("front") == {"front": "other/.C"}, "a plain look is one look")
    limit, _mcp_looks.FRONT_MOVES_S = _mcp_looks.FRONT_MOVES_S, 0
    looks._adb = lambda *_: "  mCurrentFocus=Window{1 u0 app/.A}\n"
    check([looks.take("front:moved") for _ in "ab"] == [{"front": "app/.A"}] * 2, "one that never moved")
    _mcp_looks.FRONT_MOVES_S = limit

check(set(CALLS) == set(SESSIONS), f"sessions not judged here: {set(SESSIONS) ^ set(CALLS)}")
looked = 0
for session in CALLS:
    a_session_and_each_way_it_goes_wrong(session)
    looked += a_look_that_was_not_made_is_no_pass(session)
every_check_can_go_red()
two_trees_are_the_same_or_the_screen_moved()
the_count_is_held_to_both_ends()
a_lease_another_process_took_is_let_go()
a_port_is_let_go_only_when_it_refuses()
a_window_that_comes_late_is_waited_for()
print(f"mcp-session-judge: {judged} checks over {len(CALLS)} sessions, {looked} looks left out, {fails} failed")
sys.exit(1 if fails else 0)
