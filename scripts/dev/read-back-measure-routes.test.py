#!/usr/bin/env python3
"""The route measurements read a value turning back, and say when they cannot.

`measure_routes_a` (scripts/dev/lib/read-back-measure-routes.sh) is driven
for one round against stand-in `adb`, `smix` and `curl` written into a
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
LIB = os.path.join(HERE, "lib", "read-back-measure-routes.sh")
# not shaped like a serial adb hands out: only the stand-in ever sees it
SERIAL = "stand-in-serial-0733"

# the world: files in $W. `front` is the resumed package and the time it
# came forward, `kbd` the keyboard and the time it changed; in the bouncing
# world a hand-over launch and a hidden keyboard turn back after 300 ms
ADB = r"""#!/bin/sh
echo "$*" >> "$W/adb.log"
now=$(perl -MTime::HiRes=time -e 'printf "%d", time() * 1000')
case "$*" in
  *"emu avd name") printf 'sim-smix-mini2-android\r\nOK\r\n' ;;
  *ResumedActivity*)
    read -r pkg at over < "$W/front"
    if [ "$WORLD" = bounce ] && [ "$over" = 1 ] && [ $((now - at)) -gt 300 ]; then pkg=com.android.settings; fi
    echo "  ResumedActivity: ActivityRecord{27c u0 $pkg/.Main} t9}" ;;
  *"input keyevent KEYCODE_HOME") [ "$WORLD" = deaf ] || echo "com.launcher $now 0" > "$W/front" ;;
  *"input tap"*) [ "$WORLD" = deaf ] || echo "up $now" > "$W/kbd" ;;
esac
"""

SMIX = r"""#!/bin/sh
echo "$*" >> "$W/smix.log"
now=$(perl -MTime::HiRes=time -e 'printf "%d", time() * 1000')
case "$*" in
  "tap id:fixture_hand_over_next_launch"*) touch "$W/mark" ;;
  "sim launch"* | "run "*)
    over=0; [ -e "$W/mark" ] && over=1; rm -f "$W/mark"
    echo "dev.smix.fixture $now $over" > "$W/front" ;;
  "tap id:fixture_rw_refocus"* | "tap id:fixture_rw_upper"*) echo "up $now" > "$W/kbd" ;;
  "hide-keyboard"*) echo "down $now" > "$W/kbd" ;;
  "tap id:fixture_rw_covered "*)
    read -r k at < "$W/kbd"
    if [ "$k" = down ]; then echo $(( $(cat "$W/count") + 1 )) > "$W/count"; fi ;;
esac
echo '{"ok":true,"verb":"stand-in","verified":true,"why":null}'
"""

CURL = r"""#!/bin/sh
now=$(perl -MTime::HiRes=time -e 'printf "%d", time() * 1000')
read -r k at < "$W/kbd"
if [ "$WORLD" = bounce ] && [ "$k" = down ] && [ $((now - at)) -gt 300 ]; then k=up; fi
[ "$WORLD" != deaf ] || k=down
case "$*" in
  */windows) t=1; [ "$k" = up ] && t=2
    echo "{\"status\":\"ok\",\"count\":1,\"windows\":[{\"index\":0,\"type\":$t}]}" ;;
  */tree) echo "{\"identifier\":\"root\",\"children\":[{\"identifier\":\"fixture_rw_refocus\",\"bounds\":{\"x\":0,\"y\":100,\"w\":200,\"h\":50},\"children\":[]},{\"identifier\":\"fixture_rw_covered_taps\",\"text\":\"covered taps $(cat "$W/count")\",\"bounds\":{\"x\":0,\"y\":0,\"w\":1,\"h\":1},\"children\":[]}]}" ;;
esac
"""


def drive(world: str) -> tuple[subprocess.CompletedProcess, list[str]]:
    w = tempfile.mkdtemp(dir=SCRATCH.name)
    for name, body in (("adb", ADB), ("smix", SMIX), ("curl", CURL)):
        path = os.path.join(w, name)
        with open(path, "w") as f:
            f.write(body)
        os.chmod(path, 0o755)
    for name, body in (("front", "none 0 0"), ("kbd", "down 0"), ("count", "0")):
        with open(os.path.join(w, name), "w") as f:
            f.write(body + "\n")
    out_dir = os.path.join(w, "out")
    os.mkdir(out_dir)
    env = dict(os.environ, PATH=f"{w}:{os.environ['PATH']}", W=w, WORLD=world,
               SMIX=os.path.join(w, "smix"), OUT=out_dir, SERIAL=SERIAL, MEASURE_ROUNDS="1")
    env.pop("ADB", None)
    script = 'set -u\nsource "$1"\nmeasure_routes_a\necho REACHED THE END\n'
    out = subprocess.run(["bash", "-c", script, "drive", LIB], capture_output=True, text=True,
                         env=env, timeout=300)
    calls = open(os.path.join(w, "adb.log")).read().splitlines()
    return out, calls


def lines(out: subprocess.CompletedProcess, prefix: str) -> list[str]:
    return [l for l in out.stdout.splitlines() if l.startswith(prefix)]


def main() -> int:
    out, calls = drive("bounce")
    assert "REACHED THE END" in out.stdout, (out.returncode, out.stdout, out.stderr)
    assert not lines(out, "MEASURE-UNJUDGED"), out.stdout
    for rid, to in (("M3-2", "com.android.settings"), ("M3-8", "com.android.settings"), ("M3-3", "up")):
        control = lines(out, f"MEASURE {rid} run=control ")
        assert len(control) == 1 and "turned_back_ms=" in control[0], (rid, out.stdout)
        runs = lines(out, f"MEASURE {rid} run=")
        # one round: one run after the control
        assert len(runs) == 2 and runs[1].startswith(f"MEASURE {rid} run=1 "), (rid, out.stdout)
        assert re.search(rf"left_ms=\d+ left_to={re.escape(to)} ", runs[1]), runs[1]
        assert " said={" in runs[1], runs[1]
    m2 = lines(out, "MEASURE M2 round=")
    assert len(m2) == 2, out.stdout
    assert "count_before=covered_taps_0 count_after=covered_taps_0" in m2[0], m2[0]
    assert "count_before=covered_taps_0 count_after=covered_taps_1" in m2[1], m2[1]
    assert re.search(r"^MEASURE routes-a rounds=1 round_secs=\d+ m2_secs=\d+ setup_secs=\d+ total_secs=\d+$",
                     out.stdout, re.M), out.stdout
    bounced = calls

    out, calls = drive("deaf")
    assert "REACHED THE END" in out.stdout, (out.returncode, out.stdout, out.stderr)
    unjudged = sorted(l.split()[1] for l in lines(out, "MEASURE-UNJUDGED"))
    assert unjudged == ["M3-2", "M3-3", "M3-8"], out.stdout
    # the runs after an unseen control are not taken
    assert [l.split()[1] for l in lines(out, "MEASURE M3-")] == ["M3-2", "M3-8", "M3-3", "M3-3"], out.stdout

    every = bounced + calls
    assert len(every) > 20, every
    without_s = [c for c in every if not c.startswith(f"-s {SERIAL} ")]
    assert without_s == [], without_s
    print(f"read-back-measure-routes.test: ok ({len(every)} adb calls, all with -s)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
