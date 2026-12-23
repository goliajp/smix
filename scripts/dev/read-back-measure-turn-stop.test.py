#!/usr/bin/env python3
"""A turn series says how long each step took, and stops cleanly when it must.

`measure_turn_a` and `measure_turn_b` from
scripts/dev/lib/read-back-measure-turn.sh, driven against the stand-ins of
read-back-measure-turn.test.py (a display in a file, a load1 the test
sets). No device is asked.

Checked: every smix call is written with its start and its duration, and
every round ends with its own elapsed time; between rounds the series
stops with exit 75 and a `MEASURE-STOP` line when load1 is 16 or more or
the next round would not fit before the job's end point less its teardown
reserve, keeping the readings so far and marking its summary partial;
after the control round, a turn the runner did not answer, or a look
whose console did not answer its name, stops the series right there.
The route and read-once loops (read-back-measure-routes.test.py and
read-back-measure-once.test.py stand-ins) stop between rounds the same way.
"""

import importlib.util
import os
import re
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
_spec = importlib.util.spec_from_file_location("turn_test", os.path.join(HERE, "read-back-measure-turn.test.py"))
turn = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(turn)
drive, lines = turn.drive, turn.lines


def load(name: str):
    spec = importlib.util.spec_from_file_location(name.replace("-", "_"), os.path.join(HERE, f"{name}.test.py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def stopped(out: subprocess.CompletedProcess, head: str) -> str:
    assert out.returncode == 75 and "REACHED THE END" not in out.stdout, (out.returncode, out.stdout[-800:], out.stderr[-800:])
    stops = lines(out, "MEASURE-STOP ")
    assert len(stops) == 1 and stops[0].startswith(head), stops
    return stops[0]


def timed() -> None:
    out, _, smix, d = drive("measure_turn_a")
    assert "REACHED THE END" in out.stdout, (out.returncode, out.stderr[-800:])
    ends = lines(out, "MEASURE M8 round=")
    ends = [l for l in ends if re.fullmatch(r"MEASURE M8 round=\S+ round_ms=\d+", l)]
    assert [l.split()[2] for l in ends] == ["round=control", "round=1", "round=2"], ends
    log = os.path.join(d, "msmix-commands")
    assert os.path.exists(log), "no smix call was written down with its start and duration"
    logged = open(log).read().splitlines()
    assert len(logged) == len(smix) and len(smix) >= 8, (len(logged), len(smix))
    assert all(re.fullmatch(r"start=\d\d:\d\d:\d\d start_ms=\d+ took_ms=\d+ rc=0 tag=\S+ smix .+", l) for l in logged), logged
    assert [l.split()[4] for l in logged].count("tag=M8-control-turned-back") == 1, logged


def room() -> None:
    # the third load1 read is high: load1_start, then one between each two rounds
    out, _, _, _ = drive("measure_turn_a", LOAD_HIGH_FROM="3")
    stop = stopped(out, "MEASURE-STOP reason=load ")
    assert re.fullmatch(r"MEASURE-STOP reason=load rounds_done=1 of=2 load1=20\.00 left_s=-", stop), stop
    assert len([l for l in lines(out, "MEASURE M8 round=1 ") if " exit=" in l]) == 1, out.stdout
    assert not [l for l in lines(out, "MEASURE M8 round=2 ") if " exit=" in l], out.stdout
    assert len(lines(out, "MEASURE M8 rounds=1-1 of=4 partial=yes bounced=0 ")) == 1, out.stdout
    # the end point less the reserve leaves no room for a round as long as the control's
    end = str(int(time.time()) + 100)
    out, _, _, _ = drive("measure_turn_b", MEASURE_END_AT=end, MEASURE_TEARDOWN_RESERVE_S="100")
    stop = stopped(out, "MEASURE-STOP reason=time ")
    assert re.fullmatch(r"MEASURE-STOP reason=time rounds_done=1 of=2 load1=1\.00 left_s=-?\d+", stop), stop
    assert len(lines(out, "MEASURE M8 rounds=3-3 of=4 partial=yes ")) == 1, out.stdout
    # room enough: every round runs and nothing stops
    out, _, _, _ = drive("measure_turn_b", MEASURE_END_AT=str(int(time.time()) + 3600), MEASURE_TEARDOWN_RESERVE_S="100")
    assert "REACHED THE END" in out.stdout and not lines(out, "MEASURE-STOP"), out.stdout[-800:]
    assert lines(out, "MEASURE M8 rounds=3-4 of=4 bounced=0 "), out.stdout


def unanswered() -> None:
    # the control's own turn not answered does not stop the series
    out, _, _, _ = drive("measure_turn_a", NO_ANSWER_AT="1")
    assert "REACHED THE END" in out.stdout and not lines(out, "MEASURE-STOP"), out.stdout[-800:]
    # the first turn after it not answered stops right there: no trace, no turn back
    out, adb, smix, _ = drive("measure_turn_a", NO_ANSWER_AT="2")
    stop = stopped(out, "MEASURE-STOP reason=after-control-unanswered ")
    assert stop == "MEASURE-STOP reason=after-control-unanswered step=M8-1", stop
    assert smix[-1].startswith("sim orientation landscape"), smix[-3:]
    # the console stops answering its name in the first look after the control
    t0 = time.monotonic()
    out, adb, smix, _ = drive("measure_turn_a", CONSOLE_HANGS_AT="2")
    stop = stopped(out, "MEASURE-STOP reason=after-control-unanswered ")
    assert stop == "MEASURE-STOP reason=after-control-unanswered step=console-M8-1", stop
    assert len(lines(out, "MEASURE madb-unread ")) == 1, out.stdout
    assert time.monotonic() - t0 < 60, time.monotonic() - t0
    # the console stops answering at the first turn back after the control (the control's own
    # turn back and its round's are portraits 1 and 2): the series stops while it waits for the
    # display to read tall again, and no next landscape is sent
    out, adb, smix, _ = drive("measure_turn_a", CONSOLE_HANGS_AT_PORTRAIT="3")
    stop = stopped(out, "MEASURE-STOP reason=after-control-unanswered ")
    assert stop == "MEASURE-STOP reason=after-control-unanswered step=console-M8-1-back", stop
    assert sum(c.startswith("sim orientation landscape") for c in smix) == 2, smix
    assert len(lines(out, "MEASURE madb-unread ")) == 1, out.stdout


def other_series() -> None:
    # the route and read-once loops stop the same way between two rounds
    routes = load("read-back-measure-routes")
    out, _ = routes.drive("bounce", "routes_up && measure_m2_android", MEASURE_ROUNDS="2", LOAD1="20.00")
    stop = stopped(out, "MEASURE-STOP reason=load ")
    assert stop == "MEASURE-STOP reason=load rounds_done=1 of=2 load1=20.00 left_s=-", stop
    assert lines(out, "MEASURE M2 rounds=1-1 of=2 partial=yes"), out.stdout[-800:]
    once = load("read-back-measure-once")
    run, _ = once.drive("measure_once_android_a", rc=75, REASK="1", PUSH_REVIVES="1", STICKY_BACK_MS="150", LOAD1="20.00")
    stop = stopped(run, "MEASURE-STOP reason=load ")
    assert stop == "MEASURE-STOP reason=load rounds_done=1 of=2 load1=20.00 left_s=-", stop
    assert lines(run, "MEASURE M10-android rounds=1-1 of=2 partial=yes"), run.stdout[-800:]


def main() -> int:
    timed()
    room()
    unanswered()
    other_series()
    print("read-back-measure-turn-stop.test: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
