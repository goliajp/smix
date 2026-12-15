"""Stand-ins for scripts/dev/read-back-measure-ios.test.py: a pretend fixture
on a pretend simulator, kept as one JSON state that the stand-in `smix`,
`xcrun` and `smix-mcp` and the test's pretend runner all read and write.

`scenario` in the state picks how the pretend device answers: `device`
answers as a simulator would, the others each take away what one control
needs to read the other outcome.
"""

import json
import os

STATE0 = {
    "scenario": "device", "screen": "main", "delay": 0, "asks": 0, "answer": "unanswered",
    "keyboard": False, "focused": None, "fields": {}, "running": False, "page": "",
    "orientation": "portrait", "pushed": [], "hides": 0,
    "settings": {"appearance": "light", "hardware-keyboard": False, "text-size": "large"},
}

FIELDS = {"main": ["fixture-input"], "-live": ["live-input", "live-password"],
          "-uikit-signin-taps-away": ["uks_email"], "-hardware-keys": ["hk_field"],
          "-rewriting": ["rw-upper", "rw-delayed"]}
LABELS = {"-live": "live-keyboard", "-uikit-signin-taps-away": "uks_keyboard", "-hardware-keys": "hk_keyboard"}


def node(ident, label="", value=None, box=(0, 0, 10, 10), children=()):
    x, y, w, h = box
    return {"identifier": ident, "label": label, "value": value, "children": list(children),
            "bounds": {"x": x, "y": y, "w": w, "h": h}}


def tree_of(s: dict) -> dict:
    kids = [node(f, value=s["fields"].get(f)) for f in FIELDS.get(s["screen"], [])]
    if s["screen"] == "main":
        if not (s["keyboard"] and s["scenario"] == "count-under-keyboard-unread"):
            kids.append(node("fixture-ask-count", f"asks {s['asks']} {s['answer']}"))
        kids += [node("fixture-ask-notifications", "Ask notifications", box=(20, 700, 100, 40))]
    if s["screen"] in LABELS:
        kids.append(node(LABELS[s["screen"]], "keyboard shown" if s["keyboard"] else "keyboard hidden"))
    if s["screen"] == "-rewriting":
        kids.append(node("rw-delay", f"delay {s['delay']} ms"))
    if s["keyboard"]:
        keyboard = dict(node("", box=(0, 600, 400, 300)), rawType="keyboard")
        kids.append(node("", box=(0, 500, 400, 400), children=[keyboard]))
    return {"root": node("app", box=(0, 0, 400, 900), children=kids)}


PRELUDE = """#!/usr/bin/env python3
import json, os, sys
HOME = os.environ["HOME_OF_STAND_INS"]
sys.path.insert(0, os.environ["STAND_INS_DIR"])
from read_back_measure_ios_stand_ins import *
def load():
    return json.load(open(os.path.join(HOME, "state.json")))
def save(s):
    p = os.path.join(HOME, "state.json.new")
    json.dump(s, open(p, "w"))
    os.replace(p, os.path.join(HOME, "state.json"))
def logged(name):
    with open(os.path.join(HOME, name + "-calls"), "a") as f:
        f.write(" ".join(sys.argv[1:]) + "\\n")
"""

# a call whose first two words match a line of <home>/mute does not answer: nothing on stdout
MUTED = """
import fnmatch
def muted(words):
    p = os.path.join(HOME, "mute")
    return os.path.exists(p) and any(fnmatch.fnmatch(words, m) for m in open(p).read().splitlines() if m)
"""

SMIX = PRELUDE + MUTED + """
logged("smix")
a = [w for w in sys.argv[1:] if w != "--json"]
if muted(" ".join(a[:2])):
    print("stand-in: %s does not answer" % " ".join(a[:2]), file=sys.stderr)
    sys.exit(1)
s = load()
verb = " ".join(a[:2])
out = {"ok": True, "verified": True}
rc = 0
def arg(name):
    return a[a.index(name) + 1]
if verb == "sim launch":
    rest = a[a.index("--") + 1:] if "--" in a else []
    s.update(screen=next((w for w in rest if w in FIELDS), "main"), asks=0, answer="unanswered",
             keyboard=False, focused=None, running=True, page="",
             delay=int(rest[rest.index("-rewriting-delay-ms") + 1]) if "-rewriting-delay-ms" in rest else 0,
             fields={"rw-delayed": "" if "-rewriting-empty" in rest else "zq-held"})
elif verb == "sim terminate":
    s["running"] = s["running"] and s["scenario"] == "sticky"
elif a[0] == "tree":
    out = tree_of(s)
elif a[0] == "tap":
    target = a[1][3:]
    if target == "fixture-ask-notifications":
        if not s["keyboard"] and s["scenario"] != "uncounted":
            s["asks"] += 1
            s["answer"] = "denied"
    elif target in ("rotating-enter", "portrait-enter"):
        s["page"] = "turns" if target == "rotating-enter" else "portrait-only"
    else:
        s.update(keyboard=True, focused=target)
    if "--json" not in sys.argv:
        print("tapped id:%s (aimed inside %s)" % (target, target))
        out = None
elif a[0] == "fill":
    f, text = a[1][3:], arg("--text")
    s.update(keyboard=True, focused=f)
    was = s["fields"].get(f)
    s["fields"][f] = text.upper() if f == "rw-upper" else text
    late = f == "rw-delayed" and (s["delay"] >= 200 or (was != "" and s["scenario"] == "late"))
    if f == "rw-upper" or late:
        out = {"ok": True, "verified": False, "why": "the field did not read the same at two looks in a row"}
elif a[0] == "hide-keyboard":
    if s["focused"] == "hk_field":
        out, rc = {"ok": False}, 1
    else:
        if s["scenario"] == "hide-late":
            open(os.path.join(HOME, "late-focus"), "w").write(s["focused"])
        # the focus back before the first read after the answer, which claims it went or does not
        s.update(keyboard=False, focused=s["focused"] if s["scenario"].startswith("focus-back") else None)
        out["verified"] = s["scenario"] != "focus-back-unclaimed"
    s["hides"] += 1
elif verb == "sim orientation":
    s["orientation"] = a[2]
    out["after"] = {"orientation": a[2]}
elif verb == "sim settings":
    for kv in a[2:]:
        if "=" in kv:
            k, v = kv.split("=", 1)
            s["settings"][k] = {"on": True, "off": False}.get(v, v)
    out["settings"] = s["settings"]
elif verb == "sim push":
    s["pushed"].append(json.load(open(arg("--payload")))["aps"]["alert"]["title"])
elif verb == "sim notification":
    out = [{"title": t} for t in s["pushed"]]
elif a[0] == "press-key":
    if a[1] == "tab":
        s["focused"] = "live-password"
    else:
        out["verified"] = False
elif a[0] == "system-popups":
    out = {"popups": []}
elif verb == "lease status":
    # the row `runner up` writes for its runner, with the log it writes to
    row = {"kind": "runner", "port": int(os.environ["RUNNER_PORT"]),
           "log": os.path.join(os.environ["HOME_OF_STAND_INS"], ".smix", "runner", "runner-%s.log" % arg("--device"))}
    if s["scenario"] == "no-ledger-log":
        del row["log"]
    out = {"device": arg("--device"), "lease": {"resources": [row]}}
save(s)
if out is not None:
    print(json.dumps(out, indent=1))
sys.exit(rc)
"""

XCRUN = PRELUDE + """
logged("xcrun")
# a simulator whose launchd cannot be asked
silent = os.path.join(HOME, "silent")
if os.path.exists(silent) and "launchctl" in open(silent).read().split():
    sys.exit(149)
# a launchd read that fails once: <home>/launchctl-fails-after holds how many reads pass before it
blip = os.path.join(HOME, "launchctl-fails-after")
if os.path.exists(blip) and "launchctl" in sys.argv:
    left = int(open(blip).read())
    if left == 0:
        os.remove(blip)
        sys.exit(149)
    open(blip, "w").write(str(left - 1))
if sys.argv[1:3] == ["simctl", "spawn"] and load()["running"]:
    print("4242\\t0\\tUIKitApplication:jp.golia.smix.fixture[a1b2][rb-legacy]")
"""

ADB = PRELUDE + """
logged("adb")
"""

MCP = PRELUDE + MUTED + """
for line in sys.stdin:
    msg = json.loads(line)
    if "id" not in msg:
        continue
    result = {}
    # a muted server ends without an answer, as a server that crashed does
    if msg["method"] == "tools/call" and muted("mcp"):
        sys.exit(1)
    if msg["method"] == "tools/call":
        s = load()
        # an app that is gone again before the first read after the answer
        s["running"] = not s["scenario"].startswith("app-gone")
        save(s)
        # `launchctl-blip-<n>`: the launchd read after <n> reads of this round fails once
        if s["scenario"].startswith("launchctl-blip-"):
            open(os.path.join(HOME, "launchctl-fails-after"), "w").write(s["scenario"][-1])
        verified = "false" if s["scenario"] == "app-gone-unclaimed" else "true"
        result = {"content": [{"type": "text", "text": "launched: jp.golia.smix.fixture\\nverified: " + verified}]}
    print(json.dumps({"jsonrpc": "2.0", "id": msg["id"], "result": result}), flush=True)
"""
