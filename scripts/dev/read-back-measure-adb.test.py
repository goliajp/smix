#!/usr/bin/env python3
"""The measurement scripts' adb calls go out only to smix's own AVD.

`madb_do` and `madb_read` (scripts/dev/lib/read-back-measure-adb.sh) are
the only way the measurements send a raw adb call. Each names its serial,
and is sent only after `adb -s <serial> emu avd name` reads smix's AVD;
otherwise nothing is sent and the job ends with exit 3. Driven against a
stand-in adb written into a temporary directory; no device is asked.
"""

import os
import subprocess
import sys
import tempfile

# everything this script makes goes under one directory, removed when it ends
SCRATCH = tempfile.TemporaryDirectory(prefix="smix-read-back-measure-adb-test-")

HERE = os.path.dirname(os.path.abspath(__file__))
LIB = os.path.join(HERE, "lib", "read-back-measure-adb.sh")
# not shaped like a serial adb hands out: only the stand-in ever sees it
SERIAL = "stand-in-serial-0599"
OURS = "sim-smix-mini2-android"

ADB = """#!/bin/sh
echo "$*" >> "$ADB_ASKED"
case "$*" in
  *"emu avd name") printf '%s\\r\\nOK\\r\\n' "$AVD_NAME" ;;
  *"shell sleep 5") sleep 5 ;;
esac
"""


def drive(body: str, avd: str, kind: str = "") -> tuple[subprocess.CompletedProcess, list[str]]:
    d = tempfile.mkdtemp(dir=SCRATCH.name)
    adb = os.path.join(d, "adb")
    with open(adb, "w") as f:
        f.write(ADB)
    os.chmod(adb, 0o755)
    asked = os.path.join(d, "asked")
    env = dict(os.environ, PATH=f"{d}:{os.environ['PATH']}", ADB_ASKED=asked, AVD_NAME=avd,
               MEASURE_KIND=kind, OUT=d)
    env.pop("ADB", None)
    script = f'set -uo pipefail\nsource "$1"\nS="$2"\n{body}\necho REACHED THE END\n'
    out = subprocess.run(["bash", "-c", script, "drive", LIB, SERIAL],
                         capture_output=True, text=True, env=env)
    calls = open(asked).read().splitlines() if os.path.exists(asked) else []
    return out, calls


def refused(out: subprocess.CompletedProcess, calls: list[str], why: str) -> None:
    # 3 also when refused in a command substitution: the job's TERM trap reads the mark
    assert out.returncode == 3, (out.returncode, out.stdout, out.stderr)
    assert f"MEASURE-ADB-REFUSED {why}" in out.stderr, out.stderr
    assert "REACHED THE END" not in out.stdout, out.stdout
    assert not [c for c in calls if not c.endswith("emu avd name")], calls


def main() -> int:
    name = f"-s {SERIAL} emu avd name"
    out, calls = drive('madb_do "$S" forward tcp:40001 tcp:22087', OURS)
    assert out.returncode == 0 and "REACHED THE END" in out.stdout, (out.returncode, out.stderr)
    assert calls == [name, f"-s {SERIAL} forward tcp:40001 tcp:22087"], calls

    out, calls = drive('madb_do "$S" forward tcp:40001 tcp:22087', "sim-smix-android-01")
    refused(out, calls, f"{SERIAL} is not {OURS}: emu avd name says 'sim-smix-android-01'")
    assert calls == [name], calls

    out, calls = drive('madb_do "$S" shell am force-stop dev.smix.fixture', OURS)
    refused(out, calls, "force-stop of dev.smix.fixture: only the runner's packages")
    assert calls == [], calls
    out, calls = drive('madb_do "$S" shell am force-stop dev.smix.runner', OURS)
    assert out.returncode == 0, out.stderr
    assert calls == [name, f"-s {SERIAL} shell am force-stop dev.smix.runner"], calls

    out, calls = drive('madb_do "$S" reboot', OURS, kind="measure-turn")
    refused(out, calls, "reboot outside measure-reboot (measure-turn)")
    five = "\n".join(['madb_do "$S" reboot'] * 5)
    out, calls = drive(five, OURS, kind="measure-reboot")
    assert out.returncode == 0 and calls.count(f"-s {SERIAL} reboot") == 5, (out.stderr, calls)
    out, calls = drive(five + '\nmadb_do "$S" reboot', OURS, kind="measure-reboot")
    assert out.returncode == 3 and "a reboot past the 5" in out.stderr, (out.returncode, out.stderr)
    assert calls.count(f"-s {SERIAL} reboot") == 5, calls

    out, calls = drive('madb_do "$S" install x.apk', OURS)
    refused(out, calls, "not a call madb_do sends: install x.apk")
    out, calls = drive('madb_do "$S" shell am start -n dev.smix.fixture/.MainActivity', OURS)
    refused(out, calls, "not a call madb_do sends: shell am start")

    # a read: the name once a round, and a write through it is refused
    out, calls = drive('madb_round "$S"\nx="$(madb_read "$S" shell pidof dev.smix.fixture)"\n'
                       'madb_read "$S" shell dumpsys power', OURS)
    assert out.returncode == 0, out.stderr
    assert calls == [name, f"-s {SERIAL} shell pidof dev.smix.fixture",
                     f"-s {SERIAL} shell dumpsys power"], calls
    out, calls = drive('madb_read "$S" shell am stack list', OURS)
    assert out.returncode == 0, out.stderr
    assert calls == [name, f"-s {SERIAL} shell am stack list"], calls
    out, calls = drive('madb_read "$S" shell am stack move-task 5 1', OURS)
    refused(out, calls, "madb_read only reads: shell am stack move-task 5 1")
    out, calls = drive('x="$(madb_read "$S" shell input tap 1 1)"', OURS)
    refused(out, calls, "madb_read only reads: shell input tap 1 1")
    # inside a command substitution the refusal still ends the job
    out, calls = drive('x="$(madb_read "$S" shell pidof x)"', "sim-smix-android-01")
    refused(out, calls, f"{SERIAL} is not {OURS}")
    # MADB_DEADLINE ends a call that does not answer, with the deadline's status
    deadline = os.path.join(HERE, "..", "lib", "deadline.sh")
    out, calls = drive(f'source "{deadline}"\nMADB_DEADLINE=1 madb_read "$S" shell sleep 5\necho "rc=$?"', OURS)
    assert "rc=142" in out.stdout, (out.stdout, out.stderr)
    assert calls == [name, f"-s {SERIAL} shell sleep 5"], calls
    # a TERM that is not a refusal still ends the job as TERM does
    out, calls = drive('kill -TERM $$', OURS)
    assert out.returncode == 143 and "REACHED THE END" not in out.stdout, (out.returncode, out.stderr)
    print("read-back-measure-adb.test: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
