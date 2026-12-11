#!/usr/bin/env python3
"""A serial adb does not have reads as not there, never as a failed job.

The device scripts ask `adb -s <serial> get-state` about the serial smix
answered, and never list the bus with `adb devices` (phones are on it
too). `get-state` exits non-zero with `error: device '<serial>' not found`
on stderr once the emulator is gone, and a job that waits for exactly that
(a shutdown, a guest reboot) must read it as an answer. Driven against a
stand-in adb written into a temporary directory; no device is asked.
"""

import os
import re
import subprocess
import sys
import tempfile

# everything this script makes goes under one directory, removed when it ends
SCRATCH = tempfile.TemporaryDirectory(prefix="smix-read-back-adb-state-test-")

HERE = os.path.dirname(os.path.abspath(__file__))
LIB = os.path.join(HERE, "lib", "read-back-adb-state.sh")
E2E = os.path.join(HERE, "v27.0-c11-what-a-command-says-is-read-back-e2e.sh")
# not shaped like a serial adb hands out: only the stand-in ever sees it
SERIAL = "stand-in-serial-0598"

GONE = """#!/bin/sh
echo "$*" >> "$ADB_ASKED"
echo "error: device '$2' not found" >&2
exit 1
"""
THERE = """#!/bin/sh
echo "$*" >> "$ADB_ASKED"
echo device
"""

# the two shapes the e2e script uses, under the strictest shell options
DRIVE = """set -euo pipefail
source "$1"
if adb_gone "$2"; then echo "GONE $SAW"; else echo "THERE $SAW"; fi
! adb_lists "$2" || echo "LISTED"
echo "REACHED THE END"
"""


def drive(adb_body: str) -> tuple[subprocess.CompletedProcess, list[str]]:
    d = tempfile.mkdtemp(dir=SCRATCH.name)
    adb = os.path.join(d, "adb")
    with open(adb, "w") as f:
        f.write(adb_body)
    os.chmod(adb, 0o755)
    asked = os.path.join(d, "asked")
    env = dict(os.environ, PATH=f"{d}:{os.environ['PATH']}", ADB_ASKED=asked)
    out = subprocess.run(["bash", "-c", DRIVE, "drive", LIB, SERIAL],
                         capture_output=True, text=True, env=env)
    calls = open(asked).read().splitlines() if os.path.exists(asked) else []
    return out, calls


def main() -> int:
    gone, calls = drive(GONE)
    assert gone.returncode == 0, (gone.returncode, gone.stdout, gone.stderr)
    assert f"GONE adb -s {SERIAL} get-state says error: device '{SERIAL}' not found" in gone.stdout, gone.stdout
    assert "LISTED" not in gone.stdout and "REACHED THE END" in gone.stdout, gone.stdout
    assert calls == [f"-s {SERIAL} get-state"] * 2, calls

    there, calls = drive(THERE)
    assert there.returncode == 0, (there.returncode, there.stdout, there.stderr)
    assert f"THERE adb -s {SERIAL} get-state says device" in there.stdout, there.stdout
    assert "LISTED" in there.stdout, there.stdout
    assert calls == [f"-s {SERIAL} get-state"] * 2, calls

    # the e2e script asks through these two and never lists the bus
    e2e = open(E2E, encoding="utf-8").read()
    assert 'source "$ROOT/scripts/dev/lib/read-back-adb-state.sh"' in e2e
    assert len(re.findall(r"\badb_(?:lists|gone) ", e2e)) == 4, re.findall(r"\badb_(?:lists|gone) ", e2e)
    assert not re.search(r"\badb\s+devices\b", e2e)
    print("read-back-adb-state.test: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
