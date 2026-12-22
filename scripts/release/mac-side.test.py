#!/usr/bin/env python3
"""Does the macOS proof refuse what does not prove it, and say why?"""

import copy
import importlib.util
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time

from _mac_side_fixture import WORKFLOW, mm, prove, write

HEAD = "a" * 40
OLDER = "b" * 40
ARM = "smix-cli-aarch64-apple-darwin/smix"


def tree(top, text=WORKFLOW):
    root = tempfile.mkdtemp(dir=top)
    os.makedirs(os.path.join(root, ".github", "workflows"))
    with open(os.path.join(root, ".github", "workflows", "ci.yml"), "w", encoding="utf-8") as fh:
        fh.write(text)
    return root


def script(path, text):
    with open(path, "w", encoding="utf-8") as fh:
        fh.write("#!/bin/bash\n" + text)
    os.chmod(path, 0o755)


def runs(top):
    """The side that makes the proof: what a unit runs, with what, and what it leaves."""
    spec = importlib.util.spec_from_file_location("mac_side", os.path.join(os.path.dirname(mm.__file__), "mac-side.py"))
    ms = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(ms)
    real = mm.plan(mm.ci_text(mm.ROOT))
    yield "every command of the real ci.yml can be written down", all(ms.script_of(p["step"]) for p in real)
    yield "and all of them are in a lane, once", sorted(
        n for lane in ms.lanes(real) for u in lane for n in u) == list(range(len(real)))

    out = tempfile.mkdtemp(dir=top)
    os.makedirs(os.path.join(out, "steps"))
    bin_dir, said = os.path.join(out, "bin"), os.path.join(out, "xcrun-said")
    os.mkdir(bin_dir)
    script(os.path.join(bin_dir, "xcrun"),
           f'echo "$*" >>"{said}"\ncase "$*" in "simctl create"*) echo MADE-1;; esac\n')

    def step(job, run):
        return {"job": job, "name": run, "step": {"name": run, "run": run}}

    plan = [step("build", 'echo "KV=a b" >> "$GITHUB_ENV"'), step("build", '[ "$KV" = "a b" ]'),
            step("build", '[ -z "${RUSTFLAGS+x}${SMIX_KNOWN_UNSTABLE+x}" ]'),
            step("build", "false | true"), step("build", "true"),
            step(ms.SIM_JOB, '[ "$SMIX_CORPUS_SIM" = MADE-1 ]'), step(ms.SIM_JOB, "exit 7")]
    kept = dict(os.environ)
    os.environ.update(PATH=bin_dir + os.pathsep + kept["PATH"], RUSTFLAGS="-Awarnings", SMIX_KNOWN_UNSTABLE="all")
    try:
        ms.do(out, [0, 1, 2, 3, 4], plan)
        ms.do(out, [5, 6], plan)
    finally:
        os.environ.clear()
        os.environ.update(kept)
    rc = [ms.result(out, n)[0] for n in range(len(plan))]
    yield "a value left in GITHUB_ENV reaches the next step", rc[:2] == [0, 0]
    yield "the caller's RUSTFLAGS and SMIX_* do not", rc[2] == 0
    yield "a red inside a pipe is a red step", rc[3] == 1
    yield "nothing runs after it", rc[4] is None
    yield "the corpus gets the simulator made for it", rc[5:] == [0, 7]
    with open(said, encoding="utf-8") as fh:
        asked = fh.read().splitlines()
    yield "which is deleted by its id after a red step", asked[1:] == ["simctl shutdown MADE-1", "simctl delete MADE-1"]
    started, down, deleting = (os.path.join(out, f) for f in ("started", "down", "deleting"))
    script(os.path.join(bin_dir, "xcrun"), f'''echo "$*" >>"{said}"
case "$*" in "simctl create"*) echo MADE-2;; "simctl shutdown"*) touch "{down}"; sleep 1;;
"simctl delete"*) touch "{deleting}"; sleep 1; echo deleted >>"{said}";; esac
''')
    unit = os.path.join(out, "unit.sh")
    script(unit, f'touch "{started}"; exec sleep 60\n')
    p = subprocess.Popen([sys.executable, spec.origin, "on-simulator", out, unit], stdout=subprocess.DEVNULL,
                         env={**os.environ, "PATH": bin_dir + os.pathsep + os.environ["PATH"]})
    for mark in (started, down, deleting):
        until = time.monotonic() + 20
        while not os.path.exists(mark) and time.monotonic() < until:
            time.sleep(0.05)
        p.send_signal(signal.SIGTERM)
    p.wait()
    with open(said, encoding="utf-8") as fh:
        asked = fh.read().splitlines()
    yield "and after a signal in the step, in the shutdown and in the deletion", asked[-2:] == [
        "simctl delete MADE-2", "deleted"]
    root = tempfile.mkdtemp(dir=top)
    git = ["git", "-c", "user.name=t", "-c", "user.email=t@t", "-C", root]
    for f in (ms.REBUILT, "source"):
        os.makedirs(os.path.dirname(os.path.join(root, f)), exist_ok=True)
        script(os.path.join(root, f), "1")
    subprocess.run([*git, "init", "-q"], check=True)
    subprocess.run([*git, "add", "-A"], check=True)
    subprocess.run([*git, "commit", "-qm", "c"], check=True)
    for f in (ms.REBUILT, "source", "new"):
        script(os.path.join(root, f), "2")
    was, ms.mm.ROOT = ms.mm.ROOT, root
    try:
        yield "the fixture the corpus gate compiles is put back", ms.put_back_the_rebuilt() == [ms.REBUILT]
        yield "and no other change is", ms.changed_files() == ["source", "new"]
    finally:
        ms.mm.ROOT = was
    gone = subprocess.Popen(["true"])
    gone.wait()
    ms.simulators = lambda: {"A": f"{ms.SIM_NAME}-{gone.pid}", "B": f"{ms.SIM_NAME}-{os.getpid()}", "C": "iPhone 16"}
    yield "only a simulator whose run is gone was left behind", ms.left_behind() == ["A"]


def collects(top):
    """What publish takes, fetched once and held to what was fetched."""
    root = tree(top)
    here = os.path.dirname(os.path.dirname(mm.__file__))
    for f in ("release/mac-side.py", "release/mac_side_manifest.py", "release/collect-prebuilds.sh", "dev/_ci_jobs.py"):
        os.makedirs(os.path.dirname(os.path.join(root, "scripts", f)), exist_ok=True)
        shutil.copy(os.path.join(here, f), os.path.join(root, "scripts", f))
    git = ["git", "-c", "user.name=t", "-c", "user.email=t@t", "-C", root]
    subprocess.run([*git, "init", "-q"], check=True)
    subprocess.run([*git, "commit", "-qm", "c", "--allow-empty"], check=True)
    head = subprocess.run([*git, "rev-parse", "HEAD"], check=True, capture_output=True, text=True).stdout.strip()
    bin_dir, dest = os.path.join(root, "bin"), os.path.join(root, "got")
    os.mkdir(bin_dir)
    script(os.path.join(bin_dir, "gh"), """name=$7; dir=$9; mkdir -p "$dir"; cd "$dir" || exit 1
[ "$3" = 777 ] || { echo "no such run" >&2; exit 1; }
case "$name" in
  smix-node-loader) echo x >index.js; echo x >index.d.ts;;
  smix-node-*) echo x >smix-node.linux-x64-gnu.node;;
  smix-cli-*) echo x >smix; [ -n "$SHORT" ] || echo x >smix-mcp;;
esac
""")

    def collect(*args, **env):
        p = subprocess.run(["bash", os.path.join(root, "scripts", "release", "collect-prebuilds.sh"), *args, dest],
                           capture_output=True, text=True,
                           env={**os.environ, "PATH": bin_dir + os.pathsep + os.environ["PATH"], **env})
        return p.returncode, p.stdout + p.stderr

    def refused(got, why):
        return got[0] == 1 and why in got[1]

    yield "nothing is collected without the proof", refused(collect("777"), "no macOS artifacts")
    prove(root, head)
    yield "nothing from a run that is not there", refused(collect("778"), "gives no artifact")
    yield "nothing from a run that lacks a file", refused(collect("777", SHORT="1"), "did not give every file")
    rc, text = collect("777")
    yield "all of it", rc == 0 and "5 files from CI, 3 from the macOS proof" in text
    yield "and it verifies again", collect("--verify")[0] == 0
    linux = os.path.join(dest, "ci", "smix-cli-x86_64-unknown-linux-gnu", "smix")
    with open(linux, "a", encoding="utf-8") as fh:
        fh.write("!")
    yield "a Linux file that changed since", refused(collect("--verify"), "not as it was fetched")
    with open(linux, "w", encoding="utf-8") as fh:
        fh.write("x\n")
    with open(os.path.join(dest, "mac", ARM), "a", encoding="utf-8") as fh:
        fh.write("!")
    yield "a macOS file that changed since", refused(collect("--verify"), f"{ARM} is not the file")


def main() -> int:
    ok = True
    with tempfile.TemporaryDirectory(prefix="smix-mac-side-test-") as top:

        def case(name, must_say, change=None, disk=None, text=WORKFLOW):
            nonlocal ok
            root = tree(top)
            m = copy.deepcopy(prove(root, HEAD))
            if change:
                m = change(m) or m
                write(root, HEAD, m)
            if disk:
                disk(root)
            if text != WORKFLOW:
                with open(os.path.join(root, ".github", "workflows", "ci.yml"), "w", encoding="utf-8") as fh:
                    fh.write(text)
            said = mm.check(root, HEAD)
            good = not said if must_say is None else len(said) == 1 and must_say in said[0]
            ok = ok and good
            print(f"  {'ok  ' if good else 'FAIL'} {name}" + ("" if good else f": {said}"))

        def artifact(root):
            return os.path.join(mm.directory(root, HEAD), "artifacts", ARM)

        def scribble(root):
            with open(artifact(root), "a", encoding="utf-8") as fh:
                fh.write("!")

        def extra(root):
            with open(artifact(root) + "-old", "w", encoding="utf-8") as fh:
                fh.write("x")

        def move(root):
            os.rename(mm.directory(root, HEAD), mm.directory(root, OLDER))

        case("the whole proof", None)
        case("no manifest", "no macOS manifest", disk=lambda r: os.remove(os.path.join(mm.directory(r, HEAD), mm.MANIFEST)))
        case("only an older commit was proved", "no macOS manifest", disk=move)
        case("an older commit's manifest under this one's name", "is about bbbb", lambda m: m.update(commit=OLDER))
        case("a step missing", "`swift test` of rust-and-swift is in ci.yml and not in the manifest",
             lambda m: m["steps"].pop(1) and None)
        case("a step added to ci.yml since", "`lint` of mac-prebuilds is in ci.yml and not in the manifest",
             text=WORKFLOW.replace("      - name: build\n", "      - name: lint\n        run: make lint\n      - name: build\n"))
        case("a step whose script changed since", "ran another script than ci.yml has",
             text=WORKFLOW.replace("make intel", "make intel --fast"))
        case("a step whose directory changed since", "ran another script than ci.yml has",
             text=WORKFLOW.replace("directory: swift-bridge", "directory: swift"))
        case("a red step", "`swift test` of rust-and-swift exited 65", lambda m: m["steps"][1].update(rc=65))
        case("a step that never ran", "did not run", lambda m: m["steps"][2].update(rc=None))
        case("a test step that ran no test", "exited 0 and its log counts",
             lambda m: m["steps"][0]["tests"].update(passed=0))
        case("a test step with no count", "exited 0 and its log counts", lambda m: m["steps"][0].pop("tests") and None)
        case("a changed file", f"{ARM} is not the file", disk=scribble)
        case("a missing file", f"{ARM} is in the manifest and not on disk", disk=lambda r: os.remove(artifact(r)))
        case("a file nobody listed", "is not something ci.yml uploads", disk=extra)
        case("a file the manifest leaves out", f"{ARM} is not in the manifest", lambda m: m["artifacts"].pop(0) and None)
        case("a wrong architecture", "is built for x86_64", lambda m: m["artifacts"][0].update(arch="x86_64"))
        case("a raised oldest macOS", "needs macOS 27.2", lambda m: m["artifacts"][0].update(macos="27.2"))
        case("a home directory inside", "holds the home directory", lambda m: m["artifacts"][0].update(home_paths=3))
        case("a tree that changed", "the tree changed", lambda m: m.update(clean=False))
        case("a simulator left behind", "left behind: X-1", lambda m: m.update(simulators_left=["X-1"]))
        case("a manifest that is no manifest", "cannot be read", lambda m: {"commit": HEAD})
        case("a macOS command with a condition", "cannot be read",
             text=WORKFLOW.replace("        run: swift test", "        if: failure()\n        run: swift test"))
        case("an environment around the steps", "cannot be read",
             text=WORKFLOW.replace("    runs-on: macos-15\n", "    runs-on: macos-15\n    env:\n      A: b\n", 1))
        case("a step this cannot read", "cannot be read",
             text=WORKFLOW.replace("        run: swift test", "        shell: zsh\n        run: swift test"))
        for name, good in [*runs(top), *collects(top)]:
            ok = ok and good
            print(f"  {'ok  ' if good else 'FAIL'} {name}")
    print("=== mac-side.test:", "PASS" if ok else "FAIL", "===")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
