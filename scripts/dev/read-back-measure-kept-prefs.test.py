#!/usr/bin/env python3
"""scripts/dev/lib/read-back-measure-kept-prefs.py against a stand-in `smix` and `xcrun` that share one container and one
cache of preferences. No device."""

import importlib.util
import os
import sys
import time
import unittest
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "lib"))
from read_back_measure_world import drive  # noqa: E402

SPEC = importlib.util.spec_from_file_location("kept", os.path.join(HERE, "lib/read-back-measure-kept-prefs.py"))
kept = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(kept)

# as read on iOS 27: the domain's name finds nothing, and a clear by path takes the cache too; the value the cache holds is
# not written again. FAULT: by-name-only (a smix whose clear asks by the name alone, as before it asked by path; path-refused
# and read-changes-nothing are run with that smix as well, whose clear does not hide them), healed (the name finds the domain), uninstall-keeps (a new container starts from the old cache), path-refused,
# control-loses (the app finds nothing with nothing taken), prime-unwritten, clear-fails, never-seen, delete-fails (simctl does not come to run defaults), slow-first (the first taking away never ends)
WORLD = r'''
import plistlib, shutil, subprocess
box = home + "/box%d" % st.get("box", 0)
prefs = box + "/Library/Preferences/" + app
def answer(ok, name):
    end(rc=0 if ok else 1, err="" if ok else "Error: Domain '" + name + "' not found.\nDefaults have not been changed.")
def by_product(*asked):
    """what smix itself asks of `defaults`, through whatever xcrun is first in PATH"""
    global st
    let_go()
    for words in asked:
        subprocess.run(["xcrun", "simctl", "spawn", "U", "defaults", *words], capture_output=True)
    fcntl.flock(lock, fcntl.LOCK_EX)
    st = json.load(open(path))
if me == "xcrun":
    if "get_app_container" in args:
        end(box)
    if "read" in args:
        what = args[args.index("read") + 1]
        if args[-1] == "AppleLanguages":
            if fault == "languages-silent":
                end(rc=149, err="Invalid device state")
            end("(\n    ja\n)") if what == prefs and st.get("ja") else end(rc=1, err="Domain '" + what + "' not found.")
        assert what == prefs, args
        st["cache"] = None if fault != "read-changes-nothing" else st["cache"]
        end(rc=1, err="Domain '" + what + "' not found.")
    what = args[args.index("delete") + 1]
    one_key = len(args) > args.index("delete") + 2
    if fault == "delete-fails" and (what != app or len(args) > args.index("delete") + 2):
        end(rc=149, err="Invalid device state")
    if what == app:
        if fault == "healed":
            st["cache"] = None
            if len(args) > args.index("delete") + 2 and os.path.exists(prefs + ".plist"):
                os.remove(prefs + ".plist")
        answer(fault == "healed", app)
    assert what == prefs, args
    if one_key and fault != "path-refused":
        st["cache"] = None
        plistlib.dump({"fixture-second": "second"}, open(prefs + ".plist", "wb"))
    elif fault != "path-refused":
        st["cache"] = st["second"] = None
        if os.path.exists(prefs + ".plist"):
            os.remove(prefs + ".plist")
    answer(fault != "path-refused", what)
if verb == "sim uninstall":
    if fault == "slow-first":
        let_go(); time.sleep(100)
    by_product(("delete", app))
    shutil.rmtree(box, ignore_errors=True)
    st["box"] = st.get("box", 0) + 1
    if fault != "uninstall-keeps":
        st["cache"] = None
if verb == "sim clear-data":
    if fault == "clear-fails":
        end({"ok": False}, 1)
    by_path = fault not in ("by-name-only", "path-refused", "read-changes-nothing")
    by_product(*[("delete", prefs)] * by_path, ("delete", app))
    shutil.rmtree(box, ignore_errors=True)
    by_product(*[("read", prefs)] * by_path)
if verb == "sim launch":
    assert args[args.index("--"):][:3] == ["--", "-write-pref", "-pref-value"], args
    value, st["launches"] = after("-pref-value"), st.get("launches", 0) + 1
    second, st["ja"] = st.get("second"), after("-pref-language") == "ja"
    if fault == "never-seen":
        end({"ok": True})
    if fault == "control-loses":
        st["cache"] = None
    before = st.get("cache")
    os.makedirs(box + "/Documents", exist_ok=True)
    if before != value and fault != "prime-unwritten":
        os.makedirs(os.path.dirname(prefs), exist_ok=True)
        plistlib.dump({"fixture-written": value, "fixture-second": "second"}, open(prefs + ".plist", "wb"))
    st["cache"], st["second"] = value, "second"
    said = {"at": str(int(time.time() * 1000)), "readBack": value, **({"before": before} if before else {}), **({"secondBefore": second} if second else {})}
    json.dump(said, open(box + "/seen.new", "w"))
    os.replace(box + "/seen.new", box + "/Documents/pref-seen.json")
end({"ok": True})
'''


def run(fault="", **env):
    if fault == "slow-first":  # counted from here, so that a wait for this machine's turn is not in it
        env["MEASURE_END_AT"] = str(time.time() + 45)
    return drive("read-back-measure-kept-prefs.py", WORLD, ("smix", "xcrun"), (), "rounds.jsonl", fault,
                 **{"APP": "jp.example.fixture", "APP_PATH": "/x.app", "UDID": "U", "KEPT_PREFS_PREFS_S": "0.3", "KEPT_PREFS_MOST_CYCLES": "1", "KEPT_PREFS_SEEN_S": "2" if fault == "never-seen" else "30", **env})


CASES = {f: {} for f in ("", "by-name-only", "healed", "uninstall-keeps", "path-refused", "control-loses", "prime-unwritten", "clear-fails", "never-seen", "delete-fails", "slow-first", "read-changes-nothing", "languages-silent")}
RAN = {}


def setUpModule():
    with ThreadPoolExecutor(5) as pool:
        RAN.update(zip(CASES, pool.map(lambda c: run(c[0], **c[1]), CASES.items())))


class Kept(unittest.TestCase):
    def ended(self, fault, rc, *words):
        r = RAN[fault]
        self.assertEqual(rc, r.rc, r.out + r.err)
        for w in words:
            self.assertIn(w, r.last, r.out + r.err)
        return r

    def test_an_old_value_that_stays_and_a_write_that_never_lands_are_told_apart(self):
        r = self.ended("by-name-only", 0, "verdict=read control=yes", "reinstall_same=kept0/1,unwritten0/1", "clear_same=kept1/1,unwritten1/1", "clear_new=kept1/1,unwritten0/1",
                       "path_same=kept0/1,unwritten0/1", "none_same=kept1/1,unwritten0/1", "key_new=kept1/1,unwritten0/1", "path-key_new=kept0/1", "clear-path_new=kept0/1", "clear-read_new=kept0/1")
        self.assertEqual(13, len(r.rows))
        self.assertIn("way=path-key write=new rounds=1 old_value kept=0 gone=1 other=0 plist written=1 absent=0 other=0 second_key_kept=1", r.out)
        self.assertIn("way=path write=new rounds=1 old_value kept=0 gone=1 other=0 plist written=1 absent=0 other=0 second_key_kept=0", r.out)
        self.assertIn("kept-prefs-languages set_by_the_app=yes by_name=absent by_path=value", r.out)
        self.assertEqual(["reinstall", "key", "clear", "path", "path-key", "clear-path", "none"], [x["way"] for x in r.rows[:7]])
        # read through defaults is only where that is the way, and every delete's answer is kept: smix's own and those of the ways path and key
        self.assertEqual(3, r.asked.count("defaults read"))
        self.assertEqual([1, 1, 1, 2, 1, 2, 0, 0, 1, 1, 2, 1], [len(x["deletes"]) for x in r.rows if "deletes" in x])
        self.assertIn("' not found.", r.rows[2]["deletes"][0]["words"])

    def test_a_clear_by_path_leaves_no_old_value(self):
        r = self.ended("", 0, "verdict=read control=yes", "clear_same=kept0/1,unwritten0/1", "clear_new=kept0/1,unwritten0/1", "none_same=kept1/1", "key_new=kept1/1")
        # smix deletes by path and by name and reads by path at the end, in each of the six rounds with a clear and after the languages
        self.assertEqual(3 + 7, r.asked.count("defaults read"))
        self.assertEqual([1, 1, 2, 3, 1, 3, 0, 0, 2, 1, 3, 2], [len(x["deletes"]) for x in r.rows if "deletes" in x])
        by_path, by_name = r.rows[2]["deletes"]
        self.assertEqual((0, 1), (by_path["rc"], by_name["rc"]))

    def test_the_other_answers_a_device_can_give(self):
        self.ended("healed", 0, "clear_same=kept0/1,unwritten0/1", "clear_new=kept0/1", "key_new=kept0/1")
        self.ended("uninstall-keeps", 0, "reinstall_same=kept1/1,unwritten1/1", "reinstall_new=kept1/1,unwritten0/1")
        self.ended("path-refused", 0, "path_same=kept1/1,unwritten1/1", "path_new=kept1/1,unwritten0/1")

        self.assertIn("path-key_new=kept1/1", RAN["path-refused"].last)
        self.assertIn("clear-path_new=kept1/1", RAN["path-refused"].last)
        self.ended("read-changes-nothing", 0, "clear-read_new=kept1/1")
        self.assertIn("by_name=unread: 149", self.ended("languages-silent", 0).out)

    def test_what_proves_nothing_is_not_measured(self):
        for fault, why in (("control-loses", "way=none write=new rounds=1 old_value kept=0 gone=1"), ("prime-unwritten", "the old value was not on the disk before: absent"),
                           ("clear-fails", "a step ended [1]"), ("never-seen", "the old value was not on the disk before: the app was not seen"), ("delete-fails", "way=key write=new: a step ended [149]"), ("delete-fails", "way=path write=same: a step ended [149, 0]")):
            self.assertIn(why, self.ended(fault, 4, "verdict=not-measured").out)
        self.assertIn("control=no", RAN["control-loses"].last)
        self.assertIn("without=clear-same,path-same,clear-path-new,clear-new,path-new,clear-read-new", RAN["clear-fails"].last)

    def test_nothing_is_begun_after_the_end(self):
        self.assertEqual("", run("", MEASURE_END_AT="1").asked)
        r = RAN["slow-first"]
        self.assertEqual((4, []), (r.rc, r.rows), r.out)
        self.assertIn("stopped=time in a round", r.out)

    def test_the_judge(self):
        rows = RAN[""].rows
        self.assertEqual(0, kept.judge(rows)[0])
        self.assertEqual(4, kept.judge([])[0])
        self.assertEqual(4, kept.judge([r for r in rows if r["way"] != "none"])[0])
        # one bad control among good ones
        bad = {**next(r for r in rows if r["way"] == "none"), "n": 99}
        self.assertIn("control=no", kept.judge([*rows, {**bad, "then": {**bad["then"], "disk": "absent"}}])[1][-1])
        for change, why in (({"ended": 1}, "sim terminate ended 1"), ({"after": "old-1"}, "the old plist was still there"), ({"then": {"seen": False, "launch": 1}}, "which ended 1"),
                            ({"then": {**rows[0]["then"], "disk": "unread: X"}}, "the plist was not read")):
            rc, lines = kept.judge([{**rows[0], **change}, *rows[1:]])
            self.assertEqual((4, True), (rc, why in lines[0]), lines)


if __name__ == "__main__":
    unittest.main()
