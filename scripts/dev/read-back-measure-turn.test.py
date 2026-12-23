#!/usr/bin/env python3
"""The turn measurement reads a turn back when there is one, and only then.

`measure_turn_a`, `measure_turn_b`, `measure_turn_again_a` and
`measure_turn_again_b` from
scripts/dev/lib/read-back-measure-turn.sh, driven against stand-in `adb`
and `smix` written into a temporary directory. The stand-in display is a
file: `sim orientation` writes it, `screencap` reads it, and a scripted
bounce turns it back after a given number of screenshots. No device is
asked.

Checked: the round readings and the count; a bounce leaves the window
state and the logcat excerpt; the control (the script turning the display
back itself, right after the trace first reads it wide, also when that is
not the first look) is read as a turn back, and a control the stand-in
ignores leaves the observations unjudged; the second job needs its matching
first job's control; the readings carry the gaps between looks
and the series its resolution; the push readings; M8-again's steps go out in the
device check's order; every stand-in adb call names the serial.
"""

import os
import re
import subprocess
import sys
import tempfile

SCRATCH = tempfile.TemporaryDirectory(prefix="smix-read-back-measure-turn-test-")
HERE = os.path.dirname(os.path.abspath(__file__))
LIB = os.path.join(HERE, "lib", "read-back-measure-turn.sh")
SERIAL = "stand-in-serial-5572"
# smix's real answers from an emulator, printed by the stand-in smix
FIXTURES = os.path.join(HERE, "fixtures", "read-back-measure-android")

ADB = r"""#!/usr/bin/env python3
import os, struct, sys
d = os.environ["D"]
a = sys.argv[1:]
open(d + "/adb.asked", "a").write(" ".join(a) + "\n")
rest = " ".join(a[2:])
def read(n, dflt=""):
    try: return open(d + "/" + n).read().strip()
    except OSError: return dflt
if rest == "emu avd name" and os.path.exists(d + "/console-hangs"):
    import time; time.sleep(1000)
elif rest == "emu avd name":
    # NAME_SLOW_MS: the name read before each screenshot takes this long
    import time; time.sleep(int(os.environ.get("NAME_SLOW_MS", "0")) / 1000)
    print("sim-smix-mini2-android\r\nOK\r")
elif rest == "exec-out screencap -p":
    orient = read("orient", "portrait")
    seen = int(read("seen", "0")) + 1
    open(d + "/seen", "w").write(str(seen))
    after = os.environ.get("BOUNCE_AFTER")
    if orient == "landscape" and after and seen > int(after):
        orient = "portrait"
        open(d + "/orient", "w").write(orient)
    # the display reaches landscape only from the second screenshot on
    if orient == "landscape" and os.environ.get("WIDE_LATE") and seen == 1:
        orient = "portrait"
    w, h = (2400, 1080) if orient == "landscape" else (1080, 2400)
    sys.stdout.buffer.write(b"\x89PNG\r\n\x1a\n" + b"\0\0\0\rIHDR" + struct.pack(">II", w, h))
elif rest == "shell dumpsys window displays":
    print("WINDOW MANAGER DISPLAY CONTENTS\r\n  mCurrentRotation=ROTATION_0 mLastOrientation=1\r")
elif rest in ("shell settings get system accelerometer_rotation", "shell settings get system user_rotation"):
    print("0\r")
elif rest == "logcat -d -t 200":
    print("I/WindowManager: rotation changed")
elif rest == "shell su 0 id -u":
    print("0")
"""

SMIX = r"""#!/usr/bin/env python3
import json, os, re, sys
d = os.environ["D"]
a = sys.argv[1:]
open(d + "/smix.asked", "a").write(" ".join(a) + "\n")
ok = {"ok": True, "verified": True, "why": None}
def real(name):
    # what smix printed on the emulator (FIXTURES), the serial it names (read from the answer) made the test's own
    text = open(os.path.join(os.environ["FIXTURES"], name + ".json")).read()
    sys.stdout.write(text.replace(json.loads(text)["device"]["id"], os.environ["SERIAL"]))
    sys.exit()
if a[:3] == ["sim", "orientation", "landscape"]:
    n = int(open(d + "/landscapes").read()) + 1 if os.path.exists(d + "/landscapes") else 1
    open(d + "/landscapes", "w").write(str(n))
    if str(n) == os.environ.get("NO_ANSWER_AT"):
        sys.stderr.write("runner http://127.0.0.1:1: the request was sent and no answer came back — timed out\n")
        print(json.dumps({"ok": False, "error": "the request was sent and no answer came back"})); sys.exit(1)
    if os.environ.get("LANDSCAPE_FAILS") and n > 1:
        print(json.dumps({"ok": False, "error": "the display did not turn"}, indent=2)); sys.exit(1)
    if os.environ.get("UNVERIFIED_TALL") and n > 1:
        print(json.dumps(dict(ok, verified=False, why="the display reads taller than wide"))); sys.exit()
    if str(n) == os.environ.get("CONSOLE_HANGS_AT"):
        open(d + "/console-hangs", "w").write("")
if a[:2] == ["sim", "orientation"]:
    if a[2] == "portrait":
        n = int(open(d + "/portraits").read()) + 1 if os.path.exists(d + "/portraits") else 1
        open(d + "/portraits", "w").write(str(n))
        if str(n) == os.environ.get("CONSOLE_HANGS_AT_PORTRAIT"):
            open(d + "/console-hangs", "w").write("")
        if os.environ.get("FAIL_FIRST_PORTRAIT") and n == 1:
            sys.exit(1)
        if os.environ.get("IGNORE_FIRST_PORTRAIT") and n == 1:
            print(json.dumps(ok)); sys.exit()
    open(d + "/orient", "w").write(a[2])
    open(d + "/seen", "w").write("0")
    real("sim-orientation-" + a[2])
elif a[:2] == ["sim", "launch"]:
    attempts = open(d + "/smix.asked").read().splitlines()
    n = sum(line.startswith("sim launch ") for line in attempts)
    if str(n) == os.environ.get("UNVERIFIED_LAUNCH_AT"):
        print(json.dumps(dict(ok, verified=False, why="runner unavailable"))); sys.exit()
    real("sim-launch")
elif a[:2] == ["sim", "push"]:
    title = json.load(open(a[a.index("--payload") + 1]))["message"]["notification"]["title"]
    open(d + "/notifications", "a").write(title + "\n")
elif a[:3] == ["sim", "notification", "list"]:
    titles = open(d + "/notifications").read().split("\n") if os.path.exists(d + "/notifications") else []
    print(json.dumps({"ok": True, "notifications": [{"title": t} for t in titles if t]})); sys.exit()
elif a[:2] == ["sim", "settings"] and not any("=" in x for x in a):
    print(json.dumps(dict(ok, settings={"appearance": "light"}))); sys.exit()
print(json.dumps(ok))
"""


# load1 as the stand-in machine has it: LOAD1, or 20.00 from the LOAD_HIGH_FROM-th read on
SYSCTL = r"""#!/bin/sh
n=$(($(cat "$D/sysctl.n" 2>/dev/null || echo 0) + 1)); echo "$n" > "$D/sysctl.n"
l="${LOAD1:-1.00}"; [ -z "${LOAD_HIGH_FROM:-}" ] || [ "$n" -lt "$LOAD_HIGH_FROM" ] || l=20.00
echo "{ $l 1.00 1.00 }"
"""


def drive(fn: str, **env_extra: str) -> tuple[subprocess.CompletedProcess, list[str], list[str], str]:
    d = tempfile.mkdtemp(dir=SCRATCH.name)
    open(os.path.join(d, "adb.asked"), "w").close()
    for name, text in (("adb", ADB), ("smix", SMIX), ("sysctl", SYSCTL)):
        with open(os.path.join(d, name), "w") as f:
            f.write(text)
        os.chmod(os.path.join(d, name), 0o755)
    env = dict(os.environ, PATH=f"{d}:{os.environ['PATH']}", D=d, SERIAL=SERIAL, FIXTURES=FIXTURES,
               SMIX=os.path.join(d, "smix"), OUT=d, SMIX_E2E_ANDROID="sim-smix-mini2-android", **env_extra)
    for k in ("ADB", "SMIX_E2E_EVIDENCE", "MEASURE_END_AT", "MEASURE_TEARDOWN_RESERVE_S"):
        if k not in env_extra:
            env.pop(k, None)
    script = (f'set -uo pipefail\nsource "$1"\nTURN_TRACE_LOOKS=${{LOOKS:-1}} TURN_LOOK_PAUSE_S=0.1 TURN_ROUNDS=4 PUSH_ROUNDS=2\n'
              f'{fn}\necho REACHED THE END\n')
    out = subprocess.run(["bash", "-c", script, "drive", LIB], capture_output=True, text=True, env=env,
                         timeout=240)
    adb = open(os.path.join(d, "adb.asked")).read().splitlines()
    smix = open(os.path.join(d, "smix.asked")).read().splitlines()
    return out, adb, smix, d


def lines(out: subprocess.CompletedProcess, head: str) -> list[str]:
    return [l for l in out.stdout.splitlines() if l.startswith(head)]


def every_adb_call_names_the_serial(adb: list[str]) -> None:
    assert adb, "the stand-in adb was never asked"
    assert not [c for c in adb if not c.startswith(f"-s {SERIAL} ")], adb


def main() -> int:
    # the display stays wide: no round bounces, the control does; the first
    # job turns 1 and 2 of four after the control
    out, adb, smix, d = drive("measure_turn_a")
    assert "REACHED THE END" in out.stdout, (out.returncode, out.stderr[-800:])
    rounds = [l for l in lines(out, "MEASURE M8 round=") if " exit=" in l]
    assert [l.split()[2] for l in rounds] == ["round=control", "round=1", "round=2"], rounds
    assert all(" bounced=0 " in l for l in rounds[1:]) and " bounced=1 " in rounds[0], rounds
    assert lines(out, "MEASURE M8-control turned back right after the first wide look"), out.stdout
    assert "after +0s (the first wide look) ran: turn_back_control M8" in rounds[0], rounds[0]
    # the control's own turn back is kept apart from the round's turn back after it
    assert os.path.exists(os.path.join(d, "M8-control-turned-back.json")) and os.path.exists(os.path.join(d, "M8-control-back.json"))
    assert all(re.search(r' answer_to_first_look_ms=\d+ gaps_ms="\d+" trace=', l) for l in rounds[1:]), rounds
    # the control round's gap held the command and is left out
    assert ' gaps_ms="" trace=' in rounds[0], rounds[0]
    summary = lines(out, "MEASURE M8 rounds=1-2 of=4 bounced=0 ")
    assert len(summary) == 1 and re.search(r" resolution: gaps=2 gap_ms_median=\d+ gap_ms_max=\d+ answer_to_first_look_ms_max=\d+; a turn back shorter than one gap may be missed, one longer than gap_ms_max is seen$", summary[0]), summary
    assert not lines(out, "MEASURE-UNJUDGED"), out.stdout
    assert not lines(out, "MEASURE M9-push"), out.stdout
    assert sum(c == f"-s {SERIAL} logcat -d -t 200" for c in adb) == 1, adb
    every_adb_call_names_the_serial(adb)

    # the second job puts the state back, turns 3 and 4 with no control of
    # its own, then the pushes
    out, adb, smix, d = drive("measure_turn_b")
    assert "REACHED THE END" in out.stdout, (out.returncode, out.stderr[-800:])
    assert len(lines(out, "MEASURE M8 turns-from=3 re-established the state turn 2 left in the other job: ")) == 1, out.stdout
    verbs = [" ".join(c.split()[:3]) for c in smix]
    assert verbs[:3] == ["runner up --device", "sim launch --device", "sim orientation portrait"], verbs[:3]
    rounds = [l for l in lines(out, "MEASURE M8 round=") if " exit=" in l]
    assert [l.split()[2] for l in rounds] == ["round=3", "round=4"], rounds
    assert lines(out, "MEASURE M8 rounds=3-4 of=4 bounced=0 "), out.stdout
    assert lines(out, "MEASURE-UNJUDGED M8 this job did not run a control"), out.stdout
    assert " control=external " in lines(out, "MEASURE M8 rounds=3-4 of=4 ")[0], out.stdout
    pushes = lines(out, "MEASURE M9-push round=")
    assert len(pushes) == 2 and all("push_exit=0 listed_after_ms=" in l and "=none" not in l for l in pushes), pushes
    assert all(re.search(r" reads=1 interval_ms_median=- interval_ms_max=-$| interval_ms_median=\d+ interval_ms_max=\d+$", l)
               for l in pushes), pushes
    assert sum(c == f"-s {SERIAL} logcat -d -t 200" for c in adb) == 0, adb
    every_adb_call_names_the_serial(adb)

    # every turn falls back after one screenshot: each round is a bounce
    # with its evidence, and each job prints its own count
    out, adb, _, d = drive("measure_turn_a", BOUNCE_AFTER="1")
    assert lines(out, "MEASURE M8 rounds=1-2 of=4 bounced=2 "), out.stdout
    assert sum(c == f"-s {SERIAL} logcat -d -t 200" for c in adb) == 3, adb
    for n in range(1, 4):
        assert "rotation changed" in open(os.path.join(d, f"turn-bounce-{n}-logcat.txt")).read()
        assert "WINDOW MANAGER" in open(os.path.join(d, f"turn-bounce-{n}-window.txt")).read()
    every_adb_call_names_the_serial(adb)
    out, adb, _, _ = drive("measure_turn_b", BOUNCE_AFTER="1")
    assert lines(out, "MEASURE M8 rounds=3-4 of=4 bounced=2 "), out.stdout

    # the control's turn back does not happen: the instrument is not judged
    out, adb, _, _ = drive("measure_turn_a", IGNORE_FIRST_PORTRAIT="1")
    un = lines(out, "MEASURE-UNJUDGED M8 the control turned the display back")
    assert len(un) == 1, out.stdout
    assert not lines(out, "MEASURE M8-control"), out.stdout
    every_adb_call_names_the_serial(adb)

    # the name read before each screenshot takes 600 ms: the first look's
    # moment is after it, so the answer-to-first-look wait counts it
    out, adb, _, _ = drive("measure_turn_a", NAME_SLOW_MS="600")
    firsts = [int(m) for m in re.findall(r" answer_to_first_look_ms=(\d+) ", out.stdout)]
    assert len(firsts) == 3 and min(firsts) >= 600, firsts

    # the display reads wide only from the second look: the control waits
    # for that look, then the third look reads the turn back
    out, adb, _, _ = drive("measure_turn_a", WIDE_LATE="1", LOOKS="2")
    rounds = [l for l in lines(out, "MEASURE M8 round=") if " exit=" in l]
    assert "after +1s (the first wide look) ran: turn_back_control M8" in rounds[0], rounds[0]
    assert " bounced=1 " in rounds[0], rounds[0]
    assert lines(out, "MEASURE M8-control turned back right after the first wide look"), out.stdout
    assert not lines(out, "MEASURE-UNJUDGED"), out.stdout

    # each round said `verified: true` and its first look read the display tall: turned back before it
    assert all(" verified=True " in l and " bounced=1 left_ms=0 left_to=tall before_first_read=yes " in l
               for l in rounds[1:]), rounds
    assert "before_first_read" not in rounds[0], rounds[0]
    assert lines(out, "MEASURE M8 rounds=1-2 of=4 bounced=2 "), out.stdout

    # the display never reads wide: the control never runs and the
    # instrument is not judged
    out, adb, smix, _ = drive("measure_turn_a", BOUNCE_AFTER="0")
    portraits = [c for c in smix if c.startswith("sim orientation portrait")]
    assert len(portraits) == 3 and not lines(out, "MEASURE M8-control"), smix
    assert len(lines(out, "MEASURE-UNJUDGED M8 the display never read wide in the control round, so the control did not run")) == 1, out.stdout
    assert not lines(out, "MEASURE-UNJUDGED M8 the control turned"), out.stdout

    # the control the stand-in ignores leaves the display wide on the next
    # look too: the control still runs once in its round, not once per wide look
    out, adb, smix, _ = drive("measure_turn_a", IGNORE_FIRST_PORTRAIT="1", LOOKS="2")
    portraits = [c for c in smix if c.startswith("sim orientation portrait")]
    assert len(portraits) == 4, smix

    # Every round is tallied. A missing control keeps otherwise readable
    # turns in the log but cannot turn them into counted results.
    for fn, env, control, tally in (
        ("measure_turn_a", {}, "matched", "started=2 counted=2 not_counted=0 unjudged=0 rc=0"),
        ("measure_turn_a", {"LANDSCAPE_FAILS": "1"}, "matched", "started=2 counted=0 not_counted=2 unjudged=0 rc=77"),
        ("measure_turn_a", {"IGNORE_FIRST_PORTRAIT": "1"}, "unjudged", "started=2 counted=0 not_counted=0 unjudged=2 rc=77"),
        ("measure_turn_a", {"BOUNCE_AFTER": "0"}, "unjudged", "started=2 counted=0 not_counted=0 unjudged=2 rc=77"),
        ("measure_turn_a", {"FAIL_FIRST_PORTRAIT": "1", "BOUNCE_AFTER": "1"}, "unjudged", "started=2 counted=0 not_counted=0 unjudged=2 rc=77"),
        ("measure_turn_a", {"UNVERIFIED_TALL": "1"}, "matched", "started=2 counted=0 not_counted=0 unjudged=2 rc=77"),
        ("measure_turn_b", {}, "external", "started=2 counted=0 not_counted=0 unjudged=2 rc=77"),
    ):
        assert_turn_tally(fn, control, tally, **env)

    # M8-again: the device check's steps in its order, then the same
    # series, in two jobs that each take the steps the same way
    for fn, turns in (("measure_turn_again_a", "1-2"), ("measure_turn_again_b", "3-4")):
        m8_again(fn, turns)
    failed_setup, _, calls, _ = drive('measure_turn_again_a; echo "rc=$?"', UNVERIFIED_LAUNCH_AT="6")
    assert lines(failed_setup, "rc=") == ["rc=77"], failed_setup.stdout
    assert lines(failed_setup, "MEASURE-UNJUDGED M8-again stopped before the series: EARLIER-LAUNCH-6 "), failed_setup.stdout
    assert sum(call.startswith("sim launch ") for call in calls) == 6, calls
    assert not any(call.startswith("sim orientation ") for call in calls), calls
    print("read-back-measure-turn.test: ok")
    return 0


def assert_turn_tally(fn: str, control: str, tally: str, **env: str) -> None:
    out, _, _, _ = drive(f'{fn}\nmeasure_tally k; echo "rc=$?"', **env)
    got = re.findall(r"^MEASURE-TALLY kind=k (.*)\n(rc=\d+)$", out.stdout, re.M)
    assert [" ".join(g) for g in got] == [tally], (got, out.stdout[-800:])
    summary = lines(out, "MEASURE M8 rounds=")
    assert len(summary) == 1 and f" control={control} " in summary[0], summary


def m8_again(fn: str, turns: str) -> None:
    out, adb, smix, _ = drive(fn)
    assert "REACHED THE END" in out.stdout, (out.returncode, out.stderr[-800:])
    verbs = [" ".join(c.split()[:2]) for c in smix]
    first = verbs.index("sim orientation")
    before = verbs[:first]
    assert before[:4] == ["sim settings"] * 3 + ["runner up"], before
    assert before.count("sim terminate") == 20 and before.count("sim launch") == 20 and before.count("tree --device") == 40, before
    assert before[-9:] == ["fill id:fixture_input", "hide-keyboard --device", "tap id:fixture_submit",
                           "tap label:open-scroll", "tap id:scroll_row_0", "scroll id:scroll_row_30",
                           "tap id:scroll_row_30", "swipe --direction", "press-key back"], before[-9:]
    assert len(lines(out, "MEASURE M8-again step=EARLIER-")) == 3 + 80 + 9, out.stdout
    assert lines(out, f"MEASURE M8-again rounds={turns} of=4 bounced=0 "), out.stdout
    rounds = [l.split()[2] for l in lines(out, "MEASURE M8-again round=") if " exit=" in l]
    assert rounds == (["round=control", "round=1", "round=2"] if turns == "1-2" else ["round=3", "round=4"]), rounds
    every_adb_call_names_the_serial(adb)


if __name__ == "__main__":
    sys.exit(main())
