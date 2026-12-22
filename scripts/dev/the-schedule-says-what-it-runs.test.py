#!/usr/bin/env python3
"""Does the schedule gate go red when the comment and the jobs disagree?"""

import os
import subprocess
import sys
import tempfile

# everything this script makes goes under one directory, removed when it ends
SCRATCH = tempfile.TemporaryDirectory(prefix="smix-the-schedule-says-what-it-runs-test-")

HERE = os.path.dirname(os.path.abspath(__file__))
GATE = os.path.join(HERE, "the-schedule-says-what-it-runs.py")


def workflow(comment, prebuild_if=None):
    head = "on:\n  push:\n    branches: [\"**\"]\n  schedule:\n"
    head += "".join(f"    # {line}\n" for line in comment)
    head += '    - cron: "0 8 * * *"\n\njobs:\n'
    gates = "  gates:\n    runs-on: ubuntu-latest\n    steps:\n"
    gates += "      - name: stress self-test\n        run: bash scripts/release/stress-gate.sh --selftest\n"
    pre = "  cli-prebuild:\n"
    if prebuild_if:
        pre += f"    if: {prebuild_if}\n"
    pre += "    runs-on: ubuntu-latest\n    steps:\n      - run: cargo build --release\n"
    path = os.path.join(tempfile.mkdtemp(dir=SCRATCH.name), "ci.yml")
    with open(path, "w") as f:
        f.write(head + gates + pre)
    return path


SKIP = "github.event_name != 'schedule'"


def case(name, path, want_rc, must_say=None):
    p = subprocess.run([sys.executable, GATE, path], capture_output=True, text=True)
    out = p.stdout + p.stderr
    if "Traceback" in out:
        print(f"  FAIL {name}: red by raising, not by judging\n{out}")
        return False
    if p.returncode != want_rc:
        print(f"  FAIL {name}: exit {p.returncode}, wanted {want_rc}\n{out}")
        return False
    if must_say and must_say not in out:
        print(f"  FAIL {name}: does not say {must_say!r}\n{out}")
        return False
    print(f"  ok   {name}")
    return True


def main():
    if not os.path.isfile(GATE):
        print("RED: the-schedule-says-what-it-runs.py does not exist")
        return 1
    ok = True
    ok &= case("the comment names a corpus run no step makes",
               workflow(["Nightly runs scripts/release/stress-gate.sh --tier all.",
                         "Not run on the schedule: cli-prebuild."], SKIP),
               1, "--tier all")
    ok &= case("the comment promises the full corpus in words",
               workflow(["Nightly — the graded stress tier runs the full corpus.",
                         "Not run on the schedule: cli-prebuild."], SKIP),
               1, "--tier all")
    ok &= case("a job skips the schedule and the comment does not say so",
               workflow(["Re-runs the push jobs on develop's head."], SKIP),
               1, "cli-prebuild")
    ok &= case("the comment says a job is skipped and its if: does not skip it",
               workflow(["Re-runs the push jobs.", "Not run on the schedule: cli-prebuild."]),
               1, "cli-prebuild")
    ok &= case("the comment names a job that does not exist",
               workflow(["Re-runs the push jobs.", "Not run on the schedule: cli-prebuild, nope."],
                        SKIP),
               1, "nope")
    ok &= case("a job that runs only when started by hand and the comment does not say so",
               workflow(["Re-runs the push jobs."], "github.event_name == 'workflow_dispatch'"),
               1, "cli-prebuild")
    ok &= case("comment and jobs agree",
               workflow(["Re-runs the push jobs; scripts/release/stress-gate.sh only self-tests.",
                         "Not run on the schedule: cli-prebuild."], SKIP),
               0)
    print("=== the-schedule-says-what-it-runs.test:", "PASS" if ok else "FAIL", "===")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
