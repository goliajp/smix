#!/usr/bin/env python3
"""What a push does not run, once a night, on a Mac of our own.

    nightly.py [--dir DIR] [--devices]
                             takes develop's head as it is on origin, in a
                             checkout of its own under DIR (default
                             /private/tmp/smix-nightly), and runs there

1. every command of ci.yml's macOS jobs, through scripts/release/mac-side.py;
2. the device scripts a release does not wait for, as
   `scripts/dev/e2e-lanes.py --others` lists them. Only with `--devices`:
   nothing is turned on because a commit happens to have such scripts. When
   they were not asked for, or the commit's e2e-lanes.py has no `--others`,
   none runs and the last line says so.

Before them it asks the npm registry what is known about the packages of every
tracked bun.lock (`bun audit`). An advisory is red by package and number; a
registry that did not answer is "not read", never clean.

It needs nothing but this file, git and python3 to begin, so a copy of it can
start the first run; the checkout's own copy then does the work. Whoever starts it
holds the machine's turn for simulators for the whole run: at most
MINUTES_IN_ALL, and what is not done by then is red.

The devices of part 2 are smix's own, by name. One the machine does not have
registered is red. Each must be off and held by nobody when this starts, and
is off again when it ends. The smix installed on
the machine is neither used nor changed, and that is checked.

Exit: 0 all of it green, 1 something red, 2 nothing red and something that
could not run or not be judged, a night somebody ended among them. The last
line names what was red or not judged. SIGTERM ends it in order, which can
take twenty minutes: a step deletes its simulator, then the devices go off.
"""

from __future__ import annotations

import contextlib
import fcntl
import hashlib
import json
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import traceback

ORIGIN = "https://github.com/goliajp/smix.git"
# mac-side.py took 9 minutes on a warm build directory and 22 on an empty one,
# on a busy machine. The others are allowed 40 by their own scripts, and need a
# build.
MINUTES = {"mac-side": 60, "devices": 60}
MINUTES_IN_ALL = sum(MINUTES.values()) + 20  # the fetch, and turning devices off
FREE_GB = 30
GRACE = 180  # seconds an ended step has to delete its simulator or stop its runner
GOING_OFF = 120  # smix waits up to 90 for an emulator that adb no longer lists
OFF = 2 * (GRACE + GOING_OFF + 180)  # seconds kept for turning both devices off
OWNER = "smix-nightly"
DEVICES = {"android": "sim-smix-android-01", "ios": "sim-smix-02"}
READY = "scripts/dev/mcp-android-device-ready.sh"
KEPT = ("PATH", "HOME", "USER", "LOGNAME", "SHELL", "TMPDIR", "LANG", "LC_ALL", "DEVELOPER_DIR",
        "ANDROID_HOME", "ANDROID_SDK_ROOT", "JAVA_HOME")


ENDING = (signal.SIGINT, signal.SIGTERM, signal.SIGHUP)


class CannotRun(Exception):
    pass


class Ended(BaseException):
    """Somebody ended the run; the argument is the signal."""


waiting: list[int] = []  # a signal that came while something had to be finished
finishing = 0


def ended(n: int, _) -> None:
    for sig in ENDING:
        signal.signal(sig, signal.SIG_IGN)
    if finishing:
        waiting.append(n)
    else:
        raise Ended(n)


@contextlib.contextmanager
def finished_first():
    """What is in here runs to its end; a signal is answered after it."""
    global finishing
    finishing += 1
    try:
        yield
    finally:
        finishing -= 1
    if waiting and not finishing:
        raise Ended(waiting.pop())


def ask(cmd: list[str], env: dict[str, str] | None = None, within: float = 60) -> subprocess.CompletedProcess:
    try:
        return subprocess.run(cmd, env=env, capture_output=True, text=True, timeout=within)
    except subprocess.TimeoutExpired:
        return subprocess.CompletedProcess(cmd, 124, "", f"`{os.path.basename(cmd[0])}` did not answer in {within:.0f} s")


class Step:
    """A command in a process group of its own, ended with all it started."""

    def __init__(self, log_dir: str, env: dict[str, str]):
        self.log_dir, self.env = log_dir, env

    def __call__(self, name: str, cmd: list[str], until: float, **more: str) -> int:
        """Its exit code; 1 too when it was not done by `until`, or could not begin before."""
        started = time.monotonic()
        if until - started <= GRACE:
            print(f"nightly: {name}: not begun, no time was left", flush=True)
            return 1
        with open(os.path.join(self.log_dir, f"{name}.log"), "w", encoding="utf-8") as log:
            p = subprocess.Popen(cmd, env={**self.env, **more}, stdin=subprocess.DEVNULL, stdout=log,
                                 stderr=subprocess.STDOUT, start_new_session=True)
            try:
                rc: int | str = p.wait(timeout=until - started - GRACE)
            except subprocess.TimeoutExpired:
                rc = "out of time"
            finally:
                with finished_first():
                    end_group(p)
        print(f"nightly: {name}: {rc}, {time.monotonic() - started:.0f} s", flush=True)
        return 1 if rc == "out of time" else int(rc)


def end_group(p: subprocess.Popen) -> None:
    for sig, wait in ((signal.SIGTERM, GRACE), (signal.SIGKILL, 10)):
        try:
            os.killpg(p.pid, sig)
        except (ProcessLookupError, PermissionError):  # macOS answers EPERM for a group of zombies
            break
        end = time.monotonic() + wait
        while time.monotonic() < end and group_alive(p):
            time.sleep(0.1)
    p.wait()


def group_alive(p: subprocess.Popen) -> bool:
    p.poll()
    try:
        os.killpg(p.pid, 0)
    except (ProcessLookupError, PermissionError):
        return False
    return True


def installed() -> dict[str, str]:
    got = {}
    for name in ("smix", "smix-mcp"):
        path = os.path.expanduser(f"~/.cargo/bin/{name}")
        if os.path.isfile(path):
            with open(path, "rb") as fh:
                got[name] = hashlib.sha256(fh.read()).hexdigest()
    return got


def state_of(smix: str, device: str, env: dict[str, str]) -> tuple[str, str]:
    """("off" | "ours" | "held" | "on" | "not registered" | "unknown", what smix said)

    A device keeps the row of its last holder, so a holder counts while its
    process is alive or cannot be asked about. "ours" is one this booted.
    """
    p = ask([smix, "status", "--device", device, "--json"], env)
    if p.returncode:
        # an emulator that is off has no serial to be asked about
        if "which is not running" in p.stdout + p.stderr:
            return "off", ""
        # with a registry it cannot read, smix calls every device in it unknown
        if f'unknown device ref "{device}"' in p.stderr and "could not be read" not in p.stderr:
            return "not registered", ""
        return "unknown", (p.stderr.strip().splitlines() or ["no answer"])[0]
    rows = json.loads(p.stdout)["devices"]
    if len(rows) != 1 or rows[0]["kind"] not in ("simulator", "emulator"):
        return "unknown", f"{len(rows)} rows, not one simulator or emulator"
    row = rows[0]
    if row["running"] and row["owners"].get("booted") == OWNER:
        return "ours", ""
    if row["holder"] and row["holder"]["alive"] is not False:
        return "held", json.dumps(row["holder"])
    return ("on" if row["running"] else "off"), ""


class Devices:
    """Part 2: the scripts a release leaves out."""

    def __init__(self, tree: str, step: Step, red: list[str], unjudged: list[str], end: float):
        self.step, self.env, self.red, self.unjudged = step, step.env, red, unjudged
        self.until = min(time.monotonic() + MINUTES["devices"] * 60, end - OFF)
        self.smix = os.path.join(tree, "target", "debug", "smix")

    def note(self, name: str, rc: int) -> bool:
        if rc:
            (self.unjudged if rc == 2 else self.red).append(name)
        return rc == 0

    def run(self, listed: list[tuple[str, str]]) -> None:
        build = ["cargo", "build", "-p", "smix-cli", "-p", "smix-mcp"]
        if not self.note("the build for the devices", self.step("build", build, self.until)):
            return
        now = {d: state_of(self.smix, d, self.env) for d in DEVICES.values()}
        missing = [f"{d} is not registered" for d, (s, _) in now.items() if s == "not registered"]
        busy = [f"{d} is {s}{': ' + why if why else ''}" for d, (s, why) in now.items()
                if s not in ("off", "not registered")]
        self.red += missing
        if missing or busy:
            self.unjudged.append(f"the device scripts, because {'; '.join(missing + busy)}")
            return
        try:
            self.scripts(listed)
        finally:
            with finished_first():
                self.turn_off()

    def scripts(self, listed: list[tuple[str, str]]) -> None:
        # one platform after the other, those that need both devices last
        by = {lane: [p for at, p in listed if at == lane] for lane in ("none", "android", "ios", "serial")}
        for path in by["none"]:
            self.script(path)
        android = False
        if by["android"] or by["serial"]:
            android = self.note("the emulator made ready", self.step("ready", ["bash", READY], self.until))
        if android:
            for path in by["android"]:
                self.script(path)
        for path in by["ios"]:
            self.script(path)
        if by["serial"] and android and self.boot_ios():
            for path in by["serial"]:
                self.script(path)

    def boot_ios(self) -> bool:
        if state_of(self.smix, DEVICES["ios"], self.env)[0] == "ours":
            return True
        return self.note("the simulator turned on",
                         self.step("boot-ios", [self.smix, "sim", "boot", "--device", DEVICES["ios"]], self.until))

    def script(self, path: str) -> None:
        name = os.path.basename(path)
        said = ask([self.smix, "sim", "resolve", "--device", DEVICES["ios"]], self.env).stdout.split()
        self.note(name, self.step(name, ["bash", path], self.until, SMIX_E2E_UDID=said[-1] if said else ""))

    def turn_off(self) -> None:
        for device in DEVICES.values():
            now, why = state_of(self.smix, device, self.env)
            if now == "unknown":
                now, why = state_of(self.smix, device, self.env)
            # off at the start does not make it this run's now: only what this booted goes off
            if now == "ours":
                self.step(f"off-{device}", [self.smix, "sim", "shutdown", "--device", device],
                          time.monotonic() + GRACE + GOING_OFF)
                now, why = state_of(self.smix, device, self.env)
            if now != "off":
                self.red.append(f"{device} is {now} at the end{': ' + why if why else ''}")


def mac_side(tree: str, step: Step, red: list[str], unjudged: list[str]) -> None:
    """Part 1. The turn is the caller's, so no lock is passed on."""
    tool = [sys.executable, os.path.join(tree, "scripts", "release", "mac-side.py")]
    rc = step("mac-side", [*tool, "run"], time.monotonic() + MINUTES["mac-side"] * 60)
    if rc == 2:
        unjudged.append("mac-side.py")
    elif rc:
        red.append("mac-side.py")
        try:
            with open(os.path.join(ask([*tool, "where"], step.env).stdout.strip(), "manifest.json"), encoding="utf-8") as fh:
                named = [s["name"] for s in json.load(fh)["steps"] if s["rc"] != 0]
        except FileNotFoundError:
            named = []  # it was ended before it wrote one
        red[-1] += f" ({', '.join(named) or 'see its log'})"


def npm_advisories(tree: str, env: dict[str, str], red: list[str], unjudged: list[str]) -> None:
    """Known holes in what the lockfiles name, as the registry lists them now."""
    locks = git(tree, "ls-files", "--", ":(glob)**/bun.lock").splitlines()
    if not locks:
        unjudged.append("npm advisories, because no bun.lock is tracked")
    for lock in locks:
        try:
            named = advisories(os.path.join(tree, os.path.dirname(lock)), env)
        except Exception as e:  # whatever it was, the rest of the night is still to be run
            unjudged.append(f"npm advisories in {lock} not read: {e}")
        else:
            if named:
                red.append(f"npm advisories in {lock} ({', '.join(named)})")


def advisories(folder: str, env: dict[str, str]) -> list[str]:
    """Each package with its advisories."""
    # by itself: inside a workspace bun reads the lockfile of the root instead
    with tempfile.TemporaryDirectory(prefix="smix-nightly-advisories-") as alone:
        for name in ("bun.lock", "package.json"):
            shutil.copy(os.path.join(folder, name), alone)
        p = ask(["bun", "audit", "--json", "--cwd", alone], env)
    # it exits 1 for a finding and for a registry it could not ask
    try:
        found = json.loads(p.stdout)
        named = [" ".join([name, *(a["url"].rsplit("/", 1)[-1] for a in each)]) for name, each in found.items()]
    except (ValueError, TypeError, AttributeError, KeyError):
        named = None
    if named is None or p.returncode != (1 if named else 0):
        raise CannotRun((p.stderr.strip().splitlines() or [f"exit {p.returncode}, {p.stdout.strip()[:80]!r}"])[0])
    return named


def others(tree: str) -> list[tuple[str, str]] | None:
    """What a release leaves out, or None for a commit that cannot say."""
    tool = os.path.join(tree, "scripts", "dev", "e2e-lanes.py")
    with open(tool, encoding="utf-8") as fh:
        if '"--others"' not in fh.read():
            return None
    p = ask([sys.executable, tool, "--others"])
    listed = [tuple(line.split("\t")) for line in p.stdout.splitlines()]
    if p.returncode or not listed or any(lane not in ("none", "android", "ios", "serial") for lane, _ in listed):
        raise CannotRun(f"`e2e-lanes.py --others` answered {p.stdout!r} and exit {p.returncode}")
    return listed  # type: ignore[return-value]


def judge(tree: str, logs: str, end: float, use_devices: bool) -> int:
    os.chdir(tree)
    env = {k: os.environ[k] for k in KEPT if k in os.environ}
    env |= {"SMIX_OWNER": OWNER, "SMIX_EMULATOR_NO_WINDOW": "1", "GRADLE_OPTS": "-Dorg.gradle.daemon=false",
            "SMIX_E2E_ANDROID": DEVICES["android"], "SMIX_E2E_IOS": DEVICES["ios"]}
    step = Step(logs, env)
    commit = git(tree, "rev-parse", "HEAD")
    red: list[str] = []
    unjudged: list[str] = []
    note = ""
    before = installed()
    # whatever goes wrong, the last line keeps what was found until then
    try:
        npm_advisories(tree, env, red, unjudged)  # this line alone takes it out
        mac_side(tree, step, red, unjudged)
        listed = others(tree) if use_devices else None
        if not use_devices:
            note = "; the device scripts were left out, --devices was not given"
        elif listed is None:
            note = "; no device script was run, because this commit cannot say which a release leaves out"
        else:
            Devices(tree, step, red, unjudged, end).run(listed)
    except Ended as e:
        unjudged.append(f"the rest, ended by signal {e.args[0]}")
    except CannotRun as e:
        unjudged.append(str(e))
    except Exception as e:
        traceback.print_exc()
        unjudged.append(f"the rest, stopped by {type(e).__name__}: {e}")
    if installed() != before:
        red.append("the installed smix changed")
    words = [f"RED: {', '.join(red)}"] if red else []
    words += [f"NOT JUDGED: {', '.join(unjudged)}"] if unjudged else []
    sys.stderr.flush()
    print(f"nightly: {commit[:12]} {'; '.join(words) or 'green'}{note}")
    return 1 if red else 2 if unjudged else 0


def git(tree: str, *args: str) -> str:
    p = ask(["git", "-C", tree, *args], within=300)
    if p.returncode:
        raise CannotRun(f"git {args[0]}: {p.stderr.strip()}")
    return p.stdout.strip()


def make_room(tree: str) -> None:
    def free() -> float:
        return shutil.disk_usage(tree).free / 1e9
    if free() < FREE_GB:
        shutil.rmtree(os.path.join(tree, "target"), ignore_errors=True)
    if free() < FREE_GB:
        raise CannotRun(f"{free():.0f} GB free, and it needs {FREE_GB}")


def take_develop(base: str, origin: str) -> str:
    tree = os.path.join(base, "tree")
    os.makedirs(tree, exist_ok=True)
    if not os.path.isdir(os.path.join(tree, ".git")):
        git(tree, "init", "-q")
    # of a git that was killed; no other run is in here
    for left in ("index.lock", "shallow.lock"):
        with contextlib.suppress(FileNotFoundError):
            os.remove(os.path.join(tree, ".git", left))
    git(tree, "fetch", "-q", "--depth", "1", origin, "refs/heads/develop")
    git(tree, "checkout", "-q", "--force", "--detach", "FETCH_HEAD")
    git(tree, "clean", "-fdxq", "-e", "/target", "-e", "node_modules")
    shutil.rmtree(os.path.join(tree, "target", "mac-side"), ignore_errors=True)
    make_room(tree)
    return tree


def main(argv: list[str]) -> int:
    for sig in ENDING:
        signal.signal(sig, ended)
    use_devices = "--devices" in argv
    argv = [a for a in argv if a != "--devices"]
    if argv[:1] == ["judge"] and len(argv) == 4:
        return judge(argv[1], argv[2], float(argv[3]), use_devices)
    if argv and (argv[0] != "--dir" or len(argv) != 2):
        print(__doc__)
        return 2
    end = time.monotonic() + MINUTES_IN_ALL * 60  # one clock for the machine, so the checkout's copy keeps it
    base = os.path.realpath(argv[1] if argv else "/private/tmp/smix-nightly")
    logs = os.path.join(base, "logs")
    os.makedirs(logs, exist_ok=True)
    lock = open(os.path.join(base, "lock"), "w", encoding="utf-8")
    try:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        raise CannotRun(f"another run is going on in {base}") from None
    tree = take_develop(base, os.environ.get("SMIX_NIGHTLY_ORIGIN", ORIGIN))
    # the lock goes with this process into the checkout's own copy
    os.set_inheritable(lock.fileno(), True)
    sys.stdout.flush()
    os.execv(sys.executable, [sys.executable, os.path.join(tree, "scripts", "release", "nightly.py"),
                              "judge", tree, logs, str(end), *(["--devices"] if use_devices else [])])


if __name__ == "__main__":
    try:
        sys.exit(main(sys.argv[1:]))
    except CannotRun as e:
        print(f"nightly: NOT JUDGED: {e}")
        sys.exit(2)
    except Ended as e:
        print(f"nightly: NOT JUDGED: ended by signal {e.args[0]}")
        sys.exit(2)
