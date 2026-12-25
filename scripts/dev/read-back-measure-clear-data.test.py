#!/usr/bin/env python3
"""scripts/dev/lib/read-back-measure-clear-data.py against a stand-in `smix`
and `xcrun` that share one state and one container directory. No device."""

import json
import os
import subprocess
import sys
import tempfile
import time
import unittest
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
SCRIPT = os.path.join(HERE, "lib", "read-back-measure-clear-data.py")
APP = "jp.example.fixture"

# FAULT: never-written (after a clear nothing is written until an install), control-not-written, no-label,
# late (after a clear the plist comes only once the first look for it is over), other-value, clear-fails, old-value-kept (the clear leaves what cfprefsd holds),
# defaults-silent, defaults-old-words, defaults-no-key, defaults-answers, keeps-running (terminate does nothing), launchd-silent
STAND_IN = r'''
import json, os, plistlib, shutil, subprocess, sys, time
home, app, fault = os.environ["WORLD"], os.environ["APP"], os.environ.get("FAULT", "")
me, args = os.path.basename(sys.argv[0]), sys.argv[1:]
path = home + "/state.json"
st = json.load(open(path)) if os.path.exists(path) else {"runs": True, "cleared": False, "value": None}
box = home + "/box"
prefs = box + "/Library/Preferences"
with open(home + "/asked", "a") as f:
    f.write(me + " " + " ".join(args) + "\n")
def end(said="", rc=0, err=""):
    json.dump(st, open(path, "w"))
    print(said if isinstance(said, str) else json.dumps(said))
    print(err, file=sys.stderr)
    sys.exit(rc)
if me == "xcrun":
    if "get_app_container" in args:
        end(box)
    if "launchctl" in args:
        if fault == "launchd-silent":
            end(rc=1)
        end("PID\tStatus\tLabel\n" + ("77" if st["runs"] else "-") + "\t0\tUIKitApplication:" + app + "[1][x]")
    if "defaults" in args:
        by_path = args[-1] == prefs + "/" + app
        if by_path and fault != "old-value-kept":
            st["domain"] = None
        if "delete" in args and by_path and os.path.exists(args[-1] + ".plist"):
            os.remove(args[-1] + ".plist")
            end()
        if "delete" in args or by_path:  # by its name the domain is not found, and what cfprefsd holds stays
            end(rc=1, err="2026-12-24 09:35:20.000 defaults[1:1] \nError: Domain '" + args[-1] + "' not found.")
        if fault == "defaults-silent":
            end(rc=1, err="Connection refused")
        if st.pop("due", False):  # the first look at the plist is over
            os.makedirs(prefs, exist_ok=True)
            plistlib.dump({"fixture-written": st["value"]}, open(prefs + "/" + app + ".plist", "wb"))
            st["domain"] = st["value"]
        if fault == "defaults-old-words":
            end(rc=1, err="The domain/default pair of (x, y) does not exist")
        if fault == "defaults-no-key":
            end(rc=1, err="Error: Could not find key 'fixture-written' in domain '" + app + "'.")
        if fault == "defaults-answers" and st.get("domain"):
            end(st["domain"])
        # what a simulator of iOS 27 said on 2026-12-24 of an app whose plist held the key
        end(rc=1, err="Error: Domain '" + app + "' not found.")
    end("log")
verb = " ".join(args[:2])
if verb == "sim terminate":
    st["runs"] = st["runs"] and fault == "keeps-running"
    end({"ok": True})
if verb == "sim clear-data" and fault == "slow-clear":
    time.sleep(120)
if verb == "sim clear-data":
    if fault == "clear-fails":
        end({"ok": False}, 1)
    json.dump(st, open(path, "w"))
    def asked(*words):
        return subprocess.run(["xcrun", "simctl", "spawn", "U", "defaults", *words], capture_output=True, text=True)
    asked("delete", prefs + "/" + app)
    p = asked("delete", app)
    assert (p.returncode, "' not found." in p.stderr) == (1, True), p
    shutil.rmtree(box + "/Library", ignore_errors=True)
    asked("read", prefs + "/" + app)
    st = json.load(open(path))
    st.update(runs=False, cleared=True)
    end({"ok": True, "verified": True})
if verb in ("sim install", "sim uninstall"):
    st["cleared"] = False
    end({"ok": True})
if verb == "sim launch":
    assert args[args.index("--"):] == ["--", "-write-pref"] and "--json" in args[:args.index("--")], args
    st.update(runs=True, before=st.get("domain"), value="written-%d" % (time.time() * 1e6))
    if fault == "late" and st["cleared"]:
        st["due"] = True
    elif not (fault == "control-not-written" or fault == "never-written" and st["cleared"]):
        os.makedirs(prefs, exist_ok=True)
        said = "written-0" if fault == "other-value" and st["cleared"] else st["value"]
        plistlib.dump({"fixture-written": said}, open(prefs + "/" + app + ".plist", "wb"))
        st["domain"] = said
    end({"ok": True})
if args[0] == "tree":
    said = [] if fault == "no-label" else [{"identifier": "pref-read-back", "label": st["value"], "children": []},
        {"identifier": "pref-before-write", "label": st["before"] or "nothing read back", "children": []}]
    end({"identifier": "", "children": said})
end(rc=64, err="no such command")
'''


def drive(fault="", rounds=5, end_in=None, left=None):
    with tempfile.TemporaryDirectory(prefix="smix-clear-data-test-") as d:
        for name in ("smix", "xcrun"):
            with open(f"{d}/{name}", "w") as f:
                f.write(f"#!{sys.executable}\n{STAND_IN}")
            os.chmod(f"{d}/{name}", 0o755)
        os.mkdir(f"{d}/out")
        env = {**os.environ, "PATH": f"{d}:{os.environ['PATH']}", "WORLD": d, "FAULT": fault, "SMIX": f"{d}/smix", "OUT": f"{d}/out", "UDID": "U",
               "PORT": "1", "APP": APP, "APP_PATH": "/x.app", "CLEAR_DATA_MOST_ROUNDS": str(rounds), "CLEAR_DATA_PREFS_S": "1",
               "CLEAR_DATA_LABEL_S": "2" if fault == "no-label" else "60", "CLEAR_DATA_LATE_S": "0"}
        if left is not None:  # enough to begin a round, which then outlasts it
            end_in = time.time() + left
        if end_in is not None:
            env["MEASURE_END_AT"] = str(end_in)
        p = subprocess.run([sys.executable, SCRIPT, "run"], env=env, capture_output=True, text=True, timeout=300, check=False)
        asked = ""
        if os.path.exists(f"{d}/asked"):
            with open(f"{d}/asked") as f:
                asked = f.read()
        # each command: its start and how long it took, from the end in ms
        with open(f"{d}/out/commands.tsv") if os.path.exists(f"{d}/out/commands.tsv") else open(os.devnull) as f:
            ENDS[fault] = [(int(a) - (end_in or 0) * 1000, int(b)) for a, b in (x.split("\t")[:2] for x in f)]
        return p.returncode, p.stdout, p.stderr, asked


CASES = {"": {}, "never-written": {}, "late": {"rounds": 3}, "other-value": {}, "control-not-written": {}, "no-label": {}, "clear-fails": {}, "defaults-silent": {}, "defaults-old-words": {}, "defaults-no-key": {},
         "defaults-answers": {}, "old-value-kept": {"rounds": 9},
         "keeps-running": {}, "launchd-silent": {}, "past": {"end_in": 1}, "slow-clear": {"left": 45}}
RAN, ENDS = {}, {}


def good(n, kind, **more):
    row = {"n": n, "kind": kind, "load1": 9.0, "launch": 0, "label": "written-1", "disk": "written-1", "since": "written-0", "before": "nothing read back"}
    if kind != "control":
        row.update(asked="no", ran=kind == "running", clear=0, after_clear="absent")
    return {**row, **more}


def judged(rows):
    with tempfile.NamedTemporaryFile("w", suffix=".jsonl") as f:
        f.write("".join(json.dumps(r) + "\n" for r in rows))
        f.flush()
        p = subprocess.run([sys.executable, SCRIPT, "judge", f.name], capture_output=True, text=True, check=False)
        return p.returncode, p.stdout


class ClearData(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        with ThreadPoolExecutor(5) as pool:
            for name, ran in zip(CASES, pool.map(lambda c: drive(**{"fault": c[0], **c[1]}), CASES.items())):
                RAN[name] = ran

    def said(self, fault, rc, *words):
        got, out, err, asked = RAN[fault]
        self.assertEqual(rc, got, out + err)
        for w in words:
            self.assertIn(w, out)
        return out, asked

    def test_preferences_that_come_back_are_not_the_defect(self):
        out, _ = self.said("", 0, "verdict=not-reproduced control=yes rounds=4 unjudged=0 running=0/2 stopped=0/2")
        self.assertEqual(5, out.count("MEASURE clear-data n="))

    def test_preferences_that_never_come_back_are_the_defect_and_the_app_is_installed_again(self):
        out, asked = self.said("never-written", 0, "verdict=reproduced control=yes", "clear-data-missing n=1", "disk=absent defaults={'domain': 'absent'")
        self.assertIn("sim uninstall", asked)
        self.assertIn("sim install", asked)
        # the control was taken again before the next clear
        self.assertGreaterEqual(out.count("kind=control"), 2)

    def test_what_defaults_says_judges_nothing(self):
        for fault, said in (("", "absent"), ("defaults-old-words", "no-key"), ("defaults-no-key", "no-key"), ("defaults-silent", "unread: exit 1")):
            out, _ = self.said(fault, 0, "verdict=not-reproduced control=yes rounds=4 unjudged=0")
            self.assertEqual(5, out.count(f" defaults={{'domain': '{said}', 'path': '{said}'}}"), out)
        out, _ = self.said("defaults-answers", 0, "verdict=not-reproduced")
        self.assertEqual(5, out.count(" defaults={'domain': 'written-"), out)

    def test_what_the_clear_was_answered_and_what_the_app_still_found(self):
        out, _ = self.said("", 0, "asked=no rounds=4 old_value kept=0 gone=4 other=0 unread=0")
        self.assertEqual(4, out.count("defaults[1:1]"), out)
        # the delete by path answered first in each, and the one by name found nothing
        self.assertEqual(4, out.count("delete=[{'rc': 0"), out)
        self.assertEqual(4, out.count("not found.\"}]") + out.count("not found.'}]"), out)
        # asked of `defaults` on both sides of the clear in every other four rounds only
        out, asked = self.said("old-value-kept", 0, "asked=no rounds=4 old_value kept=4 gone=0", "asked=yes rounds=4 old_value kept=4 gone=0", "verdict=not-reproduced")
        self.assertEqual((4, 4), (out.count(" defaults_before_clear="), out.count(" defaults_after_clear=")))
        self.assertIn("/box/Library/Preferences/" + APP + " fixture-written", asked)

    def test_a_plist_that_only_came_late_is_not_the_defect(self):
        self.said("late", 4, "late: the plist came between", "verdict=not-measured control=yes", "running=0/1", "late=1")

    def test_a_plist_with_another_value_did_come_back(self):
        self.said("other-value", 4, "differs: label=written-", "verdict=not-measured", "running=0/0 stopped=0/0 late=0 differs=4")

    def test_a_control_that_does_not_hold_ends_it_unmeasured(self):
        out, asked = self.said("control-not-written", 4, "the control did not hold", "verdict=not-measured")
        self.assertNotIn("clear-data --device", asked)
        self.assertNotIn("reproduced", out.replace("not-reproduced", ""))

    def test_what_was_not_read_is_no_reading(self):
        for fault, why in (("no-label", "never showed"),):
            self.said(fault, 4, why, "verdict=not-measured")
        for fault, why in (("clear-fails", "sim clear-data ended 1"), ("launchd-silent", "launchd said running=None"), ("keeps-running", "to be stopped and launchd said running=True")):
            self.said(fault, 4, why, "verdict=not-measured")

    def test_no_round_is_begun_without_time_for_it(self):
        _, asked = self.said("past", 4, "stopped=time rounds_done=0", "no control round")
        self.assertNotIn("sim", asked)

    def test_a_round_that_outlasts_the_end_is_cut_there(self):
        out, asked = self.said("slow-clear", 4, "stopped=time in a round", "verdict=not-measured control=yes rounds=0")
        self.assertIn("sim clear-data", asked)
        self.assertEqual([], [x for x in ENDS["slow-clear"] if x[0] >= 0], out)

    def test_the_judge(self):
        self.assertEqual(4, judged([])[0])
        self.assertIn("no control round", judged([])[1])
        rows = [good(0, "control"), good(1, "running"), good(2, "stopped")]
        self.assertEqual(0, judged(rows)[0])
        # the control without its plist: not measured, whatever came after
        rc, out = judged([good(0, "control", disk="absent"), good(1, "running", disk="absent"), good(2, "stopped")])
        self.assertEqual((4, True, False), (rc, "verdict=not-measured" in out, "verdict=reproduced" in out))
        # one way alone was not enough to say it does not happen
        self.assertEqual(4, judged(rows[:2])[0])
        absent, late, control = good(1, "running", disk="absent"), {"kind": "late", "n": 1, "disk": "absent", "after_s": 50}, good(2, "control")
        shown = [rows[0], absent, late, control, good(3, "stopped")]
        rc, out = judged(shown)
        self.assertEqual((0, True, True), (rc, "verdict=reproduced control=yes" in out, "running=1/1 stopped=0/1" in out), out)
        # absent once is not enough: it takes the later look and a control that holds after it
        for why, changed in (("not read again later", [*shown[:2], *shown[3:]]),
                             ("no control after it held", [*shown[:3], shown[4]]),
                             ("no control after it held", [*shown[:3], {**control, "disk": "absent"}, shown[4]]),
                             ("late: the plist came", [shown[0], absent, {**late, "disk": "written-1"}, *shown[3:]])):
            rc, out = judged(changed)
            self.assertNotIn("verdict=reproduced", out)
            self.assertIn(why, out)
        self.assertIn("control=not-every-time", judged([*shown[:3], {**control, "disk": "absent"}, shown[4]])[1])
        for value in ("no-key", "written-0"):
            rc, out = judged([rows[0], good(1, "running", disk=value), rows[2]])
            self.assertEqual((4, True), (rc, "differs=1" in out), out)
        # what the app found before it wrote is counted and changes no verdict
        for before, word in (("written-0", "kept=1"), ("written-x", "other=1"), ("unread", "unread=1")):
            rc, out = judged([rows[0], good(1, "running", before=before), rows[2]])
            self.assertEqual((0, True), (rc, word in next(x for x in out.splitlines() if "asked=no" in x)), out)
        # a value read as unread is neither
        self.assertIn("unjudged=1", judged([*rows, good(3, "running", disk="unread: InvalidFileException")])[1])


if __name__ == "__main__":
    unittest.main()
