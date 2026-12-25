#!/usr/bin/env python3
"""scripts/dev/lib/read-back-verb-cells.py on each system against stand-in
`smix`, `curl`, `adb` and `xcrun` that share one screen. No device."""

import importlib.util
import os
import re
import sys
import tempfile
import unittest
from concurrent.futures import ThreadPoolExecutor
from unittest.mock import patch

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "lib"))
from read_back_measure_world import drive  # noqa: E402

SPEC = importlib.util.spec_from_file_location("cells", os.path.join(HERE, "lib", "read-back-verb-cells.py"))
cells = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(cells)

# FAULT is `<what>:<verb>`: works (a refused verb answers ok), refuses (a verb that works fails), blind (ok and
# nothing on the screen), moves (refused, and the screen changes), words (refused in other words), found (a text on
# no screen), once (a text that is there twice is answered as one place), taps (and a tap on it goes in), silent (no tree); keyboard-left (the presses leave the keyboard setting on)
WORLD = r'''
sys.path.insert(0, os.environ["LIB"])
from read_back_verb_table import verb_table
system = os.environ["SYSTEM"]
table, why = verb_table()
what, of = (fault.split(":") + [""])[:2]
st.setdefault("n", 0)
if me == "xcrun":
    end("1" if fault == "keyboard-left" and st.get("pressed") else "0")
if me == "adb":
    if args[2:] == ["emu", "avd", "name"]:
        end(os.environ["AVD"] + "\nOK")
    end("Status: ok")
SHOWS = {
    "ios": {"double_tap_at_norm_coord": "fixture-doubletap", "long_press_at_norm_coord": "fixture-longpress-count", "drag": "row", "swipe_once": "row", "swipe_at_norm_coord": "row", "press_key_combo": "fixture-input"},
    "android": {"mouse": "desk_hover_state", "set_window_size": "desk_window", "press_key_combo": "desk_keys", "drag": "desk_drag", "set_text": "fixture_text_input",
                "double_tap_at_norm_coord": "press_counts", "long_press_at_norm_coord": "press_counts", "swipe_once": "row", "swipe_at_norm_coord": "row"},
    "tvos": {"swipe_once": "focus", "double_tap_at_norm_coord": "tv-count"},
    "watchos": {"double_tap_at_norm_coord": "watch-count", "rotate_crown": "row", "drag": "row", "swipe_once": "row", "swipe_at_norm_coord": "row"}}[system]
def tree():
    if what == "silent":
        end(rc=1, err="no answer")
    n = st["n"]
    kids = [node(i, "%s %d" % (i, n)) for i in ("fixture-doubletap", "fixture-longpress-count", "desk_hover_state", "desk_window", "desk_drag", "tv-count", "watch-count")]
    kids += [node("desk_keys", "last ctrl+" + "BK"[n % 2] + (" %d" % n if n < 0 else "")), node("press_counts", "tap 0 clong %d cdouble %d" % (n, n))]
    kids += [node({"ios": "fixture-row-%d", "android": "app:id/scroll_row_%d", "watchos": "watch-row-%d"}.get(system, "x%d") % n), *(node(i) for i in ("fixture-longpress", "press_cdouble", "press_ccombined", "desk_hover_row", "watch-press"))]
    if what == "gone":
        kids = [k for k in kids if k["identifier"] != of]
    kids += [{**node("tv-right"), "hasFocus": bool(n % 2)}, {**node("tv-middle"), "hasFocus": not n % 2}, {**node("fixture-input"), "value": st.get("field", "")}, {**node("fixture_text_input"), "value": "words %d" % n}]
    end({"root": {**node("app", "", 0, (0, 0, 100, 800)), "children": kids}})
def carry(verb, raw):
    """the verb asked for: refused by the table's word, or carried out where the screen shows it"""
    refused = table[(verb, system)].startswith("refused")
    if what == "works" and of == verb:
        refused = False
    if refused or what == "refuses" and of == verb:
        if what == "moves" and of == verb:
            st["n"] += 1
        said = "something else" if what == "words" and of == verb else why.get((verb, system), "it failed").replace("`", "")
        if what == "refuses" and of == verb and fault.endswith("window_bounds:no-window"):
            said = "x fills the display rather than sitting in a desktop window, so it has no window of its own to show"
        http({"ok": False, "error": "not_a_desktop_window" if "desktop window" in said else "unsupported_on_platform"}) if raw else end({"ok": False, "message": said}, 1)
    if verb == "press_key_combo" and system == "ios":
        st["pressed"] = True
        st["selected"] = not (what == "blind" and of == verb)
    elif verb == "swipe_once" and system != "tvos":  # a list does not go past its top
        down = body["direction"] == "down"
        st["n"] += down or st.get("down", False)
        st["down"] = down
    elif verb in SHOWS and not (what == "blind" and of == verb):
        st["n"] += 1
    if verb == "find_text_by_ocr" and raw and body["text"] == "smix fixture" and what != "once":
        http({"found": True, "frame": None, "places": [[0.1, 0.1, 0.2, 0.02], [0.1, 0.2, 0.2, 0.02]]})
    http({"ok": True, "found": True}) if raw else end({"ok": True, **({"exists": not (what == "blind" and of == verb)} if verb == "find_text_by_ocr" else {})})
if me == "curl":
    r, body = route(), json.loads(after("--data") or "{}")
    if r == "keyboard-state":
        http({} if what == "keyboard-unread" else {"hardwareKeyboard": "not-connected"})
    if r == "find-text-by-ocr" and "nowhere" in body["text"]:
        http({}, 500) if what == "control-unread" else http({"ok": True, "found": what == "found"})
    verb = {"rotate-crown": "rotate_crown", "mouse-at-norm-coord": "mouse", "window-size": "set_window_size", "window-bounds": "window_bounds", "drag-at-norm-coord": "drag",
            "swipe-at-norm-coord": "swipe_at_norm_coord", "swipe-once": "swipe_once", "find-text-by-ocr": "find_text_by_ocr", "press-key-combo": "press_key_combo", "input-text": "set_text",
            "double-tap-at-norm-coord": "double_tap_at_norm_coord", "long-press-at-norm-coord": "long_press_at_norm_coord"}.get(r)
    carry(verb or ("double_tap_at_norm_coord" if body.get("doubleTap") else "long_press_at_norm_coord"), True)
if args[0] == "tree":
    tree()
if verb == "sim screenshot":
    carry("window_bounds", False)
if verb == "tap" and args[1] == "ocrText:smix fixture" and what != "taps":
    end({"ok": False, "code": "AMBIGUOUS", "message": "OCR read it in 2 places on screen"}, 1)
if verb == "press-key" and args[1] == "delete":
    st["field"] = "" if st.pop("selected", False) else st.get("field", "")[:-1]
    end({"ok": True})
if verb == "fill" and "--set-text" not in args and what == "fill-fails":
    end({"ok": False}, 1)
if verb == "fill" and "--set-text" not in args:
    st["field"] = after("--text")
named = {"rotate-crown": "rotate_crown", "hover": "mouse", "window-size": "set_window_size", "fill": "set_text" if "--set-text" in args else None, "press-key": "press_key_combo", "drag": "drag",
         "swipe": "swipe_at_norm_coord", "find": "find_text_by_ocr", "long-press": "long_press_at_norm_coord", "run": "double_tap_at_norm_coord"}.get(verb)
carry(named, False) if named else end({"ok": True})
'''


def run(system: str, fault: str = "", **env):
    # adb by path, so that a stand-in that is not there is not looked for on this machine
    return drive("read-back-verb-cells.py", WORLD, ("smix", "curl", "adb", "xcrun"), (system,), "cells.jsonl", fault, SYSTEM=system, LIB=os.path.join(HERE, "lib"),
                 APP="example.fixture", DEVICE="U", AVD="sim-test", ADB="{world}/adb", VERB_CELLS_SEEN_S="1", VERB_CELLS_STILL_S="0", **env)


SYSTEMS = ("ios", "android", "tvos", "watchos")
FAULTS = [("tvos", "works:swipe_at_norm_coord"), ("ios", "works:mouse"), ("watchos", "refuses:rotate_crown"), ("android", "refuses:set_text"), ("android", "refuses:window_bounds"),
          ("android", "refuses:window_bounds:no-window"), ("ios", "blind:find_text_by_ocr"), ("ios", "control-unread"), ("ios", "fill-fails"), ("ios", "keyboard-unread"),
          ("android", "gone:press_cdouble"),
          ("ios", "blind:drag"), ("ios", "blind:press_key_combo"), ("android", "blind:double_tap_at_norm_coord"), ("tvos", "moves:drag"), ("watchos", "words:mouse"), ("ios", "found:x"),
          ("ios", "once:find_text_by_ocr"), ("ios", "taps:find_text_by_ocr"),
          ("ios", "silent:x"), ("ios", "keyboard-left")]
CASES = [(s, "") for s in SYSTEMS] + FAULTS
RAN = {}


def setUpModule():
    with ThreadPoolExecutor(8) as pool:
        RAN.update(zip(CASES, pool.map(lambda c: run(*c), CASES)))


class Cells(unittest.TestCase):
    def ended(self, system, fault, rc, *words):
        r = RAN[system, fault]
        self.assertEqual(rc, r.rc, f"{system} {fault}\n" + r.out[-4000:] + r.err[-2000:])
        for w in words:
            self.assertIn(w, r.last, r.out[-3000:])
        return r

    def test_a_device_that_does_as_the_table_says_ends_0_on_every_system(self):
        for system in SYSTEMS:
            r = self.ended(system, "", 0, "verdict=as-the-table", "wrong=0", "unmeasured=0")
            self.assertEqual(12, r.out.count("MEASURE-CELL "), system)
        self.assertIn("MEASURE-CELL only_ok system=tvos verb=long_press_at_norm_coord", RAN["tvos", ""].out)
        self.assertIn("MEASURE-CELL holds system=ios verb=find_text_by_ocr", RAN["ios", ""].out)

    def test_one_cell_that_differs_is_red_at_that_cell_alone(self):
        for system, fault, why in (("tvos", "works:swipe_at_norm_coord", "answered ok"), ("ios", "works:mouse", "answered ok"), ("watchos", "refuses:rotate_crown", "the table says it works"),
                                   ("android", "refuses:set_text", "the table says it works"), ("ios", "blind:drag", "the app saw nothing"), ("ios", "blind:press_key_combo", "the app saw nothing"), ("ios", "blind:find_text_by_ocr", "the table says it works and cli"),
                                   ("android", "refuses:window_bounds", "the table says it works"),
                                   ("android", "blind:double_tap_at_norm_coord", "the app saw nothing"), ("tvos", "moves:drag", "the screen went from"), ("watchos", "words:mouse", "without the table's words")):
            r = self.ended(system, fault, 3, "verdict=not-as-the-table", "wrong=1 ")
            said = next(x for x in r.out.splitlines() if x.startswith("MEASURE-CELL wrong "))
            self.assertIn(f"verb={fault.split(':')[1]} ", said)
            self.assertIn(why, said)
        self.assertIn("the table says it works and raw", self.ended("ios", "once:find_text_by_ocr", 3).out)
        self.assertIn("did not refuse and name the places", self.ended("ios", "taps:find_text_by_ocr", 3).out)
        self.assertIn("a text on no screen was found", self.ended("ios", "found:x", 3).out)

    def test_a_mouse_is_aimed_below_the_status_bar_that_lies_over_its_row(self):
        # measured on Android 16: the row is 189 px high from the top, and the status bar covers 132 of them
        act_ = next(a for a in cells.ACTS["android"]() if a.verb == "mouse")
        row = {"identifier": act_.at, "bounds": {"x": 0, "y": 0, "w": 1080, "h": 189}}
        root = {"bounds": {"x": 0, "y": 0, "w": 1080, "h": 2400}, "children": [row]}
        with patch.dict(os.environ, APP="example.fixture", OUT="/nowhere"):
            body = cells.aimed(*act_.raw[0], act_.at, root, act_.down)
        self.assertTrue(132 < body["ny"] * 2400 < 189, body)

    def test_a_table_that_says_works_everywhere_is_red_on_a_television(self):
        with open(cells.PAGE) as f:
            page = f.read()
        head, section = page.split("## Verbs by operating system", 1)
        section = re.sub(r"refused: `[^`]*`", "works", section)
        section = "\n".join(x for x in section.splitlines() if not re.match(r"\| `\w+` \| (ios|android|tvos|watchos)", x))
        with tempfile.NamedTemporaryFile("w", suffix=".md") as f:
            f.write(head + "## Verbs by operating system" + section)
            f.flush()
            rc, lines = cells.judge("tvos", RAN["tvos", ""].rows, f.name)
        self.assertEqual(3, rc, lines)
        self.assertTrue(any(x.startswith("MEASURE-CELL wrong system=tvos verb=swipe_at_norm_coord") for x in lines), lines)

    def test_a_cell_that_needs_what_the_device_has_not_is_listed_apart(self):
        r = self.ended("android", "refuses:window_bounds:no-window", 0, "needs=1 ")
        self.assertIn("MEASURE-CELL needs system=android verb=window_bounds table='works' a desktop window", r.out)

    def test_nothing_read_is_not_measured(self):
        self.ended("ios", "silent:x", 4, "verdict=not-measured", "unread=12")
        for system in SYSTEMS:
            rc, lines = cells.judge(system, [])
            self.assertEqual((4, True), (rc, "verdict=not-measured" in lines[-1]), lines)

    def test_what_was_not_prepared_or_not_read_is_no_fault_of_the_verb(self):
        for system, fault, why in (("ios", "control-unread", "verb=find_text_by_ocr"), ("ios", "fill-fails", "not prepared: fill id:fixture-input"),
                                   ("android", "gone:press_cdouble", "not prepared: press_cdouble is not on the screen")):
            r = self.ended(system, fault, 4, "verdict=not-measured", "wrong=0", "unread=1 ")
            self.assertIn(why, next(x for x in r.out.splitlines() if x.startswith("MEASURE-CELL unread ")))
        r = self.ended("ios", "keyboard-unread", 0, "wrong=0")
        self.assertIn("hardware_keyboard_before=None", r.out)
        self.assertNotIn("hardware-keyboard=off", r.asked)

    def test_a_verb_never_sent_is_named(self):
        rows = [r for r in RAN["ios", ""].rows if r["verb"] != "drag"]
        rc, lines = cells.judge("ios", rows)
        self.assertEqual(4, rc)
        self.assertTrue(any(x.startswith("MEASURE-CELL unmeasured system=ios verb=drag") for x in lines), lines)

    def test_the_keyboard_setting_is_read_around_the_presses(self):
        self.assertIn("keyboard-setting before=0 after=0 hardware_keyboard_before=False", RAN["ios", ""].out)
        self.assertIn("keyboard-setting before=0 after=1", RAN["ios", "keyboard-left"].out)
        self.assertIn("sim settings hardware-keyboard=off", RAN["ios", ""].asked.splitlines()[-1])


if __name__ == "__main__":
    unittest.main()
