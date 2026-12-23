#!/usr/bin/env python3
"""The iOS measurements print their readings, and say MEASURE-UNJUDGED when
their control reads the same outcome as the measurement.

Each of measure_keyboard_ios, measure_hide_ios, measure_fill_ios and
measure_misc_ios (scripts/dev/lib/read-back-measure-ios*.sh) is run twice
against stand-ins written into a temporary directory: a `smix`, an `xcrun`,
an `adb` and a `smix-mcp` that keep one shared state of a pretend fixture,
and a pretend runner served on this machine's loopback by this script.
Once with a fixture that answers as a device would, once with the stand-in
changed so the control cannot read the other outcome. No device, simulator
or emulator is asked; every call names the one UDID; adb is never called.
"""

import http.server
import json
import os
import re
import socket
import subprocess
import sys
import tempfile
import threading
from concurrent.futures import ThreadPoolExecutor

# the stand-ins are imported from scripts/dev/lib, which keeps no compiled copy
sys.dont_write_bytecode = True

SCRATCH = tempfile.TemporaryDirectory(prefix="smix-read-back-measure-ios-test-")
HERE = os.path.dirname(os.path.abspath(__file__))
LIB = os.path.join(HERE, "lib")
# not a UDID any simulator has: only the stand-ins ever see it
UDID = "00000000-5EE5-4D11-0000-000000000599"
sys.path.insert(0, LIB)
from read_back_measure_ios_stand_ins import SMIX, XCRUN, MCP, ADB, STATE0, tree_of  # noqa: E402

# every window ends once the reads its round needs are in (WINDOW below), however long one read or the act takes on a
# busy machine; the time is only the bound of a run that never gets them, and drive() is red when a window ran into it
SHORT = """M2_ROUNDS=2 M3_ROUNDS=2 M3_RECORDED_ROUNDS=1 M3_POLL_MS=60000 M3_CONTROL_POLL_MS=60000
M4_ROUNDS=1 M4_DELAYS="0 400" M4_POLL_MS=60000 M3_7_ROUNDS=2 M3_7_READ_MS=60000
M9_ROUNDS=2 M9_PUSHES=2 M9_PUSH_POLL_MS=60000 M9_SETTINGS=2 M9_KEY_ROUNDS=1 M9_KEY_POLL_MS=60000
MIOS_POLL="$HOME_OF_STAND_INS/bin/read-back-measure-poll.py" MIOS_LIB="$HOME_OF_STAND_INS/bin"
eval "asked_$(declare -f msmix)"; msmix() { asked_msmix "$@"; echo "$ENDED_MS" >"$OUT/answered"; }"""

# the real reader of the same name, its window over after three reads: the most a case asks for is a failed read between
# two that say a value. With a mark, the reads that began once the act asked after the first read had answered
WINDOW = """import importlib.util, os, sys, time
HERE, NAME = os.path.split(sys.argv[0])
spec = importlib.util.spec_from_file_location("real", os.path.join(os.environ["STAND_INS_DIR"], NAME))
spec.loader.exec_module(real := importlib.util.module_from_spec(spec))
POLL, NEED, begun = NAME.endswith("poll.py"), 3, []
class Window(float):
    def enough(self):
        since = int(open(os.path.join(os.environ["OUT"], "answered")).read() or 0) if self.act else begun[0]
        return since >= begun[0] and sum(b >= since for b in begun) >= NEED
    __lt__ = lambda self, t: self.enough() or float(self) < t
    __ge__ = lambda self, t: not self < t
counted = lambda read: lambda *a: (begun.append(int(time.time() * 1000)), read(*a))[1]
def windowed(reads):
    def run(what, how, bound, last):
        w, Window.act, begun[:] = Window(bound), POLL and last, []
        said = reads(counted(what) if POLL else what, how, w, last)
        w.enough() or open(os.path.join(HERE, "ran-out"), "a").write(f"{sys.argv[1:]} {len(begun)} reads\\n")
        return said
    return run
if POLL: real.poll = windowed(real.poll)
else: real.running, real.reads = counted(real.running), windowed(real.reads)
sys.exit(real.main(sys.argv[1:]))"""


def load(d: str) -> dict:
    with open(os.path.join(d, "state.json")) as f:
        return json.load(f)


class Runner(http.server.BaseHTTPRequestHandler):
    home = ""
    dropped: set = set()

    def unanswered(self, path: str, s: dict) -> bool:
        # a path named in <home>/silent gets no answer; nor does the first read after each hide of `focus-back-late`
        silent = os.path.join(self.home, "silent")
        if os.path.exists(silent) and path in open(silent).read().split():
            return True
        # a path named in <home>/drop-once gets no answer once, then is answered
        drop = os.path.join(self.home, "drop-once")
        if os.path.exists(drop) and path in open(drop).read().split():
            os.remove(drop)
            return True
        if path != "/keyboard-state" or s["scenario"] != "focus-back-late" or s["hides"] in self.dropped:
            return False
        self.dropped.add(s["hides"])
        return True

    def do_GET(self):  # noqa: N802
        s = load(self.home)
        path = self.path.split("?")[0]
        if self.unanswered(path, s):
            return
        if path == "/keyboard-state":
            if s["scenario"] != "log-silent":
                with open(os.path.join(self.home, ".smix", "runner", f"runner-{UDID}.log"), "a") as f:
                    f.write("GET /keyboard-state\n")
            focused = None if s["scenario"] == "blind" or not s["focused"] else {"identifier": s["focused"]}
            # `hide-late`: the field hide-keyboard left is read focused once more
            late = os.path.join(self.home, "late-focus")
            if os.path.exists(late):
                focused = {"identifier": open(late).read()}
                os.remove(late)
            body = {"hardwareKeyboard": "connected", "device": "simulator", "focusRead": True, "focused": focused}
        elif path == "/tree":
            body = tree_of(s)
        elif path == "/coordinate-space":
            wide = s["page"] == "turns" and s["orientation"].startswith("landscape") and s["scenario"] != "never-wide"
            body = {"appFrame": {"x": 0, "y": 0, "w": 900 if wide else 400, "h": 400 if wide else 900},
                    "deviceOrientation": s["orientation"]}
        else:
            self.send_response(404)
            self.end_headers()
            return
        data = json.dumps(body).encode()
        self.send_response(200)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *args):
        pass


def put(d: str, name: str, body: str) -> None:
    p = os.path.join(d, "bin", name)
    with open(p, "w") as f:
        f.write(body)
    os.chmod(p, 0o755)


def drive(function: str, scenario: str, more: str = "") -> tuple[str, dict]:
    d = tempfile.mkdtemp(dir=SCRATCH.name)
    for p in ("bin", "out", ".smix/runner"):
        os.makedirs(os.path.join(d, p))
    for name, body in (("smix", SMIX), ("xcrun", XCRUN), ("smix-mcp", MCP), ("adb", ADB),
                       ("read-back-measure-poll.py", WINDOW), ("read-back-measure-mcp.py", WINDOW)):
        put(d, name, body)
    with open(os.path.join(d, "state.json"), "w") as f:
        json.dump(dict(STATE0, scenario=scenario), f)
    handler = type("R", (Runner,), {"home": d, "dropped": set()})
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    port = server.server_address[1]
    env = dict(os.environ, PATH=f"{d}/bin:{os.environ['PATH']}", HOME_OF_STAND_INS=d,
               SMIX=f"{d}/bin/smix", OUT=f"{d}/out", SMIX_E2E_IOS=UDID, SMIX_MCP=f"{d}/bin/smix-mcp",
               RUNNER_PORT=str(port), STAND_INS_DIR=LIB, PYTHONDONTWRITEBYTECODE="1")
    part = {"measure_fill_ios": "-fill", "measure_misc_ios": "-misc"}.get(function.split()[0], "")
    lib = os.path.join(LIB, f"read-back-measure-ios{part}.sh")
    script = f'set -uo pipefail\nsource "$1"\n{SHORT}\n{more}\nfree_port() {{ echo {port}; }}\n{function}\necho REACHED THE END\n'
    out = subprocess.run(["bash", "-c", script, "drive", lib], capture_output=True, text=True, env=env,
                         cwd=d, timeout=600)
    server.shutdown()
    assert out.returncode == 0 and "REACHED THE END" in out.stdout, (function, scenario, out.returncode,
                                                                    out.stdout[-2000:], out.stderr[-2000:])
    assert not os.path.exists(f"{d}/bin/ran-out"), (function, scenario, open(f"{d}/bin/ran-out").read())
    logs = {name: os.path.join(d, f"{name}-calls") for name in ("smix", "xcrun", "adb")}
    return out.stdout, {n: open(p).read().splitlines() if os.path.exists(p) else [] for n, p in logs.items()}


def lines(stdout: str, start: str) -> list[str]:
    return [line for line in stdout.splitlines() if line.startswith(start)]


def device_named_once(calls: dict) -> None:
    # adb is never asked, and every call that names a device names the one UDID
    assert calls["adb"] == [], calls["adb"]
    assert calls["smix"], "the stand-in smix was never called"
    for line in calls["smix"] + calls["xcrun"]:
        words = line.split()
        assert "booted" not in words, line
        if "--device" in words:
            assert words[words.index("--device") + 1] == UDID, line
    for line in calls["xcrun"]:
        assert UDID in line.split(), line


def check(function: str, ok_lines: dict, unjudged: str) -> None:
    out, calls = drive(function, "device")
    device_named_once(calls)
    for start, n in ok_lines.items():
        got = lines(out, start)
        assert len(got) == n, (function, start, n, got, out[-3000:])
    assert not lines(out, "MEASURE-UNJUDGED"), (function, lines(out, "MEASURE-UNJUDGED"))
    scenario, want = unjudged.split(" ", 1)
    out, calls = drive(function, scenario)
    device_named_once(calls)
    assert [line for line in lines(out, "MEASURE-UNJUDGED") if line.startswith(want)], (function, want, out[-3000:])


# after the function: the tally of its rounds
TALLY = '\nmeasure_tally k'


def tallied() -> None:
    # every round each family's readings print is tallied once; on a device that answers, all count
    for function, rounds in (
            ("measure_keyboard_ios", r"^MEASURE M2 round=\d+ control=counted "),
            ("measure_hide_ios", r"^MEASURE M3-1 screen=\S+ round=\d+ "),
            ("measure_fill_ios", r"^MEASURE M4 field=\S+ (?:d=\d+ held=\S+ )?round=\d+ |^MEASURE M3-7 round=\d+ "),
            ("measure_misc_ios", r"^MEASURE M9-(?:orientation page=\S+|push|settings-time|keys key=\S+) round=\d+ ")):
        out, _ = drive(function + TALLY, "device")
        n = len(re.findall(rounds, out, re.M))
        got = re.findall(r"^MEASURE-TALLY kind=k (.*)$", out, re.M)
        assert n > 0 and got == [f"started={n} counted={n} not_counted=0 unjudged=0"], (function, n, got)


# the stand-ins stop answering the calls the lines of <home>/mute match, from the start or once a control was judged
MUTE_AT_START = 'printf "%s\\n" "$@" > "$HOME_OF_STAND_INS/mute"'
MUTE_AFTER_CONTROL = ('eval "kept_$(declare -f control_judged)"\n'
                      'control_judged() { kept_control_judged; printf "%s\\n" $MUTED > "$HOME_OF_STAND_INS/mute"; }')


def stops_answering() -> None:
    # a round counts only when its command answered: rounds whose command stops answering are not counted,
    # and a job that counted none says so by its status
    for function, more, rounds in (
            ("measure_fill_ios", 'MUTED="fill* mcp"\n' + MUTE_AFTER_CONTROL,
             r"^MEASURE M4 field=\S+ (?:d=\d+ held=\S+ )?round=\d+ exit=1 |^MEASURE M3-7 round=\d+ took=\d+ error=yes .*(?:closed its output|had ended)"),
            ("measure_misc_ios", f'set -- "sim orientation" "sim push" "sim settings" "press-key *"\n{MUTE_AT_START}',
             r"^MEASURE M9-(?:orientation page=\S+|push|settings-time|keys key=\S+) round=\d+ (?:appearance=\S+ )?exit=1 ")):
        out, _ = drive(function + '\nmeasure_tally k; echo "tally-rc=$?"', "device", more)
        n = len(re.findall(rounds, out, re.M))
        got = re.findall(r"^MEASURE-TALLY kind=k (.*)\ntally-rc=(\d+)$", out, re.M)
        assert n > 0 and got == [(f"started={n} counted=0 not_counted={n} unjudged=0", "77")], (function, n, got, out[-3000:])


def before_the_first_read() -> None:
    # an answer that says the change is there and a first read of another value: undone at 0 ms, and counted.
    # An answer that claims nothing, with no read of the value asked for, says nothing of a change undone
    cases = (("measure_hide_ios", "MEASURE M3-1 screen=live round=", "focus-back", "live-input", 2, 1),
             ("measure_fill_ios", "MEASURE M3-7 round=", "app-gone", "stopped", 2, 3))
    with ThreadPoolExecutor(4) as pool:
        ran = [[pool.submit(drive, fn + TALLY, scenario + claims) for claims in ("", "-unclaimed")]
               for fn, _, scenario, *_ in cases]
    for (fn, start, scenario, to, n, kept), (claimed, unclaimed) in zip(cases, ran):
        out, _ = claimed.result()
        runs = [l for l in lines(out, start) if "round=control" not in l]
        assert len(runs) == n and all(f" left_ms=0 left_to={to} before_first_read=yes" in l for l in runs), (runs, out[-2500:])
        assert " not_counted=0 unjudged=0" in lines(out, "MEASURE-TALLY")[0], out[-900:]
        out, _ = unclaimed.result()
        assert "before_first_read" not in out, out[-2500:]
        why = f"{start[8:-6]}round=1 its answer claimed no change and no read had the value asked for"
        assert f"MEASURE-UNJUDGED {why}" in out.splitlines(), out[-2500:]
        # the recorded screen's rounds are the refusal itself, and stay counted
        assert re.search(rf" counted={kept} not_counted=0 unjudged=[1-9]", lines(out, "MEASURE-TALLY")[0]), out[-900:]


def silent_from_start(*names: str) -> str:
    return f'printf "%s\\n" {" ".join(names)} > "$HOME_OF_STAND_INS/silent"\n'


def rounds_no_read_gave_a_value() -> None:
    # every read after the answer is unanswered: the round says nothing, whatever its answer claimed, and is unjudged
    keys_silent = ('eval "kept_$(declare -f control_judged)"; judged=0\n'
                   'control_judged() { kept_control_judged; judged=$((judged + 1)); '
                   '[ "$judged" -lt 2 ] || echo /keyboard-state >> "$HOME_OF_STAND_INS/silent"; }\n')
    cases = (
        ("measure_hide_ios", silent_from_start("/keyboard-state"), r"MEASURE M3-1 screen=\S+ round=\d+ ",
         r"M3-1 screen=\S+ round=\d+"),
        ("measure_fill_ios", silent_from_start("/tree", "launchctl"),
         r"MEASURE (?:M4 field=\S+ (?:d=\d+ held=\S+ )?round=\d+ |M3-7 round=\d+ )", r"(?:M4 field=.* |M3-7 )round=\d+"),
        # the hardware keyboard's control comes first, the keys' second: from then on the focus is not read
        ("measure_misc_ios", silent_from_start("/coordinate-space") + keys_silent
         + 'echo "sim notification" > "$HOME_OF_STAND_INS/mute"; m9_settings_time() { :; }',
         r"MEASURE M9-(?:orientation page=\S+|push|keys key=\S+) round=\d+ ", r"M9-.* round=\d+"))
    with ThreadPoolExecutor(3) as pool:
        ran = [pool.submit(drive, fn + TALLY, "device", more) for fn, more, *_ in cases]
    for (fn, _, read, said), got in zip(cases, ran):
        out, _ = got.result()
        n = len(re.findall("^" + read, out, re.M))
        assert n > 0 and lines(out, "MEASURE-TALLY") == [
            f"MEASURE-TALLY kind=k started={n} counted=0 not_counted=0 unjudged={n}"], (fn, n, out[-2500:])
        why = re.findall(rf"^MEASURE-UNJUDGED {said} no read after its answer said a value$", out, re.M)
        assert len(why) == n, (fn, n, why)


def the_first_read_is_the_first_that_says_a_value() -> None:
    # one unanswered read, then the focus back: undone before the first read that could tell
    out, _ = drive("measure_hide_ios", "focus-back-late")
    runs = [l for l in lines(out, "MEASURE M3-1 screen=live round=") if "round=control" not in l]
    assert len(runs) == 2 and all(" first=live-input " in l and " left_ms=0 left_to=live-input before_first_read=yes" in l
                                  for l in runs), runs


def a_read_with_no_value_is_no_starting_value() -> None:
    # the first read says no value and the rest one value: that value is where the reads start, and nothing changed
    cmd = "sh -c '[ -e ran ] || { touch ran; exit 1; }; echo x'"
    out, _ = drive(f'python3 "$MIOS_POLL" cmd "^x$" 20 60000 -- {cmd}', "device")
    said = re.findall(r"^read t=\d+ took=\d+ said=(.*)$", out, re.M)
    assert said[0] == "exit-1" and len(said) > 2 and set(said[1:]) == {"yes"}, out
    assert re.search(r"^reads=\d+ first=yes changed=0 first_change_ms=- back=0$", out, re.M), out


def a_window_ends_at_its_time() -> None:
    # the readers themselves, no read counted. The mcp reader may be held up between its look at the clock and a read
    real = 'MIOS_LIB="$STAND_INS_DIR" MIOS_POLL="$STAND_INS_DIR/read-back-measure-poll.py" M3_7_READ_MS=300\n'
    out, _ = drive('python3 "$MIOS_POLL" cmd "^x$" 20 100 -- echo x', "device", real)
    begun = [int(t) for t in re.findall(r"^read t=(\d+) ", out, re.M)]
    assert begun and max(begun) <= 100, out
    out, _ = drive("measure_fill_ios", "device", real + "m4_fills() { :; }; m4_text_size() { :; }")
    begun = [int(t) for t in re.findall(r"[=,](\d+):(?:running|stopped)", out)]
    assert len(begun) >= 3 and max(begun) < 5000, out


def a_failed_launchd_read_is_no_change() -> None:
    # the launchd reads after smix_launch_app: a failed read first, or one between two that list the app
    for scenario, seq in (("launchctl-blip-0", r" seq=\d+:exit-149,\d+:running,"),
                          ("launchctl-blip-1", r" seq=\d+:running,\d+:exit-149,\d+:running")):
        out, _ = drive("measure_fill_ios", scenario, "m4_fills() { :; }; m4_text_size() { :; }")
        runs = lines(out, "MEASURE M3-7 round=")[:2]
        assert len(runs) == 2 and all(re.search(seq, l) for l in runs), runs
        assert all(" first=running changed=0 first_change_ms=- " in l for l in runs), runs


def a_fill_whose_first_read_is_unanswered() -> None:
    # a fill whose first /tree read after it is unanswered: the first read that says a value is the typed text
    more = 'eval "kept_$(declare -f on)"\non() { kept_on "$@"; echo /tree > "$HOME_OF_STAND_INS/drop-once"; }'
    out, _ = drive("measure_fill_ios", "device", more + "\nm4_text_size() { :; }")
    for start, typed in (("MEASURE M4 field=delayed d=0 held=empty round=control ", "typed_m4_control"),
                         ("MEASURE M4 field=delayed d=0 held=not-empty round=1 ", "typed_m4_r1")):
        got = lines(out, start)
        assert len(got) == 1 and " values=unanswered:" in got[0], (start, got)
        assert f' first-read="{typed}" first-is-typed=yes ' in got[0], got


def keys_answered_only_before_the_key() -> None:
    # the key round is unjudged when two reads see the focus before the key and none see it afterward
    count = '$(grep -c " said=live-input$" "$OUT/$1.poll")'
    more = ('eval "kept_$(declare -f on)"\n'
            'on() { case "$1" in M9-keys-control-*) ;; M9-keys-*-focus) rm -f "$HOME_OF_STAND_INS/silent" ;;\n'
            f'  M9-keys-*) until [ "{count}" -ge 2 ] || ! kill -0 "$poller" 2>/dev/null; do\n'
            '    python3 -c "import time; time.sleep(0.02)"; done\n'
            f'    local value_reads; value_reads={count}\n'
            '    [ "$value_reads" -ge 2 ] || { echo "PREMISE $1 expected two value reads, got $value_reads" >&2; exit 1; }\n'
            '    echo "PREMISE $1 value-reads=$value_reads"; echo /keyboard-state > "$HOME_OF_STAND_INS/silent" ;;\n'
            'esac; kept_on "$@"; }\nm9_orientations() { :; }; m9_push() { :; }; m9_settings_time() { :; }')
    out, _ = drive("measure_misc_ios" + TALLY, "device", more)
    assert lines(out, "MEASURE-TALLY") == ["MEASURE-TALLY kind=k started=7 counted=0 not_counted=0 unjudged=7"], out[-2500:]
    premise = re.findall(r"^PREMISE M9-keys-\S+ value-reads=(\d+)$", out, re.M)
    assert len(premise) == 7 and all(int(n) >= 2 for n in premise), (premise, out[-2500:])
    keys = lines(out, "MEASURE M9-keys key=")
    assert len(keys) == 7 and all(" start=live-input changed=- " in l and l.endswith(" judged=no-after") for l in keys), keys
    why = re.findall(r"^MEASURE-UNJUDGED M9-keys key=\S+ round=1 no read after its answer said a value$", out, re.M)
    assert len(why) == 7, why


def a_hide_that_lands_late() -> None:
    # the first read after hide-keyboard still has the field and the later ones none, and the control's tap
    # does not bring it back (field, none, none): no read after the tap saw the focus come back
    more = 'eval "kept_$(declare -f on)"\non() { case "$1" in *-tap-back) kept_on "$1" "$2" system-popups ;; *) kept_on "$@" ;; esac; }'
    out, _ = drive("measure_hide_ios", "hide-late", more)
    for screen, field in (("live", "live-input"), ("uikit-signin-taps-away", "uks_email")):
        control = lines(out, f"MEASURE M3-1 screen={screen} round=control ")
        assert len(control) == 1 and re.search(rf" first={field} changed=[1-9]", control[0]), (control, out[-2500:])
        assert [l for l in lines(out, f"MEASURE-UNJUDGED M3-1 screen={screen} ")
                if "the control's reads did not see the focus come back" in l], out[-2500:]
    assert not [l for l in out.splitlines() if "control=read-the-focus-come-back" in l], out[-2500:]


# a round judged on fabricated reads: start_ms 10000, the command from 12000 to 12100
JUDGE = (
    # a read that ended 3 ms before the command is where the round starts; one that ended 2 ms before is in
    # neither set; one that began as the command answered is after it
    ("0 10 a|1500 497 b|1700 298 c|2100 5 b",
     "reads=4 start=b changed=0 change_ms=- back=0 after_reads=1 after=|b| judged=yes"),
    # a read that began 1 ms before the answer is in neither set
    ("0 5 a|2099 5 x|2100 5 a", "reads=3 start=a changed=0 change_ms=- back=0 after_reads=1 after=|a| judged=yes"),
    # a change before the command is no change: the round starts from the last value before it
    ("0 5 a|500 5 b|2200 5 b", "reads=3 start=b changed=0 change_ms=- back=0 after_reads=1 after=|b| judged=yes"),
    # a read with no value at either boundary is in neither set
    ("0 5 a|1500 497 unanswered:URLError|2100 5 absent|2200 5 a",
     "reads=4 start=a changed=0 change_ms=- back=0 after_reads=1 after=|a| judged=yes"),
    # a change after the answer, and back again
    ("0 5 a|2100 5 a|2150 5 b|2200 5 a", "reads=4 start=a changed=1 change_ms=150 back=1 after_reads=3 after=|a|b|a| judged=yes"),
    # a space and an underscore look the same in the summary but are distinct observations
    ("0 5 a b|2100 5 a_b|2200 5 a b",
     "reads=3 start=a_b changed=1 change_ms=100 back=1 after_reads=2 after=|a_b|a_b| judged=yes"),
    # nothing with a value after the answer, or before the command
    ("0 5 a|2100 5 unanswered:URLError", "reads=2 start=a changed=- change_ms=- back=- after_reads=0 after=- judged=no-after"),
    ("0 5 http-500|2100 5 a", "reads=2 start=- changed=- change_ms=- back=- after_reads=1 after=|a| judged=no-start"),
)


def a_round_is_judged_on_reads_around_its_command() -> None:
    for reads, want in JUDGE:
        p = os.path.join(SCRATCH.name, "judge.poll")
        with open(p, "w") as f:
            f.write("start_ms=10000\n" + "".join("read t=%s took=%s said=%s\n" % tuple(r.split(" ", 2)) for r in reads.split("|")))
        got = subprocess.run([sys.executable, os.path.join(LIB, "read-back-measure-poll.py"), "judge", p, "12000", "12100"],
                             capture_output=True, text=True)
        assert (got.returncode, got.stdout) == (0, want + "\n"), (reads, want, got.returncode, got.stdout, got.stderr)


def a_hide_that_never_answered() -> None:
    # hide-keyboard does not answer: the round is not counted, also on the recorded screen
    more = 'echo "hide-keyboard *" > "$HOME_OF_STAND_INS/mute"'
    out, _ = drive("measure_hide_ios" + TALLY, "device", more)
    n = len(re.findall(r"^MEASURE M3-1 screen=\S+ round=\d+ ", out, re.M))
    assert n > 0 and lines(out, "MEASURE-TALLY") == [
        f"MEASURE-TALLY kind=k started={n} counted=0 not_counted={n} unjudged=0"], (n, out[-2500:])


def a_count_not_read_under_the_keyboard() -> None:
    out, _ = drive("measure_keyboard_ios" + TALLY, "count-under-keyboard-unread")
    assert lines(out, "MEASURE-TALLY") == ["MEASURE-TALLY kind=k started=2 counted=0 not_counted=0 unjudged=2"], out[-900:]
    assert len(lines(out, "MEASURE M2 round=1 control=counted judged=yes counted-under-keyboard=unread")) == 1, out[-2500:]
    assert len(lines(out, "MEASURE-UNJUDGED M2 round=1 the count was not read around the tap under the keyboard")) == 1, out[-2500:]


def main() -> int:
    check("measure_keyboard_ios", {
        "MEASURE M2 round=1 at-the-tap keyboard=0,600,400,300 ancestors=0,0,400,900;0,500,400,400 "
        "button=20,700,100,40": 1,
        "MEASURE M2 round=2 keyboard-up exit=0 verified=true asks=0->0": 1,
        "MEASURE M2 round=1 control=counted judged=yes counted-under-keyboard=no": 1,
        "MEASURE M2 round=": 6,
    }, "uncounted MEASURE-UNJUDGED M2 round=1 the tap after hide-keyboard was not counted once")
    check("measure_hide_ios", {
        "MEASURE M3-1 screen=live round=1 exit=0 verified=true reads=": 1,
        "MEASURE M3-1 screen=live control=read-the-focus-come-back judged=yes": 1,
        "MEASURE M3-1 screen=uikit-signin-taps-away control=read-the-focus-come-back judged=yes": 1,
        "MEASURE M3-1 screen=hardware-keys round=1 exit=1": 1,
        "MEASURE M3-1 screen=": 9,
    }, "blind MEASURE-UNJUDGED M3-1 screen=live the control's reads did not see the focus come back")
    check("measure_fill_ios", {
        "MEASURE M4 control=verified-on-a-field-that-keeps-its-text judged=yes": 1,
        "MEASURE M4 field=upper round=1 exit=0 ok=true verified=false": 1,
        "MEASURE M4 field=delayed d=400 held=not-empty round=1 exit=0 ok=true verified=false": 1,
        "MEASURE M4 text-size=past-the-largest": 1,
        "MEASURE M3-7 round=1 took=": 1,
        "MEASURE M3-7 control=read-the-app-go judged=yes": 1,
    }, "sticky MEASURE-UNJUDGED M3-7 the control's reads did not see the app go")
    check("measure_misc_ios", {
        "MEASURE M9-orientation page=turns round=1 exit=0 verified=true after=landscapeLeft app-frame=900x400": 1,
        "MEASURE M9-orientation page=portrait-only round=2 exit=0 verified=true after=landscapeLeft "
        "app-frame=400x900": 1,
        "MEASURE M9-orientation control=the-page-that-turns-read-wide rounds=2 judged=yes": 1,
        "MEASURE M9-push round=": 2,
        "MEASURE M9-settings-time round=": 2,
        "MEASURE M9-hwkb control=a-request-of-this-script-is-in-the-log judged=yes": 1,
        "MEASURE M9-keys key=tab round=1 exit=0 took=": 1,
        "MEASURE M9-keys key=left round=1 exit=0": 1,
        "MEASURE M9-keys key=": 7,
        "MEASURE M9-keys control round=1 exit=0 reads=": 1,
    }, "never-wide MEASURE-UNJUDGED M9-orientation the page that turns never read a wide app frame")
    # the read before tab is the field the key leaves, and a read after it is another
    out, _ = drive("measure_misc_ios", "device")
    tab = lines(out, "MEASURE M9-keys key=tab round=1 ")
    assert len(tab) == 1 and " start=live-input changed=" in tab[0] and " changed=0 " not in tab[0], tab
    out, calls = drive("measure_misc_ios", "log-silent")
    assert lines(out, "MEASURE-UNJUDGED M9-hwkb one GET /keyboard-state sent by this script"), out[-3000:]
    # every M4 reading says the field was read from the runner's /tree
    out, _ = drive("measure_fill_ios", "device")
    m4 = [l for l in lines(out, "MEASURE M4 field=")]
    assert m4 and all(l.endswith(" source=runner-tree") for l in m4), m4
    # the app is launched again before every fill round, so no round starts from what the one before left
    out, calls = drive("measure_fill_ios", "device", "M4_ROUNDS=2")
    steps = [c.split()[0] if c.startswith("fill ") else "launch" for c in calls["smix"]
             if c.startswith("fill ") or (c.startswith("sim launch ") and "-rewriting" in c)]
    assert steps == ["launch", "fill"] * 7, steps
    # the focus is never read: the keys' control does not see its own tap, and no key is judged
    out, _ = drive("measure_misc_ios", "blind")
    assert lines(out, "MEASURE-UNJUDGED M9-keys the control tapped the second field"), out[-3000:]
    assert not lines(out, "MEASURE M9-keys key="), out[-3000:]
    # the ledger names no runner log: nothing is counted, and no path is made up
    out, calls = drive("measure_misc_ios", "no-ledger-log")
    assert lines(out, "MEASURE-UNJUDGED M9-hwkb no runner log to count in: smix lease status names no runner"), out[-3000:]
    assert lines(out, "MEASURE M9-hwkb was=off exit=0 verified=true log-lines-for-the-setting=unread"), out[-3000:]
    tallied()
    before_the_first_read()
    rounds_no_read_gave_a_value()
    the_first_read_is_the_first_that_says_a_value()
    a_count_not_read_under_the_keyboard()
    a_round_is_judged_on_reads_around_its_command()
    a_read_with_no_value_is_no_starting_value()
    a_window_ends_at_its_time()
    a_failed_launchd_read_is_no_change()
    a_fill_whose_first_read_is_unanswered()
    keys_answered_only_before_the_key()
    a_hide_that_lands_late()
    a_hide_that_never_answered()
    stops_answering()
    print("read-back-measure-ios.test: ok")
    return 0


if __name__ == "__main__":
    socket.setdefaulttimeout(30)
    # one check alone when named: `stops_answering`, `tallied`
    if len(sys.argv) > 1:
        globals()[sys.argv[1]]()
        sys.exit(0)
    sys.exit(main())
