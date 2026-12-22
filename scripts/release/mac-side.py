#!/usr/bin/env python3
"""The macOS half of a release, on a Mac of our own.

    mac-side.py run      every command of ci.yml's macOS jobs, at HEAD, on a
                         clean tree; writes target/mac-side/<commit>/
    mac-side.py check [--artifacts DIR]
                         is there a manifest for HEAD that proves all of it?
                         DIR: a copy of the artifacts to hold to it instead
    mac-side.py where    the directory for HEAD

The commands come from ci.yml itself, so there is no second list. Those of
portable-corpus run on a simulator this makes and deletes, never on one that
was there. SMIX_MAC_SIDE_LOCK is a command put in front of each piece of
work, for a machine that hands out turns; SMIX_MAC_SIDE_HOLD one that says a
simulator is up (it is given `--until <text>` and a command to run).

Exit: 0 proved, 1 not, 2 cannot run.
"""

from __future__ import annotations

import json
import os
import platform
import re
import shlex
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import time

import mac_side_manifest as mm

SIM_NAME = "smix-mac-side"
SIM_JOB = "portable-corpus"
# tracked, not published, and compiled anew by the corpus gate on every run
REBUILT = "test-fixtures/demo-app/build/SmixFixture.app/SmixFixture"
ENDING = (signal.SIGINT, signal.SIGTERM, signal.SIGHUP)
# all a step gets of the caller's environment: a hosted runner has no RUSTFLAGS
# and no SMIX_* of somebody's shell, and some of those loosen a verdict
KEPT = ("PATH", "HOME", "USER", "LOGNAME", "SHELL", "TMPDIR", "LANG", "LC_ALL", "DEVELOPER_DIR")
# what builds outside target/ can run beside what builds in it
APART = re.compile(r"(^|\s)(swift test|xcodebuild)\b|--suites swift")
HOME = os.path.expanduser("~").encode()


def out_of(*cmd, cwd=mm.ROOT, **how):
    return subprocess.run(cmd, cwd=cwd, **how, capture_output=True, text=True, check=True).stdout.strip()


def script_of(step: dict) -> str:
    lines = ["set -eo pipefail"]
    for k, v in step.get("env", {}).items():
        v = re.sub(r"\$\{\{ *github\.workspace *\}\}", lambda _: mm.ROOT, v)
        lines.append(f"export {k}={shlex.quote(v)}")
    if "working-directory" in step:
        lines.append(f"cd {shlex.quote(step['working-directory'])}")
    text = "\n".join([*lines, step["run"]])
    if "${{" in text:
        raise ValueError(f"step `{step.get('name')}` has an expression this cannot fill in")
    return text


def write_unit(out: str, unit: list[int], plan: list[dict]) -> str:
    """One piece of work: its steps in order, stopping at the first red."""
    env = os.path.join(out, f"env-{unit[0]:03d}")
    lines = [f"cd {shlex.quote(mm.ROOT)} || exit 1", f"export GITHUB_ENV={shlex.quote(env)}", ': >"$GITHUB_ENV"']
    for n in unit:
        base = os.path.join(out, "steps", f"{n:03d}")
        with open(base + ".sh", "w", encoding="utf-8") as fh:
            fh.write(script_of(plan[n]["step"]))
        q = shlex.quote(base)
        lines += ['while IFS= read -r kv; do export "${kv?}"; done <"$GITHUB_ENV"', "s=$SECONDS",
                  f"bash {q}.sh >{q}.log 2>&1 </dev/null; rc=$?",
                  f'echo "$rc $((SECONDS-s))" >{q}.rc; [ "$rc" = 0 ] || exit 1']
    path = os.path.join(out, "steps", f"unit-{unit[0]:03d}.sh")
    with open(path, "w", encoding="utf-8") as fh:
        fh.write("\n".join(lines) + "\n")
    return path


def simulators() -> dict[str, str]:
    said = json.loads(out_of("xcrun", "simctl", "list", "devices", "-j"))["devices"]
    return {d["udid"]: d["name"] for v in said.values() for d in v}


def running(pid: int) -> bool:
    """Is this pid a run of this script? Another process may have the number since."""
    p = subprocess.run(["ps", "-o", "command=", "-p", str(pid)], capture_output=True, text=True)
    return "mac-side" in p.stdout


def left_behind() -> list[str]:
    """Simulators of runs that are gone; one of a run still going is its own."""
    found = [(u, re.fullmatch(SIM_NAME + r"-(\d+)", name)) for u, name in simulators().items()]
    return [u for u, m in found if m and not running(int(m.group(1)))]


class Simulator:
    """One made for the work and deleted after it, by the id it was made with."""

    def __init__(self, out: str):
        self.note = os.path.join(out, "simulator")
        self.hold = self.ledger = None

    def __enter__(self):
        # a signal waits until the id is known: what has no id cannot be deleted
        signal.pthread_sigmask(signal.SIG_BLOCK, ENDING)
        try:
            self.udid = out_of("xcrun", "simctl", "create", f"{SIM_NAME}-{os.getpid()}", "iPhone 16",
                               start_new_session=True)
        except BaseException:
            signal.pthread_sigmask(signal.SIG_UNBLOCK, ENDING)
            raise
        try:
            signal.pthread_sigmask(signal.SIG_UNBLOCK, ENDING)
            return self.announce()
        except BaseException:
            self.__exit__()
            raise

    def announce(self):
        with open(self.note, "w", encoding="utf-8") as fh:
            fh.write(self.udid + "\n")
        self.ledger = tempfile.TemporaryDirectory(prefix="smix-mac-side-")
        print(f"mac-side: made the simulator {self.udid}", flush=True)
        hold = shlex.split(os.environ.get("SMIX_MAC_SIDE_HOLD", ""))
        if hold:
            self.hold = subprocess.Popen(
                [*hold, "--until", f"mac-side has run {SIM_JOB} ({self.udid})", "sh", "-c",
                 f"while kill -0 {os.getpid()} 2>/dev/null; do sleep 5; done"])
        return {"SMIX_CORPUS_SIM": self.udid, "SMIX_MACHINE_DIR": self.ledger.name}

    def __exit__(self, *_):
        # a second signal must not stop the deletion half way
        for sig in ENDING:
            signal.signal(sig, signal.SIG_IGN)
        try:
            subprocess.run(["xcrun", "simctl", "shutdown", self.udid], capture_output=True)
        finally:
            subprocess.run(["xcrun", "simctl", "delete", self.udid], check=False)
            if self.hold:
                self.hold.terminate()
            if self.ledger:
                self.ledger.cleanup()


def clean_env(**more: str) -> dict[str, str]:
    return {**{k: os.environ[k] for k in KEPT if k in os.environ}, **more}


def do(out: str, unit: list[int], plan: list[dict]) -> None:
    """The lock and the simulator see the caller's environment, the steps do not."""
    how = "on-simulator" if plan[unit[0]]["job"] == SIM_JOB else "bare"
    subprocess.run([*shlex.split(os.environ.get("SMIX_MAC_SIDE_LOCK", "")), sys.executable,
                    os.path.abspath(__file__), how, out, write_unit(out, unit, plan)], cwd=mm.ROOT)
    for n in unit:
        rc, secs = result(out, n)
        print(f"mac-side: {n:03d} rc={rc} {secs}s {plan[n]['job']}: {plan[n]['name']}", flush=True)


def one_unit(how: str, out: str, unit: str) -> int:
    if how == "bare":
        return subprocess.run(["bash", unit], env=clean_env()).returncode
    with Simulator(out) as env:
        return subprocess.run(["bash", unit], env=clean_env(**env)).returncode


def result(out: str, n: int):
    try:
        with open(os.path.join(out, "steps", f"{n:03d}.rc"), encoding="utf-8") as fh:
            rc, secs = fh.read().split()
        return int(rc), int(secs)
    except (OSError, ValueError):
        return None, None


def lanes(plan: list[dict]) -> tuple[list[list[int]], list[list[int]]]:
    inside, apart, sim = [], [], []
    for n, p in enumerate(plan):
        if p["job"] == SIM_JOB:
            sim.append(n)
        else:
            (apart if APART.search(p["step"]["run"]) else inside).append([n])
    return inside + ([sim] if sim else []), apart


def own_simulator_left(out: str) -> list[str]:
    note = os.path.join(out, "simulator")
    if not os.path.isfile(note):
        return []
    with open(note, encoding="utf-8") as fh:
        udid = fh.read().strip()
    return [udid] if udid in simulators() else []


def changed_files() -> list[str]:
    said = subprocess.run(["git", "status", "--porcelain"], cwd=mm.ROOT, capture_output=True, text=True, check=True)
    return [line[3:] for line in said.stdout.splitlines()]


def put_back_the_rebuilt() -> list[str]:
    """The one file a step may leave changed, put back; every other change stays to be judged."""
    rebuilt = [f for f in changed_files() if f == REBUILT]
    for f in rebuilt:
        out_of("git", "checkout", "--", f)
    return rebuilt


def tests_in(log: str) -> dict:
    count = {"passed": 0, "failed": 0, "ignored": 0, "binaries": 0}
    with open(log, encoding="utf-8", errors="replace") as fh:
        for m in re.finditer(r"^test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored", fh.read(), re.M):
            for k, v in zip(count, m.groups()):
                count[k] += int(v)
            count["binaries"] += 1
    return count


def describe(path: str) -> dict:
    """What a binary asks of the Mac that runs it, and whose Mac built it."""
    build = out_of("xcrun", "vtool", "-show-build", path)
    with open(path, "rb") as fh:
        homes = fh.read().count(HOME)
    return {"sha256": mm.sha256(path), "bytes": os.path.getsize(path), "arch": out_of("lipo", "-archs", path),
            "macos": re.search(r"^\s*(?:minos|version) ([\d.]+)", build, re.M).group(1),
            "libraries": re.findall(r"^\t(\S+) \(", out_of("otool", "-L", path), re.M), "home_paths": homes}


def collect(out: str, text: str) -> list[dict]:
    got = []
    for name, paths in mm.uploads(text).items():
        for p in paths:
            src = os.path.join(mm.ROOT, p)
            if not os.path.isfile(src):
                continue
            dst = os.path.join(out, "artifacts", name, os.path.basename(p))
            os.makedirs(os.path.dirname(dst), exist_ok=True)
            shutil.copy2(src, dst)
            got.append({"file": f"{name}/{os.path.basename(p)}", **describe(dst)})
    return got


def tools() -> dict[str, str]:
    asked = {"rustc": ["rustc", "-V"], "cargo": ["cargo", "-V"], "xcode": ["xcodebuild", "-version"],
             "swift": ["swift", "--version"], "bun": ["bun", "--version"]}
    return {"macos": platform.mac_ver()[0], "machine": platform.machine(),
            **{k: out_of(*v, env=clean_env()).replace("\n", " ") for k, v in asked.items()}}


def run() -> int:
    commit = out_of("git", "rev-parse", "HEAD")
    if out_of("git", "status", "--porcelain"):
        print("mac-side: CANNOT RUN — the tree has uncommitted changes, and the proof is about a commit")
        return 2
    if mm.ROOT.startswith(os.path.expanduser("~") + os.sep):
        print("mac-side: CANNOT RUN — this checkout is inside a home directory, and the linker writes where a "
              "library was built into it; check the commit out elsewhere, as under /private/tmp")
        return 2
    left = left_behind()
    if left:
        print(f"mac-side: CANNOT RUN — an earlier run left {', '.join(left)} behind; delete it by that id")
        return 2
    text = mm.ci_text(mm.ROOT)
    plan = mm.plan(text)
    out = mm.directory(mm.ROOT, commit)
    shutil.rmtree(out, ignore_errors=True)
    os.makedirs(os.path.join(out, "steps"))
    started = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
    # uploads are taken from the build directory, so a file of an earlier commit must not be there
    for paths in mm.uploads(text).values():
        for p in paths:
            if os.path.isfile(os.path.join(mm.ROOT, p)):
                os.remove(os.path.join(mm.ROOT, p))
    stop = threading.Event()

    def work(units):
        for u in units:
            if not stop.is_set():
                do(out, u, plan)

    threads = [threading.Thread(target=work, args=(lane,)) for lane in lanes(plan)]
    for t in threads:
        t.start()
    try:
        for t in threads:
            t.join()
    except BaseException:
        stop.set()
        raise
    steps = []
    for n, p in enumerate(plan):
        rc, secs = result(out, n)
        steps.append({"job": p["job"], "name": p["name"], "sum": p["sum"], "rc": rc, "seconds": secs})
        if p["name"] == mm.TESTS and rc is not None:
            steps[-1]["tests"] = tests_in(os.path.join(out, "steps", f"{n:03d}.log"))
    rebuilt = put_back_the_rebuilt()
    changed = changed_files()
    manifest = {"commit": commit, "clean": not changed and out_of("git", "rev-parse", "HEAD") == commit,
                "changed": changed, "rebuilt": rebuilt, "started": started,
                "ended": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()), "tools": tools(), "steps": steps,
                "simulators_left": own_simulator_left(out),
                "artifacts": collect(out, text)}
    with open(os.path.join(out, mm.MANIFEST), "w", encoding="utf-8") as fh:
        json.dump(manifest, fh, indent=1)
        fh.write("\n")
    return judge(commit)


def judge(commit: str, artifacts: str | None = None) -> int:
    problems = mm.check(mm.ROOT, commit, artifacts)
    if problems:
        print("mac-side: FAIL")
        for p in problems:
            print(f"  - {p}")
        return 1
    with open(os.path.join(mm.directory(mm.ROOT, commit), mm.MANIFEST), encoding="utf-8") as fh:
        m = json.load(fh)
    tests = next(s["tests"] for s in m["steps"] if s["name"] == mm.TESTS)
    print(f"mac-side: clean — {len(m['steps'])} steps at 0 on {commit[:12]}, {tests['passed']} tests, "
          f"{len(m['artifacts'])} files as they were built")
    return 0


def main(argv: list[str]) -> int:
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(143))
    signal.signal(signal.SIGHUP, lambda *_: sys.exit(129))
    if argv == ["run"]:
        return run()
    if argv[:1] in (["on-simulator"], ["bare"]) and len(argv) == 3:
        return one_unit(*argv)
    commit = out_of("git", "rev-parse", "HEAD")
    if argv == ["where"]:
        print(mm.directory(mm.ROOT, commit))
        return 0
    if argv == ["check"]:
        return judge(commit)
    if argv[:2] == ["check", "--artifacts"] and len(argv) == 3:
        return judge(commit, argv[2])
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
