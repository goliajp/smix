#!/usr/bin/env python3
"""The boot and reboot measurements read what they say they read.

`measure_boot` (six boots, the services after each) and `measure_reboot`
(five guest reboots under three commands) from
scripts/dev/lib/read-back-measure-boot.sh, driven against a stand-in
`adb` and `smix` written into a temporary directory, with a stand-in
emulator process named for this run alone. No device is asked.

Checked: the readings appear for a scripted outcome; a control that reads
the same outcome prints MEASURE-UNJUDGED; every stand-in adb call names
the serial smix answered.
"""

import os
import re
import subprocess
import sys
import tempfile

SCRATCH = tempfile.TemporaryDirectory(prefix="smix-read-back-measure-boot-test-")
HERE = os.path.dirname(os.path.abspath(__file__))
LIB = os.path.join(HERE, "lib", "read-back-measure-boot.sh")
SERIAL = "stand-in-serial-5570"

ADB = r"""#!/bin/sh
echo "$*" >> "$D/adb.asked"
case "$*" in
  *"emu avd name") printf 'sim-smix-mini2-android\r\nOK\r\n' ;;
  *get-state)
    if [ -s "$D/down" ]; then
      n=$(cat "$D/down"); echo $((n - 1)) > "$D/down"; [ "$n" -gt 1 ] || : > "$D/down"
      echo "error: device '$2' not found" >&2; exit 1
    fi
    [ -e "$D/emu.pid" ] || { echo "error: device '$2' not found" >&2; exit 1; }
    echo device ;;
  *boot_id) cat "$D/boot_id" ;;
  *"dumpsys power") [ "$SERVICES" = silent ] && echo "Can't find service: power" || echo "POWER MANAGER (dumpsys power)" ;;
  *"dumpsys window") [ "$SERVICES" = silent ] && echo "Can't find service: window" || echo "WINDOW MANAGER LAST ANR (dumpsys window lastanr)" ;;
  *"shell dumpsys user") echo "  UserInfo{0:Owner:c13} running"; echo "    State: RUNNING_UNLOCKED" ;;
  *" reboot") echo 3 > "$D/down"; echo "booted-$(date +%s%N)" > "$D/boot_id" ;;
esac
"""

SMIX = r"""#!/bin/sh
echo "$*" >> "$D/smix.asked"
emu_up() {
  [ -e "$D/emu.pid" ] && return
  python3 -c 'import time; time.sleep(120)' -avd "$AVD" >/dev/null 2>&1 &
  echo $! > "$D/emu.pid"
}
case "$*" in
  "sim boot"*) emu_up; echo "booted-$$" > "$D/boot_id"; echo '{"ok": true, "verified": true, "device": {"id": "'"$SERIAL"'"}}' ;;
  "sim shutdown"*) [ -e "$D/emu.pid" ] && kill "$(cat "$D/emu.pid")" && rm -f "$D/emu.pid"; echo '{"ok": true, "verified": true}' ;;
  "sim launch"*) [ "$LAUNCH" = fails ] && { echo '{"ok": false}'; exit 1; }; echo '{"ok": true, "verified": true}' ;;
  "sim lock"*) echo '{"ok": true, "verified": true}' ;;
  *) echo '{"ok": false}'; exit 1 ;;
esac
"""


def drive(body: str, **env_extra: str) -> tuple[subprocess.CompletedProcess, list[str], list[str]]:
    d = tempfile.mkdtemp(dir=SCRATCH.name)
    for name, text in (("adb", ADB), ("smix", SMIX)):
        with open(os.path.join(d, name), "w") as f:
            f.write(text)
        os.chmod(os.path.join(d, name), 0o755)
    open(os.path.join(d, "boot_id"), "w").write("first\n")
    avd = f"stand-in-avd-{os.getpid()}-{os.path.basename(d)}"
    env = dict(os.environ, PATH=f"{d}:{os.environ['PATH']}", D=d, AVD=avd, SERIAL=SERIAL,
               SMIX=os.path.join(d, "smix"), OUT=d, SMIX_E2E_ANDROID=avd, MEASURE_KIND="measure-reboot",
               **{"SERVICES": "answer", "LAUNCH": "ok", **env_extra})
    env.pop("ADB", None)
    script = (f'set -uo pipefail\nsource "$1"\nBOOT_WATCH_MS=1200 BOOT_CONTROL_MS=1500 REBOOT_WATCH_S=20\n'
              f'{body}\necho REACHED THE END\n')
    try:
        out = subprocess.run(["bash", "-c", script, "drive", LIB], capture_output=True, text=True, env=env,
                             timeout=240)
    finally:
        pid = os.path.join(d, "emu.pid")
        if os.path.exists(pid):
            subprocess.run(["kill", open(pid).read().strip()], check=False)
    adb = open(os.path.join(d, "adb.asked")).read().splitlines() if os.path.exists(os.path.join(d, "adb.asked")) else []
    smix = open(os.path.join(d, "smix.asked")).read().splitlines() if os.path.exists(os.path.join(d, "smix.asked")) else []
    return out, adb, smix


def lines(out: subprocess.CompletedProcess, head: str) -> list[str]:
    return [l for l in out.stdout.splitlines() if l.startswith(head)]


def every_adb_call_names_the_serial(adb: list[str]) -> None:
    assert adb, "the stand-in adb was never asked"
    assert not [c for c in adb if not c.startswith(f"-s {SERIAL} ")], adb


def main() -> int:
    # six boots, both services answering at once
    out, adb, smix = drive("measure_boot")
    assert "REACHED THE END" in out.stdout, (out.returncode, out.stderr[-800:])
    m6 = lines(out, "MEASURE M6 boot=")
    assert len(m6) == 6, out.stdout
    assert not [l for l in m6 if "power_first_ms=none" in l or "window_first_ms=none" in l], m6
    # the interval the poll kept, read from its own stamps: never under the 200 ms it sleeps
    kept = [re.search(r" interval_ms_median=(\d+) interval_ms_max=(\d+) ", l) for l in m6]
    assert all(k and 200 <= int(k[1]) <= int(k[2]) for k in kept), m6
    assert len(lines(out, "MEASURE M6-control boot=")) == 6, out.stdout
    assert not lines(out, "MEASURE-UNJUDGED"), out.stdout
    assert len([c for c in smix if c.startswith("sim boot")]) == 6, smix
    assert len(lines(out, "MEASURE M6-off boot=")) == 6, out.stdout
    every_adb_call_names_the_serial(adb)

    # the services never answer: the control reads the same, so no boot is judged
    out, adb, _ = drive("measure_boot", SERVICES="silent")
    m6 = lines(out, "MEASURE M6 boot=")
    assert len(m6) == 6 and all("power_first_ms=none window_first_ms=none" in l for l in m6), m6
    un = lines(out, "MEASURE-UNJUDGED M6 boot=")
    assert len(un) == 6 and all("did not read both services answering" in l for l in un), out.stdout
    every_adb_call_names_the_serial(adb)

    # five reboots: the window where adb does not have the serial is seen,
    # the three commands go out in it, and the shutdown there ends the round
    out, adb, smix = drive('m6_boot first; measure_reboot')
    assert "REACHED THE END" in out.stdout, (out.returncode, out.stderr[-800:])
    rounds = [l for l in lines(out, "MEASURE M7 round=") if " boot_id_before=" in l]
    assert len(rounds) == 5 and all("window_seen=1" in l for l in rounds), out.stdout
    absent = [l for l in lines(out, "MEASURE M7 round=") if " when=absent " in l]
    assert len(absent) == 15 and all(" adb=absent:" in l for l in absent), absent
    assert sum(c.endswith(" reboot") for c in adb) == 5, adb
    assert not lines(out, "MEASURE-UNJUDGED"), out.stdout
    assert lines(out, "MEASURE M7 end emulator_pid= "), out.stdout
    every_adb_call_names_the_serial(adb)

    # the control before the reboot does not answer ok: no round is judged
    out, adb, _ = drive('m6_boot first; measure_reboot', LAUNCH="fails")
    un = lines(out, "MEASURE-UNJUDGED M7 round=")
    assert len(un) == 5 and all("the control: sim launch before the reboot" in l for l in un), out.stdout
    every_adb_call_names_the_serial(adb)

    # the rounds above end in the window, before user 0's state is read:
    # it is read here, the dump asked as one word per argument
    out, adb, _ = drive('named_round; echo "user=$(user_state)"')
    assert "user=RUNNING_UNLOCKED\n" in out.stdout and "REACHED THE END" in out.stdout, (out.returncode, out.stderr)
    assert adb[-1] == f"-s {SERIAL} shell dumpsys user", adb
    print("read-back-measure-boot.test: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
