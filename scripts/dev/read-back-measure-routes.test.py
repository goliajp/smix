#!/usr/bin/env python3
"""Read values turning back and judge controls with stand-in adb, smix and curl."""

import os
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor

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
WORLD_SH = r"""if [ -n "${FIELD_CLOCK:-}" ]; then
  IFS= read -r now < "$FIELD_CLOCK"
else
  now=$(perl -MTime::HiRes=time -e 'printf "%d", time() * 1000')
fi
ms=${now#??????????}
fset() { echo "$2 $now $3 $4" > "$W/f_$1"; }
fget() {
  read -r v at later after < "$W/f_$1"
  if [ "$later" != - ] && [ $((now - at)) -ge "$after" ]; then v=$later; fi
  [ "$v" != _ ] || v=
  printf '%s' "$v"
}
# how long after the answer the bouncing world turns a value back: with
# $W/early it already has at the first read
turns=300
[ ! -e "$W/early" ] || turns=-1
"""

# the field and window-size watches share the fixture's clock, advanced between reads
FIELD_TIME = r"""for fn in m3_clear m3_input m3_size resize_back now_ms pause_ms; do
  eval "kept_$(declare -f "$fn")"
done
now_ms() {
  local current
  if [ -n "${FIELD_CLOCK:-}" ]; then
    IFS= read -r current < "$FIELD_CLOCK"
    printf '%s\n' "$current"
  else
    kept_now_ms
  fi
}
pause_ms() {
  if [ -n "${FIELD_CLOCK:-}" ]; then
    [ "$1" -le 0 ] || printf '%s\n' "$(($(now_ms) + $1))" > "$FIELD_CLOCK"
  else
    kept_pause_ms "$1"
  fi
}
with_field_clock() {
  local measure="$1" at previous=0
  shift
  at="$(now_ms)"
  local -x FIELD_CLOCK="$W/$measure-clock" FIELD_ROUND="$1"
  [ ! -e "$FIELD_CLOCK" ] || IFS= read -r previous < "$FIELD_CLOCK"
  printf '%s\n' "$((at > previous ? at : previous))" > "$FIELD_CLOCK"
  "$measure" "$@"
}
m3_clear() { with_field_clock kept_m3_clear "$@"; }
m3_input() { with_field_clock kept_m3_input "$@"; }
m3_size() { with_field_clock kept_m3_size "$@"; }
resize_back() { local -x FIELD_RESTORE=1; kept_resize_back "$@"; }
# In M2 the keyboard follows the explicit raise and hide used to test the count.
eval "fixture_$(declare -f measure_m2_android)"
measure_m2_android() { local -x M2_KEEP_HIDDEN=1; fixture_measure_m2_android "$@"; }
"""

# `front` and `kbd` record the state and when it changed; both turn back after 300 ms in the bouncing world
ADB = r"""#!/bin/sh
echo "$*" >> "$W/adb.log"
. "$W/world.sh"
case "$*" in
  # the bridge answers nothing once the field reads are gone
  *"am stack list") [ -e "$W/nofields" ] || echo "  taskId=5: dev.smix.fixture/.Main $(fget bounds) userId=0" ;;
  *"input text q") [ "$WORLD" = deaf ] || fset fixture_rw_upper "$(fget fixture_rw_upper)Q" - 0 ;;
  *"emu avd name") printf 'sim-smix-mini2-android\r\nOK\r\n' ;;
  *"dumpsys activity activities")
    # a dump whose resumed line has another shape: what is in front is unread
    if [ -n "${BLIND:-}" ]; then echo "  mFocusedApp=null"; exit 0; fi
    read -r pkg at over < "$W/front"
    if [ "$WORLD" = bounce ] && [ "$over" = 1 ] && [ $((now - at)) -gt "$turns" ]; then pkg=com.android.settings; fi
    echo "  ResumedActivity: ActivityRecord{27c u0 $pkg/.Main} t9}" ;;
  *"input keyevent KEYCODE_HOME") [ "$WORLD" = deaf ] || echo "com.launcher $now 0" > "$W/front" ;;
  # away: put down by the back key, which no later read undoes
  *"input keyevent KEYCODE_BACK") [ "$WORLD" = deaf ] || echo "away $now" > "$W/kbd" ;;
  *"logcat -d") cat "$W/route.log" ;;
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
    if [ -e "$W/early" ]; then fset fixture_rw_upper "$t" "$(fget fixture_rw_upper)" 0
    elif [ "$WORLD" = bounce ] && [ "${FIELD_ROUND:-}" != control ]; then fset fixture_rw_upper "$t" REWRITTEN 300
    else fset fixture_rw_upper "$t" - 0; fi ;;
  "fill id:fixture_rw_delayed "*)
    t=${4:-_}; d=$(cat "$W/delay"); old=$(fget fixture_rw_delayed)
    if [ -n "${LATE_CLEAR:-}" ] && [ "$t" = _ ]; then fset fixture_rw_delayed zq-held _ 150
    elif [ "$WORLD" = bounce ] && [ "$t" = _ ]; then
      later=zq-held
      [ "${FIELD_ROUND:-}" != control ] || later=-
      fset fixture_rw_delayed _ "$later" "$turns"
    elif [ "$d" = 0 ] || [ "$WORLD" = deaf ]; then fset fixture_rw_delayed "$t" - 0
    else fset fixture_rw_delayed "${old:-_}" "$t" "$d"; fi ;;
  "window-size "*)
    if [ "$WORLD" = deaf ]; then echo '{"ok":false,"code":"not_a_desktop_window"}'; exit 1; fi
    back="bounds=[0,0][1080,2400]"
    [ "${FIELD_ROUND:-} ${FIELD_RESTORE:-}" != "control " ] || back=-
    fset bounds "bounds=[0,0][${2%x*},${2#*x}]" "$back" "$turns" ;;
  "tap id:fixture_hand_over_next_launch"*) touch "$W/mark" ;;
  "sim launch"* | "run "*)
    over=0; [ -e "$W/mark" ] && over=1; rm -f "$W/mark"
    echo "dev.smix.fixture $now $over" > "$W/front" ;;
  "tap id:fixture_rw_refocus"* | "tap id:fixture_rw_upper"*) echo "up $now" > "$W/kbd" ;;
  # the runner's own log line: the stage is there when the route pressed the key
  "hide-keyboard"*)
    read -r k at < "$W/kbd"; stage=; [ "$k" != up ] || stage=" limitMs=6500 ${KEY_STAGE:-stages=[keyboard-gone=31]}"
    { [ -n "${LOG_ONCE:-}" ] && grep -q 'route=/hide' "$W/route.log"; } || echo "12-15 05:00:00.$ms  1 2 I smix-route: route=/hide-keyboard status=200 tookMs=40$stage" >> "$W/route.log"
    echo "down $now" > "$W/kbd" ;;
  "tap id:fixture_rw_covered "*)
    read -r k at < "$W/kbd"
    # COUNTS_ONCE: the button counts its first tap and no other
    if [ -n "${COUNTS_ONCE:-}" ] && [ "$(cat "$W/count")" != 0 ]; then k=gone; fi
    if [ "$k" = down ]; then echo $(( $(cat "$W/count") + 1 )) > "$W/count"; fi ;;
esac
case "$WORLD $1" in "deaf fill") verified=false ;; esac
[ ! -e "$W/unverified" ] || verified=false
# the verbs a device run kept an answer for print that answer (FIXTURES), the serial made the test's own
real() { sed "s/emulator-5610/$SERIAL/; s/\"verified\": true/\"verified\": $verified/" "$FIXTURES/$1.json"; exit 0; }
case "$1 $2" in "hide-keyboard "*) real hide-keyboard ;; "tap "*) real tap ;; "sim launch") real sim-launch ;; esac
echo "{\"ok\":true,\"verb\":\"stand-in\",\"verified\":$verified,\"why\":null}"
"""

CURL = r"""#!/bin/sh
. "$W/world.sh"
node() { printf '{"identifier":"%s","text":"%s","bounds":{"x":0,"y":%s,"w":200,"h":50},"children":[]},' "$@"; }
read -r k at < "$W/kbd"
if [ "$WORLD" = bounce ] && [ -z "${M2_KEEP_HIDDEN:-}" ] && [ "$k" = down ] && [ $((now - at)) -gt "$turns" ]; then k=up; fi
[ "$WORLD" != deaf ] || k=down
case "$*" in
  */windows) t=1; [ "$k" = up ] && t=2
    echo "{\"status\":\"ok\",\"count\":1,\"windows\":[{\"index\":0,\"type\":$t}]}" ;;
  */tree)
    printf '{"identifier":"root","children":['
    node fixture_rw_refocus "" 100
    { [ -n "${COUNT_HIDDEN:-}" ] && [ "$k" = up ]; } || node fixture_rw_covered_taps "covered taps $(cat "$W/count")" 0
    node fixture_rw_delay "delay $(cat "$W/delay") ms" 200
    [ -e "$W/nofields" ] || node fixture_rw_delayed "$(fget fixture_rw_delayed)" 300
    [ -e "$W/nofields" ] || node fixture_rw_upper "$(fget fixture_rw_upper)" 400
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
    for name, body in (("front", "none 0 0"), ("kbd", "down 0"), ("count", "0"), ("delay", "0"), ("route.log", "no route line yet"),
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
    script = f'{pre}source "$1"\n{FIELD_TIME}\n{fn}\necho REACHED THE END\n'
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


def judged_then(files: str) -> str:
    # <files> appear in the stand-ins' world once a control was judged, and go when the next route begins;
    # the parts that judge each round on its own control are left out
    return ('eval "kept_$(declare -f control_judged)"\neval "kept_$(declare -f m3_route)"\n'
            f'control_judged() {{ kept_control_judged; (cd "$W" && touch {files}); }}\n'
            'm3_route() { (cd "$W" && rm -f early unverified nofields); kept_m3_route "$@"; }\n'
            'measure_m2_android() { :; }\nmeasure_m4_android() { :; }\n')


JOBS = (("measure_routes_a", 4, {"M3-2": "com.android.settings", "M3-8": "com.android.settings", "M3-3": "up"}),
        ("measure_routes_b", 3, {"M3-4": "zq-held", "M3-5": "ABCCONTROLQ", "M3-6": "bounds=[0,0][1080,2400]"}))


def undone_before_the_first_read() -> None:
    # an answer that says the change is there, and a first read that already has another value: undone, at 0 ms
    for fn, n, turned_to in JOBS:
        out, _ = drive("bounce", judged_then("early") + fn + "\nmeasure_tally k", boot_first=True)
        assert not lines(out, "MEASURE-UNJUDGED"), out.stdout
        for rid, to in turned_to.items():
            runs = lines(out, f"MEASURE {rid} run=1 ")
            assert len(runs) == (2 if rid == "M3-3" else 1), (rid, out.stdout[-3000:])
            for run in runs:
                assert f" left_ms=0 left_to={to} before_first_read=yes " in run, (rid, run)
        assert lines(out, "MEASURE-TALLY") == [
            f"MEASURE-TALLY kind=k started={n} counted={n} not_counted=0 unjudged=0"], (n, out.stdout[-900:])


def an_answer_that_claims_nothing() -> None:
    # `verified: false` and no read of the value asked for: the round says nothing of a change undone. `run`
    # answers the runner's /foreground with ok alone, which is its claim, and stays judged
    for fn, n, turned_to in JOBS:
        out, _ = drive("bounce", judged_then("early unverified") + fn + "\nmeasure_tally k", boot_first=True)
        said = [l.split(" ", 1)[1] for l in lines(out, "MEASURE-UNJUDGED")]
        want = {"M3-3": ["M3-3-at-once run=1", "M3-3-up-1s run=1"], "M3-2": []}
        expect = [w for rid in turned_to for w in want.get(rid, [f"{rid} run=1"])]
        why = " its answer claimed no change and no read had the value asked for"
        assert sorted(said) == sorted(w + why for w in expect), (said, out.stdout[-3000:])
        if fn == "measure_routes_a":
            assert " left_ms=0 " in lines(out, "MEASURE M3-2 run=1 ")[0], out.stdout
        assert lines(out, "MEASURE-TALLY") == [f"MEASURE-TALLY kind=k started={n} counted={n - len(expect)} "
                                               f"not_counted=0 unjudged={len(expect)}"], (n, out.stdout[-900:])


def rounds_no_read_gave_a_value() -> None:
    # `verified: true`, and no read finds the field, or the window's bounds: nothing was read, and nothing is counted
    why = " no read after its answer said a value"
    out, _ = drive("bounce", judged_then("nofields") + "measure_routes_b\nmeasure_tally k", boot_first=True)
    assert [l for l in lines(out, "MEASURE-")] == [f"MEASURE-UNJUDGED {rid} run=1{why}" for rid in ("M3-4", "M3-5", "M3-6")] + [
        "MEASURE-TALLY kind=k started=3 counted=0 not_counted=0 unjudged=3"], out.stdout
    out, _ = drive("bounce", 'control_judged() { : >"$W/nofields"; }\nroutes_up && measure_m4_android\nmeasure_tally k')
    late = [f"M4 field=late d={d} run=1" for d in (0, 50, 100, 200, 400, 800)]
    assert lines(out, "MEASURE-") == [f"MEASURE-UNJUDGED {r}{why}" for r in ["M4 field=capitals run=1"] + late] + [
        "MEASURE-TALLY kind=k started=7 counted=0 not_counted=0 unjudged=7"], out.stdout
    # the covered button's count not read while the keyboard is up: whether that tap counted is not known
    out, _ = drive("bounce", "routes_up && measure_m2_android\nmeasure_tally k", COUNT_HIDDEN="1")
    assert lines(out, "MEASURE M2 round=1 control=") == [
        "MEASURE M2 round=1 control=counted judged=yes counted-under-keyboard=unread"], out.stdout
    assert [l.split(":")[0] for l in lines(out, "MEASURE-")] == [
        "MEASURE-UNJUDGED M2 round=1 the count was not read around the tap under the keyboard",
        "MEASURE-TALLY kind=k started=1 counted=0 not_counted=0 unjudged=1"], out.stdout


def each_keyboard_round_says_where_it_started() -> None:
    # the keyboard put down before every round whatever the last one left, read again between the raise and the
    # hide, and the back key read from the runner's log
    out, _ = drive("bounce", "routes_up && m3_hides", MEASURE_ROUNDS="2")
    runs = [l for l in lines(out, "MEASURE M3-3 run=") if "run=control" not in l]
    assert [l.split()[2:4] for l in runs] == [["run=1", "variant=at-once"], ["run=2", "variant=at-once"],
                                              ["run=1", "variant=up-1s"], ["run=2", "variant=up-1s"]], out.stdout
    for run in runs:
        assert " start=down raised=up " in run and " back_key=pressed " in run, run
        waited = int(re.search(r" raise_to_hide_ms=(\d+) ", run)[1])
        assert (waited >= 1000) == ("variant=up-1s" in run), run
        # the clock the job's other lines use, and how long after the answer the first read was back
        assert re.search(r" answered_at_ms=1[0-9]{12} answer_to_first_read_ms=[1-9]\d* ", run), run
    assert not lines(out, "MEASURE-UNJUDGED"), out.stdout

    # a key that used the whole limit up leaves no time for the wait after it: it was pressed all the same
    out, _ = drive("bounce", "routes_up && m3_hides", KEY_STAGE="stoppedBefore=keyboard-gone")
    runs = lines(out, "MEASURE M3-3 run=1 ")
    assert len(runs) == 2 and all(" back_key=pressed " in l for l in runs), runs

    # the log's only line is the control's, and none is new since the last round's: the key is unread, and not the last round's
    out, _ = drive("bounce", "routes_up && m3_hides", LOG_ONCE="1")
    assert " back_key=unread " in lines(out, "MEASURE M3-3 run=1 ")[0], out.stdout

    # a keyboard that will not go down started no round from the state it names; one that never comes up is
    # what an at-once round reads and not a round of the other variant
    why = "the round did not start as its variant says:"
    for reads, unjudged in (
            ("up", [f"M3-3-at-once run=1 {why} start=up raised=up", f"M3-3-up-1s run=1 {why} start=up raised=up"]),
            ("down", [f"M3-3-up-1s run=1 {why} start=down raised=down"])):
        out, _ = drive("bounce", 'eval "kept_$(declare -f read_ime)"\n'
                       f'read_ime() {{ if [ -n "$TURN_BACK" ]; then kept_read_ime; else echo {reads}; fi; }}\n'
                       "routes_up && m3_hides")
        assert [l.split(" ", 1)[1] for l in lines(out, "MEASURE-UNJUDGED")] == unjudged, (reads, out.stdout)


def stops_answering() -> None:
    # a run counts only when the route it asked answered: every run after a control whose route then stops
    # answering is not counted; the M2 rounds, whose control is the round, still count
    for fn, verbs, starts, runs, counted in (
            ("measure_routes_a", "sim run hide-keyboard", ("m3_route", "measure_m2_android"),
             r"^MEASURE M3-\d run=\d+ (?:armed=\S+ |variant=.* )?exit=1 ", r"^MEASURE M2 round=\d+ control=counted "),
            ("measure_routes_b", "fill window-size", ("m3_route", "measure_m4_android", "fixture_fresh"),
             r"^MEASURE (?:M3-\d run=\d+(?: size=\S+)?|M4 field=\S+ (?:d=\d+ )?run=\d+) exit=1 ", None)):
        out, _ = drive("bounce", muted_rounds(verbs, *starts) + fn + '\nmeasure_tally k; echo "tally-rc=$?"', boot_first=True)
        n = len(re.findall(runs, out.stdout, re.M))
        c = len(re.findall(counted, out.stdout, re.M)) if counted else 0
        got = re.findall(r"^MEASURE-TALLY kind=k (.*)\ntally-rc=(\d+)$", out.stdout, re.M)
        want = (f"started={n + c} counted={c} not_counted={n} unjudged=0", "0" if c else "77")
        assert n > 0 and got == [want], (fn, n, c, got, out.stdout[-2000:])


def a_control_only_turns_back_when_it_is_restored() -> None:
    for rid, turn, measure, first in (("M3-4", "hold_now", "m3_clear", "<empty>"),
                                      ("M3-5", "type_q", "m3_input", "ABCCONTROL"),
                                      ("M3-6", "resize_back", "m3_size", "bounds=[0,0][800,600]")):
        out, _ = drive("bounce", f"routes_up\n{turn}() {{ :; }}\nm3_route {rid} {turn} {measure}")
        control = lines(out, f"MEASURE {rid} run=")
        assert len(control) == 1 and " run=control " in control[0], out.stdout
        assert f" first={first} asked={first} asked_ms=0 left_ms=never " in control[0], control[0]
        assert " turned_back_ms=0 " in control[0], control[0]
        unjudged = lines(out, f"MEASURE-UNJUDGED {rid} ")
        assert len(unjudged) == 1 and "the control did not read its own turn back" in unjudged[0], out.stdout


def main() -> int:
    # each check drives a world of its own and mostly waits: three at a time, the first failure raised
    with ThreadPoolExecutor(3) as pool:
        # what the rest of this reads, in the order it reads it
        worlds = [
            pool.submit(drive, "bounce", "measure_routes_a", boot_first=True),
            pool.submit(drive, "deaf", "measure_routes_a"),
            pool.submit(drive, "bounce", "measure_routes_a", BLIND="1"),
            pool.submit(drive, "bounce", "routes_up && measure_m2_android", MEASURE_ROUNDS="2", COUNTS_ONCE="1"),
            pool.submit(drive, "bounce", "measure_routes_b", boot_first=True),
            pool.submit(drive, "bounce", "measure_routes_b", LATE_CLEAR="1"),
            pool.submit(drive, "deaf", "measure_routes_b"),
        ]
        for check in [pool.submit(c) for c in (tallied, undone_before_the_first_read, an_answer_that_claims_nothing,
                                               rounds_no_read_gave_a_value, each_keyboard_round_says_where_it_started,
                                               stops_answering, a_control_only_turns_back_when_it_is_restored)]:
            check.result()
    out, calls = worlds[0].result()
    assert "REACHED THE END" in out.stdout, (out.returncode, out.stdout, out.stderr)
    assert "unbound variable" not in out.stderr, out.stderr
    # the job takes the boot reading itself; a route function takes none
    assert not lines(out, "MEASURE M6"), out.stdout
    assert not lines(out, "MEASURE-UNJUDGED"), out.stdout
    for rid, to in (("M3-2", "com.android.settings"), ("M3-8", "com.android.settings"), ("M3-3", "up")):
        control = lines(out, f"MEASURE {rid} run=control ")
        # the keyboard's two variants each have their control and their round
        each = 2 if rid == "M3-3" else 1
        assert len(control) == each and "turned_back_ms=" in control[0], (rid, out.stdout)
        runs = lines(out, f"MEASURE {rid} run=")
        # one round: one run after the control
        assert len(runs) == 2 * each and runs[1].startswith(f"MEASURE {rid} run=1 "), (rid, out.stdout)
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

    out, calls = worlds[1].result()
    assert "REACHED THE END" in out.stdout, (out.returncode, out.stdout, out.stderr)
    unjudged = sorted(l.split()[1] for l in lines(out, "MEASURE-UNJUDGED"))
    assert unjudged == ["M3-2", "M3-3-at-once", "M3-3-up-1s", "M3-8"], out.stdout
    # the runs after an unseen control are not taken
    assert [l.split()[1] for l in lines(out, "MEASURE M3-")] == ["M3-2", "M3-8", "M3-3", "M3-3", "M3-3"], out.stdout

    deaf = calls

    # the resumed line unmatched: every read of what is in front is unread,
    # never a leave, so the two launch controls are not judged and M3-3,
    # read from the runner's windows, still is
    out, calls = worlds[2].result()
    assert "REACHED THE END" in out.stdout, (out.returncode, out.stdout, out.stderr)
    unjudged = sorted(l.split()[1] for l in lines(out, "MEASURE-UNJUDGED"))
    assert unjudged == ["M3-2", "M3-8"], out.stdout
    for rid in ("M3-2", "M3-8"):
        control = lines(out, f"MEASURE {rid} run=control ")
        assert len(control) == 1 and " left_ms=never " in control[0], (rid, out.stdout)
        assert re.search(r" unread=[1-9]\d* ", control[0]) and "turned_back_ms=" not in control[0], control[0]
    assert len(lines(out, "MEASURE M3-3 run=")) == 4, out.stdout
    deaf += calls

    # two M2 rounds whose second control is not counted: that round alone
    # is unjudged, the first still judged
    out, calls = worlds[3].result()
    assert "REACHED THE END" in out.stdout, (out.returncode, out.stdout, out.stderr)
    assert len(lines(out, "MEASURE M2 round=1 control=counted judged=yes ")) == 1, out.stdout
    assert [l.split()[1:3] for l in lines(out, "MEASURE-UNJUDGED")] == [["M2", "round=2"]], out.stdout
    deaf += calls

    out, calls = worlds[4].result()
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
    assert " first=<empty> asked=<empty> asked_ms=0 left_ms=300 " in lines(out, "MEASURE M3-4 run=1 ")[0], out.stdout
    assert " first=ABC1 asked=ABC1 asked_ms=0 left_ms=300 " in lines(out, "MEASURE M3-5 run=1 ")[0], out.stdout
    assert " first=bounds=[0,0][700,500] asked=bounds=[0,0][700,500] asked_ms=0 left_ms=300 " in lines(out, "MEASURE M3-6 run=1 ")[0], out.stdout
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

    # the clear lands 150 ms after an answer that said it was there, and
    # stays: the round is undone before its first read, the moment the empty
    # field came is kept, and the control still is judged
    out, calls = worlds[5].result()
    assert "REACHED THE END" in out.stdout, (out.returncode, out.stdout, out.stderr)
    m34 = lines(out, "MEASURE M3-4 run=")
    assert len(m34) == 2 and "turned_back_ms=" in m34[0], out.stdout
    assert " asked_ms=150 left_ms=0 left_to=zq-held before_first_read=yes " in m34[1], m34[1]
    bounced += calls

    out, calls = worlds[6].result()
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
    # one check alone when named
    if len(sys.argv) > 1:
        globals()[sys.argv[1]]()
        sys.exit(0)
    sys.exit(main())
