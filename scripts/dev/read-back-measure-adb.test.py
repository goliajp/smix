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
  # a read that does not answer, as a device mid-boot can leave it
  *"shell getprop sys.boot_completed") sleep 5 ;;
esac
"""


def drive(body: str, avd: str, kind: str = "", **env_extra: str) -> tuple[subprocess.CompletedProcess, list[str]]:
    d = tempfile.mkdtemp(dir=SCRATCH.name)
    adb = os.path.join(d, "adb")
    with open(adb, "w") as f:
        f.write(ADB)
    os.chmod(adb, 0o755)
    asked = os.path.join(d, "asked")
    env = dict(os.environ, PATH=f"{d}:{os.environ['PATH']}", ADB_ASKED=asked, AVD_NAME=avd,
               MEASURE_KIND=kind, OUT=d, **env_extra)
    env.pop("ADB", None)
    if "MADB_REBOOT_LEDGER" not in env_extra:
        env.pop("MADB_REBOOT_LEDGER", None)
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


ONLY = "madb_read only reads, and only the forms it lists:"
# every read form the wrapper lists, one call each
READS = ["shell dumpsys power", "shell dumpsys activity activities", "shell dumpsys window displays",
         "shell dumpsys window windows", "shell getprop", "shell getprop ro.build.version.sdk",
         "shell pidof dev.smix.fixture", "shell cat /proc/meminfo",
         "shell settings get global stay_on_while_plugged_in", "shell uiautomator dump /dev/tty",
         "shell wm size", "shell am stack list", "exec-out screencap -p", "forward --list",
         "logcat -d", "logcat -d -t 200", "shell su 0 id -u"]
# a call one word past or beside a read form, or a write spelled as one argument
NOT_READS = {
    'madb_read "$S" shell "dumpsys power; reboot"': "an argument with a space or a shell character: 'dumpsys power; reboot'",
    'madb_read "$S" shell "dumpsys activity activities | grep x"': "an argument with a space",
    'madb_read "$S" shell dumpsys power "x&&reboot"': "an argument with a space or a shell character: 'x&&reboot'",
    'madb_read "$S" shell pidof \'$(x)\'': "an argument with a space or a shell character: '$(x)'",
    'madb_read "$S" shell pidof \'a`b`\'': "an argument with a space or a shell character: 'a`b`'",
    'madb_read "$S" shell dumpsys power ">/sdcard/x"': "an argument with a space or a shell character: '>/sdcard/x'",
    "madb_read \"$S\" shell $'pidof\\nreboot'": "an argument with a space or a shell character",
    'madb_read "$S" shell settings put global stay_on_while_plugged_in 1': f"{ONLY} shell settings put",
    'madb_read "$S" shell wm size 800x600': f"{ONLY} shell wm size 800x600",
    'madb_read "$S" shell dumpsys battery unplug': f"{ONLY} shell dumpsys battery unplug",
    'madb_read "$S" shell cat /proc/../data/x': f"{ONLY} shell cat /proc/../data/x",
    'madb_read "$S" shell svc wifi disable': f"{ONLY} shell svc wifi disable",
    'madb_read "$S" shell su 0 setprop x 1': f"{ONLY} shell su 0 setprop x 1",
    'madb_read "$S" logcat -c': f"{ONLY} logcat -c",
    'madb_read "$S" get-state': f"{ONLY} get-state",
    'madb_do "$S" forward --remove-all': "not a call madb_do sends: forward --remove-all",
    'madb_do "$S" forward tcp:40001 localabstract:x': "forward is only forward tcp:<port> tcp:<port>",
    'madb_do "$S" forward tcp:40001 tcp:2808x': "forward is only forward tcp:<port> tcp:<port>",
    'madb_do "$S" forward --remove tcp:40001 tcp:40002': "forward --remove names one tcp:<port>",
    'madb_do "$S" shell "input tap 1 1; reboot"': "an argument with a space or a shell character",
}


def reads_and_refusals(name: str) -> None:
    for form in READS:
        out, calls = drive(f'madb_read "$S" {form}', OURS)
        assert out.returncode == 0, (form, out.stderr)
        assert calls == [name, f"-s {SERIAL} {form}"], (form, calls)
    assert len(READS) == 17, len(READS)
    out, calls = drive('madb_do "$S" forward --remove tcp:40001', OURS)
    assert out.returncode == 0 and calls == [name, f"-s {SERIAL} forward --remove tcp:40001"], calls
    seen = 0
    for body, why in NOT_READS.items():
        out, calls = drive(body, OURS)
        refused(out, calls, why)
        assert calls == [], (body, calls)
        seen += 1
    assert seen == 20, seen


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
    refused(out, calls, "reboot outside measure-reboot-a/-b/-c (measure-turn)")
    # the old single kind is no longer one that may reboot
    out, calls = drive('madb_do "$S" reboot', OURS, kind="measure-reboot")
    refused(out, calls, "reboot outside measure-reboot-a/-b/-c (measure-reboot)")
    # 2 + 2 + 1: each job its own count, five in all
    for kind, most in (("measure-reboot-a", 2), ("measure-reboot-b", 2), ("measure-reboot-c", 1)):
        some = "\n".join(['madb_do "$S" reboot'] * most)
        out, calls = drive(some, OURS, kind=kind)
        assert out.returncode == 0 and calls.count(f"-s {SERIAL} reboot") == most, (kind, out.stderr, calls)
        out, calls = drive(some + '\nmadb_do "$S" reboot', OURS, kind=kind)
        assert out.returncode == 3 and f"a reboot past the {most} this job may send" in out.stderr, (kind, out.returncode, out.stderr)
        assert calls.count(f"-s {SERIAL} reboot") == most, calls

    # the ledger outside the job holds the five across kinds and reruns
    ledger = os.path.join(SCRATCH.name, "reboots.ledger")
    with open(ledger, "w") as f:
        f.write("".join(f"2026-12-12T08:0{k}:00 measure-reboot-a {SERIAL}\n" for k in range(4)))
    out, calls = drive('madb_do "$S" reboot\nmadb_do "$S" reboot', OURS, kind="measure-reboot-b",
                       MADB_REBOOT_LEDGER=ledger)
    assert out.returncode == 3 and f"a reboot past the five the ledger {ledger} allows" in out.stderr, (out.returncode, out.stderr)
    assert calls.count(f"-s {SERIAL} reboot") == 1, calls
    assert len(open(ledger).read().splitlines()) == 5, open(ledger).read()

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
    refused(out, calls, f"{ONLY} shell am stack move-task 5 1")
    out, calls = drive('x="$(madb_read "$S" shell input tap 1 1)"', OURS)
    refused(out, calls, f"{ONLY} shell input tap 1 1")
    reads_and_refusals(name)
    # inside a command substitution the refusal still ends the job
    out, calls = drive('x="$(madb_read "$S" shell pidof x)"', "sim-smix-android-01")
    refused(out, calls, f"{SERIAL} is not {OURS}")
    # MADB_DEADLINE ends a call that does not answer, with the deadline's status
    deadline = os.path.join(HERE, "..", "lib", "deadline.sh")
    out, calls = drive(f'source "{deadline}"\nMADB_DEADLINE=1 madb_read "$S" shell getprop sys.boot_completed\necho "rc=$?"', OURS)
    assert "rc=142" in out.stdout, (out.stdout, out.stderr)
    assert calls == [name, f"-s {SERIAL} shell getprop sys.boot_completed"], calls
    # a TERM that is not a refusal still ends the job as TERM does
    out, calls = drive('kill -TERM $$', OURS)
    assert out.returncode == 143 and "REACHED THE END" not in out.stdout, (out.returncode, out.stderr)
    print("read-back-measure-adb.test: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
