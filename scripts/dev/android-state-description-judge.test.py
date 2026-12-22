#!/usr/bin/env python3
"""The judge of the state-words screen passes that screen and no other.

A run that went right is written out as the script leaves it, then one thing is
made wrong at a time, on each of the two ways the app is read.
"""

import copy
import json
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
JUDGE = os.path.join(HERE, "android-state-description-judge.py")
SCRATCH = tempfile.TemporaryDirectory(prefix="smix-state-words-judge-")
ROADS = {"probe": "semantics", "a11y": "a11y"}
ANSWERS = ("tree", "state", "tap", "fill", "filled", "row", "last")

fails = judged = 0


def check(ok, what):
    global fails, judged
    judged += 1
    if not ok:
        fails += 1
        print(f"  FAIL {what}")


def el(identifier=None, **said):
    return {"rawType": "View", "bounds": {"x": 0, "y": 0, "w": 9, "h": 9}, "children": [],
            **({"identifier": identifier} if identifier else {}), **said}


def screen(source, typed=""):
    root = el(children=[
        el("words_ctoggle", text="toggle"),
        el("words_chalf", text="progress", value="half"),
        el(text="Wi-Fi", value="On"),
        # empty through the probe, absent through accessibility
        el("words_coff", **({"value": ""} if source == "semantics" else {})),
        el("words_switch", text="switch", value="ON"),
        el("words_check", text="check", value="not checked"),
        el("words_steps", text="steps", value="3 of 5"),
        el("words_field"),
        el("words_field_no_input"),
        el("words_form", children=[el("words_form_pick", text="Japan"), el("words_form_field", text=typed)]),
    ])
    return {"ok": True, "source": source, "root": root}


def right():
    refusal = ("fill: tapping text: \"Wi-Fi\" did not put the keyboard focus inside what it matched: the focus was in "
               "words_form_field. Nothing was typed")
    return {road: {
        "tree": (0, screen(source)),
        "state": (0, {"ok": True, "exists": True}),
        "tap": (0, {"ok": True, "verified": True}),
        "fill": (0, {"ok": True, "verified": True}),
        "filled": (0, screen(source, "Osaka")),
        "row": (1, {"ok": False, "code": "ELEMENT_NOT_FOUND", "message": refusal}),
        "last": (0, screen(source, "Osaka")),
    } for road, source in ROADS.items()}


def judge(run):
    work = tempfile.mkdtemp(dir=SCRATCH.name)
    for road, answers in run.items():
        os.makedirs(os.path.join(work, road))
        for name, (code, said) in answers.items():
            with open(os.path.join(work, road, name + ".json"), "w") as f:
                f.write(said if isinstance(said, str) else json.dumps(said))
            with open(os.path.join(work, road, name + ".rc"), "w") as f:
                f.write(str(code))
    ran = subprocess.run([sys.executable, JUDGE, work], capture_output=True, text=True)
    return ran.returncode, ran.stdout + ran.stderr


def wrong(said, road, why):
    return any(ln.startswith(f"  WRONG {road}: ") and why in ln for ln in said.splitlines())


def element(run, road, tree, identifier, key="identifier"):
    def walk(n):
        yield n
        for c in n["children"]:
            yield from walk(c)
    return next(n for n in walk(run[road][tree][1]["root"]) if n.get(key) == identifier)


code, said = judge(right())
check(code == 0 and "10 of 10 rules held" in said, f"all right: {code} {said}")
check('words_switch: probe "ON", a11y "ON"' in said, f"the system's words are not printed: {said}")

for road in ROADS:
    for name in ANSWERS:
        run = right()
        del run[road][name]
        code, said = judge(run)
        check(code == 1 and wrong(said, road, f"{name} was not answered"), f"{road}: {name} missing: {code} {said}")
        run = right()
        run[road][name] = (0, "")
        code, said = judge(run)
        check(code == 1 and wrong(said, road, f"{name} was not answered"), f"{road}: {name} empty: {code} {said}")
    for name in ("tree", "filled", "last"):
        run = right()
        run[road][name][1]["source"] = "a11y" if road == "probe" else "semantics"
        code, said = judge(run)
        check(code == 1 and wrong(said, road, f"{name} was read through"), f"{road}: {name} by the other way: {said}")
        run = right()
        run[road][name] = (1, {"ok": False, "message": "no runner"})
        code, said = judge(run)
        check(code == 1 and wrong(said, road, f"{name} exited 1"), f"{road}: {name} failed: {said}")
    for name, says in (("state", "was not found"), ("tap", "is not verified"), ("fill", "is not verified")):
        run = right()
        run[road][name] = (1, {"ok": False, "message": "ELEMENT_NOT_FOUND"})
        code, said = judge(run)
        check(code == 1 and wrong(said, road, says), f"{road}: {name} failed: {said}")
    for name, key in (("state", "exists"), ("tap", "verified"), ("fill", "verified")):
        run = right()
        run[road][name][1][key] = False
        code, said = judge(run)
        check(code == 1, f"{road}: {name} with {key} false: {said}")
    # what each element of the screen may not say
    for ident, value, why in (
        ("words_steps", None, "words_steps says '3 of 5' and its value is None"),
        ("words_chalf", "progress", "words_chalf says 'half'"),
        ("words_field", "half", "words_field is an empty field"),
        ("words_field_no_input", "closed", "words_field_no_input is an empty field"),
        ("words_coff", "Empty", "words_coff is an empty field"),
    ):
        run = right()
        element(run, road, "tree", ident)["value"] = value
        code, said = judge(run)
        check(code == 1 and wrong(said, road, why), f"{road}: {ident} {value}: {said}")
        run = right()
        element(run, road, "tree", ident)["identifier"] = "gone"
        code, said = judge(run)
        check(code == 1 and wrong(said, road, f"0 elements have the identifier {ident!r}"), f"{road}: no {ident}: {said}")
    run = right()
    del element(run, road, "tree", "Wi-Fi", "text")["value"]
    code, said = judge(run)
    check(code == 1 and wrong(said, road, "the Wi-Fi row says 'On'"), f"{road}: the row without its state: {said}")
    for tree in ("filled", "last"):
        for ident, text in (("words_form_field", "x"), ("words_form_pick", "Osaka")):
            run = right()
            element(run, road, tree, ident)["text"] = text
            code, said = judge(run)
            check(code == 1 and wrong(said, road, f"{ident} reads {text!r}"), f"{road}: {tree} {ident}: {said}")
    run = right()
    run[road]["row"] = (0, {"ok": True, "verified": True})
    code, said = judge(run)
    check(code == 1 and wrong(said, road, "was carried out"), f"{road}: the row filled: {said}")
    run = right()
    run[road]["row"][1]["message"] = "did not put the keyboard focus in it: what was tapped is not in the runner's view"
    code, said = judge(run)
    check(code == 1 and wrong(said, road, "does not say the row was matched"), f"{road}: the row not seen: {said}")

run = right()
element(run, "a11y", "tree", "words_switch")["value"] = "On"
code, said = judge(run)
check(code == 1 and "words_switch says" in said and "the two ways differ" in said, f"two words for one switch: {said}")
run = copy.deepcopy(right())
element(run, "a11y", "tree", "words_ctoggle")["value"] = "Not checked"
code, said = judge(run)
check(code == 0 and 'words_ctoggle: probe null, a11y "Not checked"' in said, f"what only accessibility says: {code} {said}")
code, said = judge({})
check(code == 1 and "0 of 10 rules held" in said, f"nothing was read: {code} {said}")

print(f"android-state-description-judge: {judged} checks, {fails} failed")
sys.exit(1 if fails else 0)
