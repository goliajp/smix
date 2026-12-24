"""What the device says for itself, beside what the MCP server answers.

Each look is made without the server under test: `adb` or `simctl` against
the one device named, the `smix` command line, the runner's port. One that
could not be made is written down as `{"unread": why}`, which the judge never
takes for a reading.
"""

import errno
import json
import os
import socket
import subprocess
import time


FRONT_MOVES_S = 20


def port_said(code):
    """What a connection's error code says of a runner's port. Only a refusal
    says that nothing listens: a runner that hangs lets the time run out."""
    if code not in (0, errno.ECONNREFUSED):
        raise OSError(code, os.strerror(code))
    return {"refused": code != 0}


class Looks:
    def __init__(self, ctx, smix, err_log):
        self.ctx, self.smix, self.err_log = ctx, smix, err_log
        self.front_was = None

    def _run(self, argv, within=60):
        out = subprocess.run(argv, capture_output=True, text=True, timeout=within, cwd=self.ctx["work"])
        if out.returncode != 0:
            raise RuntimeError(f"{' '.join(argv[:6])} exited {out.returncode}: {(out.stderr or out.stdout)[-300:]}")
        return out.stdout

    def _adb(self, *words):
        return self._run(["adb", "-s", self.ctx["device"], *words]).replace("\r", "")

    def _smix(self, *words):
        return self._run([self.smix, *words, "--device", self.ctx["device"], "--runner-port", str(self.ctx["port"])])

    def take(self, name):
        """One look, by its name in the table; `{"unread": why}` when it failed."""
        kind, _, rest = name.partition(":")
        try:
            return getattr(self, "look_" + kind)(rest)
        except (RuntimeError, OSError, ValueError, KeyError, subprocess.TimeoutExpired) as e:
            return {"unread": str(e)}

    def arrange(self, name):
        kind, _, rest = name.partition(":")
        getattr(self, "do_" + kind)(rest)

    # --- arrangements: what a tool cannot do, done before a step ---------

    def do_open(self, activity):
        self._adb("shell", "am", "start", "-S", "-W", "-n", self.ctx["bundle"] + "/" + activity)

    def do_plant(self, _):
        self._adb("shell", f"run-as {self.ctx['bundle']} sh -c 'mkdir -p files && echo planted > files/planted'")

    def do_quiet(self, _):
        """No command until the server says it gave the device back, or half
        as long again as its limit and a minute for the runner to stop."""
        limit = int(os.environ["SMIX_MCP_IDLE_RELEASE"].rstrip("s"))
        until = time.monotonic() + limit * 1.5 + 60
        while time.monotonic() < until:
            with open(self.err_log, "rb") as log:
                if b"given back after" in log.read():
                    return
            time.sleep(1)

    # --- looks -----------------------------------------------------------

    def _port(self, port):
        with socket.socket() as s:
            s.settimeout(3)
            return port_said(s.connect_ex(("127.0.0.1", int(port))))

    def _holder(self, device):
        said = json.loads(self._run([self.smix, "lease", "status", "--device", device, "--json"]))
        return {"heldBy": said["heldBy"]}

    def look_port(self, _):
        return self._port(self.ctx["port"])

    def look_holder(self, _):
        return self._holder(self.ctx["device"])

    def look_both(self, _):
        """The runner's port and the lease of each of the two devices."""
        c = self.ctx
        return {
            "ios": {**self._port(c["ios_port"]), **self._holder(c["ios"])},
            "android": {**self._port(c["port"]), **self._holder(c["device"])},
        }

    def look_front(self, moved):
        """The package and activity whose window has the focus. `front:moved`,
        for a call that returns before the screen changes: its second look is
        made until another window has the focus, or `FRONT_MOVES_S` is over."""
        if not moved:
            return self._front()
        if self.front_was is None:
            self.front_was = self._front()
            return self.front_was
        until = time.monotonic() + FRONT_MOVES_S
        while True:
            now = self._front()
            if now["front"] not in (None, self.front_was["front"]) or time.monotonic() >= until:
                self.front_was = None
                return now
            time.sleep(0.5)

    def _front(self):
        for line in self._adb("shell", "dumpsys", "window").splitlines():
            if "mCurrentFocus=" in line:
                named = [w.rstrip("}") for w in line.split() if "/" in w]
                return {"front": named[0] if named else None}
        raise ValueError("dumpsys window names no mCurrentFocus")

    def look_planted(self, _):
        listed = self._adb("shell", f"run-as {self.ctx['bundle']} sh -c 'ls files 2>/dev/null; echo listed'").split()
        if "listed" not in listed:
            raise ValueError(f"the app's files were not listed: {listed}")
        return {"there": "planted" in listed}

    def look_container(self, path):
        root = self._run(["xcrun", "simctl", "get_app_container", self.ctx["device"], self.ctx["bundle"], "data"]).strip()
        if not os.path.isdir(root):
            raise ValueError(f"the app has no data container at {root!r}")
        return {"there": os.path.exists(os.path.join(root, path))}

    def look_png(self, path):
        with open(path, "rb") as f:
            png = f.read()
        return {"signature": png[:8] == b"\x89PNG\r\n\x1a\n", "ended": png[-8:-4] == b"IEND", "bytes": len(png)}

    def _root(self):
        return json.loads(self._smix("tree", "--json"))["root"]

    def look_tree(self, _):
        return {"root": self._root()}

    def look_keyboard(self, _):
        return {"up": any(n.get("rawType") == "keyboard" or n.get("role") == "keyboard" for n in nodes(self._root()))}

    def look_rows(self, prefix):
        tops = {n["identifier"]: n["bounds"]["y"] for n in nodes(self._root())
                if (n.get("identifier") or "").startswith(prefix)}
        return {"tops": tops}

    def look_find(self, selector):
        return {"exists": json.loads(self._smix("find", selector, "--json"))["exists"]}


def nodes(root):
    yield root
    for child in root.get("children", []):
        yield from nodes(child)
