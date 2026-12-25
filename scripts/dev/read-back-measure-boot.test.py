#!/usr/bin/env python3
"""The boot and reboot measurements read what they say they read.

`measure_boot` (six boots, the services after each) and `measure_reboot`
(five guest reboots under three commands, in jobs of 2, 2 and 1) from
scripts/dev/lib/read-back-measure-boot.sh, driven against a stand-in
`adb` and `smix` written into a temporary directory, with a stand-in
emulator process named for this run alone. No device is asked.

Checked: the readings appear for a scripted outcome; a control that reads
the same outcome prints MEASURE-UNJUDGED; every stand-in adb call names
the serial smix answered; the reboot window file exists from the reboot
until adb lists the serial again or the round ends, and the emulator
process kept next to it is the one running; a guest that never comes
back is a reading, and the job then ends the emulator by the pid read at
its boot and reads it gone.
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
# what the stand-in package dump writes on stderr, to be found in the kept answers
DEAD_OBJECT = "Error dumping service info: (Status(-32, EX_TRANSACTION_FAILED): 'DEAD_OBJECT') package"
# smix's real answers from an emulator, printed by the stand-in smix
FIXTURES = os.path.join(HERE, "fixtures", "read-back-measure-android")

ADB = r"""#!/bin/sh
echo "$*" >> "$D/adb.asked"
case "$*" in
  *"emu avd name") printf 'sim-smix-mini2-android\r\nOK\r\n' ;;
  *get-state)
    if [ -s "$D/down" ]; then
      n=$(cat "$D/down"); echo $((n - 1)) > "$D/down"; [ "$n" -gt 1 ] || : > "$D/down"
      echo "error: device '$2' not found" >&2; exit 1
    fi
    [ -e "$D/emu.pid" ] && kill -0 "$(cat "$D/emu.pid")" 2>/dev/null || { echo "error: device '$2' not found" >&2; exit 1; }
    echo device ;;
  *boot_id) [ -e "$MEASURE_REBOOT_WINDOW" ] && echo open >> "$D/window-at-boot-id"; cat "$D/boot_id" ;;
  *"dumpsys power") [ "$SERVICES" = silent ] && echo "Can't find service: power" || echo "POWER MANAGER (dumpsys power)" ;;
  *"dumpsys window") [ "$SERVICES" = silent ] && echo "Can't find service: window" || echo "WINDOW MANAGER LAST ANR (dumpsys window lastanr)" ;;
  *"shell dumpsys user") echo "  UserInfo{0:Owner:c13} running"; echo "    State: RUNNING_UNLOCKED" ;;
  *"shell cmd package resolve-activity "*) echo 'No activity found' ;;
  *"shell getprop sys.boot_completed") echo 1 ;;
  *"shell dumpsys lock_settings") echo '    CredentialType: NONE' ;;
  *"shell dumpsys package "*) echo 'Packages:'; echo "  Package [$6] (fb0956):"; echo "$DEAD_OBJECT" >&2 ;;
  *"shell pm list packages") echo 'package:android'; echo 'package:dev.smix.fixture' ;;
  # after a reboot get-state answers not found this many times: the round's own look, then one each
  # for the queries kept beside the launch, the launch's reading and the lock's
  *" reboot") [ -e "$MEASURE_REBOOT_WINDOW" ] && echo open >> "$D/window-at-reboot"
    echo "${REBOOT_DOWN:-4}" > "$D/down"; echo "booted-$(date +%s%N)" > "$D/boot_id" ;;
esac
"""

# the stand-in `emulator` launcher: its qemu child names the AVD too and is
# the process kept in emu.pid. EMU_IGNORES_TERM: the qemu ignores TERM;
# EMU_RESPAWNS: on TERM the qemu starts another qemu for the AVD and exits
EMULATOR = r"""#!/bin/sh
@PYTHON@ -c '
import os, signal, subprocess, sys, time
d = os.environ["D"]
def respawn(*_):
    q = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(120)", "qemu-system-stand-in", "-avd", sys.argv[-1]])
    open(d + "/respawn.pid", "w").write(str(q.pid))
    sys.exit(0)
if os.environ.get("EMU_IGNORES_TERM"):
    signal.signal(signal.SIGTERM, signal.SIG_IGN)
elif os.environ.get("EMU_RESPAWNS"):
    signal.signal(signal.SIGTERM, respawn)
time.sleep(120)' qemu-system-stand-in -avd "$2" &
echo $! > "$D/emu.pid"
wait
"""

SMIX = r"""#!/bin/sh
echo "$*" >> "$D/smix.asked"
# a command whose first two words match a line of $D/mute does not answer: nothing on stdout
if [ -s "$D/mute" ]; then
  while read -r p; do case "$1 $2" in $p) echo "stand-in: $1 $2 does not answer" >&2; exit 1 ;; esac; done < "$D/mute"
fi
# what smix printed on the emulator (FIXTURES), the serial made the test's own
real() { sed "s/emulator-5610/$SERIAL/" "$FIXTURES/$1.json"; }
emu_up() {
  [ -e "$D/emu.pid" ] && return
  # the launcher stays up as the parent of the qemu process, as `emulator` does
  "$D/emulator" -avd "$AVD" >/dev/null 2>&1 &
  until [ -s "$D/emu.pid" ]; do sleep 0.05; done
}
case "$*" in
  "sim boot"*) [ "$BOOT" = once ] && [ -e "$D/booted-once" ] && { echo '{"ok": false}'; exit 1; }; : > "$D/booted-once"; emu_up; echo "booted-$$" > "$D/boot_id"; real sim-boot ;;
  "sim shutdown"*) [ "$SHUTDOWN" = ignored ] && { echo '{"ok": false}'; exit 1; }
    [ "$SHUTDOWN" = ignored-in-window ] && [ -e "$MEASURE_REBOOT_WINDOW" ] && { echo '{"ok": true, "verified": true}'; exit 0; }
    [ -e "$D/emu.pid" ] && kill "$(cat "$D/emu.pid")" && rm -f "$D/emu.pid"; real sim-shutdown ;;
  "sim launch"*) [ "$LAUNCH" = refused-in-window ] && [ -e "$MEASURE_REBOOT_WINDOW" ] && { echo "[c10-wrapper] refused: sim launch :: stand-in" >&2; exit 2; }
    [ -e "$MEASURE_REBOOT_WINDOW" ] && echo "$(cat "$MEASURE_REBOOT_WINDOW.pid") $(cat "$D/emu.pid")" >> "$D/launch-in-window"
    [ "$LAUNCH" = fails ] && { real sim-launch-not-installed; exit 1; }; real sim-launch ;;
  "sim lock"*) real sim-lock ;;
  *) echo '{"ok": false}'; exit 1 ;;
esac
"""


# what became of the other processes a drive started (by output): alive at the end or not
OTHERS: dict[str, list[bool]] = {}
# whether a qemu the stand-in started again on TERM was still up at the end
RESPAWNED: dict[str, bool] = {}


def drive(body: str, others: tuple[str, ...] = (), **env_extra: str) -> tuple[subprocess.CompletedProcess, list[str], list[str]]:
    d = tempfile.mkdtemp(dir=SCRATCH.name)
    # the interpreter itself, not a launcher shim that would be a second process naming the AVD
    for name, text in (("adb", ADB), ("smix", SMIX), ("emulator", EMULATOR.replace("@PYTHON@", sys.executable))):
        with open(os.path.join(d, name), "w") as f:
            f.write(text)
        os.chmod(os.path.join(d, name), 0o755)
    open(os.path.join(d, "boot_id"), "w").write("first\n")
    avd = f"stand-in-avd-{os.getpid()}-{os.path.basename(d)}"
    env = dict(os.environ, PATH=f"{d}:{os.environ['PATH']}", D=d, AVD=avd, SERIAL=SERIAL, FIXTURES=FIXTURES,
               SMIX=os.path.join(d, "smix"), OUT=d, SMIX_E2E_ANDROID=avd, DEAD_OBJECT=DEAD_OBJECT,
               MEASURE_REBOOT_WINDOW=os.path.join(d, "reboot-window"),
               **{"MEASURE_KIND": "measure-reboot-a", "SERVICES": "answer", "LAUNCH": "ok", "SHUTDOWN": "obeyed", "BOOT": "always", **env_extra})
    env.pop("ADB", None)
    script = (f'set -uo pipefail\nsource "$1"\nBOOT_WATCH_MS=1200 BOOT_CONTROL_MS=1500 REBOOT_WATCH_S=${{WATCH_S:-20}} REBOOT_OFF_S=1\n'
              f'{body}\necho REACHED THE END\n')
    # processes that are not this job's emulator: another AVD whose name
    # starts with this one's, or a second process naming this AVD
    procs = [subprocess.Popen([sys.executable, "-c", "import time; time.sleep(200)", "qemu-system-other", "-avd", avd + suffix])
             for suffix in others]
    try:
        out = subprocess.run(["bash", "-c", script, "drive", LIB], capture_output=True, text=True, env=env,
                             timeout=240)
        OTHERS[out.stdout] = [q.poll() is None for q in procs]
    finally:
        for q in procs:
            q.kill()
            q.wait()
        RESPAWNED[out.stdout if "out" in locals() else ""] = False
        for n in ("emu.pid", "respawn.pid"):
            pid = os.path.join(d, n)
            if os.path.exists(pid) and open(pid).read().strip():
                q = open(pid).read().strip()
                if n == "respawn.pid" and "out" in locals():
                    RESPAWNED[out.stdout] = subprocess.run(["kill", "-0", q], capture_output=True).returncode == 0
                subprocess.run(["kill", "-KILL", q], capture_output=True, check=False)
    adb = open(os.path.join(d, "adb.asked")).read().splitlines() if os.path.exists(os.path.join(d, "adb.asked")) else []
    smix = open(os.path.join(d, "smix.asked")).read().splitlines() if os.path.exists(os.path.join(d, "smix.asked")) else []
    WINDOWS[out.stdout] = {n: read_lines(os.path.join(d, n)) for n in
                           ("window-at-reboot", "window-at-boot-id", "launch-in-window")}
    WINDOWS[out.stdout]["window-open-at-end"] = os.path.exists(os.path.join(d, "reboot-window"))
    QUERIES[out.stdout] = {n: open(os.path.join(d, n)).read() for n in os.listdir(d) if n.endswith(".queries")}
    return out, adb, smix


# what each drive's stand-ins saw of the reboot window, by its output
WINDOWS: dict[str, dict] = {}
# the package queries each drive kept beside its launches, file name to text, by its output
QUERIES: dict[str, dict[str, str]] = {}


def read_lines(p: str) -> list[str]:
    return open(p).read().splitlines() if os.path.exists(p) else []


def lines(out: subprocess.CompletedProcess, head: str) -> list[str]:
    return [l for l in out.stdout.splitlines() if l.startswith(head)]


def every_adb_call_names_the_serial(adb: list[str]) -> None:
    assert adb, "the stand-in adb was never asked"
    assert not [c for c in adb if not c.startswith(f"-s {SERIAL} ")], adb


# after the body: the tally of its rounds and the status measure_tally gave it
TALLY = '\nmeasure_tally k; echo "tally-rc=$?"'


def tallied(out: subprocess.CompletedProcess, counts: str, rc: int) -> None:
    got = [l for l in out.stdout.splitlines() if l.startswith(("MEASURE-TALLY ", "tally-rc="))]
    assert got == [f"MEASURE-TALLY kind=k {counts}", f"tally-rc={rc}"], (got, out.stdout[-800:])


def lookup_queries() -> list[str]:
    """The queries smix's launcher lookup asks, read from its source, the package named."""
    src = open(os.path.join(HERE, "..", "..", "crates", "smix-adb", "src", "launcher_lookup.rs")).read()
    body = re.search(r"fn args<'a>\(&self, package: &'a str\) -> Vec<&'a str> \{(.*?)\n    \}\n", src, re.S)
    assert body, "the lookup's query list is not where this test reads it"
    vecs = re.findall(r"vec!\[(.*?)\]", body[1], re.S)
    words = [[w if w else "dev.smix.fixture" for w in re.findall(r'"([^"]*)"|package', v)] for v in vecs]
    # the package named in the two that take it, and no query twice
    assert sum("dev.smix.fixture" in w for w in words) == 2 and len({tuple(w) for w in words}) == len(words), words
    return ["shell " + " ".join(w) for w in words]


def launch_queries_kept(out: subprocess.CompletedProcess, first: int, last: int) -> None:
    # beside every launch: before the reboot the queries smix asks, each with its exit and both
    # streams; in the window, where adb does not list the serial, a file saying nothing was read
    kept = QUERIES[out.stdout]
    rounds = range(first, last + 1)
    assert sorted(kept) == sorted([f"M7-{r}-{w}-launch.queries" for r in rounds for w in ("before", "absent")]), kept
    asked = lookup_queries()
    for r in rounds:
        text = kept[f"M7-{r}-before-launch.queries"]
        got = re.findall(rf"^== query: adb -s {SERIAL} (.*)$", text, re.M)
        assert got == asked, (got, asked)
        assert re.findall(r"^== exit: (.*)$", text, re.M) == ["0"] * len(asked), text
        assert "\n    CredentialType: NONE\n" in text, text
        assert "\n  Package [dev.smix.fixture] (fb0956):\n" in text and f"\n{DEAD_OBJECT}\n" in text, text
        assert "\npackage:dev.smix.fixture\n" in text, text
        assert re.match(r"# the package queries .*\n== not read: adb says absent:", kept[f"M7-{r}-absent-launch.queries"]), kept
    said = lines(out, "MEASURE M7-queries tag=")
    assert [l.split(" file=")[0] for l in said] == [x for r in rounds for x in (
        f"MEASURE M7-queries tag=M7-{r}-before-launch exited_0={len(asked)} adb=device",
        f"MEASURE M7-queries tag=M7-{r}-absent-launch exited_0=0 adb=absent:error:_device_'{SERIAL}'_not_found")], said


def stops_answering() -> None:
    # a reboot round counts only when the commands sent in its window answered: with launch and lock silent
    # after each round's control, every round is not counted and the job, none counted, says so by its status.
    # Each round's own control (launch before the reboot) is asked with the commands answering again
    hook = ('eval "kept_$(declare -f control_judged)"\n'
            'control_judged() { kept_control_judged; printf "%s\\n" "sim launch" "sim lock" > "$D/mute"; }\n'
            'eval "kept_$(declare -f m7_round)"\nm7_round() { rm -f "$D/mute"; kept_m7_round "$@"; }\n')
    out, _, _ = drive(hook + 'm6_boot first; measure_reboot 1 2' + TALLY)
    rounds = [l for l in lines(out, "MEASURE M7 round=") if " boot_id_before=" in l and " window_seen=1 " in l]
    silent = lines(out, "MEASURE M7 round=")
    silent = [l for l in silent if " when=absent " in l and " exit=1 " in l and "said=no-object" in l]
    assert len(rounds) == 2 and len(silent) == 4, (rounds, silent, out.stdout[-1500:])
    tallied(out, "started=2 counted=0 not_counted=2 unjudged=0", 77)


def main() -> int:
    stops_answering()
    # six boots, both services answering at once
    out, adb, smix = drive("measure_boot" + TALLY)
    assert "REACHED THE END" in out.stdout, (out.returncode, out.stderr[-800:])
    tallied(out, "started=6 counted=6 not_counted=0 unjudged=0", 0)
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
    out, adb, _ = drive("measure_boot" + TALLY, SERVICES="silent")
    # every boot unjudged by its control: rounds answered, none counted
    tallied(out, "started=6 counted=0 not_counted=0 unjudged=6", 77)
    m6 = lines(out, "MEASURE M6 boot=")
    assert len(m6) == 6 and all("power_first_ms=none window_first_ms=none" in l for l in m6), m6
    un = lines(out, "MEASURE-UNJUDGED M6 boot=")
    assert len(un) == 6 and all("did not read both services answering" in l for l in un), out.stdout
    every_adb_call_names_the_serial(adb)

    # five reboots in three jobs (2, 2, 1): the window where adb does not
    # have the serial is seen, the three commands go out in it, and the
    # shutdown there ends the round
    total = {"rounds": 0, "absent": 0, "reboots": 0, "at_reboot": 0, "launched": 0, "kept": 0}
    for kind, first, last in (("measure-reboot-a", 1, 2), ("measure-reboot-b", 3, 4), ("measure-reboot-c", 5, 5)):
        out, adb, smix = drive(f'm6_boot first; measure_reboot {first} {last}' + TALLY, MEASURE_KIND=kind)
        tallied(out, f"started={last - first + 1} counted={last - first + 1} not_counted=0 unjudged=0", 0)
        assert "REACHED THE END" in out.stdout, (kind, out.returncode, out.stderr[-800:])
        rounds = [l for l in lines(out, "MEASURE M7 round=") if " boot_id_before=" in l]
        assert [l.split()[2] for l in rounds] == [f"round={r}" for r in range(first, last + 1)], rounds
        assert all("window_seen=1" in l for l in rounds), out.stdout
        absent = [l for l in lines(out, "MEASURE M7 round=") if " when=absent " in l]
        assert all(" adb=absent:" in l for l in absent), absent
        assert not lines(out, "MEASURE-UNJUDGED"), out.stdout
        assert lines(out, "MEASURE M7 end emulator_pid= avd_processes= "), out.stdout
        every_adb_call_names_the_serial(adb)
        launch_queries_kept(out, first, last)
        # the window was open at each reboot, each launch in it saw the pid
        # kept at that boot still running, and it is closed after the last
        w = WINDOWS[out.stdout]
        launched = w["launch-in-window"]
        assert all(k.split()[0] == k.split()[1] for k in launched), launched
        kept = [l for l in lines(out, "MEASURE M7 boot=") if " emulator_pid_at_boot=" in l]
        assert all(re.search(r"emulator_pid_at_boot=\d+$", l) for l in kept), kept
        assert not w["window-open-at-end"] and not w["window-at-boot-id"], w
        for k, v in (("rounds", len(rounds)), ("absent", len(absent)), ("reboots", sum(c.endswith(" reboot") for c in adb)),
                     ("at_reboot", w["window-at-reboot"].count("open")), ("launched", len(launched)), ("kept", len(kept))):
            total[k] += v
    assert total == {"rounds": 5, "absent": 15, "reboots": 5, "at_reboot": 5, "launched": 5, "kept": 5}, total

    # the guest never comes back within the watch and `sim shutdown` does
    # nothing: the round is a reading as it stands, then the emulator is
    # ended by the pid read at its boot and read back gone
    out, adb, smix = drive('m6_boot first; measure_reboot 5 5', MEASURE_KIND="measure-reboot-c",
                           SHUTDOWN="ignored", REBOOT_DOWN="100000", WATCH_S="3")
    assert "REACHED THE END" in out.stdout, (out.returncode, out.stderr[-800:])
    rounds = [l for l in lines(out, "MEASURE M7 round=5 boot_id_before=")]
    assert len(rounds) == 1 and re.search(r" last=\d+,absent:", rounds[0]), out.stdout
    assert len(lines(out, "MEASURE M7 end the emulator is still up after sim shutdown: ending pid ")) == 1, out.stdout
    assert lines(out, "MEASURE M7 end emulator_pid= avd_processes= absent:"), out.stdout
    assert sum(c.startswith("sim shutdown") for c in smix) == 2, smix
    every_adb_call_names_the_serial(adb)

    # the reading of each round says what the reboot call exited with
    # (the shutdown in the window does nothing, so the guest comes back)
    out, adb, _ = drive('m6_boot first; measure_reboot 1 1; echo "off_done=$M7_OFF_DONE"', SHUTDOWN="ignored-in-window")
    # the end ran: the job's exit path does not run it again
    assert "off_done=1\n" in out.stdout, out.stdout[-400:]
    assert re.search(r"^MEASURE M7 round=1 boot_id_before=\S+ reboot_exit=0 back=1 ", out.stdout, re.M), out.stdout

    # the emulator ignores TERM: after the shutdown does nothing it is ended
    # by KILL, by the pid read at its boot; another AVD whose name starts
    # with this one's is neither taken for it nor touched
    out, adb, smix = drive('m6_boot first; measure_reboot 5 5; echo "returned=$?"', others=("-x",),
                           MEASURE_KIND="measure-reboot-c", SHUTDOWN="ignored", REBOOT_DOWN="100000",
                           WATCH_S="3", EMU_IGNORES_TERM="1")
    assert "returned=0\n" in out.stdout, (out.stdout[-800:], out.stderr[-800:])
    assert len(lines(out, "MEASURE M7 end pid ")) == 1 and lines(out, "MEASURE M7 end pid ")[0].endswith(": KILL"), out.stdout
    assert lines(out, "MEASURE M7 end emulator_pid= avd_processes= absent:"), out.stdout
    assert OTHERS[out.stdout] == [True], OTHERS[out.stdout]
    assert not lines(out, "MEASURE-UNJUDGED M7 boot="), out.stdout

    # two processes name this AVD: which one is ours is not known, no pid is
    # kept, nothing is ended, and the end says it is not read off
    out, adb, smix = drive('m6_boot first; measure_reboot 5 5; echo "returned=$?"', others=("",),
                           MEASURE_KIND="measure-reboot-c", SHUTDOWN="ignored", REBOOT_DOWN="100000", WATCH_S="3")
    assert "returned=1\n" in out.stdout, (out.stdout[-800:], out.stderr[-800:])
    assert len(lines(out, "MEASURE-UNJUDGED M7 boot=job not one emulator process names the AVD")) == 1, out.stdout
    assert not lines(out, "MEASURE M7 end the emulator is still up after sim shutdown: ending pid"), out.stdout
    assert OTHERS[out.stdout] == [True], OTHERS[out.stdout]

    # TERM ends the qemu kept at boot, but another qemu for the AVD takes
    # its place: that one is not the pid kept, so no KILL goes out, it is
    # left running, and the end says it is not read off
    out, adb, smix = drive('m6_boot first; measure_reboot 5 5; echo "returned=$?"', MEASURE_KIND="measure-reboot-c",
                           SHUTDOWN="ignored", REBOOT_DOWN="100000", WATCH_S="3", EMU_RESPAWNS="1")
    assert "returned=1\n" in out.stdout, (out.stdout[-800:], out.stderr[-800:])
    assert len(lines(out, "MEASURE M7 end the emulator is still up after sim shutdown: ending pid ")) == 1, out.stdout
    assert RESPAWNED[out.stdout], "the qemu that took the kept one's place was ended"
    assert not lines(out, "MEASURE M7 end pid "), out.stdout

    # the guest does not come back in round 1, round 2 turns it off and its
    # boot fails: the job's exit path is still told to turn it off
    out, adb, smix = drive('m6_boot first; measure_reboot 1 2; echo "returned=$? off_done=${M7_OFF_DONE}"',
                           SHUTDOWN="ignored-in-window", REBOOT_DOWN="100000", WATCH_S="3", BOOT="once")
    assert len(lines(out, "MEASURE M7 round=2 the guest did not come back in the round before")) == 1, out.stdout
    assert "returned=1 off_done=\n" in out.stdout, (out.stdout[-800:], out.stderr[-800:])

    # the guest does not come back in round 3: no reboot goes to the offline
    # guest in round 4, which turns it off and boots it again first
    out, adb, smix = drive('m6_boot first; measure_reboot 3 4; echo "returned=$?"', MEASURE_KIND="measure-reboot-b",
                           SHUTDOWN="ignored-in-window", REBOOT_DOWN="100000", WATCH_S="3")
    assert "returned=0\n" in out.stdout, (out.stdout[-800:], out.stderr[-800:])
    assert len(lines(out, "MEASURE M7 round=4 the guest did not come back in the round before: turned off and booted again first")) == 1, out.stdout
    assert [c.split()[:2] for c in smix].count(["sim", "boot"]) == 2, smix
    assert re.search(r"^MEASURE M7 round=3 boot_id_before=\S+ reboot_exit=0 back=0 ", out.stdout, re.M), out.stdout

    # the shutdown in the window does nothing: adb lists the serial again,
    # and the window is closed before the guest is read again
    out, adb, _ = drive('m6_boot first; measure_reboot 1 1', SHUTDOWN="ignored-in-window")
    assert "REACHED THE END" in out.stdout, (out.returncode, out.stderr[-800:])
    w = WINDOWS[out.stdout]
    assert w["window-at-reboot"] == ["open"] and len(w["launch-in-window"]) == 1, w
    reads = [l for l in lines(out, "MEASURE M7 round=1 boot_id_before=")]
    assert len(reads) == 1 and "window_seen=1" in reads[0], out.stdout
    assert re.search(r"last=\d+,device,booted-", reads[0]), reads
    assert not w["window-at-boot-id"] and not w["window-open-at-end"], w
    every_adb_call_names_the_serial(adb)

    # the control before the reboot does not answer ok: no round is judged
    out, adb, _ = drive('m6_boot first; measure_reboot 1 2', LAUNCH="fails")
    un = lines(out, "MEASURE-UNJUDGED M7 round=")
    assert len(un) == 2 and all("the control: sim launch before the reboot" in l for l in un), out.stdout
    every_adb_call_names_the_serial(adb)

    # a boot between rounds that fails ends the measurement non-zero, so the
    # job cannot end as passed with rounds missing
    out, adb, _ = drive('m6_boot first; measure_reboot 1 2; echo "returned=$? off_done=${M7_OFF_DONE}"', BOOT="once")
    # the end was not reached, so the job's exit path is told to turn it off
    assert "returned=1 off_done=\n" in out.stdout, (out.stdout[-800:], out.stderr[-800:])
    assert len(lines(out, "MEASURE-UNJUDGED M7 round=2 sim boot before the round exit 1")) == 1, out.stdout
    every_adb_call_names_the_serial(adb)

    # a launch the job's wrapper refuses in the window never reached smix:
    # it is said unjudged, never written as smix's answer
    out, adb, _ = drive('m6_boot first; measure_reboot 1 1', LAUNCH="refused-in-window")
    assert "REACHED THE END" in out.stdout, (out.returncode, out.stderr[-800:])
    un = lines(out, "MEASURE-UNJUDGED M7 round=1 when=absent command=launch refused")
    assert len(un) == 1, out.stdout
    assert not [l for l in lines(out, "MEASURE M7 round=1 when=absent command=launch")], out.stdout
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
