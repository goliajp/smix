#!/usr/bin/env python3
"""The M1 measurements against stand-ins.

`measure_m1_a_b` and `measure_m1_c` (scripts/dev/lib/read-back-measure-android.sh
and read-back-measure-m1c.sh) are driven against stand-in `adb` and `smix`
written into a temporary directory; no device, emulator or network is
asked. M1-c judges the fixture's Submit count from the log lines the live
fixture process wrote; the screen's count, read with `uiautomator dump`,
is printed beside it. The stand-in adb's dump answers nothing while the
stand-in runner is up, as a live runner holding UiAutomation does, and
logs that it was asked then. `runner up` relaunches the fixture as a new
process whose count starts again at 0.
"""

import os
import re
import subprocess
import sys
import tempfile

# everything this script makes goes under one directory, removed when it ends
SCRATCH = tempfile.TemporaryDirectory(prefix="smix-read-back-measure-android-test-")

HERE = os.path.dirname(os.path.abspath(__file__))
LIB = os.path.join(HERE, "lib", "read-back-measure-android.sh")
# not shaped like a serial adb hands out: only the stand-in ever sees it
SERIAL = "stand-in-serial-0812"

ADB = r"""#!/bin/sh
echo "$*" >> "$W/adb.log"
case "$*" in
  *"emu avd name") printf 'sim-smix-mini2-android\r\nOK\r\n' ;;
  *"shell pidof dev.smix.fixture") [ -e "$W/pid" ] || exit 1; printf '%s\r\n' "$(cat "$W/pid")" ;;
  *"logcat -d") cat "$W/logcat" ;;
  *"dumpsys activity activities") printf '  mResumedActivity: ActivityRecord{1 u0 dev.smix.fixture/.MainActivity t9}\r\n' ;;
  *"uiautomator dump /dev/tty")
    if [ -e "$W/up" ]; then echo DUMP-WHILE-UP >> "$W/adb.log"; exit 1; fi
    if [ "$WORLD" = nodump ]; then echo "ERROR: null root node returned by UiTestAutomationBridge." >&2; exit 0; fi
    echo "<node text=\"submits $(cat "$W/count")\" />" ;;
  *"am force-stop dev.smix.runner.test") rm -f "$W/up"; if [ "$WORLD" = gone ]; then rm -f "$W/pid"; fi ;;
esac
"""

# a fixture process writes its count to the log the way the fixture does
SMIX = r"""#!/bin/sh
echo "$*" >> "$W/smix.log"
# a command whose first word matches a line of $W/mute does not answer: nothing on stdout
if [ -s "$W/mute" ]; then
  while read -r p; do case "$1" in $p) echo "stand-in: $1 does not answer" >&2; exit 1 ;; esac; done < "$W/mute"
fi
logged() { [ ! -e "$W/nolog" ] || return 0; printf '12-12 05:31:59.123  %s  %s I smix-fixture-submits: submits %s\r\n' "$(cat "$W/pid")" "$(cat "$W/pid")" "$1" >> "$W/logcat"; }
case "$*" in
  "runner up "*)
    touch "$W/up"
    if [ "$WORLD" != quiet ]; then
      echo $(($(cat "$W/pid") + 1)) > "$W/pid"; echo 0 > "$W/count"; [ "$WORLD" = silent ] || logged 0
      echo "[runner] relaunched dev.smix.fixture"
    fi
    echo '{"ok":true}' ;;
  "tap "*)
    if [ -e "$W/up" ]; then echo $(($(cat "$W/count") + 1)) > "$W/count"; logged "$(cat "$W/count")"
      if [ "$WORLD" = alivefails ]; then echo '{"ok":false,"code":"TAP_MISSED"}'; exit 1; fi
      echo '{"ok":true}'; exit 0; fi
    # a tap that reaches the app with no runner up: the none control must not be judged
    if [ "$WORLD" = nonecounts ]; then echo $(($(cat "$W/count") + 1)) > "$W/count"; logged "$(cat "$W/count")"; fi
    # an answer that is not exit 6 with no runner up: the none control must not be judged either
    if [ "$WORLD" = noneanswers ]; then echo '{"ok":true}'; exit 0; fi
    echo '{"ok":false,"code":"RUNNER_UNREACHABLE"}'; exit 6 ;;
  *) echo '{"ok":false,"code":"RUNNER_UNREACHABLE"}'; exit 6 ;;
esac
"""

# before the run: process 4100 shows 5; an older process logged 9 under the
# same tag, and 4100 logged 7 under another tag after its own last count
LOGCAT = (
    "12-12 05:30:00.000  3000  3000 I smix-fixture-submits: submits 9\r\n"
    "12-12 05:30:01.000  4100  4100 I smix-fixture-submits: submits 5\r\n"
    "12-12 05:30:02.000  4100  4100 I other-tag: submits 7\r\n"
)


def drive(fn: str, world: str) -> tuple[str, list[str], str]:
    w = tempfile.mkdtemp(dir=SCRATCH.name)
    for name, body in (("adb", ADB), ("smix", SMIX)):
        with open(os.path.join(w, name), "w") as f:
            f.write(body)
        os.chmod(os.path.join(w, name), 0o755)
    # a count left from before the run: a reading of it is not the start
    for name, body in (("count", "5\n"), ("pid", "4100\n"), ("logcat", LOGCAT)):
        with open(os.path.join(w, name), "w") as f:
            f.write(body)
    out_dir = os.path.join(w, "out")
    os.mkdir(out_dir)
    env = dict(os.environ, PATH=f"{w}:{os.environ['PATH']}", W=w, WORLD=world,
               SMIX=os.path.join(w, "smix"), OUT=out_dir, SERIAL=SERIAL)
    env.pop("ADB", None)
    run = subprocess.run(["bash", "-c", f'set -uo pipefail\nsource "$1"\n{fn}', "drive", LIB],
                         capture_output=True, text=True, env=env, timeout=300)
    assert run.returncode == 0, (fn, run.returncode, run.stderr[-2000:])
    calls = open(os.path.join(w, "adb.log")).read().splitlines()
    assert "DUMP-WHILE-UP" not in calls, calls
    assert calls, "the stand-in adb was never asked"
    no_s = [c for c in calls if not c.startswith(f"-s {SERIAL} ")]
    assert not no_s, no_s
    return run.stdout, calls, out_dir


def control(out: str, which: str) -> str:
    m = re.search(rf"^MEASURE M1-c control={which} (.*)$", out, re.M)
    assert m, out
    return m[1]


def read_files_are_kept(out: str, out_dir: str, expect: int) -> None:
    named = re.findall(r" read_\w+=(submits-read-\d+\.txt)", out)
    assert named, out
    for name in named:
        body = open(os.path.join(out_dir, name)).read()
        assert "== pidof dev.smix.fixture" in body and "== log lines tagged" in body, body
    kept = [n for n in os.listdir(out_dir) if re.fullmatch(r"submits-read-\d+\.txt", n)]
    assert len(kept) == expect, (len(kept), expect)


def cell(line: str) -> str:
    env = dict(os.environ, SERIAL=SERIAL, OUT=SCRATCH.name, SMIX="false")
    run = subprocess.run(["bash", "-c", 'source "$1"\nm1_c_cell "$2"', "cell", LIB, line],
                         capture_output=True, text=True, env=env, timeout=60)
    assert run.returncode == 0, run.stderr
    return run.stdout.strip()


def tallied() -> None:
    # every round the readings print is tallied once, and each counts: these readings drop none
    tally = '\nmeasure_tally k; echo "tally-rc=$?"'
    for fn, heads in (("measure_m1_a_b", ("MEASURE M1-a round=", "MEASURE M1-b line=")), ("measure_m1_c", ("MEASURE M1-c offset=",))):
        out, _, _ = drive(fn + tally, "relaunching")
        n = sum(l.startswith(heads) for l in out.splitlines())
        got = [l for l in out.splitlines() if l.startswith("MEASURE-TALLY ") or l.startswith("tally-rc=")]
        assert n >= 10 and got == [f"MEASURE-TALLY kind=k started={n} counted={n} not_counted=0 unjudged=0", "tally-rc=0"], (fn, n, got)


# the stand-in stops answering the named commands once a control was judged
MUTE_AFTER_CONTROL = ('eval "kept_$(declare -f control_judged)"\n'
                      'control_judged() { kept_control_judged; printf "%s\\n" "$MUTE" > "$W/mute"; }\n')


def stops_answering() -> None:
    # a round counts only when its command answered: a stand-in that stops answering leaves every round it
    # stopped answering not counted, and a job none of whose rounds counted says so by its status
    tally = '\nmeasure_tally k; echo "tally-rc=$?"'
    # forward has no control: the commands go silent from the start; the bare connections are not commands
    out, _, _ = drive('echo "*" > "$W/mute"\nmeasure_m1_a_b' + tally, "relaunching")
    a = len(re.findall(r"^MEASURE M1-a round=", out, re.M))
    b = len(re.findall(r"^MEASURE M1-b line=\d+ exit=1 .* said=no-object", out, re.M))
    got = [l for l in out.splitlines() if l.startswith("MEASURE-TALLY ") or l.startswith("tally-rc=")]
    assert (a, b) == (10, 26) and got == [
        "MEASURE-TALLY kind=k started=36 counted=10 not_counted=26 unjudged=0", "tally-rc=0"], (a, b, got, out[-1500:])
    # dies: the tap goes silent after the two controls; every offset is not counted, and none counted is 77
    out, _, _ = drive(f'export MUTE=tap\n{MUTE_AFTER_CONTROL}measure_m1_c' + tally, "relaunching")
    n = len(re.findall(r"^MEASURE M1-c offset=\d+ms exit=1 ", out, re.M))
    got = [l for l in out.splitlines() if l.startswith("MEASURE-TALLY ") or l.startswith("tally-rc=")]
    assert n == 12 and got == ["MEASURE-TALLY kind=k started=12 counted=0 not_counted=12 unjudged=0", "tally-rc=77"], (n, got, out[-1500:])


def a_count_that_was_not_read() -> None:
    # the tap answers and the fixture's log has no count: what happened to the count is not known, and no round counts
    out, _, _ = drive('eval "kept_$(declare -f control_judged)"\ncontrol_judged() { kept_control_judged; : >"$W/nolog"; }\n'
                      'measure_m1_c\nmeasure_tally k; echo "tally-rc=$?"', "relaunching")
    got = [l for l in out.splitlines() if l.startswith("MEASURE-TALLY ") or l.startswith("tally-rc=")]
    assert got == ["MEASURE-TALLY kind=k started=12 counted=0 not_counted=0 unjudged=12", "tally-rc=77"], got
    assert "MEASURE M1-c cells exit=0,unread:12" in out, out
    assert len(re.findall(r"^MEASURE-UNJUDGED M1-c offset=\d+ms the fixture's count was not read around the tap$", out, re.M)) == 12, out


def main() -> int:
    tallied()
    a_count_that_was_not_read()
    stops_answering()
    out, _, out_dir = drive("measure_m1_c", "relaunching")
    alive = control(out, "alive")
    assert ("exit=0 before=0 before_pid=4101 after=1 after_pid=4101 after_dump=1 "
            "before_up=5 before_up_pid=4100 before_up_dump=5 ") in alive, alive
    none = control(out, "none")
    assert "exit=6 before=1 before_pid=4101 after=1 after_pid=4101 after_dump=1 " in none, none
    offsets = re.findall(r"^MEASURE M1-c offset=\d+ms exit=0 before=0 before_pid=\d+ after=1 ", out, re.M)
    assert len(offsets) == 12, out
    assert "MEASURE M1-c cells exit=0,counted:12" in out, out
    assert "MEASURE-UNJUDGED" not in out, out
    # three reads for each round with a runner up, two for the round without
    read_files_are_kept(out, out_dir, 3 + 2 + 12 * 3)

    # a runner up that does not relaunch the fixture: the start is the live
    # process's own last count, read from its log
    out, _, _ = drive("measure_m1_c", "quiet")
    assert "exit=0 before=5 before_pid=4100 after=6 after_pid=4100 " in control(out, "alive"), out
    assert "MEASURE-UNJUDGED" not in out and "MEASURE M1-c cells exit=0,counted:12" in out, out

    # the screen gives nothing, as on the device: judged from the log, the
    # dump's own words kept
    out, _, out_dir = drive("measure_m1_c", "nodump")
    assert "exit=0 before=0 before_pid=4101 after=1 after_pid=4101 after_dump=unread " in control(out, "alive"), out
    assert "MEASURE-UNJUDGED" not in out and "MEASURE M1-c cells exit=0,counted:12" in out, out
    first = re.search(r" read_after=(\S+)", control(out, "alive"))[1]
    assert "null root node" in open(os.path.join(out_dir, first)).read()

    # the fixture ends with the runner: the reading says gone, the control
    # is not judged and no offset is sent
    out, _, _ = drive("measure_m1_c", "gone")
    assert " after=gone after_pid=- " in control(out, "alive"), out
    assert "MEASURE-UNJUDGED M1-c the controls did not read both outcomes: alive=gone " in out, out
    assert "offset=" not in out, out

    # the relaunched process has logged nothing yet: the count of the one
    # before it is not its count
    out, _, _ = drive("measure_m1_c", "silent")
    assert " before=unread before_pid=4101 " in control(out, "alive"), out
    assert "MEASURE-UNJUDGED M1-c the controls did not read both outcomes: alive=unread " in out, out

    # each half of each control is needed: a none round whose count went up,
    # or an alive round that did not answer exit 0, leaves M1-c unjudged
    out, _, _ = drive("measure_m1_c", "nonecounts")
    assert "MEASURE-UNJUDGED M1-c the controls did not read both outcomes: alive=counted " in out, out
    assert " none=counted " in out and "offset=" not in out, out
    out, _, _ = drive("measure_m1_c", "noneanswers")
    assert "MEASURE M1-c control=none exit=0 " in out, out
    assert "MEASURE-UNJUDGED M1-c the controls did not read both outcomes: alive=counted " in out, out
    assert " none=not-counted " in out and "offset=" not in out, out
    out, _, _ = drive("measure_m1_c", "alivefails")
    assert "MEASURE M1-c control=alive exit=1 " in out, out
    assert "MEASURE-UNJUDGED M1-c the controls did not read both outcomes: alive=counted " in out, out
    assert "offset=" not in out, out

    # gone is its own cell: an ended or replaced process never reads as not-counted
    assert cell("exit=0 before=gone before_pid=- after=gone after_pid=- said={}") == "gone"
    base = "exit=6 before=3 before_pid=4100 after=%s after_pid=%s said={}"
    assert cell(base % ("gone", "-")) == "gone"
    assert cell(base % ("0", "4200")) == "gone"
    assert cell(base % ("3", "4100")) == "not-counted"
    assert cell(base % ("4", "4100")) == "counted"
    assert cell(base % ("unread", "4100")) == "unread"

    out, calls, _ = drive("measure_m1_a_b", "relaunching")
    lines = re.findall(r"^MEASURE M1-b line=\d+ exit=\S+( route=not-runner)? command=\"([^\"]*)\"", out, re.M)
    assert len(lines) == 26 and "MEASURE M1-b lines=26" in out, out
    apart = sorted(cmd.split(" --")[0] for tag, cmd in lines if tag)
    assert apart == ["sim orientation landscape", "sim screenshot"], apart
    assert len(re.findall(r"^MEASURE M1-a round=\d+ ", out, re.M)) == 10, out
    port = re.search(r"^MEASURE M1-a round=1 port=(\d+) ", out, re.M)[1]
    assert f"-s {SERIAL} forward tcp:{port} tcp:28080" in calls, calls
    assert f"-s {SERIAL} forward --remove tcp:{port}" in calls, calls
    print("read-back-measure-android.test: ok")
    return 0


if __name__ == "__main__":
    # one check alone when named
    if len(sys.argv) > 1:
        globals()[sys.argv[1]]()
        sys.exit(0)
    sys.exit(main())
