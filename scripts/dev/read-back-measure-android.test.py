#!/usr/bin/env python3
"""The M1 measurement reads the fixture's count only while no runner is up.

`measure_m1_a_b` and `measure_m1_c` (scripts/dev/lib/read-back-measure-android.sh)
are driven against stand-in `adb` and `smix` written into a temporary
directory; no device, emulator or network is asked. The stand-in adb's
`uiautomator dump` answers nothing while the stand-in runner is up, as a
live runner holding UiAutomation does, and logs that it was asked then.
`runner up` relaunches the fixture, whose count starts again at 0.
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
  *"uiautomator dump /dev/tty")
    if [ -e "$W/up" ]; then echo DUMP-WHILE-UP >> "$W/adb.log"; exit 1; fi
    echo "<node text=\"submits $(cat "$W/count")\" />" ;;
  *"am force-stop dev.smix.runner.test") rm -f "$W/up" ;;
esac
"""

SMIX = r"""#!/bin/sh
echo "$*" >> "$W/smix.log"
case "$*" in
  "runner up "*)
    touch "$W/up"
    if [ "$WORLD" != quiet ]; then echo 0 > "$W/count"; echo "[runner] relaunched dev.smix.fixture"; fi
    echo '{"ok":true}' ;;
  "tap "*)
    if [ -e "$W/up" ]; then echo $(($(cat "$W/count") + 1)) > "$W/count"; echo '{"ok":true}'; exit 0; fi
    echo '{"ok":false,"code":"RUNNER_UNREACHABLE"}'; exit 6 ;;
  *) echo '{"ok":false,"code":"RUNNER_UNREACHABLE"}'; exit 6 ;;
esac
"""


def drive(fn: str, world: str) -> tuple[str, list[str]]:
    w = tempfile.mkdtemp(dir=SCRATCH.name)
    for name, body in (("adb", ADB), ("smix", SMIX)):
        with open(os.path.join(w, name), "w") as f:
            f.write(body)
        os.chmod(os.path.join(w, name), 0o755)
    # a count left from before the run: a reading of it is not the start
    with open(os.path.join(w, "count"), "w") as f:
        f.write("5\n")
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
    return run.stdout, calls


def main() -> int:
    out, _ = drive("measure_m1_c", "relaunching")
    alive = re.search(r"^MEASURE M1-c control=alive (.*)$", out, re.M)
    assert alive and "exit=0 before=0 after=1 before_up=5 " in alive[1], out
    none = re.search(r"^MEASURE M1-c control=none (.*)$", out, re.M)
    assert none and "exit=6 before=1 after=1 before_up=1 " in none[1], out
    offsets = re.findall(r"^MEASURE M1-c offset=\d+ms exit=0 before=0 after=1 ", out, re.M)
    assert len(offsets) == 12, out
    assert "MEASURE M1-c cells exit=0,counted:12" in out, out
    assert "MEASURE-UNJUDGED" not in out, out

    # a runner up that does not say it relaunched the fixture: the start is unknown
    out, _ = drive("measure_m1_c", "quiet")
    assert re.search(r"^MEASURE M1-c control=alive exit=0 before=unread ", out, re.M), out
    assert "MEASURE-UNJUDGED M1-c the controls did not read both outcomes" in out, out
    assert "offset=" not in out, out

    out, calls = drive("measure_m1_a_b", "relaunching")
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
    sys.exit(main())
