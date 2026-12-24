"""For the tests of the device measurements: a directory of stand-in commands
that share one state, and a run of a measurement against them. No device.

A stand-in is one Python text installed under several command names. It
starts with `me` (the name it was called by), `args`, `fault`, the state `st`
(kept in one locked file, so that commands asked at once see each other) and
`end(said, rc, err)`, which writes the state back and ends.
"""

import json
import os
import subprocess
import sys
import tempfile
from dataclasses import dataclass

HEAD = r'''
import fcntl, json, os, sys, time
home, fault, app = os.environ["WORLD"], os.environ["FAULT"], os.environ.get("APP", "")
me, args = os.path.basename(sys.argv[0]), sys.argv[1:]
lock = open(home + "/lock", "a")
fcntl.flock(lock, fcntl.LOCK_EX)
path = home + "/state.json"
st = json.load(open(path)) if os.path.exists(path) else {}
with open(home + "/asked", "a") as f:
    f.write(me + " " + " ".join(args) + "\n")
def save():
    json.dump(st, open(path, "w"))
def let_go():
    save()
    fcntl.flock(lock, fcntl.LOCK_UN)
def end(said="", rc=0, err=""):
    save()
    print(said if isinstance(said, str) else json.dumps(said))
    print(err, end="", file=sys.stderr)
    sys.exit(rc)
def after(flag):
    return args[args.index(flag) + 1] if flag in args else None
def node(ident, label="", kind=0, box=(0, 0, 100, 40), **more):
    return {"identifier": ident, "label": label, "elementTypeRaw": kind, "bounds": dict(zip("xywh", box)), "children": [], **more}
def route():
    return next(a for a in args if a.startswith("http")).split("/", 3)[3]
def http(said, status=200):
    save()
    sys.stdout.write(json.dumps(said) + "\n" + str(status))
    sys.stdout.flush()
    os._exit(0)
verb = " ".join(args[:2]) if args[:1] == ["sim"] else (args or [""])[0]
'''


@dataclass
class Ran:
    rc: int
    out: str
    err: str
    asked: str  # every command, in order
    rows: list  # what the measurement kept

    @property
    def last(self) -> str:
        return self.out.strip().splitlines()[-1] if self.out.strip() else ""


def drive(script: str, stand_in: str, names: tuple, words: tuple, kept: str, fault: str = "", **env) -> Ran:
    here = os.path.dirname(os.path.abspath(__file__))
    with tempfile.TemporaryDirectory(prefix="smix-measure-test-") as d:
        for name in names:
            with open(f"{d}/{name}", "w") as f:
                f.write(f"#!{sys.executable} -B\n{HEAD}{stand_in}")
            os.chmod(f"{d}/{name}", 0o755)
        os.mkdir(f"{d}/out")
        env = {**os.environ, "PATH": f"{d}:{os.environ['PATH']}", "WORLD": d, "FAULT": fault, "SMIX": f"{d}/smix", "OUT": f"{d}/out", "PORT": "1", **env}
        env = {k: v.replace("{world}", d) for k, v in env.items()}
        p = subprocess.run([sys.executable, "-B", os.path.join(here, script), "run", *words], env=env, capture_output=True, text=True, timeout=400, check=False)
        asked = ""
        if os.path.exists(f"{d}/asked"):
            with open(f"{d}/asked") as f:
                asked = f.read()
        rows = []
        if os.path.exists(f"{d}/out/{kept}"):
            with open(f"{d}/out/{kept}") as f:
                rows = [json.loads(x) for x in f]
        return Ran(p.returncode, p.stdout, p.stderr, asked, rows)
