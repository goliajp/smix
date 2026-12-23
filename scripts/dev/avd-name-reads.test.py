#!/usr/bin/env python3
"""Every read of an emulator's AVD name is timed and written down.

`avd_name_timed` (scripts/lib/avd-name-read.sh) writes one
`AVD-NAME-READ ms=<n> answered=yes|no serial=<s>` line per read and
`avd_name_reads_summary` counts them. Driven against a stand-in adb written
into a temporary directory: one console that answers after a set delay,
one that never answers, one serial adb does not have. The measurements'
name read (madb_ours) and the stay-awake check's (awake_ours) write the
same line. No device is asked.
"""

import os
import re
import subprocess
import sys
import tempfile
import time

# everything this script makes goes under one directory, removed when it ends
SCRATCH = tempfile.TemporaryDirectory(prefix="smix-avd-name-reads-test-")

HERE = os.path.dirname(os.path.abspath(__file__))
LIB = os.path.join(HERE, "..", "lib")
HELPER = os.path.join(LIB, "avd-name-read.sh")
DEADLINE = os.path.join(LIB, "deadline.sh")
MADB = os.path.join(HERE, "lib", "read-back-measure-adb.sh")
AWAKE = os.path.join(HERE, "lib", "read-back-android-awake.sh")
# not shaped like a serial adb hands out: only the stand-in ever sees it
SERIAL = "stand-in-serial-0911"
OURS = "sim-smix-mini2-android"
LINE = re.compile(r"AVD-NAME-READ ms=(\d+) answered=(yes|no) serial=(\S+)")

ADB = """#!/bin/sh
case "$*" in
  *"emu avd name")
    case "$CONSOLE" in
      answers) sleep "$DELAY"; printf '%s\\r\\nOK\\r\\n' "$AVD_NAME" ;;
      silent) exec sleep 1000 ;;
      # the name comes, the closing OK never does
      partial) printf '%s\r\n' "$AVD_NAME"; exec sleep 1000 ;;
      absent) echo "error: device '$2' not found" >&2; exit 1 ;;
    esac ;;
esac
"""


def drive(body: str, console: str, delay: str = "0", log: bool = True) -> tuple[subprocess.CompletedProcess, list[str], float]:
    d = tempfile.mkdtemp(dir=SCRATCH.name)
    adb = os.path.join(d, "adb")
    with open(adb, "w") as f:
        f.write(ADB)
    os.chmod(adb, 0o755)
    reads = os.path.join(d, "reads")
    env = dict(os.environ, PATH=f"{d}:{os.environ['PATH']}", CONSOLE=console, DELAY=delay, AVD_NAME=OURS,
               OUT=d, ADB=adb)
    env.pop("AVD_NAME_READS_LOG", None)
    if log:
        env["AVD_NAME_READS_LOG"] = reads
    script = f'set -uo pipefail\nsource "{DEADLINE}"\nsource "{HELPER}"\nS={SERIAL}\n' + body
    t0 = time.monotonic()
    out = subprocess.run(["bash", "-c", script], capture_output=True, text=True, env=env, timeout=60)
    took = time.monotonic() - t0
    lines = open(reads).read().splitlines() if os.path.exists(reads) else []
    return out, lines, took


def one_read(lines: list[str], answered: str) -> int:
    assert len(lines) == 1, lines
    m = LINE.fullmatch(lines[0])
    assert m, lines
    assert m.group(2) == answered, f"answered={m.group(2)}, not {answered}: {lines[0]}"
    assert m.group(3) == SERIAL, lines[0]
    return int(m.group(1))


def an_answering_console_is_timed() -> None:
    out, lines, _ = drive('n="$(avd_name_timed "$S" /dev/null adb -s "$S" emu avd name)"; echo "rc=$? name=$n"\n',
                          "answers", "0.3")
    assert out.stdout == f"rc=0 name={OURS}\n", (out.stdout, out.stderr)
    ms = one_read(lines, "yes")
    # the stand-in took 0.3 s: a clock that reads 0, or seconds as ms, is not this
    assert 300 <= ms < 5000, f"a 0.3 s answer read as ms={ms}"


def a_silent_console_is_no_within_its_bound() -> None:
    out, lines, took = drive('avd_name_timed "$S" /dev/null with_deadline 2 adb -s "$S" emu avd name; echo "rc=$?"\n',
                             "silent")
    assert out.stdout.splitlines()[-1] == "rc=142", (out.stdout, out.stderr)
    ms = one_read(lines, "no")
    assert 2000 <= ms < 6000, f"a read ended by a 2 s bound read as ms={ms}"
    assert took < 10, f"the read held the caller {took:.1f} s past a 2 s bound"


def a_name_without_its_end_is_no() -> None:
    out, lines, _ = drive('avd_name_timed "$S" /dev/null with_deadline 2 adb -s "$S" emu avd name; echo "rc=$?"\n',
                          "partial")
    assert out.stdout.splitlines()[-1] == "rc=142", (out.stdout, out.stderr)
    assert 2000 <= one_read(lines, "no") < 6000, lines


def an_absent_serial_is_no() -> None:
    out, lines, _ = drive('avd_name_timed "$S" /dev/null adb -s "$S" emu avd name; echo "rc=$?"\n', "absent")
    assert out.stdout.splitlines()[-1] == "rc=1", (out.stdout, out.stderr)
    one_read(lines, "no")


def no_file_named_writes_nothing() -> None:
    # the reads sit in command substitutions that fold stderr in: a line there would become part of the answer
    out, lines, _ = drive('n="$(avd_name_timed "$S" /dev/null adb -s "$S" emu avd name 2>&1)"; echo "name=$n"\n',
                          "answers", log=False)
    assert lines == [], lines
    assert out.stdout == f"name={OURS}\n" and out.stderr == "", (out.stdout, out.stderr)


def the_summary_counts() -> None:
    d = tempfile.mkdtemp(dir=SCRATCH.name)
    cases = [
        ([], "AVD-NAME-READS n=0 max_ms=- over_1s=0"),
        ([7], "AVD-NAME-READS n=1 max_ms=7 over_1s=0"),
        # exactly 1000 is not over 1 s; the largest is not the last
        ([1000, 2001, 1001, 4], "AVD-NAME-READS n=4 max_ms=2001 over_1s=2"),
    ]
    for i, (ms, want) in enumerate(cases):
        f = os.path.join(d, f"reads-{i}")
        with open(f, "w") as fh:
            fh.write("a line of the job that is not a read\n")
            for j, m in enumerate(ms):
                fh.write(f"AVD-NAME-READ ms={m} answered={'no' if j % 2 else 'yes'} serial={SERIAL}\n")
        out = subprocess.run(["bash", "-c", f'source "{HELPER}"; avd_name_reads_summary "$1"', "s", f],
                             capture_output=True, text=True)
        assert out.stdout == want + "\n", (ms, out.stdout, out.stderr)


def the_measurements_name_read_is_timed() -> None:
    body = f'source "{MADB}"\nMADB_NAME_BOUND_S=2\nmadb_round "$S"; echo "round=$?"\n'
    out, lines, _ = drive(body, "answers")
    assert out.stdout == "round=0\n", (out.stdout, out.stderr)
    one_read(lines, "yes")
    out, lines, took = drive(body, "silent")
    assert out.stdout.splitlines()[-1] == "round=4", (out.stdout, out.stderr)
    assert 2000 <= one_read(lines, "no") < 6000, lines
    assert took < 20, took


def the_stay_awake_name_read_is_timed() -> None:
    body = f'source "{AWAKE}"\nSERIAL="$S" AND={OURS}\nawake_ours; echo "ours=$?"\n'
    out, lines, _ = drive(body, "answers")
    assert out.stdout == "ours=0\n", (out.stdout, out.stderr)
    one_read(lines, "yes")


def main() -> int:
    an_answering_console_is_timed()
    a_silent_console_is_no_within_its_bound()
    a_name_without_its_end_is_no()
    an_absent_serial_is_no()
    no_file_named_writes_nothing()
    the_summary_counts()
    the_measurements_name_read_is_timed()
    the_stay_awake_name_read_is_timed()
    print("avd-name-reads.test: ok (8 cases)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
