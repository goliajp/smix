#!/usr/bin/env python3
"""The stay-awake check changes the setting by adb only on the AVD it booted.

`stay_awake_restore` (scripts/dev/lib/read-back-android-awake.sh) puts
`stay_on_while_plugged_in` back with `settings put` or `settings delete`.
Before either it reads `emu avd name` of the run's serial; a serial whose
AVD is not the run's gets no write. Driven against a stand-in adb written
into a temporary directory; no device is asked.
"""

import os
import subprocess
import sys
import tempfile

# everything this script makes goes under one directory, removed when it ends
SCRATCH = tempfile.TemporaryDirectory(prefix="smix-read-back-android-awake-test-")

HERE = os.path.dirname(os.path.abspath(__file__))
LIB = os.path.join(HERE, "lib", "read-back-android-awake.sh")
DEADLINE = os.path.join(HERE, "..", "lib", "deadline.sh")
# not shaped like a serial adb hands out: only the stand-in ever sees it
SERIAL = "stand-in-serial-0907"
OURS = "smix-read-back-stand-in-avd"

ADB = """#!/bin/sh
echo "$*" >> "$ADB_ASKED"
case "$*" in
  *"emu avd name") printf '%s\\r\\nOK\\r\\n' "$AVD_NAME" ;;
  *"settings get global stay_on_while_plugged_in") cat "$SETTING" ;;
  *"settings put global stay_on_while_plugged_in "*) echo "${8}" > "$SETTING" ;;
  *"settings delete global stay_on_while_plugged_in") echo null > "$SETTING" ;;
esac
"""


def restore(raw: str, avd: str) -> tuple[subprocess.CompletedProcess, list[str]]:
    d = tempfile.mkdtemp(dir=SCRATCH.name)
    adb = os.path.join(d, "adb")
    with open(adb, "w") as f:
        f.write(ADB)
    os.chmod(adb, 0o755)
    setting = os.path.join(d, "setting")
    with open(setting, "w") as f:
        f.write("0\n")
    asked = os.path.join(d, "asked")
    env = dict(os.environ, PATH=f"{d}:{os.environ['PATH']}", ADB_ASKED=asked, AVD_NAME=avd,
               SETTING=setting)
    script = ('set -uo pipefail\nsource "$1"\nsource "$2"\n'
              'and_sh() { with_deadline 20 adb -s "$SERIAL" shell "$@" 2>/dev/null | tr -d \'\\r\'; }\n'
              f'SERIAL={SERIAL} AND={OURS} STAY_AWAKE_RAW={raw}\n'
              'if stay_awake_restore; then echo "RESTORED"; else echo "NOT RESTORED: $SAW"; fi\n')
    out = subprocess.run(["bash", "-c", script, "drive", DEADLINE, LIB],
                         capture_output=True, text=True, env=env)
    calls = open(asked).read().splitlines() if os.path.exists(asked) else []
    return out, calls


def main() -> int:
    name = f"-s {SERIAL} emu avd name"
    get = f"-s {SERIAL} shell settings get global stay_on_while_plugged_in"
    out, calls = restore("3", OURS)
    assert out.stdout.strip() == "RESTORED", (out.stdout, out.stderr)
    assert calls == [name, f"-s {SERIAL} shell settings put global stay_on_while_plugged_in 3", get], calls
    out, calls = restore("null", OURS)
    assert out.stdout.strip() == "RESTORED", (out.stdout, out.stderr)
    assert calls == [name, f"-s {SERIAL} shell settings delete global stay_on_while_plugged_in", get], calls

    for raw in ("3", "null"):
        out, calls = restore(raw, "someone-elses-avd")
        assert out.stdout.strip() == (
            f"NOT RESTORED: {SERIAL} says its AVD is 'someone-elses-avd', not {OURS}, "
            "so stay_on_while_plugged_in was not changed by adb"), (out.stdout, out.stderr)
        assert calls == [name], calls
    print("read-back-android-awake.test: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
