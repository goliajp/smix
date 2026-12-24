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

# as read on iOS 27: the domain's name finds nothing, so a clear leaves the cache; the value the cache holds is not written
# again. FAULT: healed (the name finds the domain), uninstall-keeps (a new container starts from the old cache), path-refused,
# control-loses (the app finds nothing with nothing taken), prime-unwritten, clear-fails, never-seen, delete-fails (simctl does not come to run defaults), slow-first (the first taking away never ends)
WORLD = r'''
import plistlib, shutil, subprocess
box = home + "/box%d" % st.get("box", 0)
prefs = box + "/Library/Preferences/" + app
def answer(ok, name):
    end(rc=0 if ok else 1, err="" if ok else "Error: Domain '" + name + "' not found.\nDefaults have not been changed.")
def by_product():
    """what smix itself sends, through whatever xcrun is first in PATH"""
    global st
    let_go()
    subprocess.run(["xcrun", "simctl", "spawn", "U", "defaults", "delete", app], capture_output=True)
    fcntl.flock(lock, fcntl.LOCK_EX)
    st = json.load(open(path))
if me == "xcrun":
    if "get_app_container" in args:
        end(box)
    what = args[args.index("delete") + 1]
    if fault == "delete-fails" and (what != app or len(args) > args.index("delete") + 2):
        end(rc=149, err="Invalid device state")
    if what == app:
        if fault == "healed":
            st["cache"] = None
            if len(args) > args.index("delete") + 2 and os.path.exists(prefs + ".plist"):
                os.remove(prefs + ".plist")
        answer(fault == "healed", app)
    assert what == prefs, args
    if fault != "path-refused":
        st["cache"] = None
        if os.path.exists(prefs + ".plist"):
            os.remove(prefs + ".plist")
    answer(fault != "path-refused", what)
if verb == "sim uninstall":
    if fault == "slow-first":
        let_go(); time.sleep(100)
    by_product()
    shutil.rmtree(box, ignore_errors=True)
    st["box"] = st.get("box", 0) + 1
    if fault != "uninstall-keeps":
        st["cache"] = None
if verb == "sim clear-data":
    if fault == "clear-fails":
        end({"ok": False}, 1)
    by_product()
    shutil.rmtree(box, ignore_errors=True)
if verb == "sim launch":
    assert args[args.index("--"):][:3] == ["--", "-write-pref", "-pref-value"], args
    value, st["launches"] = args[-1], st.get("launches", 0) + 1
    if fault == "never-seen":
        end({"ok": True})
    if fault == "control-loses":
        st["cache"] = None
    before = st.get("cache")
    os.makedirs(box + "/Documents", exist_ok=True)
    if before != value and fault != "prime-unwritten":
        os.makedirs(os.path.dirname(prefs), exist_ok=True)
        plistlib.dump({"fixture-written": value}, open(prefs + ".plist", "wb"))
    st["cache"] = value
    said = {"at": str(int(time.time() * 1000)), "readBack": value, **({"before": before} if before else {})}
    json.dump(said, open(box + "/seen.new", "w"))
    os.replace(box + "/seen.new", box + "/Documents/pref-seen.json")
end({"ok": True})
'''


def run(fault="", **env):
    if fault == "slow-first":  # counted from here, so that a wait for this machine's turn is not in it
        env["MEASURE_END_AT"] = str(time.time() + 45)
    return drive("read-back-measure-kept-prefs.py", WORLD, ("smix", "xcrun"), (), "rounds.jsonl", fault,
                 **{"APP": "jp.example.fixture", "APP_PATH": "/x.app", "UDID": "U", "KEPT_PREFS_PREFS_S": "0.3", "KEPT_PREFS_MOST_CYCLES": "1", "KEPT_PREFS_SEEN_S": "2" if fault == "never-seen" else "30", **env})


CASES = {f: {} for f in ("", "healed", "uninstall-keeps", "path-refused", "control-loses", "prime-unwritten", "clear-fails", "never-seen", "delete-fails", "slow-first")}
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
        r = self.ended("", 0, "verdict=read control=yes", "reinstall_same=kept0/1,unwritten0/1", "clear_same=kept1/1,unwritten1/1", "clear_new=kept1/1,unwritten0/1",
                       "path_same=kept0/1,unwritten0/1", "none_same=kept1/1,unwritten0/1", "key_new=kept1/1,unwritten0/1")
        self.assertEqual(9, len(r.rows))
        self.assertEqual(["reinstall", "key", "clear", "path", "none"], [x["way"] for x in r.rows[:5]])
        # nothing is read through defaults, and every delete's answer is kept: smix's own and those of the ways path and key
        self.assertNotIn("defaults read", r.asked)
        self.assertEqual([1, 1, 1, 2, 0, 1, 1, 2, 0], [len(x["deletes"]) for x in r.rows])
        self.assertIn("' not found.", r.rows[2]["deletes"][0]["words"])

    def test_the_other_answers_a_device_can_give(self):
        self.ended("healed", 0, "clear_same=kept0/1,unwritten0/1", "clear_new=kept0/1", "key_new=kept0/1")
        self.ended("uninstall-keeps", 0, "reinstall_same=kept1/1,unwritten1/1", "reinstall_new=kept1/1,unwritten0/1")
        self.ended("path-refused", 0, "path_same=kept1/1,unwritten1/1", "path_new=kept1/1,unwritten0/1")

    def test_what_proves_nothing_is_not_measured(self):
        for fault, why in (("control-loses", "way=none write=new rounds=1 old_value kept=0 gone=1"), ("prime-unwritten", "the old value was not on the disk before: absent"),
                           ("clear-fails", "a step ended [1]"), ("never-seen", "the old value was not on the disk before: the app was not seen"), ("delete-fails", "way=key write=new: a step ended [149]"), ("delete-fails", "way=path write=same: a step ended [149, 0]")):
            self.assertIn(why, self.ended(fault, 4, "verdict=not-measured").out)
        self.assertIn("control=no", RAN["control-loses"].last)
        self.assertIn("without=clear-same,path-same,clear-new,path-new", RAN["clear-fails"].last)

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
