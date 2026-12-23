#!/usr/bin/env python3
"""Does the gate on when CI runs go red, once for each thing it holds?

Every case is the real workflow with one thing changed, and a change that
finds nothing to change is a failure of the case, not a pass.
"""

import os
import subprocess
import sys
import tempfile

# everything this script makes goes under one directory, removed when it ends
SCRATCH = tempfile.TemporaryDirectory(prefix="smix-the-schedule-says-what-it-runs-test-")

HERE = os.path.dirname(os.path.abspath(__file__))
GATE = os.path.join(HERE, "the-schedule-says-what-it-runs.py")
ROOT = os.path.dirname(os.path.dirname(HERE))
with open(os.path.join(ROOT, ".github", "workflows", "ci.yml"), encoding="utf-8") as fh:
    REAL = fh.read()
PUSH = "  push:\n    branches: [develop]\n"


def case(name, files, must_say, want=1):
    if want and files.get("ci.yml") == REAL and len(files) == 1:
        print(f"  FAIL {name}: the change did not land")
        return False
    root = tempfile.mkdtemp(dir=SCRATCH.name)
    workflows = os.path.join(root, ".github", "workflows")
    os.makedirs(workflows)
    for file, text in files.items():
        with open(os.path.join(workflows, file), "w", encoding="utf-8") as out:
            out.write(text)
    p = subprocess.run([sys.executable, GATE, root], capture_output=True, text=True)
    said = p.stdout + p.stderr
    if p.returncode != want or "Traceback" in said or must_say not in said:
        print(f"  FAIL {name}: exit {p.returncode}, wanted {want} and {must_say!r}\n{said}")
        return False
    print(f"  ok   {name}")
    return True


def changed(old, new):
    return {"ci.yml": REAL.replace(old, new, 1)}


def main():
    ok = case("the workflow as it is", {"ci.yml": REAL}, "clean", want=0)
    ok &= case("a push to any branch", changed(PUSH, PUSH.replace("[develop]", '["**"]')), "a push to `**`")
    ok &= case("a push to one branch more", changed(PUSH, PUSH.replace("[develop]", "[develop, master]")),
               "a push to `develop, master`")
    ok &= case("branches written as a list below", changed(PUSH, "  push:\n    branches:\n      - develop\n"),
               "cannot read")
    ok &= case("a push with no branch named", changed(PUSH, "  push:\n"), "a push to every branch and tag")
    ok &= case("a tag", changed(PUSH, PUSH + '    tags: ["v*"]\n'), "`push` also has `tags`")
    ok &= case("a schedule", changed("  workflow_dispatch:\n", '  schedule:\n    - cron: "0 8 * * *"\n  workflow_dispatch:\n'),
               "`schedule`")
    ok &= case("a pull request", changed("  workflow_dispatch:\n", "  pull_request:\n  workflow_dispatch:\n"),
               "`pull_request`")
    ok &= case("no start by hand", changed("  workflow_dispatch:\n", "  workflow_call:\n"), "cannot be started by hand")
    ok &= case("no push at all", changed(PUSH, ""), "no push starts it")
    ok &= case("events on one line", changed("on:\n", "on: [push]\nnot-on:\n"), "cannot read")
    ok &= case("a job that leaves a run started by hand",
               changed("\n  deny:\n", "\n  deny:\n    if: github.event_name == 'push'\n"), "`deny` runs only if")
    ok &= case("a job for one branch",
               changed("\n  deny:\n", "\n  deny:\n    if: github.ref == 'refs/heads/develop'\n"), "`deny` runs only if")
    ok &= case("a schedule in another workflow",
               {"ci.yml": REAL, "extra.yml": 'on:\n  schedule:\n    - cron: "0 8 * * *"\njobs:\n'},
               "extra.yml runs on a `schedule`")
    ok &= case("no workflow", {}, "no .github/workflows/ci.yml")
    print("=== the-schedule-says-what-it-runs.test:", "PASS" if ok else "FAIL", "===")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
