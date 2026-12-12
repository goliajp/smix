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

# the stand-ins are imported from scripts/dev/lib, which keeps no compiled copy
sys.dont_write_bytecode = True

SCRATCH = tempfile.TemporaryDirectory(prefix="smix-read-back-measure-ios-test-")
HERE = os.path.dirname(os.path.abspath(__file__))
LIB = os.path.join(HERE, "lib")
# not a UDID any simulator has: only the stand-ins ever see it
UDID = "00000000-5EE5-4D11-0000-000000000599"
sys.path.insert(0, LIB)
from read_back_measure_ios_stand_ins import SMIX, XCRUN, MCP, ADB, STATE0, tree_of  # noqa: E402

SHORT = """M2_ROUNDS=2 M3_ROUNDS=2 M3_RECORDED_ROUNDS=1 M3_POLL_MS=200 M3_CONTROL_POLL_MS=1500
M4_ROUNDS=1 M4_DELAYS="0 400" M4_POLL_MS=200 M3_7_ROUNDS=2 M3_7_READ_MS=300
M9_ROUNDS=2 M9_PUSHES=2 M9_PUSH_POLL_MS=800 M9_SETTINGS=2 M9_KEY_ROUNDS=1 M9_KEY_POLL_MS=400"""


def load(d: str) -> dict:
    with open(os.path.join(d, "state.json")) as f:
        return json.load(f)


class Runner(http.server.BaseHTTPRequestHandler):
    home = ""

    def do_GET(self):  # noqa: N802
        s = load(self.home)
        path = self.path.split("?")[0]
        if path == "/keyboard-state":
            if s["scenario"] != "log-silent":
                with open(os.path.join(self.home, ".smix", "runner", f"runner-{UDID}.log"), "a") as f:
                    f.write("GET /keyboard-state\n")
            focused = None if s["scenario"] == "blind" or not s["focused"] else {"identifier": s["focused"]}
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
    os.makedirs(os.path.join(d, "bin"))
    os.makedirs(os.path.join(d, "out"))
    os.makedirs(os.path.join(d, ".smix", "runner"))
    for name, body in (("smix", SMIX), ("xcrun", XCRUN), ("smix-mcp", MCP), ("adb", ADB)):
        put(d, name, body)
    with open(os.path.join(d, "state.json"), "w") as f:
        json.dump(dict(STATE0, scenario=scenario), f)
    handler = type("R", (Runner,), {"home": d})
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    port = server.server_address[1]
    env = dict(os.environ, PATH=f"{d}/bin:{os.environ['PATH']}", HOME_OF_STAND_INS=d,
               SMIX=f"{d}/bin/smix", OUT=f"{d}/out", SMIX_E2E_IOS=UDID, SMIX_MCP=f"{d}/bin/smix-mcp",
               RUNNER_PORT=str(port), STAND_INS_DIR=LIB, PYTHONDONTWRITEBYTECODE="1")
    first = function.split()[0]
    lib = os.path.join(LIB, "read-back-measure-ios-fill.sh" if first == "measure_fill_ios" else
                       "read-back-measure-ios-misc.sh" if first == "measure_misc_ios" else
                       "read-back-measure-ios.sh")
    script = f'set -uo pipefail\nsource "$1"\n{SHORT}\n{more}\nfree_port() {{ echo {port}; }}\n{function}\necho REACHED THE END\n'
    out = subprocess.run(["bash", "-c", script, "drive", lib], capture_output=True, text=True, env=env,
                         cwd=d, timeout=600)
    server.shutdown()
    assert out.returncode == 0 and "REACHED THE END" in out.stdout, (function, scenario, out.returncode,
                                                                    out.stdout[-2000:], out.stderr[-2000:])
    calls = {}
    for name in ("smix", "xcrun", "adb"):
        p = os.path.join(d, f"{name}-calls")
        calls[name] = open(p).read().splitlines() if os.path.exists(p) else []
    return out.stdout, calls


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
    scenario = unjudged.split(" ", 1)[0]
    out, calls = drive(function, scenario)
    device_named_once(calls)
    want = unjudged.split(" ", 1)[1]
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
    assert len(tab) == 1 and " first=live-input changed=" in tab[0] and " changed=0 " not in tab[0], tab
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
    # the focus is never read: the keys' control does not see its own tap,
    # and no key is judged
    out, _ = drive("measure_misc_ios", "blind")
    assert lines(out, "MEASURE-UNJUDGED M9-keys the control tapped the second field"), out[-3000:]
    assert not lines(out, "MEASURE M9-keys key="), out[-3000:]
    # the ledger names no runner log: nothing is counted, and no path is made up
    out, calls = drive("measure_misc_ios", "no-ledger-log")
    assert lines(out, "MEASURE-UNJUDGED M9-hwkb no runner log to count in: smix lease status names no runner"), out[-3000:]
    assert lines(out, "MEASURE M9-hwkb was=off exit=0 verified=true log-lines-for-the-setting=unread"), out[-3000:]
    tallied()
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
