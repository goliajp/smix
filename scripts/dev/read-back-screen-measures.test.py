#!/usr/bin/env python3
"""The measurements that act on a screen (hide-textview, covered-sibling,
launch-behind-a-tree, fold-and-turn) against stand-in `smix`, `curl`, `adb`
and `xcrun`. No device."""

import importlib.util
import os
import sys
import tempfile
import time
import unittest
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "lib"))
from read_back_measure_world import drive  # noqa: E402

APP = "example.fixture"
# by path, so that a stand-in that is not there is not looked for on this machine
ENV = {"APP": APP, "DEVICE": "U", "AVD": "sim-test", "ADB": "{world}/adb"}

HIDE = r'''
if me == "xcrun":
    end("0") if fault != "minimized" else end("1")
if me == "curl":
    http({"focusRead": fault != "focus-unread", "focused": {"identifier": "another_field" if fault == "another-focus" else "long_area"} if st.get("up") else None})
if verb == "sim launch":
    st.update(up=False, rounds=st.get("rounds", 0) + 1)
if args[0] == "tap":
    st["up"] = fault != "minimized"
if args[0] == "tree":
    area = node("long_area", "words", 52, (10, 200, 80, 100))
    inside = node("scroll", "", 46, (0, 100, 100, 300)) if fault == "drag-failed" else node("box", "", 1, (0, 100, 100, 300))
    inside["children"] = [area]
    kids = [inside, node("row", "", 46, (0, 50, 100, 40))]
    kids += [node("keyboard", "", 19, (0, 500, 100, 200))] if st.get("up") else [node("keyboard", "", 19, (0, 900, 100, 200))]
    end({} if fault == "tree-gone" and st.get("hid") else {**node("app", "", 2, (0, 0, 100, 800)), "children": kids})
if args[0] == "hide-keyboard":
    st["hid"] = True
    said = {"": "tried tap_blank, return_key; focus: long_area", "drag-failed": "tried tap_blank, drag; focus: long_area", "nothing-found": "tried tap_blank; focus: nothing reports keyboard focus",
            "no-focus-named": "timed out"}.get(fault, "tried tap_blank; focus: nothing reports keyboard focus")
    if fault == "text-changed":
        st["up"] = False
        end({"ok": False, "error": "keyboard_text_changed", "saw": "after the Return key the text of long_area is another one, and the keyboard is gone; focus: long_area"}, 1)
    if fault == "goes-away" or fault == "differs" and st["rounds"] == 2:
        st["up"] = False
        end({"ok": True, "saw": "dismissed by tap_blank"})
    end({"ok": False, "error": "keyboard_did_not_close", "saw": said}, 1)
end({"ok": True})
'''


def hide(fault="", mode="before", rounds=2, **env):
    return drive("read-back-measure-hide-textview.py", HIDE, ("smix", "curl", "xcrun"), (mode,), "rounds.jsonl", fault, **ENV, HIDE_TEXTVIEW_ROUNDS=str(rounds), **env)


# FAULT: the step's own name makes that touch come out the other way; refused-counts, refused-otherwise, silent
COVERED = r'''
if me == "adb":
    if args[2:] == ["emu", "avd", "name"]:
        end(os.environ["AVD"] + "\nOK")
    st.update(on=args[-1].rsplit("/", 1)[1], c=0, s=0, cover=True, card=0, over=0)
    end("Status: ok")
if me == "curl":
    http({"source": "accessibility", "root": {**node("compose_root"), "children": [node("a", drawingOrder=2), node("b")]}})
if args[0] == "tree":
    if fault == "silent":
        end(rc=1)
    if st["on"] == ".SiblingActivity":
        kids = [node("x:id/sibling_covered_count", "covered %d" % st["c"]), node("x:id/sibling_shaded_count", "shaded %d" % st["s"])] + ([node("x:id/sibling_cover")] if st["cover"] else [])
    else:
        kids = [node("x:id/interop_card_count", "card %d overlay %d" % (st["card"], st["over"]))]
    end({"root": {**node("root"), "children": kids}})
if verb == "sim screenshot":
    end({"ok": False, "message": "no window of its own"}, 1)
what, aim = args[0], args[1]
if what == "run":
    said = open(args[1]).read()
    what, aim = "double", "id:" + said.split("{ id: ")[1].split(" }")[0]
name = {"tap": "tap", "double": "double-tap", "long-press": "long-press"}[what]
step = {"id:sibling_covered": ("covered-" if st["cover"] else "uncovered-") + name, "id:sibling_shaded": "shaded-tap", "id:sibling_uncover": "uncover",
        "id:interop_overlay": "overlay-tap", "id:fixture_interop_player": "player-tap"}[aim]
if step.startswith("covered-"):
    if fault == step:
        end({"ok": True})
    if fault == "refused-counts":
        st["c"] += 1
    end({"ok": False, "code": "TIMEOUT" if fault == "refused-otherwise" else "NOT_VISIBLE"}, 1)
if fault == step:
    end({"ok": True})
if step == "uncover":
    st["cover"] = False
key = {"uncovered-tap": "c", "shaded-tap": "s", "overlay-tap": "over", "player-tap": "card"}.get(step)
if key:
    st[key] += 1
end({"ok": True})
'''
STEPS = ("covered-tap", "covered-double-tap", "covered-long-press", "shaded-tap", "uncover", "uncovered-tap", "overlay-tap", "player-tap")


def covered(fault="", **env):
    return drive("read-back-covered-sibling.py", COVERED, ("smix", "curl", "adb"), (), "steps.jsonl", fault, **ENV, COVERED_SEEN_S="1", **env)


# the runner answers one request at a time. A launch that finds it busy with a tree ends well and unread, in the product's words:
# under `at-bound` the runner's own at its bound, under `not-reached` the host's. By the order of the requests, not by a time
LAUNCH = r'''
import subprocess
let_go()
def turn():
    f = open(home + "/runner", "a")
    fcntl.flock(f, fcntl.LOCK_EX)
    return f
if me == "curl":
    if fault == "no-trees":
        time.sleep(0.2)
        sys.exit(7)
    f = turn()
    open(home + "/holding", "w").close()
    time.sleep(0.2)
    http({"root": node("app")})
if fault == "launch-fails":
    end({"ok": False}, 1)
unread = {"at-bound": "XCUITest did not say within the runner's 7 s whether the app is in front: another request held it", "not-reached": "the runner was not answered: timed out"}.get(fault)
behind = unread and os.path.exists(home + "/quiet")
if behind:  # the launch comes while a tree is being made, however slow this machine
    if os.path.exists(home + "/holding"):
        os.remove(home + "/holding")
    while not os.path.exists(home + "/holding"):
        time.sleep(0.02)
open(home + "/quiet", "w").close()
f = turn()
end({"ok": True, "timing": {"steps": [{"summary": "launchApp x", "verified": not behind, "readOutcome": "unread" if behind else "matched", "why": unread if behind else None}]}})
'''
RUNNER_LOG = """    t =     0.00s Start Test at 2026-12-23 23:14:08.856
    t =     1.00s Find the Application 'x'
    t =    65.20s Get all elements
    t =    65.30s Tear Down
    t =     0.00s Set Up
"""


def launch(fault="", rounds=0):
    rounds = rounds or (2 if fault in ("at-bound", "not-reached") else 4)
    with tempfile.TemporaryDirectory() as d:
        with open(f"{d}/runner.log", "w") as f:
            f.write(RUNNER_LOG)
        return drive("read-back-measure-launch-behind-a-tree.py", LAUNCH, ("smix", "curl"), (), "launches.jsonl", fault, **ENV,
                     LAUNCH_TREE_ROUNDS=str(rounds), RUNNER_LOG=f"{d}/runner.log")


FOLD = r'''
st.setdefault("open", False)
st.setdefault("faces", "portrait")
if me == "xcrun":
    if fault == "devicectl-silent":
        end(rc=1)
    lit = st["open"] != (fault == "wrong-panel" and st.get("asked", 0) > 0)
    said = {"displays": [{"displayId": 1, "primary": True, "active": not lit}, {"displayId": 3, "primary": False, "active": lit}], "orientation": {"currentDeviceOrientation": st["faces"]}}
    json.dump({"result": said}, open(after("--json-output"), "w"))
    end()
st["asked"] = 1
if verb == "sim posture":
    st["open"] = args[2] == "open"
    if st["open"]:
        st["faces"] = "landscapeRight"
if verb == "sim orientation":
    if args[2] == "landscapeLeft" and fault != "turns-left":
        if fault == "left-moves":
            st["faces"] = "portraitUpsideDown"
        end({"ok": False, "message": "an opened foldable cannot face that way" if fault != "left-otherwise" else "timed out"}, 1)
    if fault != "does-not-turn":
        st["faces"] = args[2]
end({"ok": True, "verified": fault != "unverified"})
'''


def fold(fault="", **env):
    return drive("read-back-fold-and-turn.py", FOLD, ("smix", "xcrun"), (), "steps.jsonl", fault, **ENV, **env)


CASES = {(hide, f): {} for f in ("", "drag-failed", "nothing-found", "goes-away", "text-changed", "minimized", "focus-unread", "another-focus", "no-focus-named", "differs", "tree-gone")}
CASES.update({(covered, f): {} for f in ("", *STEPS, "refused-counts", "refused-otherwise", "silent")})
CASES.update({(launch, f): {} for f in ("", "at-bound", "not-reached", "no-trees", "launch-fails")})
CASES.update({(fold, f): {} for f in ("", "wrong-panel", "does-not-turn", "turns-left", "left-moves", "left-otherwise", "unverified", "devicectl-silent")})
RAN = {}


def setUpModule():
    with ThreadPoolExecutor(8) as pool:
        RAN.update(zip(CASES, pool.map(lambda c: c[0](c[1], **CASES[c]), CASES)))


def module(name):
    spec = importlib.util.spec_from_file_location("m", os.path.join(HERE, "lib", name))
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


class Measures(unittest.TestCase):
    def ended(self, of, fault, rc, *words):
        r = RAN[of, fault]
        self.assertEqual(rc, r.rc, f"{of.__name__} {fault}\n" + r.out[-3000:] + r.err[-2000:])
        for w in words:
            self.assertIn(w, r.last, r.out[-3000:])
        return r

    def test_each_way_hide_keyboard_ends_is_told_apart(self):
        for fault, verdict in (("", "no-scroller"), ("drag-failed", "drag-failed"), ("nothing-found", "nothing-found"), ("goes-away", "went-away"),
                               ("text-changed", "text-changed")):
            self.ended(hide, fault, 0, f"verdict={verdict}", "rounds=2/2")
        self.assertIn("scrollView (not around it)", RAN[hide, ""].out)

    def test_after_the_repair_only_a_keyboard_that_went_away_ends_0(self):
        m = module("read-back-measure-hide-textview.py")
        self.assertEqual(0, m.judge(RAN[hide, "goes-away"].rows, "after")[0])
        for fault in ("", "drag-failed", "nothing-found", "text-changed"):
            self.assertEqual(3, m.judge(RAN[hide, fault].rows, "after")[0])
        for mode in ("before", "after"):
            self.assertEqual(4, m.judge([], mode)[0])

    def test_a_round_whose_control_did_not_hold_is_not_measured(self):
        for fault, why in (("minimized", "keyboard setting 1"), ("focus-unread", "focus is on None"), ("another-focus", "focus is on another_field"),
                           ("no-focus-named", "names no focus"), ("tree-gone", "screen after was not read")):
            self.assertIn(why, self.ended(hide, fault, 4, "verdict=not-measured").out)
        self.ended(hide, "differs", 4, "verdict=not-measured", "seen=nothing-found,went-away")

    def test_a_covered_element_is_refused_and_the_rest_land(self):
        r = self.ended(covered, "", 0, "verdict=as-said", "holds=8")
        self.assertIn("compose-drawing-order status=200 source=accessibility elements=3 with_an_order=1", r.out)
        self.assertIn("window-picture exit=1", r.out)

    def test_each_step_that_comes_out_the_other_way_is_red_at_that_step(self):
        for step in STEPS:
            r = self.ended(covered, step, 3, "verdict=not-as-said")
            self.assertIn(f"MEASURE-STEP wrong covered-sibling step={step}:", r.out)
        for fault, why in (("refused-counts", "refused, and the counters went"), ("refused-otherwise", "failed for another reason")):
            self.assertIn(why, self.ended(covered, fault, 3).out)

    def test_counters_that_were_not_read_are_not_measured(self):
        self.ended(covered, "silent", 4, "verdict=not-measured", "unread=8")
        self.assertEqual(4, module("read-back-covered-sibling.py").judge([])[0])

    def test_a_launch_that_waits_behind_a_tree_is_told_from_one_that_does_not(self):
        r = self.ended(launch, "", 0, "verdict=did-not-wait", "beside=2", " did_not_wait=2 ", "runner_log=read")
        self.assertIn("stay_s=64.2 at_t=1.00 step=\"Find the Application 'x'\"", r.out)
        self.assertTrue(all(x["trees"] > 0 for x in r.rows if x["beside"]) and not any(x["trees"] for x in r.rows if not x["beside"]), r.rows)

    def test_an_unread_launch_is_told_by_the_words_it_was_unread_with(self):
        self.ended(launch, "at-bound", 0, "verdict=answered-at-bound", "beside=1", " answered_at_bound=1 ")
        self.ended(launch, "not-reached", 0, "verdict=unread-otherwise", " unread_otherwise=1 ")

    def test_each_end_of_a_launch_beside_trees_has_its_own_name(self):
        m = module("read-back-measure-launch-behind-a-tree.py")
        quiet, beside = RAN[launch, "at-bound"].rows
        slow, words = quiet["took_ms"], beside["why"]
        late, limit = slow + m.OVER_S * 1000, slow + (m.BOUND_S + m.OVER_S) * 1000
        for took, status, verified, why, verdict in (
                (limit, 0, False, words, "answered-at-bound"), (slow, 0, False, words, "answered-at-bound"), (limit + 1, 0, False, words, "waited"),
                (limit, 0, False, "launchctl list was not read", "unread-otherwise"), (limit + 1, 0, False, "the runner was not answered", "waited"),
                (late, 0, True, "", "did-not-wait"), (late + 1, 0, True, "", "read-late"), (limit, 0, True, "", "read-late"), (limit + 1, 0, True, "", "waited"),
                (slow, 1, None, "", "failed"), (limit + 1, 1, None, "", "waited"), (limit + 1, "timeout", None, "", "waited"), (limit, "timeout", None, "", "not-measured")):
            row = {**beside, "took_ms": took, "exit": status, "verified": verified, "why": why}
            self.assertIn(f"verdict={verdict} ", m.judge([quiet, row])[1][-1], (took - slow, status, verified, why))
        cut = {**beside, "exit": "timeout"}
        self.assertIn("beside_trees=1 cut_off=1", m.judge([quiet, cut])[1][-1])
        self.assertIn("verdict=answered-at-bound beside=2 waited=0 cut_off=1 ", m.judge([quiet, beside, cut])[1][-1])

    def test_of_several_ends_the_verdict_is_the_worst(self):
        m = module("read-back-measure-launch-behind-a-tree.py")
        quiet, beside = RAN[launch, "at-bound"].rows
        slow = quiet["took_ms"]
        read = {**beside, "took_ms": slow, "verified": True, "why": ""}
        left = [("did-not-wait", read), ("read-late", {**read, "took_ms": slow + m.OVER_S * 1000 + 1}), ("unread-otherwise", {**read, "verified": False}),
                ("answered-at-bound", {**beside, "took_ms": slow}), ("failed", {**read, "exit": 1}), ("waited", {**read, "took_ms": slow + (m.BOUND_S + m.OVER_S) * 1000 + 1})]
        while left:
            self.assertIn(f"verdict={left[-1][0]} beside={len(left)} ", m.judge([quiet, *(r for _, r in left)])[1][-1])
            left.pop()

    def test_the_runners_bound_and_its_words_are_the_products(self):
        m = module("read-back-measure-launch-behind-a-tree.py")
        crates = os.path.join(HERE, "../../crates")
        with open(f"{crates}/smix-runner-client/src/route_limits.rs") as f:
            self.assertIn(f"pub const APP_LAUNCHED_MS: u64 = {m.BOUND_S}_000;", f.read())
        with open(f"{crates}/smix-sdk/src/app/lifecycle_read/device.rs") as f:
            self.assertIn(m.BOUND_SAID.replace(f" {m.BOUND_S} s", " {} s"), f.read())

    def test_launches_without_a_tree_or_a_control_are_not_measured(self):
        m = module("read-back-measure-launch-behind-a-tree.py")
        self.ended(launch, "launch-fails", 4, "verdict=not-measured", "quiet_read_back=0")
        self.assertEqual(4, m.judge([])[0])
        self.assertIn("runner_log=unread", m.judge(RAN[launch, ""].rows)[1][-1])
        self.assertEqual(4, m.judge([{**x, "trees": 0} for x in RAN[launch, ""].rows])[0])

    def test_trees_refused_at_once_are_no_trees(self):
        r = self.ended(launch, "no-trees", 4, "verdict=not-measured", "beside_trees=0")
        self.assertTrue(all(x["trees"] == 0 and x["trees_refused"] > 0 for x in r.rows if x["beside"]), r.rows)

    def test_a_foldable_that_does_as_told_ends_0(self):
        r = self.ended(fold, "", 0, "verdict=as-said", "holds=6")
        self.assertIn("landscapeLeft", r.asked)

    def test_smix_and_devicectl_that_differ_are_red_at_the_step(self):
        for fault, step, why in (("wrong-panel", "closed", "reads the inner screen lit"), ("does-not-turn", "back-portrait", "devicectl reads landscapeRight"),
                                 ("turns-left", "landscape-left", "exit 0"), ("left-moves", "landscape-left", "-> portraitUpsideDown"),
                                 ("left-otherwise", "landscape-left", "timed out"), ("unverified", "open", "verified=False")):
            r = self.ended(fold, fault, 3, "verdict=not-as-said")
            said = [x for x in r.out.splitlines() if x.startswith(f"MEASURE-STEP wrong fold-and-turn step={step}:")]
            self.assertTrue(said and why in said[0], (fault, r.out[-2500:]))

    def test_a_foldable_whose_screens_were_not_read_is_not_measured(self):
        self.ended(fold, "devicectl-silent", 4, "verdict=not-measured", "unread=6")
        m = module("read-back-fold-and-turn.py")
        self.assertEqual(4, m.judge([])[0])
        self.assertEqual(4, m.judge([{**x, "exit": "timeout"} if x["step"] == "open" else x for x in RAN[fold, ""].rows])[0])

    def test_no_step_is_begun_without_the_time_for_it(self):
        for of, named in ((covered, "touch"), (hide, "hide-keyboard"), (fold, "sim posture")):
            r = of("", MEASURE_END_AT=str(int(time.time()) + 10))
            self.assertEqual((4, False), (r.rc, named in r.asked), r.out)


if __name__ == "__main__":
    unittest.main()
