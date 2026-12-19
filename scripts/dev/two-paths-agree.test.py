#!/usr/bin/env python3
"""Self-test for two-paths-agree, on payloads recorded from a real device.

Recorded rather than hand-written: the shapes here are what the two readers
actually produced on the fixture (screen coordinates, system bars, the
activity's content frame around the Compose root), and a hand-written
payload would encode what the author believed instead. 9.0.0 spent three
rounds on gate scanners whose fixtures were built differently from the
thing they scanned.
"""

import copy
import json
import pathlib
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
FIX = HERE / "fixtures" / "two-paths"
GATE = HERE / "two-paths-agree.py"

failures = []
checked = [0]


def run(a11y, semantics, *extra, tmp=None):
    a = tmp / "a.json"
    s = tmp / "s.json"
    a.write_text(json.dumps(a11y))
    s.write_text(json.dumps(semantics))
    r = subprocess.run(
        [sys.executable, str(GATE), "--a11y", str(a), "--semantics", str(s), *extra],
        capture_output=True, text=True,
    )
    return r.returncode, r.stdout + r.stderr


def load(name):
    return json.loads((FIX / name).read_text())


def check(label, cond, detail=""):
    checked[0] += 1
    if not cond:
        failures.append(f"{label}{': ' + detail if detail else ''}")


def find_tag(roots, tag):
    for r in roots:
        stack = [r]
        while stack:
            n = stack.pop()
            if n.get("testTag") == tag:
                return n
            stack.extend(n.get("children") or [])
    return None


def find_id(payload, ident):
    # The recorded payload is the wire's envelope, `{source, root}`.
    stack = [payload.get("root", payload)]
    while stack:
        n = stack.pop()
        if n.get("identifier") == ident:
            return n
        stack.extend(n.get("children") or [])
    return None


def main():
    import tempfile
    scratch = tempfile.TemporaryDirectory(prefix="smix-two-paths-agree-test-")
    tmp = pathlib.Path(scratch.name)

    base_a, base_s = load("base-a11y.json"), load("base-semantics.json")
    dlg_a, dlg_s = load("dialog-a11y.json"), load("dialog-semantics.json")

    # 1. The recorded base screen is what the gate was built to pass.
    rc, out = run(base_a, base_s, "--min-both", "16", tmp=tmp)
    check("base screen should reconcile", rc == 0, out.strip()[:160])

    # 1b. API 36 draws apps edge to edge: the app's Compose root covers the
    #     status bar, and the status bar's ids sit inside it by geometry
    #     while belonging to another window. They are not the subject.
    edge = copy.deepcopy(base_a)
    root = edge.get("root", edge)
    l, t, r, b = base_s[0]["bounds"]
    root["children"].append({
        "rawType": "android.widget.FrameLayout", "elementTypeRaw": 0,
        "enabled": True, "hasFocus": False, "selected": False, "visible": True,
        "bounds": {"x": l, "y": t, "w": r - l, "h": 60},
        "children": [{
            "identifier": "status_bar", "rawType": "android.widget.FrameLayout",
            "elementTypeRaw": 0, "enabled": True, "hasFocus": False,
            "selected": False, "visible": True,
            "bounds": {"x": l + 10, "y": t + 10, "w": 200, "h": 40},
        }],
    })
    rc, out = run(edge, base_s, "--min-both", "16", tmp=tmp)
    check("a status bar in its own window over the app's root should not count", rc == 0, out.strip()[:200])

    # 2. Take a tag away from the probe's side. The gate has to notice a
    #    node the accessibility path can see and the probe cannot — that
    #    direction is the probe being wrong, and it is the one that would
    #    otherwise pass by looking like "the probe sees more".
    holed = copy.deepcopy(base_s)
    node = find_tag(holed, "compose_submit")
    check("fixture should carry compose_submit", node is not None)
    if node:
        node["testTag"] = None
    rc, out = run(base_a, holed, "--min-both", "15", tmp=tmp)
    check("a tag missing from the probe should red", rc != 0, out.strip()[:160])
    check("and should name it", "compose_submit" in out, out.strip()[:160])

    # 3. The count is exact for a reason: a screen half of which stopped
    #    answering still has some tags on both sides.
    rc, out = run(base_a, base_s, "--min-both", "99", tmp=tmp)
    check("a too-low match count should red", rc != 0, out.strip()[:160])

    # 4. An empty screen must not reconcile perfectly with another empty
    #    screen. This is the check that stops the whole gate passing when
    #    one of the two readers has silently returned nothing.
    rc, out = run({"children": []}, [], tmp=tmp)
    check("two empty trees must not agree", rc != 0, out.strip()[:160])

    # 5. The rule list is empty today. Proving differences must therefore
    #    not become vacuous — it still has to require real agreement.
    rc, out = run({"children": []}, [], "--prove-differences-exhibited", tmp=tmp)
    check("prove-mode on nothing must still red", rc != 0, out.strip()[:160])

    # 6. The recorded dialog state: this is the defect, stated. The
    #    accessibility path sees none of the app; the probe sees all of it.
    rc, out = run(dlg_a, dlg_s, "--superset-only", tmp=tmp)
    check("probe should be a superset with the dialog open", rc == 0, out.strip()[:160])
    check(
        "and should say how much more it saw",
        "more" in out,
        out.strip()[:160],
    )
    rc, out = run(dlg_a, dlg_s, "--min-both", "16", tmp=tmp)
    check(
        "reconciliation must NOT pass with the dialog open — that state is "
        "the defect, not an agreed difference",
        rc != 0,
        out.strip()[:160],
    )

    # 6b. A tag the probe sees and the accessibility path does not, on a
    #     screen where they otherwise agree, and with no rule to excuse it.
    #     The rule list is empty today, so this is the check that says so
    #     out loud instead of passing.
    extra = copy.deepcopy(base_s)
    holder = find_tag(extra, "compose_submit")
    if holder:
        holder["children"] = (holder.get("children") or []) + [{
            "id": 9901, "testTag": "invented_by_the_test",
            "bounds": holder["bounds"], "focused": False, "enabled": True,
            "actions": [], "children": [],
        }]
    rc, out = run(base_a, extra, "--min-both", "16", tmp=tmp)
    check("an unexplained semantics-only tag should red", rc != 0, out.strip()[:160])
    check("and should name it", "invented_by_the_test" in out, out.strip()[:160])

    # 6c. The geometric scoping has to be checkable too. If a root's
    #     rectangle covered the whole device, every system id would fall
    #     "inside a Compose root" and the scoping would be excusing by
    #     accident. Nothing on a real screen exercises that, so it is done
    #     here.
    huge = copy.deepcopy(base_s)
    for r in huge:
        r["bounds"] = [-1, -1, 100000, 100000]
    rc, out = run(base_a, huge, "--min-both", "16", tmp=tmp)
    check(
        "a root rectangle covering the device should red the scoping",
        rc != 0 and "not what they claim" in out,
        out.strip()[:200],
    )

    # 7. The superset half must bite when the probe really does miss
    #    something that the accessibility path found inside a Compose root.
    holed2 = copy.deepcopy(base_s)
    n2 = find_tag(holed2, "compose_input")
    if n2:
        n2["testTag"] = None
    rc, out = run(base_a, holed2, "--superset-only", tmp=tmp)
    check("superset should red when the probe drops a node", rc != 0, out.strip()[:160])
    check("superset should name the dropped node", "compose_input" in out, out.strip()[:160])

    # 7b. Where a thing is, not just whether it is named. The second half
    #     of what a consumer reported was entirely positional: a row named
    #     by both readers, in two different places, and the tap went to the
    #     probe's one.
    moved = copy.deepcopy(base_s)
    m = find_tag(moved, "compose_submit")
    check("fixture should carry compose_submit for the move", m is not None)
    if m:
        b = m["bounds"]
        m["bounds"] = [b[0], b[1] + 400, b[2], b[3] + 400]
    rc, out = run(base_a, moved, "--min-both", "16", tmp=tmp)
    check("a node in two places should red", rc != 0, out.strip()[:200])
    check("and should print both rectangles", "is in two places" in out, out.strip()[:200])

    # 7b2. A chart's bar scrolled off the screen: the accessibility side
    #      gives its whole rectangle, the probe says none of it shows. The
    #      same place is agreement, another place is not, and a probe that
    #      calls a node on the screen hidden is still wrong.
    def with_bar(a11y_y, probe_y):
        a, s = copy.deepcopy(base_a), copy.deepcopy(base_s)
        find_id(a, "compose_submit").setdefault("children", []).append({
            "identifier": "bar-3", "rawType": "android.view.View",
            "elementTypeRaw": 0, "enabled": True, "hasFocus": False,
            "selected": False, "visible": True,
            "bounds": {"x": 0, "y": a11y_y, "w": 500, "h": 100},
        })
        find_tag(s, "compose_submit").setdefault("children", []).append({
            "id": -1, "resourceId": "bar-3", "bounds": [0, probe_y, 500, probe_y + 100],
            "visibleBounds": [0, probe_y, 0, probe_y], "focused": False,
            "enabled": True, "visible": False, "actions": [], "children": [],
        })
        return run(a, s, "--min-both", "17", tmp=tmp)
    rc, out = with_bar(9000, 9000)
    check("a bar both readers put off the screen should agree", rc == 0, out.strip()[:200])
    rc, out = with_bar(9000, 9500)
    check("a bar put off the screen in two places should red", rc != 0 and "`bar-3` is in two places" in out, out.strip()[:200])
    rc, out = with_bar(600, 600)
    check("a bar on the screen the probe calls hidden should red", rc != 0 and "`bar-3` is in two places" in out, out.strip()[:200])

    # 7c. The two readers report different rectangles for a good reason —
    #     accessibility gets Compose's touch target, padded to 48dp, and
    #     semantics gets the visual box. Measured on these very payloads:
    #     compose_open_dialog is 132px tall to one and 110px to the other.
    #     A gate that reds on that would be turned off within a week.
    padded = copy.deepcopy(base_a)
    def pad(n):
        if n.get("identifier") == "compose_submit":
            n["bounds"] = {"x": n["bounds"]["x"] - 10, "y": n["bounds"]["y"] - 20,
                           "w": n["bounds"]["w"] + 20, "h": n["bounds"]["h"] + 40}
        for c in n.get("children") or []:
            pad(c)
    pad(padded["root"])
    rc, out = run(padded, base_s, "--min-both", "16", tmp=tmp)
    check("a padded touch target must not red", rc == 0, out.strip()[:200])

    # 7d. The comparison must not be over an empty set: two readers naming
    #     disjoint things would otherwise "agree" about every one of the
    #     nothing they share.
    rc, out = run(base_a, base_s, "--min-both", "16",
                  "--min-bounds-compared", "99", tmp=tmp)
    check("comparing too few rectangles should red", rc != 0, out.strip()[:200])

    # 7e. A View that Compose hosts names itself with a resource id, not a
    #     testTag. Reading only testTags is how the probe's own blindness
    #     to hosted Views stayed invisible to this gate for two majors.
    hosted = copy.deepcopy(base_s)
    h = find_tag(hosted, "compose_submit")
    if h:
        h["children"] = (h.get("children") or []) + [{
            "id": 9902, "resourceId": "btn_hosted_by_the_test",
            "bounds": h["bounds"], "focused": False, "enabled": True,
            "visible": True, "actions": [], "children": [],
        }]
    rc, out = run(base_a, hosted, "--min-both", "16", tmp=tmp)
    check(
        "a hosted View's resource id should be read on the semantics side",
        "btn_hosted_by_the_test" in out,
        "the gate did not mention it at all, so it never saw the id: "
        + out.strip()[:160],
    )

    # 7f. Focus and enablement, not only presence and place. The probe's
    #     View walk wrote `focused = false` as a constant and passed this
    #     gate, while every `inputText` after a `tapOn` on a View field
    #     found nothing focused.
    fa, fs = copy.deepcopy(base_a), copy.deepcopy(base_s)
    an, sn = find_id(fa, "compose_input"), find_tag(fs, "compose_input")
    check("fixtures should carry compose_input on both sides", an is not None and sn is not None)
    if an is not None and sn is not None:
        an["hasFocus"], sn["focused"] = True, False
    rc, out = run(fa, fs, "--min-both", "16", tmp=tmp)
    check("the readers disagreeing about focus should red", rc != 0, out.strip()[:200])
    check("and should name the node and what", "compose_input" in out and "focus" in out,
          out.strip()[:200])

    # 7g. The presence half: a field tapped to take focus that neither
    #     reader calls focused is "agreement" over nothing.
    rc, out = run(base_a, base_s, "--min-both", "16", "--focus", "compose_input", tmp=tmp)
    check("a focused field nobody reports should red", rc != 0, out.strip()[:200])
    check("and should say it was tapped for focus", "tapped to take focus" in out,
          out.strip()[:200])

    # 7h. And when both readers do report it, the same run is green.
    if an is not None and sn is not None:
        sn["focused"] = True
    rc, out = run(fa, fs, "--min-both", "16", "--focus", "compose_input", tmp=tmp)
    check("both readers reporting the focus should pass", rc == 0, out.strip()[:200])

    # 8. The fixtures are recorded, and recorded fixtures go stale in
    #    silence: this suite stayed green for a whole checkpoint while the
    #    gate was blind to the live wire, because the payloads it was
    #    recorded from pre-dated the envelope `smix tree --json` grew. So
    #    the shape is asserted, both ways.
    check(
        "the recorded a11y payload should be in the envelope the wire "
        "actually emits — re-record it if the wire changed",
        "source" in load("base-a11y.json"),
        "base-a11y.json has no `source`, so it is older than the wire",
    )
    rc, out = run({"nothing": "resembling a tree"}, base_s, tmp=tmp)
    check(
        "a payload that is not a tree should red, and say so",
        rc != 0 and "not a tree" in out,
        out.strip()[:180],
    )

    if failures:
        print("two-paths-agree.test: FAIL")
        for f in failures:
            print(f"  - {f}")
        return 1
    print(f"two-paths-agree.test: clean — {checked[0]} assertions over 4 recorded payloads")
    return 0


if __name__ == "__main__":
    sys.exit(main())
