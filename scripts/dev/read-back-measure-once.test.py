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
# smix's own answers from a run on the simulator, as it printed them (the README there)
FIXTURES = os.path.join(HERE, "fixtures", "read-back-measure-once")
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
# an answer as smix prints it: a real one kept from a device run where there is one (FIXTURES), else
# the same shape, an indented object over several lines
def ok(real=None, **k):
    if real:
        sys.stdout.write(open(os.path.join(os.environ["FIXTURES"], real + ".json")).read()); sys.exit(0)
    print(json.dumps(dict(ok=True, verified=True, **k), indent=2)); sys.exit(0)
w = " ".join(a)
if a[:2] in (["runner", "up"], ["runner", "down"]): ok("runner-" + a[1])
if a[:2] == ["sim", "permission"]:
    if "reset" in a and not env("RESET_DOES_NOTHING"): drop("answered")
    ok("sim-permission-" + a[-1] if a[-1] in ("revoke", "reset") else None)
if a[0] == "tap":
    if a[1] in ("id:fixture_ask_camera", "id:fixture_ask_camera_again", "id:fixture-ask-notifications"):
        put("asks", str(int(get("asks", "0")) + 1))
        if not has("answered"):
            put("popup", "Allow the fixture to use the camera?")
        if a[1].endswith("_again"): put("again")
    if a[1] == "id:fixture_start_sticky": put("sticky")
    ok("tap")
if a[0] == "system-popups":
    t = get("popup")
    p = [{"id": "popup-1", "title": t, "buttons": [{"id": "b-deny", "label": "Don’t allow"}, {"id": "b-allow", "label": "Allow"}]}] if t else []
    print(json.dumps({"popups": p})); sys.exit(0)
if a[0] == "system-popup-action":
    t = get("popup"); drop("popup"); put("answered")
    if has("again"):
        drop("again")
        if env("REASK"): put("popup", t)
    ok("system-popup-action")
if a[0] == "tree":
    print(json.dumps({"root": {"identifier": "fixture-ask-count", "label": "asks %s" % get("asks", "0"), "children": []}})); sys.exit(0)
if a[0] == "press-key":
    if not env("UNLOCK_FAILS"): put("lockstate", "0")
    ok("press-key")
if a[:2] == ["sim", "launch"]:
    n = int(get("launches", "0")) + 1
    put("launches", str(n))
    if n <= int(os.environ.get("LAUNCH_WORKS_TIMES", "1000")): put("running")
    ok("sim-launch")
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
    ok("sim-terminate")
if a[:2] == ["sim", "push"]:
    if env("PUSH_REVIVES"): put("running")
    # this one wakes the device once a look after the lock has asked for the second of its two reads, within 20 s
    if env("PUSH_WAKES"):
        end = time.time() + 20
        while "dumpsys window" not in get("adb.log")[int(get("adb-at-lock", "0")):]:
            if time.time() > end: sys.exit(1)
            time.sleep(0.02)
        put("wake", "Awake")
    ok()
if a[:2] == ["sim", "lock"]:
    put("adb-at-lock", str(len(get("adb.log"))))
    n = int(get("locks", "0")) + 1
    put("locks", str(n))
    if not env("LOCK_DOES_NOTHING") and int(os.environ.get("LOCK_UNDONE_TO", "0")) < n < int(os.environ.get("LOCK_UNDONE_AT", "1000")):
        put("wake", "Asleep"); put("keyguard", "false" if env("NO_KEYGUARD") else "true"); put("lockstate", "1")
    if env("NO_KEYGUARD"): ok(after={"locked": False, "screen": "off"})
    ok("sim-lock")
if a[:2] == ["sim", "wake"]:
    put("wake", "Awake"); ok()
if a[:2] == ["sim", "accessibility"]:
    for flag in ("--screen-reader", "--reduce-motion"):
        if flag in a:
            on = a[a.index(flag) + 1] == "on"
            if on or not env("OFF_DOES_NOTHING"): put("a11y", "true" if on else "false")
            ok("sim-accessibility-" + a[a.index(flag) + 1] if flag == "--reduce-motion" else None)
    v = get("a11y", "false") == "true"
    print(json.dumps({"ok": True, "app": {"touchExploration": v, "reduceMotion": v}}, indent=2)); sys.exit(0)
print("stand-in smix does not know: " + w, file=sys.stderr); sys.exit(9)
'''

ADB = r'''#!/bin/sh
echo "$*" >> "$STATE/adb.log"
case "$*" in
  *"emu avd name") printf 'sim-smix-mini2-android\r\nOK\r\n' ;;
  *"shell pidof dev.smix.fixture") [ -e "$STATE/running" ] && echo 4242 || exit 1 ;;
  *"shell dumpsys power") echo "  mWakefulness=$(cat "$STATE/wake" 2>/dev/null || echo Awake)" ;;
  *"shell dumpsys window") echo "    isKeyguardShowing=$(cat "$STATE/keyguard" 2>/dev/null || echo false)" ;;
  *"shell input keyevent 82") [ -n "${UNLOCK_FAILS:-}" ] || [ "$(cat "$STATE/wake" 2>/dev/null)" != Awake ] || echo false > "$STATE/keyguard" ;;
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

# The acts are asked 200 and 300 ms into a window and the looks end with it. A window of 700 ms was over before a busy
# machine had answered the act (2026-12-24, load 58): the last look came 1 ms before the answer.
SMALL = dict(M10_ROUNDS="2", M10_IOS_ROUNDS="1", M10_WINDOW_MS="2500", M11_ROUNDS="2", M11_WINDOW_MS="2500",
             M12_ROUNDS="2", M12_IDLE_ROUNDS="1", M12_WINDOW_MS="2500", M13_ROUNDS="2", M13_WINDOW_MS="2500",
             M13_WAKE_ROUNDS="1", M13_WAKE_WINDOW_MS="2500", M13_WAKE_EVERY_MS="300", M14_ROUNDS="2",
             M14_WINDOW_MS="2500", CONTROL_WINDOW_MS="5000")


def drive(body: str, rc: int = 0, timeout: float = 240, **switches: str) -> tuple[subprocess.CompletedProcess, dict]:
    d = tempfile.mkdtemp(dir=SCRATCH.name)
    bin_dir, state, out = (os.path.join(d, n) for n in ("bin", "state", "out"))
    for p in (bin_dir, state, out):
        os.mkdir(p)
    for name, text in (("smix", SMIX), ("adb", ADB), ("xcrun", XCRUN),
                       ("sysctl", '#!/bin/sh\necho "{ ${LOAD1:-1.00} 1.00 1.00 }"\n')):  # load1 as the test sets it
        with open(os.path.join(bin_dir, name), "w") as f:
            f.write(text)
        os.chmod(os.path.join(bin_dir, name), 0o755)
    env = dict(os.environ, PATH=f"{bin_dir}:{os.environ['PATH']}", STATE=state, OUT=out,
               SMIX=os.path.join(bin_dir, "smix"), SERIAL=SERIAL, UDID=UDID, FIXTURES=FIXTURES, **{**SMALL, **switches})
    for k in ("ADB", "SMIX_E2E_EVIDENCE", "MEASURE_KIND"):
        env.pop(k, None)
    script = f'set -uo pipefail\nsource "$1"\n{body}\necho REACHED THE END\n'
    run = subprocess.run(["bash", "-c", script, "drive", LIB], capture_output=True, text=True, env=env, timeout=timeout)
    logs = {}
    for n in ("adb", "xcrun", "smix"):
        p = os.path.join(state, n + ".log")
        logs[n] = open(p).read().splitlines() if os.path.exists(p) else []
    assert run.returncode == rc and ("REACHED THE END" in run.stdout) == (rc == 0), (run.returncode, run.stdout[-2000:], run.stderr[-2000:])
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


# after the body: the tally of the rounds it ran, and the status measure_tally gave it
TALLY = '\nmeasure_tally k; echo "tally-rc=$?"'


def tallied(out: str, answers: int, counted: int, not_counted: int, unjudged: int, rc: int = 0) -> None:
    # every round of every measurement is answered once and lands in exactly one of the three
    got = re.findall(r"^MEASURE-TALLY kind=k (.*)$\ntally-rc=(\d+)$", out, re.M)
    assert got == [(f"started={answers} counted={counted} not_counted={not_counted} unjudged={unjudged}", str(rc))], (got, out[-1500:])


def a_job_ended_from_outside() -> None:
    # the rounds finished keep their class, the one under way is unjudged, and the class is partly counted only
    # with a control judged and a round counted
    for body, line, tally, rc in (
            ("", "in_flight=0 control=no class=not-counted", "started=0 counted=0 not_counted=0 unjudged=0", 80),
            ("round_started", "in_flight=1 control=no class=not-counted", "started=1 counted=0 not_counted=0 unjudged=1", 80),
            ("control_judged; round_started", "in_flight=1 control=yes class=not-counted",
             "started=1 counted=0 not_counted=0 unjudged=1", 80),
            ("round_started; tally_round 0; round_started; tally_round 1", "in_flight=0 control=no class=not-counted",
             "started=2 counted=1 not_counted=1 unjudged=0", 80),
            ("control_judged; round_started; tally_round 0; round_started", "in_flight=1 control=yes class=partly-counted",
             "started=2 counted=1 not_counted=0 unjudged=1", 79),
            # a tally that does not add up is not made to: two rounds untallied (a round path that skipped its
            # class) and a round tallied that never started are each red, nothing tallied for them
            ("control_judged; round_started; tally_round 0; round_started; round_started",
             "in_flight=2 control=yes class=tally-wrong", "started=3 counted=1 not_counted=0 unjudged=0", 78),
            ("control_judged; round_started; tally_round 0; tally_round 1", "in_flight=-1 control=yes class=tally-wrong",
             "started=1 counted=1 not_counted=1 unjudged=0", 78)):
        run, _ = drive(body + '\nmeasure_reclaimed k; echo "rc=$?"')
        got = [l for l in run.stdout.splitlines() if l.startswith(("MEASURE-RECLAIMED ", "MEASURE-TALLY ", "rc="))]
        assert got == [f"MEASURE-RECLAIMED kind=k {line}", f"MEASURE-TALLY kind=k {tally}", f"rc={rc}"], (body, got)


def the_decision() -> None:
    run, _ = drive("summary X decides 100 - 300\nsummary Y decides 334\nsummary Z decides - -\n"
                   "summary W decides\nsummary V recorded 900")
    assert summary(run.stdout, "X") == dict(rounds="3", back="2", longest_back_ms="300", hold_needed_ms="450",
                                            row="hold-500ms"), run.stdout
    assert summary(run.stdout, "Y")["row"] == "read-once-came-back-later", run.stdout
    assert summary(run.stdout, "Z") == dict(rounds="2", back="0", longest_back_ms="-", hold_needed_ms="-",
                                            row="none-came-back"), run.stdout
    assert "MEASURE W unreadable no round was answered with verified: true and then read" in run.stdout, run.stdout
    assert summary(run.stdout, "V")["row"] == "recorded-only:read-once-came-back-later", run.stdout


def an_answer_is_read_whole() -> None:
    # smix's real answer, many lines, is one object; text around an object, or two objects, is not one,
    # and is kept as the raw text rather than a last object picked out of it
    run, _ = drive('cp "$FIXTURES/sim-lock.json" "$OUT/real.json"; answer real; RC=0; answered real && echo "real answered"\n'
                   'printf \'warning: slow\\n{"ok":true,"verified":true}\\n\' > "$OUT/two.json"; answer two\n'
                   'RC=0; answered two || echo "two not answered"; echo "field=$(field_of two \'o["ok"]\')"')
    out = run.stdout.splitlines()
    assert out[0].startswith('{"ok":true,"device":{') and out[0].endswith('"verified":true,"why":null}'), out
    assert out[1:4] == ["real answered", 'no-object:"warning: slow\\n{\\"ok\\":true,\\"verified\\":true}\\n"',
                        "two not answered"], out
    assert out[4] == "field=-", out


def android_a() -> None:
    # the command answers 4 s after it was asked and the sticky process is back 150 ms after the answer: counted from
    # the answer that is under 4 s, counted from the ask over it. The answer's check takes 1 s, before the looks
    late = 'eval "kept_$(declare -f answered)"\nanswered() { case "$1" in M12-r[0-9]*) sleep 1 ;; esac; kept_answered "$@"; }\n'
    run, logs = drive(late + "measure_once_android_a" + TALLY, REASK="1", PUSH_REVIVES="1", STICKY_BACK_MS="150",
                      TERMINATE_TAKES_MS="4000", M11_WINDOW_MS="5000", M12_WINDOW_MS="5000")
    out = run.stdout
    assert "MEASURE-UNJUDGED" not in out, out
    tallied(out, 6, 6, 0, 0)
    # the popup the entry asks for again is back at the first look; the controls and both rounds of each are there
    assert [r[1] for r in rounds(out, "M10-android")] == ["yes", "yes", "yes"], out
    assert summary(out, "M10-android")["rounds"] == "2", out
    assert [r[0] for r in rounds(out, "M11-android")] == ["control", "1", "2"], out
    assert summary(out, "M11-android")["back"] == "2", out
    assert re.search(r"^MEASURE M11-android round=1 act_at_ms=200 act_ran_ms=\d+ act=\"and_push\" act_exit=0", out, re.M), out
    assert [r[1] for r in rounds(out, "M12-idle")] == ["no", "yes"], out
    s = summary(out, "M12")
    assert s["rounds"] == "2" and s["back"] == "2" and int(s["longest_back_ms"]) < 4000, s
    answered = re.findall(r"^MEASURE M12-sticky round=\d+ counted-from=answer answered_ms=(\d+) t0_from_ask=(\d+)$", out, re.M)
    assert len(answered) == 2 and all(int(ms) >= 4000 for ms, _ in answered), out
    # the count starts right after the answer: an origin taken after its check opens a gap of that second between the two
    assert all(0 <= int(t0) - int(ms) < 1000 for ms, t0 in answered), answered
    # the control's act runs from its offset on, inside its window, and the reading carries when it ran
    ran = re.findall(r"^MEASURE M1[12]-\S+ round=control act_at_ms=300 act_ran_ms=(\d+) ", out, re.M)
    assert len(ran) == 2 and all(300 <= int(t) < 5000 for t in ran), out
    every_adb_call_names_the_serial(logs)


def android_b() -> None:
    run, logs = drive("measure_once_android_b" + TALLY, PUSH_WAKES="1", M13_WINDOW_MS="5000")
    out = run.stdout
    assert "MEASURE-UNJUDGED" not in out, out
    assert re.search(r"^MEASURE M13-android round=1 before back wakefulness=Awake keyguard=false$", out, re.M), out
    tallied(out, 5, 5, 0, 0)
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
    run, logs = drive("measure_once_ios_popup" + TALLY)
    out = run.stdout
    assert "MEASURE-UNJUDGED" not in out, out
    assert "MEASURE M10-ios round=control after revoke, reset and a new start: back" in out, out
    tallied(out, 1, 1, 0, 0)
    assert summary(out, "M10-ios")["back"] == "0", out
    assert re.search(r'^MEASURE M10-ios-again round=1 tap_exit=0 asks_before="asks 3" asks_after="asks 4" popup_back=no', out, re.M), out
    assert "M11-ios" not in out and "M13-ios" not in out and "M14-ios" not in out, out
    runner_calls_name_the_simulator_and_a_port(logs)
    assert not logs["adb"], logs["adb"]

    run, logs = drive("measure_once_ios" + TALLY, PUSH_REVIVES="1")
    out = run.stdout
    assert "MEASURE-UNJUDGED" not in out, out
    assert "M10-ios" not in out, out
    runner_calls_name_the_simulator_and_a_port(logs)
    assert summary(out, "M11-ios")["back"] == "2", out
    # the control reaches its looks on smix's real answer, and its reading names the window it looked in
    assert re.search(r"^MEASURE M11-ios round=control back=yes back_ms=\d+ looks=\d+ window_ms=2500$", out, re.M), out
    assert summary(out, "M13-ios")["back"] == "0", out
    assert summary(out, "M14-ios")["rounds"] == "2", out
    tallied(out, 6, 6, 0, 0)
    assert logs["xcrun"] and all(f" {UDID} " in f" {c} " for c in logs["xcrun"]), logs["xcrun"]
    assert not logs["adb"], logs["adb"]


def an_unlock_that_fails_is_unjudged() -> None:
    # a round whose unlock before the lock left the device locked is said unjudged, and the rounds before it still count
    for body, mid, said in (("once_android_up\nm13_android", "M13-android", "back wakefulness=Awake keyguard=true"),
                            ('WORK="$OUT" DEV="$UDID" PORT=1\nm13_ios', "M13-ios", "as-asked com.apple.springboard.lockstate 1")):
        run, _ = drive(body + TALLY, UNLOCK_FAILS="1")
        unjudged = re.findall(r"^MEASURE-UNJUDGED (.*)$", run.stdout, re.M)
        assert unjudged == [f"{mid} round=2 the unlock before the lock did not read it open: {said}"], (unjudged, run.stdout)
        assert summary(run.stdout, mid)["rounds"] == "1", run.stdout
        tallied(run.stdout, 2, 1, 0, 1)
    # every round answered and none counted: the job is not a measurement, said by its own exit
    run, _ = drive("once_android_up\nm13_android" + TALLY, LOCK_DOES_NOTHING="1")
    tallied(run.stdout, 2, 0, 0, 2, rc=77)


def a_lock_undone_before_the_first_look() -> None:
    # a first look that reads it open after `verified: true` is undone at 0 ms, once another round has read a lock
    for body, mid, said in (("once_android_up\nm13_android", "M13-android", "wakefulness=Awake keyguard=false"),
                            ('WORK="$OUT" DEV="$UDID" PORT=1\nm13_ios', "M13-ios", "com.apple.springboard.lockstate 0")):
        run, _ = drive(body + TALLY, LOCK_UNDONE_AT="2")
        early = f'MEASURE {mid} round=2 left_ms=0 left_to="{said}" before_first_read=yes'
        assert early in run.stdout.splitlines(), run.stdout
        got = summary(run.stdout, mid)
        assert (got["rounds"], got["back"], got["longest_back_ms"]) == ("2", "1", "0"), run.stdout
        tallied(run.stdout, 2, 2, 0, 0)


LOCKS = (("once_android_up\nm13_android", "M13-android"), ('WORK="$OUT" DEV="$UDID" PORT=1\nm13_ios', "M13-ios"))


def a_lock_undone_before_any_was_read_as_asked() -> None:
    # the round undone first is classed once the rounds are over: a later one read the lock, so it counts, at 0 ms
    for body, mid in LOCKS:
        run, _ = drive(body + TALLY, LOCK_UNDONE_TO="1")
        assert re.search(rf"^MEASURE {mid} round=1 left_ms=0 left_to=.* before_first_read=yes$", run.stdout, re.M), run.stdout
        got = summary(run.stdout, mid)
        assert (got["rounds"], got["back"], got["longest_back_ms"]) == ("2", "1", "0"), run.stdout
        assert "MEASURE-UNJUDGED" not in run.stdout, run.stdout
        tallied(run.stdout, 2, 2, 0, 0)
        # a job stopped before that later round leaves it unjudged, and the tally adding up
        run, _ = drive('eval "kept_$(declare -f measure_next)"\n'
                       f'measure_next() {{ [ "$2" = 1 ] || {{ {TALLY.strip()}; exit 3; }}; kept_measure_next "$@"; }}\n{body}',
                       rc=3, LOCK_UNDONE_TO="1")
        tallied(run.stdout, 1, 0, 0, 1, rc=77)
    # an unread first look dates nothing: the first that says a value does, and an undone lock keeps its own time
    for body, mid in LOCKS:
        blink = ('eval "kept_$(declare -f look_after)"\n'
                 'blink() { if [ -e "$OUT/blinked-$R" ]; then "$P"; else : >"$OUT/blinked-$R"; echo "unread blinked"; fi; }\n'
                 'look_after() { R="$2" P="$5"; kept_look_after "$1" "$2" "$3" "$4" blink "${@:6}"; }\n')
        run, _ = drive(blink + body + TALLY, LOCK_UNDONE_AT="2")
        got = summary(run.stdout, mid)
        assert (got["rounds"], got["back"]) == ("2", "1") and int(got["longest_back_ms"]) > 0, run.stdout
        tallied(run.stdout, 2, 2, 0, 0)


# every look after an answer reads nothing, from the start or once a control was judged
BLIND = ('eval "kept_$(declare -f look_after)"\nblind_probe() { echo "unread blinded"; }\n'
         'blind() { look_after() { kept_look_after "$1" "$2" "$3" "$4" blind_probe "${@:6}"; }; }\n')
BLIND_AFTER_CONTROL = BLIND + 'eval "kept_$(declare -f control_judged)"\ncontrol_judged() { kept_control_judged; blind; }\n'


def a_round_whose_looks_read_nothing() -> None:
    # `verified: true` and no look that read the state: the round says nothing of a change undone, and is unjudged
    ios = 'WORK="$OUT" DEV="$UDID" PORT=1\n'
    for hook, body, mid, n in (
            (BLIND_AFTER_CONTROL, "once_android_up\nm10_android", "M10-android", 2),
            (BLIND_AFTER_CONTROL, "once_android_up\nm11_android", "M11-android", 2),
            (BLIND_AFTER_CONTROL, "once_android_up\nm12", "M12-sticky", 2),
            (BLIND + "blind\n", "once_android_up\nm13_android", "M13-android", 2),
            (BLIND + "blind\n", "once_android_up\nm13_wake", "M13-wake", 1),
            (BLIND_AFTER_CONTROL, "once_android_up\nm14_android", "M14-android", 2),
            (BLIND_AFTER_CONTROL, ios + "m10_ios", "M10-ios", 1), (BLIND_AFTER_CONTROL, ios + "m11_ios", "M11-ios", 2),
            (BLIND + "blind\n", ios + "m13_ios", "M13-ios", 2), (BLIND_AFTER_CONTROL, ios + "m14_ios", "M14-ios", 2)):
        run, _ = drive(hook + body + TALLY)
        tallied(run.stdout, n, 0, 0, n, rc=77)
        why = re.findall(rf"^MEASURE-UNJUDGED {mid} round=\d+ no look after its answer read the state$", run.stdout, re.M)
        assert len(why) == n and " summary " not in run.stdout, (mid, run.stdout)
    # a control that read nothing is said so, not taken for a command that did not answer
    for body, why in (("once_android_up\nm14_android", "M14-android the control did not read an app see the screen reader off"),
                      (ios + "m14_ios", "M14-ios the control did not read an app see reduce motion off")):
        run, _ = drive(BLIND + "blind\n" + body)
        assert f"MEASURE-UNJUDGED {why}" in run.stdout and "unreadable" not in run.stdout, run.stdout
    # with no service, rounds that read nothing do not show that the process stays away
    run, _ = drive(BLIND + "blind\nonce_android_up\nm12")
    assert "MEASURE-UNJUDGED M12 the control with no service read 0 of 0 rounds coming back" in run.stdout, run.stdout


def a_device_with_no_lock_screen_is_locked_when_its_screen_is_off() -> None:
    # the answer says there is no lock screen (`locked: false` beside `verified: true`): the screen off is all it claims
    run, _ = drive("once_android_up\nm13_android" + TALLY, NO_KEYGUARD="1")
    assert "MEASURE-UNJUDGED" not in run.stdout, run.stdout
    assert re.search(r"^MEASURE M13-android round=1 t=\d+ as-asked wakefulness=Asleep keyguard=false$", run.stdout, re.M), run.stdout
    assert summary(run.stdout, "M13-android")["back"] == "0", run.stdout
    tallied(run.stdout, 2, 2, 0, 0)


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


# M11-ios's control with a stand-in act (a launch of 0.4 s) and probe; SLOW's first look returns past the act's 300 ms
ACT = 'WORK="$OUT" DEV="$UDID" PORT=1\nios_launch() { : >"$OUT/act-began"; sleep 0.4; : >"$OUT/act-done"; }\n'
BACK_IF = 'if {}; then echo "back pid=1"; else echo "as-asked no-process"; fi'
SLOW = '[ -e "$OUT/slowed" ] || { : >"$OUT/slowed"; sleep 0.5; }; ' + BACK_IF.format('[ -e "$OUT/act-done" ]')
JUDGED, UNJUDGED = r"^MEASURE M11-ios round=control back=yes ", "MEASURE-UNJUDGED M11-ios the control did not read the process come back"


def a_control_is_read_after_its_act() -> None:
    act_drive = lambda probe, before="", **kw: drive(ACT + before + f"ios_pid_probe() {{ {probe}; }}\nm11_ios", M11_WINDOW_MS="3000", **kw)[0].stdout  # noqa: E731
    # the looks read alone: a `back` begun once the act returned counts after a look that read it as asked by the act's start
    out = drive('printf "act-ran-ms 100\\nact-ended-ms 300\\n" >"$OUT/s"; for a in back as-asked; do printf "0 5 %s\\n400 410 back\\n" $a >"$OUT/l"; judge_look "$OUT/l" "$OUT/s"; done')[0].stdout
    assert out.splitlines() == ["410", "REACHED THE END"], out
    # the probe says `back` while the act runs and never once it returned: the control is not judged; once it returned, it is
    out = act_drive(BACK_IF.format('[ -e "$OUT/act-began" ] && [ ! -e "$OUT/act-done" ]'))
    assert re.search(r"^MEASURE M11-ios round=control t=\d+ back pid=1$", out, re.M) and UNJUDGED in out, out
    out = act_drive(BACK_IF.format('[ -e "$OUT/act-done" ]'))
    assert re.search(JUDGED, out, re.M) and "UNJUDGED" not in out, out
    # the first look returns after the act's 300 ms: the act waits for it, and the control is still judged
    out = act_drive(SLOW)
    assert int(re.search(r"^MEASURE M11-ios round=control t=(\d+) as-asked", out, re.M)[1]) > 300 and re.search(JUDGED, out, re.M) and "UNJUDGED" not in out, out
    # no look reads the state: the act is not run, and the control ends unjudged within its window and 20 s
    out = act_drive('echo "unread nothing"', timeout=3 + 20)
    assert re.search(r"^MEASURE M11-ios round=control act_at_ms=300 act_ran_ms=- ", out, re.M) and UNJUDGED in out, out
    # marks a run before left in $OUT neither start the act before the slow first look nor stop it
    out = act_drive(SLOW, ': >"$OUT/M11-ios-rcontrol-act.asked"; : >"$OUT/M11-ios-rcontrol-act.over"\n')
    assert re.search(JUDGED, out, re.M) and "UNJUDGED" not in out, out


def main() -> int:
    for check in (a_job_ended_from_outside, the_decision, an_answer_is_read_whole, an_unlock_that_fails_is_unjudged, a_lock_undone_before_the_first_look,
                  a_lock_undone_before_any_was_read_as_asked, a_round_whose_looks_read_nothing,
                  a_device_with_no_lock_screen_is_locked_when_its_screen_is_off, android_a, android_b, ios, controls_that_read_the_same_outcome, a_control_is_read_after_its_act):
        check()
    print("read-back-measure-once.test: ok")
    return 0


if __name__ == "__main__":
    # one check alone when named
    if len(sys.argv) > 1:
        globals()[sys.argv[1]]()
        sys.exit(0)
    sys.exit(main())
