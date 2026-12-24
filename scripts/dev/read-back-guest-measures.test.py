#!/usr/bin/env python3
"""The measurements of an emulator's guest (reboot-back, guest-restart,
resumed) against stand-in `smix`, `adb` and `ps`. No device."""

import importlib.util
import os
import sys
import time
import unittest
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "lib"))
from read_back_measure_world import drive  # noqa: E402

APP, AVD = "dev.example.fixture", "sim-test"
# by path, so that a stand-in that is not there is not looked for on this machine
ENV = {"APP": APP, "AVD": AVD, "DEVICE": "emulator-5610", "ADB": "{world}/adb"}

# the guest's life after `reboot`: gone from adb, listed and starting, up
GUEST = r'''
serial = "emulator-5610"
def life():
    """gone | starting | up, by what was asked since the reboot and not by the clock: this machine may be slow"""
    if not st.get("rebooted"):
        return "up"
    if st["looks"] <= 2 or fault == "never-back":
        return "gone"
    return "starting" if st["answers"] < 4 else "up"
def boot_id():
    return "%08d-0000-4000-8000-000000000000" % st.get("boots", 0)
if me == "ps":
    end("qemu-" + "system-aarch64 -avd " + os.environ["AVD"] + " -port 5610")
if me == "adb":
    words = args[2:]
    if words == ["emu", "avd", "name"]:
        end(("another" if fault == "another-avd" else os.environ["AVD"]) + "\nOK")
    if words == ["get-state"]:
        st["looks"] = st.get("looks", 0) + 1
    if life() == "gone":
        end(rc=1, err="error: device '" + serial + "' not found")
    if words == ["get-state"]:
        end("device")
    if words == ["reboot"]:
        st.update(rebooted=True, looks=0, answers=0, boots=st.get("boots", 0) + 1)
        end()
    said = words[1]
    if "boot_id" in said:
        if fault == "first-unread":
            end("\n1\n  Started users state: {0=RUNNING_UNLOCKED}")
        if fault == "state-unread" and life() == "starting":
            end(rc=1)
        if fault == "services-down" and life() == "starting":
            end(boot_id() + "\n\n")
        up = life() == "up"
        end(boot_id() + "\n" + ("1" if up else "") + "\n  Started users state: {0=" + ("RUNNING_UNLOCKED" if up else "RUNNING_LOCKED") + "}")
    if "lock_settings" in said:
        end("" if fault == "credential-unread" else "  CredentialType: " + ("PIN" if fault == "has-a-pin" else "NONE"))
    if "pm list" in said and fault == "packages-unread":
        end(rc=1)
    if "pm list" in said:
        end("package:" + app)
'''
REBOOT = GUEST + r'''
if verb == "sim wake":
    end({"ok": True})
if life() == "up":
    if fault == "control-fails" and verb == "sim launch":
        end({"ok": False, "cause": "device", "message": "no"}, 1)
    end({"ok": True})
st["answers"] = st.get("answers", 0) + 1
if fault == "never-answers":
    let_go()
    time.sleep(60)
said = {"": "the guest is still starting", "says-locked": serial + " is locked - its PIN has not been entered since it booted",
        "has-a-pin": serial + " is locked - its PIN has not been entered since it booted", "credential-unread": serial + " is locked",
        "says-no-activity": app + " has no MAIN activity", "packages-unread": app + " has no MAIN activity", "says-not-running": serial + " is not running"}.get(fault, "the guest is still starting")
end({"ok": False, "cause": "app" if fault in ("says-cause-app", "state-unread", "services-down") else "device", "message": said}, 1)
'''


def reboot(fault="", rounds=2, **env):
    return drive("read-back-measure-reboot-back.py", REBOOT, ("smix", "adb", "ps"), (), "answers.jsonl", fault,
                 **ENV, REBOOT_BACK_MOST_ROUNDS=str(rounds), REBOOT_BACK_WATCH_S="8" if fault == "never-back" else "60", **env)


# a boot: `snapshot` ones start again at the second look under the fault, seen by adb's list, the boot id, the record and the console
RESTART = r'''
serial = "emulator-5610"
if me == "adb" and args[2:] == ["get-state"]:
    st["looks"] = st.get("looks", 0) + 1
came = 1 if st.get("again") and st["looks"] > 2 else 0
def boot_id():
    return "%04d%04d-0000-4000-8000-000000000000" % (st.get("n", 0), came)
if me == "adb":
    words = args[2:]
    if words == ["emu", "avd", "name"]:
        end(os.environ["AVD"] + "\nOK")
    if not st.get("on") or st.get("again") and st["looks"] == 2:
        end(rc=1, err="not found")
    if words == ["get-state"]:
        end("device")
    if "boot_id" in words[1]:
        end("" if fault == "guest-silent" or fault == "falls-silent" and st["looks"] > 1 else boot_id() + "\n1\n  Started users state: {0=RUNNING_UNLOCKED}")
    if "dropbox" in words[1]:
        end("2026-12-24 08:00:00 SYSTEM_BOOT (text, 1 bytes)\n" * (3 + came) + "\nUPTIME 12.5 1.0\nREASON reboot cold")
if verb == "sim boot":
    if fault == "boot-fails" and "--cold" not in args:
        end({"ok": False}, 1)
    n = st.get("n", 0) + 1
    snap = "--cold" not in args and fault != "no-snapshot"
    st.update(n=n, on=True, looks=0, again=fault == "restarts" and "--cold" not in args)
    with open(home + "/" + os.environ["AVD"] + "-%d.log" % n, "w") as f:
        f.write("Successfully loaded snapshot 'default_boot' using 414 ms\n" if snap else "Boot completed in 9 ms\n")
        f.write("Boot completed in 9 ms\n" if snap and fault == "inside-the-boot" else "")
    end({"ok": True, "device": {"id": serial}})
if verb == "sim shutdown":
    st["on"] = False
    end({"ok": fault != "shutdown-fails"}, 1 if fault == "shutdown-fails" else 0)
'''


def restart(fault="", boots=2, **env):
    return drive("read-back-measure-guest-restart.py", RESTART, ("smix", "adb"), (), "boots.jsonl", fault,
                 **ENV, GUEST_RESTART_MOST_BOOTS=str(boots), GUEST_RESTART_WATCH_S="4", CONSOLES="{world}", **env)


RESUMED = r'''
if me == "adb":
    words = args[2:]
    if words == ["emu", "avd", "name"]:
        end(os.environ["AVD"] + "\nOK")
    said = words[1]
    if "version.sdk" in said:
        end("36\n16\nprint" if fault == "another-level" else "37\n17\nprint")
    if "dumpsys window" in said:
        end("mCurrentFocus=Window{1 u0 " + app + "/" + app + ".Main}")
    if "dumpsys power" in said:
        end("mWakefulness=" + ("Awake" if not st.get("locked") or fault == "stays-awake" else "Asleep"))
    if fault == "empty-dump":
        end(rc=1)
    line = "ResumedActivity: ActivityRecord{1 u0 " + ("other.app" if fault == "another-line" else app) + "/.Main t8}"
    end("ACTIVITY MANAGER\n  " + ("" if st.get("locked") or fault == "no-line" else line))
if verb == "sim lock":
    st["locked"] = True
if verb == "sim frontmost":
    end({"ok": True, "frontmost": None if st.get("locked") else "other.app" if fault == "smix-another" else app})
end({"ok": True})
'''


def resumed(fault=""):
    return drive("read-back-measure-resumed.py", RESUMED, ("smix", "adb"), ("37",), "states.jsonl", fault, **ENV)


CASES = {(reboot, f): {} for f in ("", "says-locked", "has-a-pin", "credential-unread", "packages-unread", "state-unread", "says-no-activity", "says-not-running", "says-cause-app", "services-down", "first-unread", "control-fails", "never-back", "another-avd")}
CASES.update({(restart, f): {} for f in ("", "restarts", "inside-the-boot", "no-snapshot", "boot-fails", "guest-silent", "falls-silent", "shutdown-fails")})
CASES.update({(resumed, f): {} for f in ("", "another-level", "another-line", "no-line", "smix-another", "empty-dump", "stays-awake")})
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
        self.assertEqual(rc, r.rc, r.out[-3000:] + r.err[-2000:])
        for w in words:
            self.assertIn(w, r.last, r.out[-3000:])
        return r

    def test_true_sentences_of_a_starting_guest_end_0(self):
        r = self.ended(reboot, "", 0, "verdict=sentences-true", "rounds_judged=2", "locked_said_without_credential=0")
        self.assertEqual(2, r.asked.count("adb -s emulator-5610 reboot"))
        back = [x for x in r.rows if x.get("when") == "back"]
        self.assertTrue(any(x["exit"] != 0 and x["state_before"]["user"] == "RUNNING_LOCKED" for x in back), back)

    def test_each_wrong_sentence_is_named_and_ends_3(self):
        for fault, what in (("says-locked", "locked-without-a-credential"), ("says-no-activity", "no-main-activity-while-installed"),
                            ("says-not-running", "not-running-while-it-runs"), ("says-cause-app", "cause-app-while-starting"), ("services-down", "cause-app-while-starting")):
            r = self.ended(reboot, fault, 3, "verdict=sentences-wrong", "before_wrong=0/")
            self.assertIn(f"what={what}", r.out)
        self.assertNotIn("locked_said_without_credential=0", RAN[reboot, "says-locked"].last)

    def test_locked_is_no_wrong_word_with_a_credential(self):
        self.ended(reboot, "has-a-pin", 0, "locked_said_without_credential=0")

    def test_a_sentence_about_what_was_not_read_is_not_judged(self):
        for fault, why in (("credential-unread", "whether there is a credential was not read"), ("packages-unread", "whether the app is installed was not read"),
                           ("state-unread", "how far the guest was was not read")):
            self.assertIn(why, self.ended(reboot, fault, 4, "verdict=not-measured", "rounds_judged=0").out)
        m = module("read-back-measure-reboot-back.py")
        rows = [{**r, "exit": "timeout", "words": "", "cause": None} if r.get("when") == "back" and r["exit"] != 0 else r for r in RAN[reboot, ""].rows]
        rc, lines = m.judge(rows)
        self.assertEqual((4, True), (rc, "no launch was answered while the guest was starting" in "\n".join(lines)), lines)

    def test_no_round_is_begun_without_the_time_for_it(self):
        end = str(int(time.time()) + 30)
        self.assertNotIn("emulator-5610 reboot", reboot("", MEASURE_END_AT=end).asked)
        self.assertNotIn("sim boot", restart("", MEASURE_END_AT=end).asked)

    def test_reboots_that_show_nothing_are_not_measured(self):
        self.assertIn("did not answer ok", self.ended(reboot, "control-fails", 4, "verdict=not-measured").out)
        r = self.ended(reboot, "never-back", 4, "verdict=not-measured")
        self.assertEqual(1, r.asked.count("emulator-5610 reboot"))
        r = self.ended(reboot, "first-unread", 4, "verdict=not-measured")
        self.assertEqual((True, False), ("the boot id was not read: not rebooted" in r.out, "emulator-5610 reboot" in r.asked))
        r = self.ended(reboot, "another-avd", 4, "verdict=not-measured")
        self.assertNotIn("emulator-5610 reboot", r.asked)
        self.assertEqual(4, module("read-back-measure-reboot-back.py").judge([])[0])

    def test_an_answer_of_the_jobs_guard_is_none_of_smix(self):
        m = module("read-back-measure-reboot-back.py")
        state = {"adb": "device", "user": "RUNNING_LOCKED", "booted": False}
        row = {"round": 1, "when": "back", "command": "launch", "exit": 1, "words": "x is not running", "cause": "device", "state_before": state, "state_after": state,
               "installed": True, "credential": False, "emulator": True}
        self.assertIn("back_wrong=1/1", m.judge([row])[1][-1])
        self.assertIn("back_wrong=0/0", m.judge([{**row, "not_sent": True}])[1][-1])

    def test_a_read_that_did_not_end_is_no_answer(self):
        m = module("read-back-measure-reboot-back.py")
        up = {"adb": "device", "user": "RUNNING_UNLOCKED", "booted": True}
        silent = {"adb": "unread", "user": None, "booted": None}
        row = {"round": 1, "when": "back", "command": "launch", "exit": 1, "words": "x is not running", "cause": "device", "installed": True, "credential": False}
        gone = {**silent, "adb": "absent"}
        for before, after, emulator, why in ((silent, silent, False, True), (gone, gone, None, True), (gone, gone, False, False), (silent, silent, True, False)):
            self.assertEqual(why, bool(m.undecided({**row, "state_before": before, "state_after": after, "emulator": emulator})), (before, after, emulator))
        app = {**row, "cause": "app", "words": "no", "emulator": True}
        self.assertEqual(("", True), (m.wrong({**app, "state_before": silent, "state_after": silent}), bool(m.undecided({**app, "state_before": silent, "state_after": silent}))))
        self.assertEqual("cause-app-while-starting", m.wrong({**app, "state_before": gone, "state_after": gone}))
        # one side read and wrong there, the other not read: neither true nor wrong
        start = {"adb": "device", "user": "RUNNING_LOCKED", "booted": False}
        for one in ({**app, "state_before": silent, "state_after": start}, {**app, "state_before": start, "state_after": silent}, {**row, "state_before": silent, "state_after": up, "emulator": None}):
            self.assertEqual(("", "how far the guest was"), (m.wrong(one), m.undecided(one)), one)
        # up by its flag, with no line of its user: not read, and not a guest that is starting
        half = {**up, "user": None}
        self.assertEqual((False, True, True), (m.starting(half), m.unread(half), bool(m.undecided({**app, "state_before": half, "state_after": half}))))

    def test_a_restart_is_counted_for_the_way_of_booting_it_followed(self):
        self.ended(restart, "", 0, "verdict=counted", "snapshot_restarted=0/1", "cold_restarted=0/1", "snapshot_record_grew=0")
        r = self.ended(restart, "restarts", 0, "snapshot_restarted=1/1", "snapshot_record_grew=1", "cold_restarted=0/1")
        self.assertEqual(2, r.rows[0]["boot_ids"], r.rows)
        r = self.ended(restart, "inside-the-boot", 0, "snapshot_restarted=1/1", "cold_restarted=0/1")
        self.assertEqual((1, 1, True), (r.rows[0]["boot_ids"], r.rows[0]["console_boots"], r.rows[0]["from_snapshot"]))
        # a boot that found no snapshot to load is a cold one, whatever was asked for
        self.ended(restart, "no-snapshot", 4, "snapshot_restarted=0/0", "cold_restarted=0/2")

    def test_boots_that_were_not_read_are_not_measured(self):
        self.ended(restart, "boot-fails", 4, "verdict=not-measured", "snapshot_restarted=0/0")
        self.ended(restart, "guest-silent", 4, "verdict=not-measured")
        self.ended(restart, "falls-silent", 4, "verdict=not-measured", "snapshot_restarted=0/0")
        r = self.ended(restart, "shutdown-fails", 4, "verdict=not-measured")
        self.assertEqual(1, len(r.rows), "a boot was begun while the one before was still on")
        self.assertEqual(4, module("read-back-measure-guest-restart.py").judge([])[0])

    def test_the_resumed_line_is_read_in_both_states(self):
        r = self.ended(resumed, "", 0, "verdict=read", f"u0 {APP}/.Main", "locked=[]")
        self.assertLess(r.asked.index("sim frontmost"), r.asked.index("sim lock"))
        self.assertIn("sim wake", r.asked)

    def test_a_line_smix_does_not_read_ends_3(self):
        for fault in ("another-line", "no-line"):
            self.ended(resumed, fault, 3, "verdict=line-not-as-smix-reads-it")
        self.ended(resumed, "smix-another", 3, "verdict=smix-named-another")

    def test_a_state_that_was_not_there_is_not_measured(self):
        r = self.ended(resumed, "another-level", 4, "verdict=not-measured", "the device is API 36")
        self.assertNotIn("sim launch", r.asked)
        self.ended(resumed, "empty-dump", 4, "verdict=not-measured")
        self.ended(resumed, "stays-awake", 4, "verdict=not-measured")
        m = module("read-back-measure-resumed.py")
        self.assertEqual(4, m.judge("37", [])[0])
        # the kept file holds the app: what the judge says does not hang on who asks
        self.assertEqual((0, None), (m.judge("37", RAN[resumed, ""].rows)[0], os.environ.get("APP")))


if __name__ == "__main__":
    unittest.main()
