#!/usr/bin/env python3
"""Hold what an MCP server answered against the session that was sent.

Reads <workdir>/out.jsonl and <workdir>/looks.jsonl, as
mcp-session-driver.py leaves them, and says of every step of the session what
it came to. A step is wrong when it answered an error, when it answered
something else than its table entry wants, when what the device says for
itself disagrees, and when it was not answered at all: no answer is not a
pass, and neither is a look that could not be made.

`--calls` is how many calls the caller knows the session to have. It is held
to the table and to the answers, so a step cannot leave the session unseen.

Usage:
  mcp-session-judge.py <session> <workdir> --calls N device=... port=... [name=value ...]
  mcp-session-judge.py moves <workdir> --calls 3 --readings device=... port=... ...

With `--readings` nothing is judged right or wrong: what was read is printed.

Exit: 0 every step is as wanted (or, with --readings, everything was read),
1 a step is not, 2 the screen changed between two reads that were to be the
same (or, with --readings, something was not read).
"""

import json
import os
import sys
from collections import Counter

from _mcp_looks import nodes
from _mcp_sessions import INITIALIZE, SESSIONS, TOOLS_LIST, filled, id_of


class ScreenMoved(Exception):
    """Two reads of one screen differ from each other, so neither can be held
    against a third."""


def text_of(reply):
    """What an answer says: its texts, or an error's message."""
    if "error" in reply:
        return str(reply["error"].get("message", reply["error"]))
    return "\n".join(c.get("text", "") for c in reply["result"].get("content", []))


def refused(reply):
    return "error" in reply or bool(reply["result"].get("isError"))


def wrong_answer(step, reply, ctx):
    """What is wrong with `reply` as the answer of `step`; None when nothing."""
    text = text_of(reply)
    if step.refused and not refused(reply):
        return f"was to be refused and answered: {text[:200]}"
    if not step.refused and refused(reply):
        return f"answered an error: {text[:600]}"
    for words in filled(step.says, ctx):
        if words not in text:
            return f"does not say {words!r}: {text[:300]}"
    if step.is_text is not None and text != step.is_text:
        return f"answered {text[:200]!r}, not {step.is_text!r}"
    if step.verified is not None:
        fields = reply["result"].get("structuredContent") or {}
        if fields.get("ok") is not True or fields.get("verified") is not step.verified:
            return f"was to say verified: {json.dumps(step.verified)} and says {json.dumps(fields)[:400]}"
    if step.lists:
        rows = [r for r in json.loads(reply["result"]["content"][0]["text"]) if r["udid"] == ctx["device"]]
        if len(rows) != 1:
            return f"lists {ctx['device']} {len(rows)} times"
        if rows[0].get("usable") is not True:
            return f"says {ctx['device']} is not usable: {rows[0].get('why')}"
    return None


# --- what the device says for itself, before and after a step -------------
# each takes (before, after, reply, ctx), the readings by look name


def one(readings):
    (read,) = readings.values()
    return read


def port_let_go(before, after, _reply, ctx):
    if one(before)["refused"]:
        return f"port {ctx['port']} was refused before the release, so nothing was let go"
    return None if one(after)["refused"] else f"port {ctx['port']} still takes a connection"


def keyboard_left(before, after, _reply, _ctx):
    if not one(before)["up"]:
        return "no keyboard was up before the call, so none was put away"
    return "the keyboard is still in the tree" if one(after)["up"] else None


def back_to_main(before, after, _reply, _ctx):
    was, now = one(before)["front"], one(after)["front"]
    if not str(was).endswith(".CodeActivity"):
        return f"{was} was in front before back, not the screen the tap opened"
    return None if str(now).endswith(".MainActivity") else f"{now} is in front after back"


def rows_moved_up(before, after, _reply, _ctx):
    was, now = one(before)["tops"], one(after)["tops"]
    both = sorted(set(was) & set(now))
    if not both:
        return f"no row is in both trees ({len(was)} before, {len(now)} after)"
    stayed = [r for r in both if now[r] >= was[r]]
    return f"{len(stayed)} of {len(both)} rows did not move up" if stayed else None


def a_whole_png(_before, after, _reply, _ctx):
    png = one(after)
    if png["signature"] and png["ended"] and png["bytes"] > 1000:
        return None
    return f"the file is no whole PNG: {png}"


def another_app_in_front(_before, after, _reply, ctx):
    front = one(after)["front"]
    if not front or front.startswith(ctx["bundle"] + "/"):
        return f"{front} is in front after the URL was opened"
    return None


def planted_file_gone(before, after, _reply, ctx):
    if not before["planted"]["there"]:
        return "the app had no file before the call, so none was cleared"
    if after["planted"]["there"]:
        return "the file the app had is still there"
    front = after["front"]["front"]
    return None if str(front).startswith(ctx["bundle"] + "/") else f"{front} is in front, not the app started again"


def container_file_gone(before, after, _reply, _ctx):
    if not one(before)["there"]:
        return "the app had not written its file before the call, so none was cleared"
    return "the file the app wrote is still in its container" if one(after)["there"] else None


def held(_before, after, _reply, ctx):
    if not (after["holder"]["heldBy"] or {}).get("pid"):
        return f"nobody holds {ctx['device']} while the server drives it"
    return f"port {ctx['port']} is refused while the server drives it" if after["port"]["refused"] else None


def given_back(before, _after, _reply, ctx):
    if before["holder"]["heldBy"]:
        return f"{ctx['device']} is still held: {before['holder']['heldBy']}"
    return None if before["port"]["refused"] else f"port {ctx['port']} still takes a connection"


def comparable(root):
    """The tree without what only the command line asks the runner for."""
    kept = {k: v for k, v in root.items() if k not in ("touchBounds", "children")}
    kept["children"] = [comparable(c) for c in root.get("children", [])]
    return kept


def differences(a, b, at="root"):
    if isinstance(a, dict) and isinstance(b, dict):
        for key in sorted(set(a) | set(b)):
            yield from differences(a.get(key), b.get(key), f"{at}.{key}")
    elif isinstance(a, list) and isinstance(b, list) and len(a) == len(b):
        for i, (x, y) in enumerate(zip(a, b)):
            yield from differences(x, y, f"{at}[{i}]")
    elif a != b:
        yield f"{at}: the tool says {json.dumps(a)[:80]}, the command line {json.dumps(b)[:80]}"


def same_tree(before, after, reply, _ctx):
    said = comparable(json.loads(text_of(reply)))
    was, now = comparable(one(before)["root"]), comparable(one(after)["root"])
    if len(list(nodes(said))) < 5:
        return "the tree has fewer than 5 nodes: that is no screen"
    if said in (was, now):
        return None
    if was != now:
        raise ScreenMoved("the command line read two different trees around the call")
    found = list(differences(said, was))
    return f"{len(found)} differences: " + "; ".join(found[:5])


def same_find(before, after, reply, _ctx):
    was, now = one(before)["exists"], one(after)["exists"]
    if was != now:
        raise ScreenMoved(f"the command line found it {was} and then {now}")
    said = text_of(reply)
    return None if said == json.dumps(was) else f"the tool says {said}, the command line {json.dumps(was)}"


CHECKS = {
    f.__name__: f
    for f in (
        port_let_go, keyboard_left, back_to_main, rows_moved_up, a_whole_png, another_app_in_front,
        planted_file_gone, container_file_gone, held, given_back, same_tree, same_find,
    )
}


# --- a whole session ------------------------------------------------------


def replies_of(path):
    """Every answer by its id, and the lines that are no message."""
    replies, broken = {}, []
    with open(path, encoding="utf-8") as lines:
        for n, line in enumerate(lines, 1):
            if not line.strip():
                continue
            try:
                msg = json.loads(line)
            except json.JSONDecodeError:
                broken.append(f"line {n} is not a message: {line[:80]!r}")
                continue
            if "method" not in msg and ("result" in msg or "error" in msg):
                replies.setdefault(msg.get("id"), []).append(msg)
    return replies, broken


def readings_of(path, msg_id):
    """What was read before and after a step, each by look name."""
    around = {"before": {}, "after": {}}
    with open(path, encoding="utf-8") as lines:
        for row in map(json.loads, lines):
            if row["id"] == msg_id:
                around[row["when"]][row["look"].partition(":")[0]] = row["read"]
    return around["before"], around["after"]


def not_read(step, before, after):
    """Why a look `step` needs is not there."""
    for name in (n.partition(":")[0] for n in step.looks):
        for when, readings in (("before", before), ("after", after)):
            if name not in readings:
                return f"{name} was not read {when} the call"
            why = readings[name].get("unread")
            # the file a screenshot goes to is not there before it
            if why and not (name == "png" and when == "before"):
                return f"{name} could not be read {when} the call: {why}"
    return None


def of_step(step, reply, looks, msg_id, ctx):
    wrong = wrong_answer(step, reply, ctx)
    if wrong or not step.looks:
        return wrong
    before, after = readings_of(looks, msg_id)
    wrong = not_read(step, before, after)
    if wrong or step.check is None:
        return wrong
    return CHECKS[step.check](before, after, reply, ctx)


def judge(session, work, calls, ctx):
    """A line for each step that is right, for each thing that is wrong, and
    for each step whose screen moved."""
    steps = SESSIONS[session]
    replies, wrong = replies_of(os.path.join(work, "out.jsonl"))
    looks = os.path.join(work, "looks.jsonl")
    right, moved = [], []
    if len(steps) != calls:
        wrong.append(f"the session has {len(steps)} calls, and {calls} were expected")
    for msg_id, name in ((INITIALIZE, "initialize"), (TOOLS_LIST, "tools/list")):
        if len(replies.get(msg_id, [])) != 1:
            wrong.append(f"{name}: no answer" if msg_id not in replies else f"{name}: answered more than once")
    for reply in replies.get(TOOLS_LIST, [])[:1]:
        offered = {t["name"] for t in reply.get("result", {}).get("tools", [])}
        missing = sorted({s.tool for s in steps} - offered)
        if missing:
            wrong.append(f"tools/list does not offer {', '.join(missing)}")
    for index, step in enumerate(steps):
        msg_id = id_of(index)
        name = f"step {index + 1}, {step.tool}"
        given = replies.get(msg_id, [])
        if len(given) != 1:
            wrong.append(f"{name}: no answer" if not given else f"{name}: answered {len(given)} times")
            continue
        try:
            said = of_step(step, given[0], looks, msg_id, ctx)
        except ScreenMoved as e:
            moved.append(f"{name}: {e}")
            continue
        if said:
            wrong.append(f"{name}: {said}")
        else:
            right.append(name)
    known = {INITIALIZE, TOOLS_LIST, *map(id_of, range(len(steps)))}
    wrong += [f"an answer to no call that was sent: id {i}" for i in replies if i not in known]
    return right, wrong, moved


def readings(session, work, ctx):
    """What was read after each call, one line each, and what was not read."""
    replies, missing = replies_of(os.path.join(work, "out.jsonl"))
    said = []
    for index, step in enumerate(SESSIONS[session]):
        name = f"after {step.tool}({filled(step.args, ctx).get('udid', '')})"
        given = replies.get(id_of(index), [])
        wrong = "no answer" if len(given) != 1 else wrong_answer(step, given[0], ctx)
        before, after = readings_of(os.path.join(work, "looks.jsonl"), id_of(index))
        wrong = wrong or not_read(step, before, after)
        if wrong:
            missing.append(f"{name}: {wrong}")
            continue
        for device, read in after["both"].items():
            holder = read["heldBy"]
            whose = f"pid {holder['pid']}, {holder['cmd']}" if holder else "nobody"
            runner = "gone (its port refuses)" if read["refused"] else "still answering its port"
            said.append(f"{name}: the {device} device's runner is {runner}; its lease is held by {whose}")
    return said, missing


def main(argv):
    if len(argv) < 4 or argv[0] not in SESSIONS or argv[2] != "--calls":
        print(__doc__, file=sys.stderr)
        return 2
    session, work, calls = argv[0], argv[1], int(argv[3])
    pairs = [a.partition("=") for a in argv[4:] if a != "--readings"]
    ctx = {"work": work, **{name: value for name, _, value in pairs}}
    if "--readings" in argv:
        said, missing = readings(session, work, ctx)
        print("\n".join(said + [f"NOT READ {m}" for m in missing]))
        return 2 if missing else 0
    right, wrong, moved = judge(session, work, calls, ctx)
    for line in right:
        print(f"  ok    {line}")
    for line in wrong:
        print(f"  WRONG {line}")
    for line in moved:
        print(f"  cannot judge {line}")
    tools = Counter(s.tool for s in SESSIONS[session])
    print(f"{session}: {len(right)} of {len(SESSIONS[session])} calls ({len(tools)} tools) are as wanted")
    return 1 if wrong else 2 if moved else 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
