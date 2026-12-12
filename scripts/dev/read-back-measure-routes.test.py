#!/usr/bin/env python3
"""The route measurements read a value turning back, and say when they cannot.

`measure_routes_a` (scripts/dev/lib/read-back-measure-routes.sh) and
`measure_routes_b` (read-back-measure-routes-b.sh) are each driven for one round against stand-in `adb`, `smix` and `curl` written into a
temporary directory; no device, emulator or network is asked. In one world
the device turns every value back a moment after the command's answer, and
the readings say so; in a world whose reads never change, the controls (the
script turning the value back itself) are not seen and each route prints
MEASURE-UNJUDGED. Every adb call names the job's serial.
"""

import os
import re
import subprocess
import sys
import tempfile

# everything this script makes goes under one directory, removed when it ends
SCRATCH = tempfile.TemporaryDirectory(prefix="smix-read-back-measure-routes-test-")

HERE = os.path.dirname(os.path.abspath(__file__))
LIB = os.path.join(HERE, "lib", "read-back-measure-routes-b.sh")
BOOT_LIB = os.path.join(HERE, "lib", "read-back-measure-boot.sh")
# not shaped like a serial adb hands out: only the stand-in ever sees it
SERIAL = "stand-in-serial-0733"
# smix's real answers from an emulator, printed by the stand-in smix
FIXTURES = os.path.join(HERE, "fixtures", "read-back-measure-android")

# a field is `value at later after` in $W/f_<id>: it reads `later` from
# `after` ms past `at`; `_` is empty
WORLD_SH = r"""now=$(perl -MTime::HiRes=time -e 'printf "%d", time() * 1000')
fset() { echo "$2 $now $3 $4" > "$W/f_$1"; }
fget() {
  read -r v at later after < "$W/f_$1"
  if [ "$later" != - ] && [ $((now - at)) -ge "$after" ]; then v=$later; fi
  [ "$v" != _ ] || v=
  printf '%s' "$v"
}
"""

# the world: files in $W. `front` is the resumed package and the time it
# came forward, `kbd` the keyboard and the time it changed; in the bouncing
# world a hand-over launch and a hidden keyboard turn back after 300 ms
ADB = r"""#!/bin/sh
echo "$*" >> "$W/adb.log"
. "$W/world.sh"
case "$*" in
  *"am stack list") echo "  taskId=5: dev.smix.fixture/.Main $(fget bounds) userId=0" ;;
  *"input text q") [ "$WORLD" = deaf ] || fset fixture_rw_upper "$(fget fixture_rw_upper)Q" - 0 ;;
  *"emu avd name") printf 'sim-smix-mini2-android\r\nOK\r\n' ;;
  *"dumpsys activity activities")
    # a dump whose resumed line has another shape: what is in front is unread
    if [ -n "${BLIND:-}" ]; then echo "  mFocusedApp=null"; exit 0; fi
    read -r pkg at over < "$W/front"
    if [ "$WORLD" = bounce ] && [ "$over" = 1 ] && [ $((now - at)) -gt 300 ]; then pkg=com.android.settings; fi
    echo "  ResumedActivity: ActivityRecord{27c u0 $pkg/.Main} t9}" ;;
  *"input keyevent KEYCODE_HOME") [ "$WORLD" = deaf ] || echo "com.launcher $now 0" > "$W/front" ;;
  *"input tap"*) [ "$WORLD" = deaf ] || { echo "up $now" > "$W/kbd"; fset fixture_rw_delayed zq-held - 0; } ;;
esac
"""

SMIX = r"""#!/bin/sh
echo "$*" >> "$W/smix.log"
# a command whose first word matches a line of $W/mute does not answer: nothing on stdout
if [ -s "$W/mute" ]; then
  while read -r p; do case "$1" in $p) echo "stand-in: $1 does not answer" >&2; exit 1 ;; esac; done < "$W/mute"
fi
. "$W/world.sh"
verified=true
case "$*" in
  "tap id:fixture_rw_hold "*) fset fixture_rw_delayed zq-held - 0 ;;
  "tap id:fixture_rw_empty "*) fset fixture_rw_delayed _ - 0 ;;
  "tap id:fixture_rw_delay_next "*)
    case "$(cat "$W/delay")" in 0) d=50 ;; 50) d=100 ;; 100) d=200 ;; 200) d=400 ;; 400) d=800 ;; *) d=0 ;; esac
    echo "$d" > "$W/delay" ;;
  "fill id:fixture_rw_upper "*)
    t=$(printf '%s' "$4" | tr a-z A-Z)
    if [ "$WORLD" = bounce ]; then fset fixture_rw_upper "$t" REWRITTEN 300; else fset fixture_rw_upper "$t" - 0; fi ;;
  "fill id:fixture_rw_delayed "*)
    t=${4:-_}; d=$(cat "$W/delay"); old=$(fget fixture_rw_delayed)
    if [ -n "${LATE_CLEAR:-}" ] && [ "$t" = _ ]; then fset fixture_rw_delayed zq-held _ 150
    elif [ "$WORLD" = bounce ] && [ "$t" = _ ]; then fset fixture_rw_delayed _ zq-held 300
    elif [ "$d" = 0 ] || [ "$WORLD" = deaf ]; then fset fixture_rw_delayed "$t" - 0
    else fset fixture_rw_delayed "${old:-_}" "$t" "$d"; fi ;;
  "window-size "*)
    if [ "$WORLD" = deaf ]; then echo '{"ok":false,"code":"not_a_desktop_window"}'; exit 1; fi
    fset bounds "bounds=[0,0][${2%x*},${2#*x}]" "bounds=[0,0][1080,2400]" 300 ;;
  "tap id:fixture_hand_over_next_launch"*) touch "$W/mark" ;;
  "sim launch"* | "run "*)
    over=0; [ -e "$W/mark" ] && over=1; rm -f "$W/mark"
    echo "dev.smix.fixture $now $over" > "$W/front" ;;
  "tap id:fixture_rw_refocus"* | "tap id:fixture_rw_upper"*) echo "up $now" > "$W/kbd" ;;
  "hide-keyboard"*) echo "down $now" > "$W/kbd" ;;
  "tap id:fixture_rw_covered "*)
    read -r k at < "$W/kbd"
    # COUNTS_ONCE: the button counts its first tap and no other
    if [ -n "${COUNTS_ONCE:-}" ] && [ "$(cat "$W/count")" != 0 ]; then k=gone; fi
    if [ "$k" = down ]; then echo $(( $(cat "$W/count") + 1 )) > "$W/count"; fi ;;
esac
case "$WORLD $1" in "deaf fill") verified=false ;; esac
# the verbs a device run kept an answer for print that answer (FIXTURES), the serial made the test's own
real() { sed "s/emulator-5610/$SERIAL/" "$FIXTURES/$1.json"; exit 0; }
case "$1 $2" in "hide-keyboard "*) real hide-keyboard ;; "tap "*) real tap ;; "sim launch") real sim-launch ;; esac
echo "{\"ok\":true,\"verb\":\"stand-in\",\"verified\":$verified,\"why\":null}"
"""

CURL = r"""#!/bin/sh
. "$W/world.sh"
node() { printf '{"identifier":"%s","text":"%s","bounds":{"x":0,"y":%s,"w":200,"h":50},"children":[]},' "$@"; }
read -r k at < "$W/kbd"
if [ "$WORLD" = bounce ] && [ "$k" = down ] && [ $((now - at)) -gt 300 ]; then k=up; fi
[ "$WORLD" != deaf ] || k=down
case "$*" in
  */windows) t=1; [ "$k" = up ] && t=2
    echo "{\"status\":\"ok\",\"count\":1,\"windows\":[{\"index\":0,\"type\":$t}]}" ;;
  */tree)
    printf '{"identifier":"root","children":['
    node fixture_rw_refocus "" 100
    node fixture_rw_covered_taps "covered taps $(cat "$W/count")" 0
    node fixture_rw_delay "delay $(cat "$W/delay") ms" 200
    node fixture_rw_delayed "$(fget fixture_rw_delayed)" 300
    node fixture_rw_upper "$(fget fixture_rw_upper)" 400
    node fixture_rw_hold "hold" 500
    echo '{}]}' ;;
esac
"""


def drive(world: str, fn: str, boot_first: bool = False, **extra: str) -> tuple[subprocess.CompletedProcess, list[str]]:
    w = tempfile.mkdtemp(dir=SCRATCH.name)
    with open(os.path.join(w, "world.sh"), "w") as f:
        f.write(WORLD_SH)
    for name, body in (("adb", ADB), ("smix", SMIX), ("curl", CURL),
                       ("sysctl", '#!/bin/sh\necho "{ ${LOAD1:-1.00} 1.00 1.00 }"\n')):  # load1 as the test sets it
        path = os.path.join(w, name)
        with open(path, "w") as f:
            f.write(body)
        os.chmod(path, 0o755)
    for name, body in (("front", "none 0 0"), ("kbd", "down 0"), ("count", "0"), ("delay", "0"),
                       ("f_fixture_rw_delayed", "zq-held 0 - 0"), ("f_fixture_rw_upper", "_ 0 - 0"),
                       ("f_bounds", "bounds=[0,0][1080,2400] 0 - 0")):
        with open(os.path.join(w, name), "w") as f:
            f.write(body + "\n")
    out_dir = os.path.join(w, "out")
    os.mkdir(out_dir)
    env = dict(os.environ, PATH=f"{w}:{os.environ['PATH']}", W=w, WORLD=world, FIXTURES=FIXTURES,
               SMIX=os.path.join(w, "smix"), OUT=out_dir, SERIAL=SERIAL, **{"MEASURE_ROUNDS": "1", **extra})
    env.pop("ADB", None)
    # boot_first: the job's own shape, the boot measurement sourced before
    # the routes under `set -uo pipefail`
    pre = 'set -uo pipefail\nsource "$2"\n' if boot_first else "set -u\n"
    script = f'{pre}source "$1"\n{fn}\necho REACHED THE END\n'
    out = subprocess.run(["bash", "-c", script, "drive", LIB, BOOT_LIB], capture_output=True, text=True,
                         env=env, timeout=300)
    log = os.path.join(w, "adb.log")
    # a job that dies before its first read leaves no log; the end line says so
    calls = open(log).read().splitlines() if os.path.exists(log) else []
    return out, calls


def lines(out: subprocess.CompletedProcess, prefix: str) -> list[str]:
    return [l for l in out.stdout.splitlines() if l.startswith(prefix)]


def tallied() -> None:
    # every run and round the readings print is tallied once, and here all count
    for fn, rounds, extra in (
            ("measure_routes_a", r"^MEASURE (?:M3-\d run=\d+ |M2 round=\d+ control=)", {}),
            ("measure_routes_b", r"^MEASURE (?:M3-\d run=\d+ |M4 field=\S+ (?:d=\d+ )?run=\d+ )", {})):
        out, _ = drive("bounce", fn + '\nmeasure_tally k; echo "tally-rc=$?"', boot_first=True, **extra)
        n = len(re.findall(rounds, out.stdout, re.M))
        got = re.findall(r"^MEASURE-TALLY kind=k (.*)\ntally-rc=(\d+)$", out.stdout, re.M)
        assert n > 0 and got == [(f"started={n} counted={n} not_counted=0 unjudged=0", "0")], (fn, n, got)


def muted_rounds(verbs: str, *starts: str) -> str:
    # the stand-in stops answering <verbs> once a control was judged, and answers again when one of <starts>
    # (a function that runs a control of its own) begins
    hooks = "".join(f'eval "kept_$(declare -f {f})"\n{f}() {{ rm -f "$W/mute"; kept_{f} "$@"; }}\n' for f in starts)
    return (f'eval "kept_$(declare -f control_judged)"\n'
            f'control_judged() {{ kept_control_judged; printf "%s\\n" {verbs} > "$W/mute"; }}\n{hooks}')


def stops_answering() -> None:
    # a run counts only when the route it asked answered: every run after a control whose route then stops
    # answering is not counted; the M2 rounds, whose control is the round, still count
    for fn, verbs, starts, runs, counted in (
            ("measure_routes_a", "sim run hide-keyboard", ("m3_route", "measure_m2_android"),
             r"^MEASURE M3-\d run=\d+ (?:armed=\S+ )?exit=1 ", r"^MEASURE M2 round=\d+ control=counted "),
            ("measure_routes_b", "fill window-size", ("m3_route", "measure_m4_android", "fixture_fresh"),
             r"^MEASURE (?:M3-\d run=\d+(?: size=\S+)?|M4 field=\S+ (?:d=\d+ )?run=\d+) exit=1 ", None)):
        out, _ = drive("bounce", muted_rounds(verbs, *starts) + fn + '\nmeasure_tally k; echo "tally-rc=$?"', boot_first=True)
        n = len(re.findall(runs, out.stdout, re.M))
        c = len(re.findall(counted, out.stdout, re.M)) if counted else 0
        got = re.findall(r"^MEASURE-TALLY kind=k (.*)\ntally-rc=(\d+)$", out.stdout, re.M)
        want = (f"started={n + c} counted={c} not_counted={n} unjudged=0", "0" if c else "77")
        assert n > 0 and got == [want], (fn, n, c, got, out.stdout[-2000:])


def main() -> int:
    tallied()
    stops_answering()
    out, calls = drive("bounce", "measure_routes_a", boot_first=True)
    assert "REACHED THE END" in out.stdout, (out.returncode, out.stdout, out.stderr)
    assert "unbound variable" not in out.stderr, out.stderr
    # the job takes the boot reading itself; a route function takes none
    assert not lines(out, "MEASURE M6"), out.stdout
    assert not lines(out, "MEASURE-UNJUDGED"), out.stdout
    for rid, to in (("M3-2", "com.android.settings"), ("M3-8", "com.android.settings"), ("M3-3", "up")):
        control = lines(out, f"MEASURE {rid} run=control ")
        assert len(control) == 1 and "turned_back_ms=" in control[0], (rid, out.stdout)
        runs = lines(out, f"MEASURE {rid} run=")
        # one round: one run after the control
        assert len(runs) == 2 and runs[1].startswith(f"MEASURE {rid} run=1 "), (rid, out.stdout)
        assert re.search(rf"left_ms=\d+ left_to={re.escape(to)} ", runs[1]), runs[1]
        assert " said={" in runs[1], runs[1]
        # the interval the watch kept, from its own stamps
        kept = re.search(r" interval_ms_median=(\d+) interval_ms_max=(\d+) ", runs[1])
        assert kept and 0 < int(kept[1]) <= int(kept[2]), runs[1]
    m2 = [l for l in lines(out, "MEASURE M2 round=") if " state=" in l]
    assert len(m2) == 2, out.stdout
    assert lines(out, "MEASURE M2 round=1 control=") == [
        "MEASURE M2 round=1 control=counted judged=yes counted-under-keyboard=no"], out.stdout
    assert "count_before=covered_taps_0 count_after=covered_taps_0" in m2[0], m2[0]
    assert "count_before=covered_taps_0 count_after=covered_taps_1" in m2[1], m2[1]
    assert re.search(r"^MEASURE routes-a rounds=1 round_secs=\d+ m2_secs=\d+ setup_secs=\d+ total_secs=\d+$",
                     out.stdout, re.M), out.stdout
    bounced = calls

    out, calls = drive("deaf", "measure_routes_a")
    assert "REACHED THE END" in out.stdout, (out.returncode, out.stdout, out.stderr)
    unjudged = sorted(l.split()[1] for l in lines(out, "MEASURE-UNJUDGED"))
    assert unjudged == ["M3-2", "M3-3", "M3-8"], out.stdout
    # the runs after an unseen control are not taken
    assert [l.split()[1] for l in lines(out, "MEASURE M3-")] == ["M3-2", "M3-8", "M3-3", "M3-3"], out.stdout

    deaf = calls

    # the resumed line unmatched: every read of what is in front is unread,
    # never a leave, so the two launch controls are not judged and M3-3,
    # read from the runner's windows, still is
    out, calls = drive("bounce", "measure_routes_a", BLIND="1")
    assert "REACHED THE END" in out.stdout, (out.returncode, out.stdout, out.stderr)
    unjudged = sorted(l.split()[1] for l in lines(out, "MEASURE-UNJUDGED"))
    assert unjudged == ["M3-2", "M3-8"], out.stdout
    for rid in ("M3-2", "M3-8"):
        control = lines(out, f"MEASURE {rid} run=control ")
        assert len(control) == 1 and " left_ms=never " in control[0], (rid, out.stdout)
        assert re.search(r" unread=[1-9]\d* ", control[0]) and "turned_back_ms=" not in control[0], control[0]
    assert len(lines(out, "MEASURE M3-3 run=")) == 2, out.stdout
    deaf += calls

    # two M2 rounds whose second control is not counted: that round alone
    # is unjudged, the first still judged
    out, calls = drive("bounce", "routes_up && measure_m2_android", MEASURE_ROUNDS="2", COUNTS_ONCE="1")
    assert "REACHED THE END" in out.stdout, (out.returncode, out.stdout, out.stderr)
    assert len(lines(out, "MEASURE M2 round=1 control=counted judged=yes ")) == 1, out.stdout
    assert [l.split()[1:3] for l in lines(out, "MEASURE-UNJUDGED")] == [["M2", "round=2"]], out.stdout
    deaf += calls

    out, calls = drive("bounce", "measure_routes_b", boot_first=True)
    assert "REACHED THE END" in out.stdout, (out.returncode, out.stdout, out.stderr)
    assert "unbound variable" not in out.stderr, out.stderr
    assert not lines(out, "MEASURE M6"), out.stdout
    assert not lines(out, "MEASURE-UNJUDGED"), out.stdout
    for rid, to in (("M3-4", "zq-held"), ("M3-5", "REWRITTEN"), ("M3-6", "bounds=[0,0][1080,2400]")):
        runs = lines(out, f"MEASURE {rid} run=")
        assert len(runs) == 2 and "turned_back_ms=" in runs[0], (rid, out.stdout)
        turned, left = re.search(r" left_ms=(\d+) .* turned_back_ms=(\d+)", runs[0]).groups()[::-1]
        assert int(left) > int(turned), runs[0]
        assert re.search(rf"left_ms=\d+ left_to={re.escape(to)} ", runs[1]), runs[1]
    assert " asked=<empty> " in lines(out, "MEASURE M3-4 run=1 ")[0], out.stdout
    late = lines(out, "MEASURE M4 field=late ")
    # one run at each of the six delays, each arriving no sooner than its
    # delay: both count from the moment the fill was asked, and a read is
    # stamped when it is back
    assert [re.search(r" d=(\d+) ", l)[1] for l in late] == ["0", "50", "100", "200", "400", "800"], late
    for l in late:
        d, arrived = re.search(r" d=(\d+) .*arrived_ms=(\d+) ", l).groups()
        assert int(arrived) >= int(d), l
    assert len(lines(out, "MEASURE M4 control d=0 empty exit=0 ")) == 1, out.stdout
    assert len(lines(out, "MEASURE M4 field=capitals run=1 ")) == 1, out.stdout
    assert len(lines(out, "MEASURE M4 text-size=3 exit=0 ")) == 1, out.stdout
    assert re.search(r"^MEASURE routes-b rounds=1 round_secs=\d+ m4_secs=\d+ setup_secs=\d+ total_secs=\d+$",
                     out.stdout, re.M), out.stdout
    bounced += calls

    # the clear lands 150 ms after its answer and stays: the reads of the
    # text before it are not a leave, and the control still is judged
    out, calls = drive("bounce", "measure_routes_b", LATE_CLEAR="1")
    assert "REACHED THE END" in out.stdout, (out.returncode, out.stdout, out.stderr)
    m34 = lines(out, "MEASURE M3-4 run=")
    assert len(m34) == 2 and "turned_back_ms=" in m34[0], out.stdout
    assert re.search(r" asked_ms=\d+ left_ms=never ", m34[1]), m34[1]
    bounced += calls

    out, calls = drive("deaf", "measure_routes_b")
    assert "REACHED THE END" in out.stdout, (out.returncode, out.stdout, out.stderr)
    unjudged = sorted(l.split()[1] for l in lines(out, "MEASURE-UNJUDGED"))
    assert unjudged == ["M3-4", "M3-5", "M3-6", "M4"], out.stdout
    assert not lines(out, "MEASURE M4 field="), out.stdout

    every = bounced + deaf + calls
    assert len(every) > 20, every
    without_s = [c for c in every if not c.startswith(f"-s {SERIAL} ")]
    assert without_s == [], without_s
    print(f"read-back-measure-routes.test: ok ({len(every)} adb calls, all with -s)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
