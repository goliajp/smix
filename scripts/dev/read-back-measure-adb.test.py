#!/usr/bin/env python3
"""The measurement scripts' adb calls go out only to smix's own AVD.

`madb_do` and `madb_read` (scripts/dev/lib/read-back-measure-adb.sh) are
the only way the measurements send a raw adb call. Each names its serial,
and is sent only after `adb -s <serial> emu avd name` reads smix's AVD;
otherwise nothing is sent and the job ends with exit 3. Driven against a
stand-in adb written into a temporary directory; no device is asked.
"""

import http.server
import os
import re
import subprocess
import sys
import tempfile
import threading
import time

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
  # NAME_HANGS: the console never answers; this process becomes the sleep, so its pid is the adb call's
  *"emu avd name") [ -z "${NAME_HANGS:-}" ] || { echo $$ > "$OUT/hung.pid"; exec sleep 1000; }
    printf '%s\\r\\nOK\\r\\n' "$AVD_NAME" ;;
  *get-state) echo device ;;
  # a read that does not answer, as a device mid-boot can leave it
  *"shell getprop sys.boot_completed") sleep 5 ;;
esac
"""


def drive(body: str, avd: str, kind: str = "", d: str = "", **env_extra: str) -> tuple[subprocess.CompletedProcess, list[str]]:
    d = d or tempfile.mkdtemp(dir=SCRATCH.name)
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
    p = subprocess.Popen(["bash", "-c", script, "drive", LIB, SERIAL], stdout=subprocess.PIPE,
                         stderr=subprocess.PIPE, text=True, env=env, start_new_session=True)
    try:
        stdout, stderr = p.communicate(timeout=40)
    except subprocess.TimeoutExpired:
        # the whole group the calls started ends with it, the stand-in's sleep included
        os.killpg(p.pid, 9)
        p.communicate()
        raise AssertionError(f"the calls were still waiting after 40 s: {body!r}") from None
    out = subprocess.CompletedProcess(p.args, p.returncode, stdout, stderr)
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
         "logcat -d", "logcat -d -t 200", "shell su 0 id -u", "shell dumpsys package dev.smix.fixture",
         "shell cmd package resolve-activity --brief -c android.intent.category.LAUNCHER dev.smix.fixture",
         "shell pm list packages"]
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
    'madb_read "$S" shell dumpsys package dev.smix.fixture x': f"{ONLY} shell dumpsys package dev.smix.fixture x",
    'madb_read "$S" shell cmd package clear dev.smix.fixture': f"{ONLY} shell cmd package clear",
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
    assert len(READS) == 20, len(READS)
    out, calls = drive('madb_do "$S" forward --remove tcp:40001', OURS)
    assert out.returncode == 0 and calls == [name, f"-s {SERIAL} forward --remove tcp:40001"], calls
    seen = 0
    for body, why in NOT_READS.items():
        out, calls = drive(body, OURS)
        refused(out, calls, why)
        assert calls == [], (body, calls)
        seen += 1
    assert seen == 22, seen


class Health(http.server.BaseHTTPRequestHandler):
    def do_GET(self) -> None:
        self.send_response(200 if self.path == "/health" else 404)
        self.end_headers()

    def log_message(self, *args: object) -> None:
        pass


def gone(pid: int) -> bool:
    return subprocess.run(["kill", "-0", str(pid)], capture_output=True).returncode != 0


def console_that_never_answers(name: str) -> None:
    # the look is recorded unread within the bound, what else answers is read at that moment, the
    # job goes on, nothing past the name is sent, and the adb call that hung is ended
    # the stand-in emulator's command line names an AVD of this run only, as the job's recorded pid's would
    avd = f"stand-in-avd-{os.getpid()}"
    emulator = subprocess.Popen(["bash", "-c", f'exec -a "qemu-stand-in -avd {avd} -port 5999" sleep 1000'])
    server = http.server.HTTPServer(("127.0.0.1", 0), Health)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    try:
        d = tempfile.mkdtemp(dir=SCRATCH.name)
        with open(os.path.join(d, "emulator.pid"), "w") as f:
            f.write(f"{emulator.pid}\n")
        t0 = time.monotonic()
        out, calls = drive('MADB_AVD="$AVD_NAME"\nmadb_round "$S"; echo "round=$?"\nx="$(madb_read "$S" shell pidof x)"; echo "read=$?"\n'
                           'madb_read "$S" shell pidof x; echo "again=$?"', avd, d=d, NAME_HANGS="1",
                           MADB_EMULATOR_PID_FILE=os.path.join(d, "emulator.pid"),
                           MADB_RUNNER_PORT=str(server.server_address[1]))
        took = time.monotonic() - t0
        unread = [l for l in out.stdout.splitlines() if l.startswith("MEASURE madb-unread ")]
        assert len(unread) == 1, (out.stdout, out.stderr)
        assert re.fullmatch(rf"MEASURE madb-unread serial={SERIAL} console did not answer emu avd name within 10 s; "
                            rf"get_state=device emulator_pid={emulator.pid} emulator_stat=[A-Z][a-zA-Z+<]* runner_health=200",
                            unread[0]), unread[0]
        assert "round=4" in out.stdout and "read=4" in out.stdout and "again=4" in out.stdout, out.stdout
        assert "REACHED THE END" in out.stdout and out.returncode == 0, (out.returncode, out.stderr)
        # one name asked for the whole look, then get-state; the read itself never went out
        assert calls == [name, f"-s {SERIAL} get-state"], calls
        assert 10 <= took < 20, took
        hung = int(open(os.path.join(d, "hung.pid")).read())
        assert gone(hung), f"the adb call {hung} that did not answer is still running"
    finally:
        emulator.kill()
        emulator.wait()
        server.shutdown()
    # the recorded pid is now another process, or none: said so, its state not read as the emulator's
    other = subprocess.Popen(["sleep", "1000"])
    try:
        d = tempfile.mkdtemp(dir=SCRATCH.name)
        for pid, said in ((other.pid, '"pid no longer the emulator"'), (2 ** 22 + 7, "gone")):
            with open(os.path.join(d, "emulator.pid"), "w") as f:
                f.write(f"{pid}\n")
            out, _ = drive('madb_round "$S"', OURS, d=d, NAME_HANGS="1", MADB_EMULATOR_PID_FILE=os.path.join(d, "emulator.pid"))
            assert f" emulator_pid={pid} emulator_stat={said} runner_health=no-port" in out.stdout, out.stdout
    finally:
        other.kill()
        other.wait()
    # nothing records the emulator and no runner port is named: said so, not guessed
    out, calls = drive('madb_do "$S" forward tcp:40001 tcp:22087; echo "do=$?"', OURS, NAME_HANGS="1")
    assert re.search(r"get_state=device emulator_pid=unrecorded emulator_stat=- runner_health=no-port$",
                     out.stdout.splitlines()[0]), out.stdout
    assert "do=4" in out.stdout and calls == [name, f"-s {SERIAL} get-state"], (out.stdout, calls)


def group_deadline() -> None:
    # smix starts adb: at the deadline the whole group ends, a child that ignores TERM included
    d = tempfile.mkdtemp(dir=SCRATCH.name)
    deadline = os.path.join(HERE, "..", "lib", "deadline.sh")
    body = ('source "$1"; t=$SECONDS\n'
            'with_group_deadline 2 sh -c \'trap "" TERM; sleep 60 & echo $! > child; echo $$ > leader; wait\' >/dev/null 2>&1; '
            'echo "rc=$? took=$((SECONDS - t))"\n'
            'with_group_deadline 5 sh -c "exit 7"; echo "own=$?"\n'
            'echo "said=$(with_group_deadline 5 echo hi)"')
    out = subprocess.run(["bash", "-c", body, "drive", deadline], capture_output=True, text=True, cwd=d, timeout=30)
    took = int(re.search(r"rc=142 took=(\d+)", out.stdout).group(1))
    assert 2 <= took <= 6, out.stdout
    assert "own=7" in out.stdout and "said=hi" in out.stdout, out.stdout
    pids = [int(open(os.path.join(d, n)).read()) for n in ("leader", "child")]
    left = subprocess.run(["pgrep", "-g", str(pids[0])], capture_output=True, text=True).stdout.split()
    for p in pids:
        if not gone(p):
            os.kill(p, 9)
    assert left == [], f"still running in the group {pids[0]} after its deadline: {left}"


def main() -> int:
    name = f"-s {SERIAL} emu avd name"
    group_deadline()
    console_that_never_answers(name)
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
