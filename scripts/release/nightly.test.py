#!/usr/bin/env python3
"""nightly.py, over a small origin and stand-ins for what it starts.

git is real, and so is nightly.py. mac-side.py, cargo, smix and the device
scripts are stand-ins that write down what they were asked; what they answer
is a file in the HOME of the run.
"""

import json
import os
import signal
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
DEV = "scripts/dev"
SMIX = r'''#!/usr/bin/env python3
import json, os, sys, time
home = os.environ["HOME"]
a = sys.argv[1:]
d = a[a.index("--device") + 1]
at = os.path.join(home, "device-" + d)
now = open(at).read() if os.path.exists(at) else "off"
def write(s): open(at, "w").write(s)
if os.path.exists(os.path.join(home, "deaf-" + a[0])): time.sleep(60)
def asked(): open(os.path.join(home, "asked"), "a").write(" ".join(["smix", *a]) + "\n")
if a[0] == "status":
    if now == "unreadable": print("smix: the registry r could not be read (x); the devices in it count as unregistered", file=sys.stderr)
    if now in ("unknown", "unreadable"): sys.exit("error: unknown device ref \"" + d + "\" — pass an explicit UDID or one of: " + "x, " * 200)
    if now == "off" and "android" in d: sys.exit(f"error: {d} names the AVD `{d}`, which is not running.")
    kind = "physical-ios" if now == "phone" else "emulator" if "android" in d else "simulator"
    alive = {"held": True, "busy": True, "asleep": None}.get(now, False)
    print(json.dumps({"devices": [{"kind": kind, "running": now in ("on", "held", "asleep", "stuck", "theirs", "busy"),
                                   "owners": {} if now in ("theirs", "held", "asleep") else {"booted": "smix-nightly"},
                                   "holder": {"pid": 7, "alive": alive}}]}))
elif a[:2] == ["sim", "resolve"]: print("UDID-1")
elif a[:2] == ["sim", "boot"]: asked(); write("on")
elif a[:2] == ["sim", "shutdown"]:
    asked()
    if os.path.exists(os.path.join(home, "slow-off")): time.sleep(2)
    if now not in ("stuck", "held"): write("off")
'''
MAC = r'''import json, os, signal, sys, time
home = os.environ["HOME"]
if sys.argv[1] == "where": print(home); sys.exit()
open(os.path.join(home, "asked"), "a").write("mac-side\n")
said = os.path.join(home, "mac")
rc, steps = json.load(open(said)) if os.path.exists(said) else (0, {})
json.dump({"steps": [{"name": n, "rc": r} for n, r in steps.items()]}, open(os.path.join(home, "manifest.json"), "w"))
if rc == "hang":
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(143))
    try: time.sleep(60)
    finally: open(os.path.join(home, "asked"), "a").write("mac-side deleted its simulator\n")
sys.exit(rc)
'''
LANES = '''import sys
# knows "--others"
for lane, n in (("serial", "both"), ("android", "short-a"), ("ios", "short-i")):
    print(f"{lane}\\tscripts/dev/{n}-e2e.sh")
'''
SCRIPT = '''n=$(basename "$0"); echo "$n udid=$SMIX_E2E_UDID owner=$SMIX_OWNER phone=${SMIX_E2E_PHYSICAL_IOS:-none}" >> "$HOME/asked"
case $n in mcp-android-device-ready.sh) printf on > "$HOME/device-sim-smix-android-01" ;; esac
[ ! -f "$HOME/do-$n" ] || . "$HOME/do-$n"
'''


# what it answers for a lockfile is in bun-<what the file says>: an exit code, then what it prints.
# Like the real one it takes the lockfile above for that of a workspace's member
BUN = r'''#!/bin/sh
echo "bun $*" >> "$HOME/bun-asked"
[ -f "$4/package.json" ] || { echo "error: no package.json" >&2; exit 1; }
lock="$4/bun.lock"; [ ! -f "$4/../bun.lock" ] || lock="$4/../bun.lock"
at="$HOME/bun-$(cat "$lock")"
[ -f "$at" ] || { echo "{}"; exit 0; }
case $(head -1 "$at") in 7) echo "error: POST http://registry - ConnectionRefused" >&2; exit 1 ;; esac
tail -n +2 "$at"; exit "$(head -1 "$at")"
'''
FOUND = json.dumps({"left-pad": [{"url": "https://github.com/advisories/GHSA-aaaa"}, {"url": "https://github.com/advisories/GHSA-bbbb"}],
                    "semver": [{"url": "https://github.com/advisories/GHSA-cccc"}]})


def put(root, path, text, mode=0o644):
    path = os.path.join(root, path)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as fh:
        fh.write(text)
    os.chmod(path, mode)


def world(t, files, lanes):
    """An origin with develop on it, and a HOME."""
    home, origin = os.path.join(t, "home"), os.path.join(t, "origin")
    put(home, "bin/cargo", f'#!/bin/sh\necho cargo >> "$HOME/asked"\n[ ! -f "$HOME/no-build" ] || exit 101\n'
                           f'mkdir -p target/debug && cp "{home}/fake-smix" target/debug/smix\n', 0o755)
    put(home, "fake-smix", SMIX, 0o755)
    put(home, "bin/bun", BUN, 0o755)
    for at in () if "no-locks" in files else ("", "web/"):
        put(origin, f"{at}bun.lock", at.strip("/") or "root")
        if at.strip("/") != files.get("no-package"):
            put(origin, f"{at}package.json", "{}")
    put(home, ".cargo/bin/smix", "installed")
    with open(os.path.join(HERE, "nightly.py"), encoding="utf-8") as fh:
        put(origin, "scripts/release/nightly.py", fh.read())
    put(origin, "scripts/release/mac-side.py", MAC)
    put(origin, f"{DEV}/e2e-lanes.py", lanes)
    for n in ("both-e2e", "short-a-e2e", "short-i-e2e", "mcp-android-device-ready"):
        put(origin, f"{DEV}/{n}.sh", SCRIPT)
    for path, text in files.items():
        put(home, path, text)
    for cmd in (["init", "-q", "-b", "develop"], ["add", "-A"],
                ["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "one"]):
        subprocess.run(["git", "-C", origin, *cmd], check=True)
    return home, origin


def start(t, home, origin, edit=(), devices=True):
    if os.path.exists(os.path.join(home, "locks")):
        tree = os.path.join(t, "work", "tree")
        subprocess.run(["git", "init", "-q", tree], check=True)
        for name in ("index.lock", "shallow.lock"):
            put(tree, f".git/{name}", "")
    tool = os.path.join(t, "nightly.py")
    with open(os.path.join(HERE, "nightly.py"), encoding="utf-8") as fh:
        text = fh.read()
    put(t, "nightly.py", text)
    if edit:
        for old, new in edit:
            assert text.count(old) == 1, old
            text = text.replace(old, new)
        put(origin, "scripts/release/nightly.py", text)
        subprocess.run(["git", "-C", origin, "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qam", "two"], check=True)
    env = {**os.environ, "HOME": home, "PATH": f"{home}/bin:{os.environ['PATH']}", "SMIX_NIGHTLY_ORIGIN": origin,
           "SMIX_E2E_PHYSICAL_IOS": "a phone"}
    return subprocess.Popen([sys.executable, tool, "--dir", os.path.join(t, "work"), *(["--devices"] if devices else [])], env=env, text=True,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT)


def asked_in(home):
    try:
        with open(os.path.join(home, "asked"), encoding="utf-8") as fh:
            return fh.read()
    except FileNotFoundError:
        return ""


def case(label, rc, *says, devices=True, files=None, lanes=LANES, asked=(), never=(), edit=(), end_after=None, twice=False):
    with tempfile.TemporaryDirectory() as t:
        home, origin = world(t, files or {}, lanes)
        p = start(t, home, origin, edit, devices)
        if twice or end_after:
            until = time.monotonic() + 20
            while (end_after or "mac-side") not in asked_in(home) and time.monotonic() < until:
                time.sleep(0.05)
        if twice:
            first, p = p, start(t, home, origin)
        if end_after:
            p.send_signal(signal.SIGTERM)
        out = p.communicate(timeout=60)[0]
        if twice:
            first.terminate()
            first.communicate(timeout=60)
        did = asked_in(home)
        last = (out.strip().splitlines() or [""])[-1]
        on = [d for d in os.listdir(home) if d.startswith("device-") and open(os.path.join(home, d)).read() in ("on", "ours")]
    bad = [f"exit {p.returncode}, wanted {rc}"] if p.returncode != rc else []
    bad += [f"the last line does not say {s!r}" for s in says if s not in last]
    bad += [f"did not ask {s!r}" for s in asked if s not in did]
    bad += [f"asked {s!r}" for s in never if s in did]
    bad += [f"left on: {on}"] if on else []
    detail = "\n    " + (out + did).replace("\n", "\n    ") if bad else ""
    print(f"  {'FAIL' if bad else 'ok  '} {label}{': ' + '; '.join(bad) if bad else ''}{detail}\n", end="", flush=True)
    return not bad


ANDROID, IOS = "device-sim-smix-android-01", "device-sim-smix-02"
HANG = json.dumps(["hang", {}])
QUICK = ("GRACE = 180", "GRACE = 5")


def main() -> int:
    # they wait more than they work, and share nothing
    at_once = ThreadPoolExecutor(5).submit
    asked = [
        at_once(case, "a green night", 0, "green",
             asked=["mac-side\ncargo\nmcp-android-device-ready.sh", "short-i-e2e.sh udid=UDID-1 owner=smix-nightly phone=none",
                    "smix sim boot --device sim-smix-02\nboth-e2e.sh", "shutdown --device sim-smix-02",
                    "shutdown --device sim-smix-android-01"]),
        at_once(case, "a commit that cannot name the others", 0, "green; no device script was run", lanes="print('ios\\tx')\n",
             never=["cargo", "e2e.sh"]),
        at_once(case, "a run nobody asked to use devices", 0, "green; the device scripts were left out, --devices was not given",
                devices=False, never=["cargo", "e2e.sh", "ready", "smix"]),
        at_once(case, "an advisory for an npm package", 1,
                "RED: npm advisories in web/bun.lock (left-pad GHSA-aaaa GHSA-bbbb, semver GHSA-cccc)",
                files={"bun-web": f"1\n{FOUND}"}, asked=["mac-side\ncargo", "both-e2e.sh"]),
        at_once(case, "a registry that does not answer", 2, "NOT JUDGED: npm advisories in web/bun.lock not read: error: POST http://registry",
                files={"bun-web": "7"}, asked=["mac-side\ncargo"]),
        at_once(case, "an advisory in one and no answer for the other", 1, "RED: npm advisories in web/bun.lock (left-pad",
                "NOT JUDGED: npm advisories in bun.lock not read", files={"bun-web": f"1\n{FOUND}", "bun-root": "7"}),
        at_once(case, "an audit that fails and names nothing", 2, "NOT JUDGED: npm advisories in web/bun.lock not read", files={"bun-web": "1\n{}"}),
        at_once(case, "an audit that says something else", 2, "NOT JUDGED: npm advisories in web/bun.lock not read", files={"bun-web": "0\n[]"}),
        at_once(case, "an audit that answers an error in JSON", 2, "NOT JUDGED: npm advisories in web/bun.lock not read",
                files={"bun-web": '1\n{"error": "unavailable"}'}, asked=["mac-side\ncargo"]),
        at_once(case, "a lockfile without its package.json", 2, "NOT JUDGED: npm advisories in web/bun.lock not read",
                files={"no-package": "web"}, asked=["mac-side\ncargo"]),
        at_once(case, "a machine without bun", 2, "npm advisories in bun.lock not read",
                edit=[('["bun", "audit"', '["no-such-bun", "audit"')], asked=["mac-side\ncargo"]),
        at_once(case, "no lockfile to ask about", 2, "NOT JUDGED: npm advisories, because no bun.lock is tracked", files={"no-locks": ""}),
        at_once(case, "a red macOS step", 1, "RED: mac-side.py (swift test)", asked=["short-a-e2e.sh", "both-e2e.sh"],
             files={"mac": json.dumps([1, {"cargo test": 0, "swift test": 1, "never ran": 0}])}),
        at_once(case, "a macOS side that could not run", 2, "NOT JUDGED: mac-side.py", files={"mac": "[2, {}]"}),
        at_once(case, "a red device script", 1, "RED: short-a-e2e.sh", files={"do-short-a-e2e.sh": "exit 1\n"},
             asked=["short-i-e2e.sh", "both-e2e.sh"]),
        at_once(case, "a red one and one that could not judge", 1, "RED: short-i-e2e.sh; NOT JUDGED: both-e2e.sh",
             files={"do-short-i-e2e.sh": "exit 1\n", "do-both-e2e.sh": "exit 2\n"}),
        at_once(case, "an emulator that is not ready", 1, "RED: the emulator made ready", asked=["short-i-e2e.sh"],
             never=["short-a-e2e.sh", "both-e2e.sh"], files={"do-mcp-android-device-ready.sh": "exit 1\n"}),
        at_once(case, "a tree that does not build", 1, "RED: the build for the devices", files={"no-build": ""}, never=["e2e.sh"]),
        at_once(case, "a device somebody holds", 2, "NOT JUDGED: the device scripts, because sim-smix-02 is held", files={IOS: "held"},
             never=["ready", "e2e.sh", "shutdown"]),
        at_once(case, "a device that is on already", 2, "sim-smix-android-01 is on", files={ANDROID: "theirs"},
             never=["ready", "e2e.sh", "shutdown"]),
        at_once(case, "a name that is a phone", 2, "sim-smix-02 is unknown", files={IOS: "phone"}, never=["ready", "shutdown"]),
        at_once(case, "a device that is not registered", 1, "RED: sim-smix-02 is not registered", files={IOS: "unknown"}, never=["ready"]),
        at_once(case, "a registry that cannot be read", 2, "sim-smix-02 is unknown: smix: the registry r could not be read",
                files={IOS: "unreadable"}, never=["ready"]),
        at_once(case, "an emulator that does not turn off", 1, "sim-smix-android-01 is ours at the end",
             files={"do-both-e2e.sh": f'printf stuck > "$HOME/{ANDROID}"\n'}),
        at_once(case, "a script that changes the installed smix", 1, "the installed smix changed",
             files={"do-both-e2e.sh": 'echo new > "$HOME/.cargo/bin/smix"\n'}),
        at_once(case, "an empty list of others", 1, "RED: mac-side.py (swift test); NOT JUDGED: `e2e-lanes.py --others` answered ''",
             lanes='"--others"\n', files={"mac": json.dumps([1, {"swift test": 1}])}, never=["e2e.sh"]),
        at_once(case, "a macOS side that takes too long", 1, "RED: mac-side.py (see its log)", files={"mac": HANG},
             edit=[('"mac-side": 60', '"mac-side": 0.1'), QUICK], asked=["deleted its simulator\ncargo", "both-e2e.sh"]),
        at_once(case, "a night ended on the macOS side", 2, "ended by signal 15", files={"mac": HANG}, end_after="mac-side",
             asked=["deleted its simulator"], never=["cargo"]),
        at_once(case, "a night ended while a device is on", 1, "RED: mac-side.py (swift test); NOT JUDGED: the rest, ended by signal 15",
             files={"do-short-a-e2e.sh": "sleep 60\n", "mac": json.dumps([1, {"swift test": 1}])},
             end_after="short-a-e2e.sh", asked=["shutdown --device sim-smix-android-01"], never=["short-i-e2e.sh"]),
        at_once(case, "a night ended while the devices go off", 2, "ended by signal 15", files={"slow-off": ""},
             end_after="shutdown --device sim-smix-android-01", asked=["shutdown --device sim-smix-02"]),
        at_once(case, "a device somebody took meanwhile", 1, "sim-smix-02 is on at the end", never=["shutdown --device sim-smix-02"],
             files={"do-both-e2e.sh": f'printf theirs > "$HOME/{IOS}"\n'}),
        at_once(case, "a device somebody holds at the end", 1, "sim-smix-02 is held at the end",
                never=["shutdown --device sim-smix-02"], files={"do-both-e2e.sh": f'printf held > "$HOME/{IOS}"\n'}),
        at_once(case, "a device smix lost sight of", 1, "sim-smix-02 is not registered at the end",
                never=["shutdown --device sim-smix-02"], files={"do-both-e2e.sh": f'printf unknown > "$HOME/{IOS}"\n'}),
        at_once(case, "our own device while a command of ours is at it", 0, "green",
                asked=["shutdown --device sim-smix-02"], files={"do-both-e2e.sh": f'printf busy > "$HOME/{IOS}"\n'}),
        at_once(case, "a night after one that was killed", 0, "green", files={"locks": ""}),
        at_once(case, "a holder smix cannot ask about", 2, "sim-smix-02 is held", files={IOS: "asleep"}, never=["ready", "shutdown"]),
        at_once(case, "a script after its time", 1, "RED: short-a-e2e.sh, short-i-e2e.sh", files={"do-short-a-e2e.sh": "sleep 60\n"},
             edit=[('"devices": 60', '"devices": 0.15'), QUICK], never=["short-i-e2e.sh", "both-e2e.sh"],
             asked=["shutdown --device sim-smix-android-01"]),
        at_once(case, "a smix that does not answer", 2, "did not answer in 1 s", files={"deaf-status": ""},
             edit=[("within: float = 60", "within: float = 1")], never=["ready", "shutdown"]),
        at_once(case, "a list that fails", 1, "RED: mac-side.py (swift test); NOT JUDGED: `e2e-lanes.py --others` answered '' and exit 3",
             lanes='import sys\nsys.exit(3)  # "--others"\n', files={"mac": json.dumps([1, {"swift test": 1}])}),
        at_once(case, "a second run beside the first", 2, "another run is going on", files={"mac": HANG}, twice=True),
    ]
    ok = [a.result() for a in asked]
    print(f"=== nightly.test: {'PASS' if all(ok) else 'FAIL'} ===")
    return 0 if all(ok) else 1


if __name__ == "__main__":
    sys.exit(main())
