#!/usr/bin/env python3
"""The read-once measurements read what they are scripted to read.

scripts/dev/lib/read-back-measure-once.sh holds the three device job kinds
that time whether a state a command read back once comes back undone
(M10-M14). Driven here against stand-in `smix`, `adb` and `xcrun` scripts
written into a temporary directory, which keep a small device in files:
no device, emulator or simulator is asked. Checked: each measurement
prints its rounds and its summary for a scripted outcome; a control the
stand-in keeps from reading the other outcome ends the measurement on
MEASURE-UNJUDGED; the decision's numbers; and every adb call names the
job's serial.
"""

import os
import re
import subprocess
import sys
import tempfile

# everything this script makes goes under one directory, removed when it ends
SCRATCH = tempfile.TemporaryDirectory(prefix="smix-read-back-measure-once-test-")

HERE = os.path.dirname(os.path.abspath(__file__))
LIB = os.path.join(HERE, "lib", "read-back-measure-once.sh")
# not shaped like a serial adb or simctl hands out: only the stand-ins see them
SERIAL = "stand-in-serial-0612"
UDID = "STAND-IN-UDID-0612"

# a device kept in files under $STATE; the switches in the environment
# break one part of it on purpose
SMIX = r'''#!/usr/bin/env python3
import json, os, sys, time
a = sys.argv[1:]
st = os.environ["STATE"]
open(os.path.join(st, "smix.log"), "a").write(" ".join(a) + "\n")
def has(n): return os.path.exists(os.path.join(st, n))
def put(n, v="1"): open(os.path.join(st, n), "w").write(v)
def get(n, d=""): return open(os.path.join(st, n)).read() if has(n) else d
def drop(n):
    if has(n): os.remove(os.path.join(st, n))
def env(n): return os.environ.get(n) == "1"
def ok(**k): print(json.dumps(dict(ok=True, verified=True, **k))); sys.exit(0)
w = " ".join(a)
if a[:2] in (["runner", "up"], ["runner", "down"]): ok()
if a[:2] == ["sim", "permission"]:
    if "reset" in a and not env("RESET_DOES_NOTHING"): drop("answered")
    ok()
if a[0] == "tap":
    if a[1] in ("id:fixture_ask_camera", "id:fixture_ask_camera_again", "id:fixture-ask-notifications"):
        put("asks", str(int(get("asks", "0")) + 1))
        if not has("answered"):
            put("popup", "Allow the fixture to use the camera?")
        if a[1].endswith("_again"): put("again")
    if a[1] == "id:fixture_start_sticky": put("sticky")
    ok()
if a[0] == "system-popups":
    t = get("popup")
    p = [{"id": "popup-1", "title": t, "buttons": [{"id": "b-deny", "label": "Don’t allow"}, {"id": "b-allow", "label": "Allow"}]}] if t else []
    print(json.dumps({"popups": p})); sys.exit(0)
if a[0] == "system-popup-action":
    t = get("popup"); drop("popup"); put("answered")
    if has("again"):
        drop("again")
        if env("REASK"): put("popup", t)
    ok()
if a[0] == "tree":
    print(json.dumps({"root": {"identifier": "fixture-ask-count", "label": "asks %s" % get("asks", "0"), "children": []}})); sys.exit(0)
if a[0] == "press-key":
    put("lockstate", "0"); ok()
if a[:2] == ["sim", "launch"]:
    n = int(get("launches", "0")) + 1
    put("launches", str(n))
    if n <= int(os.environ.get("LAUNCH_WORKS_TIMES", "1000")): put("running")
    ok()
if a[:2] == ["sim", "terminate"]:
    drop("running")
    if "--reclaim" in a:
        # as the real command: it ends the process, waits, reads it gone and
        # only then answers; a sticky one comes back after the answer
        time.sleep(int(os.environ.get("TERMINATE_TAKES_MS", "0")) / 1000)
        if has("running"):
            print(json.dumps({"ok": False, "said": "still running"})); sys.exit(1)
        if has("sticky"):
            drop("sticky")
            if os.fork() == 0:
                time.sleep(int(os.environ.get("STICKY_BACK_MS", "0")) / 1000); put("running"); os._exit(0)
    ok()
if a[:2] == ["sim", "push"]:
    if env("PUSH_REVIVES"): put("running")
    if env("PUSH_WAKES"): put("wake", "Awake")
    ok()
if a[:2] == ["sim", "lock"]:
    if not env("LOCK_DOES_NOTHING"): put("wake", "Asleep"); put("keyguard", "true"); put("lockstate", "1")
    ok()
if a[:2] == ["sim", "wake"]:
    put("wake", "Awake"); ok()
if a[:2] == ["sim", "accessibility"]:
    for flag in ("--screen-reader", "--reduce-motion"):
        if flag in a:
            on = a[a.index(flag) + 1] == "on"
            if on or not env("OFF_DOES_NOTHING"): put("a11y", "true" if on else "false")
            ok()
    v = get("a11y", "false") == "true"
    print(json.dumps({"ok": True, "app": {"touchExploration": v, "reduceMotion": v}})); sys.exit(0)
print("stand-in smix does not know: " + w, file=sys.stderr); sys.exit(9)
'''

ADB = r'''#!/bin/sh
echo "$*" >> "$STATE/adb.log"
case "$*" in
  *"emu avd name") printf 'sim-smix-mini2-android\r\nOK\r\n' ;;
  *"shell pidof dev.smix.fixture") [ -e "$STATE/running" ] && echo 4242 || exit 1 ;;
  *"shell dumpsys power") echo "  mWakefulness=$(cat "$STATE/wake" 2>/dev/null || echo Awake)" ;;
  *"shell dumpsys window") echo "    isKeyguardShowing=$(cat "$STATE/keyguard" 2>/dev/null || echo false)" ;;
  *"shell input keyevent 82") [ "$(cat "$STATE/wake" 2>/dev/null)" = Awake ] && echo false > "$STATE/keyguard" ;;
  *"settings get system screen_off_timeout") echo 60000 ;;
  *"settings get global stay_on_while_plugged_in") echo 0 ;;
  *) echo "stand-in adb does not know: $*" >&2; exit 9 ;;
esac
'''

XCRUN = r'''#!/bin/sh
echo "$*" >> "$STATE/xcrun.log"
case "$*" in
  *"launchctl list")
    printf 'PID\tStatus\tLabel\n'
    [ -e "$STATE/running" ] && printf '4242\t0\tUIKitApplication:jp.golia.smix.fixture[1a2b][rb-legacy]\n'
    printf -- '-\t0\tcom.apple.other\n' ;;
  *"notifyutil -g com.apple.springboard.lockstate") echo "com.apple.springboard.lockstate $(cat "$STATE/lockstate" 2>/dev/null || echo 0)" ;;
  *) echo "stand-in xcrun does not know: $*" >&2; exit 9 ;;
esac
'''

SMALL = dict(M10_ROUNDS="2", M10_IOS_ROUNDS="1", M10_WINDOW_MS="600", M11_ROUNDS="2", M11_WINDOW_MS="700",
             M12_ROUNDS="2", M12_IDLE_ROUNDS="1", M12_WINDOW_MS="900", M13_ROUNDS="2", M13_WINDOW_MS="800",
             M13_WAKE_ROUNDS="1", M13_WAKE_WINDOW_MS="900", M13_WAKE_EVERY_MS="300", M14_ROUNDS="2",
             M14_WINDOW_MS="800", CONTROL_WINDOW_MS="2500")


def drive(body: str, **switches: str) -> tuple[subprocess.CompletedProcess, dict]:
    d = tempfile.mkdtemp(dir=SCRATCH.name)
    bin_dir, state, out = (os.path.join(d, n) for n in ("bin", "state", "out"))
    for p in (bin_dir, state, out):
        os.mkdir(p)
    for name, text in (("smix", SMIX), ("adb", ADB), ("xcrun", XCRUN)):
        with open(os.path.join(bin_dir, name), "w") as f:
            f.write(text)
        os.chmod(os.path.join(bin_dir, name), 0o755)
    env = dict(os.environ, PATH=f"{bin_dir}:{os.environ['PATH']}", STATE=state, OUT=out,
               SMIX=os.path.join(bin_dir, "smix"), SERIAL=SERIAL, UDID=UDID, **{**SMALL, **switches})
    for k in ("ADB", "SMIX_E2E_EVIDENCE", "MEASURE_KIND"):
        env.pop(k, None)
    script = f'set -uo pipefail\nsource "$1"\n{body}\necho REACHED THE END\n'
    run = subprocess.run(["bash", "-c", script, "drive", LIB], capture_output=True, text=True, env=env, timeout=240)
    logs = {}
    for n in ("adb", "xcrun", "smix"):
        p = os.path.join(state, n + ".log")
        logs[n] = open(p).read().splitlines() if os.path.exists(p) else []
    assert run.returncode == 0 and "REACHED THE END" in run.stdout, (run.returncode, run.stdout[-2000:], run.stderr[-2000:])
    return run, logs


def summary(out: str, mid: str) -> dict:
    m = re.findall(rf"^MEASURE {mid} summary (.*)$", out, re.M)
    assert len(m) == 1, (mid, out)
    return dict(kv.split("=", 1) for kv in m[0].split())


def rounds(out: str, mid: str) -> list[tuple[str, str]]:
    return re.findall(rf"^MEASURE {mid} round=([\w-]+) back=(yes|no) back_ms=(\S+) looks=[1-9]", out, re.M)


def every_adb_call_names_the_serial(logs: dict) -> None:
    assert logs["adb"], "the stand-in adb was never asked: the check below would pass on nothing"
    bare = [c for c in logs["adb"] if not c.startswith(f"-s {SERIAL} ")]
    assert not bare, bare


def the_decision() -> None:
    run, _ = drive("summary X decides 100 - 300\nsummary Y decides 334\nsummary Z decides - -\n"
                   "summary W decides\nsummary V recorded 900")
    assert summary(run.stdout, "X") == dict(rounds="3", back="2", longest_back_ms="300", hold_needed_ms="450",
                                            row="hold-500ms"), run.stdout
    assert summary(run.stdout, "Y")["row"] == "read-once-came-back-later", run.stdout
    assert summary(run.stdout, "Z") == dict(rounds="2", back="0", longest_back_ms="-", hold_needed_ms="-",
                                            row="none-came-back"), run.stdout
    assert "MEASURE W unreadable no round was answered with verified: true" in run.stdout, run.stdout
    assert summary(run.stdout, "V")["row"] == "recorded-only:read-once-came-back-later", run.stdout


def android_a() -> None:
    # the command answers 600 ms after it was asked and the sticky process
    # is back 150 ms after the answer: counted from the answer that is
    # under 600, counted from the ask it would be at least 750. No lower
    # bound: the stand-in's own exit and msmix's bookkeeping after it come
    # before the stamp of the answer, so a look can read it back under 150
    run, logs = drive("measure_once_android_a", REASK="1", PUSH_REVIVES="1", STICKY_BACK_MS="150",
                      TERMINATE_TAKES_MS="600")
    out = run.stdout
    assert "MEASURE-UNJUDGED" not in out, out
    # the popup the entry asks for again is back at the first look; the
    # controls and both rounds of each measurement are there
    assert [r[1] for r in rounds(out, "M10-android")] == ["yes", "yes", "yes"], out
    assert summary(out, "M10-android")["rounds"] == "2", out
    assert [r[0] for r in rounds(out, "M11-android")] == ["control", "1", "2"], out
    assert summary(out, "M11-android")["back"] == "2", out
    assert re.search(r"^MEASURE M11-android round=1 act_at_ms=200 act_ran_ms=\d+ act=\"and_push\" act_exit=0", out, re.M), out
    assert [r[1] for r in rounds(out, "M12-idle")] == ["no", "yes"], out
    s = summary(out, "M12")
    assert s["rounds"] == "2" and s["back"] == "2" and int(s["longest_back_ms"]) < 600, s
    answered = re.findall(r"^MEASURE M12-sticky round=\d+ counted-from=answer answered_ms=(\d+) t0_from_ask=(\d+)$", out, re.M)
    assert len(answered) == 2 and all(int(ms) >= 600 for ms, _ in answered), out
    # the lower side: the count starts right after the answer, not after the
    # look's setup; an origin taken late opens a gap between the two numbers
    assert all(0 <= int(t0) - int(ms) < 100 for ms, t0 in answered), answered
    # the control's act runs at its offset, and the reading carries when it ran
    ran = re.findall(r"^MEASURE M1[12]-\S+ round=control act_at_ms=300 act_ran_ms=(\d+) ", out, re.M)
    assert len(ran) == 2 and all(300 <= int(t) < 2000 for t in ran), out
    every_adb_call_names_the_serial(logs)


def android_b() -> None:
    run, logs = drive("measure_once_android_b", PUSH_WAKES="1")
    out = run.stdout
    assert "MEASURE-UNJUDGED" not in out, out
    assert re.search(r"^MEASURE M13-android round=1 before back wakefulness=Awake keyguard=false$", out, re.M), out
    assert re.search(r"^MEASURE M13-android round=1 t=\d+ as-asked wakefulness=Asleep keyguard=true$", out, re.M), out
    assert summary(out, "M13-android")["back"] == "2", out
    assert "MEASURE M13-wake screen_off_timeout=60000" in out and "MEASURE M13-wake stay_on_while_plugged_in=0" in out, out
    assert summary(out, "M13-wake")["row"] == "recorded-only:none-came-back", out
    assert summary(out, "M14-android")["back"] == "0", out
    assert [r[1] for r in rounds(out, "M14-android")] == ["yes", "no", "no"], out
    every_adb_call_names_the_serial(logs)


def runner_calls_name_the_simulator_and_a_port(logs: dict) -> None:
    # never a runner down that would end every runner on the machine
    calls = [c.split() for c in logs["smix"] if c.split()[:1] == ["runner"]]
    assert calls, logs["smix"]
    for c in calls:
        assert c[c.index("--device") + 1] == UDID and "--runner-port" in c, c


def ios() -> None:
    run, logs = drive("measure_once_ios_popup")
    out = run.stdout
    assert "MEASURE-UNJUDGED" not in out, out
    assert "MEASURE M10-ios round=control after revoke, reset and a new start: back" in out, out
    assert summary(out, "M10-ios")["back"] == "0", out
    assert re.search(r'^MEASURE M10-ios-again round=1 tap_exit=0 asks_before="asks 3" asks_after="asks 4" popup_back=no', out, re.M), out
    assert "M11-ios" not in out and "M13-ios" not in out and "M14-ios" not in out, out
    runner_calls_name_the_simulator_and_a_port(logs)
    assert not logs["adb"], logs["adb"]

    run, logs = drive("measure_once_ios", PUSH_REVIVES="1")
    out = run.stdout
    assert "MEASURE-UNJUDGED" not in out, out
    assert "M10-ios" not in out, out
    runner_calls_name_the_simulator_and_a_port(logs)
    assert summary(out, "M11-ios")["back"] == "2", out
    assert summary(out, "M13-ios")["back"] == "0", out
    assert summary(out, "M14-ios")["rounds"] == "2", out
    assert logs["xcrun"] and all(f" {UDID} " in f" {c} " for c in logs["xcrun"]), logs["xcrun"]
    assert not logs["adb"], logs["adb"]


def controls_that_read_the_same_outcome() -> None:
    up = "once_android_up\n"
    cases = [
        (up + "m10_android", dict(RESET_DOES_NOTHING="1"), "M10-android the control did not read the popup come back"),
        (up + "m11_android", dict(LAUNCH_WORKS_TIMES="1"), "M11-android the control did not read the process come back"),
        (up + "m12", dict(LAUNCH_WORKS_TIMES="2", M12_IDLE_ROUNDS="1"), "M12 the control did not read the process come back"),
        (up + "m12", dict(STICKY_BACK_MS="0", M12_IDLE_ROUNDS="1"), None),
        (up + "m13_android", dict(LOCK_DOES_NOTHING="1"), "M13-android no round read the screen open before sim lock and locked after it"),
        (up + "m14_android", dict(OFF_DOES_NOTHING="1"), "M14-android the control did not read an app see the screen reader off"),
        ('WORK="$OUT" DEV="$UDID" PORT=1\nm10_ios', dict(RESET_DOES_NOTHING="1"), "M10-ios the control did not read the popup listed again"),
        ('WORK="$OUT" DEV="$UDID" PORT=1\nm11_ios', dict(LAUNCH_WORKS_TIMES="1"), "M11-ios the control did not read the process come back"),
        ('WORK="$OUT" DEV="$UDID" PORT=1\nm14_ios', dict(OFF_DOES_NOTHING="1"), "M14-ios the control did not read an app see reduce motion off"),
    ]
    for body, switches, why in cases:
        run, logs = drive(body, **switches)
        unjudged = re.findall(r"^MEASURE-UNJUDGED (.*)$", run.stdout, re.M)
        if why is None:
            # a sticky process back before the first look is still read as back
            assert not unjudged and summary(run.stdout, "M12")["back"] == "2", run.stdout
            continue
        assert len(unjudged) == 1 and unjudged[0].startswith(why), (switches, run.stdout)
        assert " summary " not in run.stdout, run.stdout
        if logs["adb"]:
            every_adb_call_names_the_serial(logs)


def main() -> int:
    the_decision()
    android_a()
    android_b()
    ios()
    controls_that_read_the_same_outcome()
    print("read-back-measure-once.test: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
