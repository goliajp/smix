#!/usr/bin/env python3
"""Has CI passed, on the exact tree this ship is about to publish?

The release already depended on this and asked it too late and too
loosely. Too late: the question lived beside the `gh run download` that
pulls the three .node addons, at line 1349 of ship.sh — 144 minutes into
10.0.0's sixth run, after every gate and after crates.io had gone out.
Too loosely: it read the run-level `conclusion`, and a run whose job is
marked `continue-on-error` is green at the run level while that job is
red (see the `ci_job_allowed_to_fail_is_not_a_gate` finding).

Four things must hold, and the last is the one that makes the others mean
anything:

1. a ci.yml run exists whose head_sha is HEAD;
2. every job in it concluded `success` — read per job, never from the run;
3. every job ci.yml gives a hosted Mac is among them. Those jobs are
   skipped on a feature branch, and a run without them judged nothing on
   macOS and built no macOS binary;
4. the worktree is clean.

A run whose only fault is a skipped job is set aside, because the same
commit can have a full run beside it: a push to develop beside a push of
the feature branch, or beside the nightly run, which builds no binaries.
If no full run is there, the skipped jobs are named and the answer is no.

Without (4) the answer is about HEAD while the ship publishes the
worktree, so a dirty tree would be signed off by a run that never saw it.

On success the run id is printed on stdout, so ship.sh takes the value
from the same call that judged it rather than asking twice and risking
two different answers.
"""

import json
import os
import subprocess
import sys

from _ci_jobs import mac_jobs

REPO = "goliajp/smix"


def sh(*args, cwd=None):
    p = subprocess.run(args, capture_output=True, text=True, cwd=cwd)
    return p.returncode, p.stdout.strip(), p.stderr.strip()


def main() -> int:
    root = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

    code, head, err = sh("git", "rev-parse", "HEAD", cwd=root)
    if code != 0:
        print("ci-is-green-on-this-commit: CANNOT RUN")
        print(f"  - git rev-parse HEAD failed: {err}")
        return 2

    code, dirty, _ = sh("git", "status", "--porcelain", cwd=root)
    if code != 0:
        print("ci-is-green-on-this-commit: CANNOT RUN")
        print("  - git status failed; without it this gate cannot tell whether")
        print("    CI saw the tree that is about to be published.")
        return 2
    if dirty:
        n = len(dirty.splitlines())
        print("ci-is-green-on-this-commit: FAIL")
        print(f"  - the worktree has {n} uncommitted change(s). CI judged HEAD;")
        print("    the ship publishes the worktree. A green run says nothing")
        print("    about changes it never saw.")
        for line in dirty.splitlines()[:10]:
            print(f"      {line}")
        return 1

    code, out, err = sh(
        "gh", "run", "list", "--repo", REPO, "--workflow", "ci.yml",
        "--commit", head, "--json", "databaseId,conclusion,status",
    )
    if code != 0:
        print("ci-is-green-on-this-commit: CANNOT RUN")
        print(f"  - `gh run list` failed — is gh authenticated for {REPO}?")
        print(f"    {err}")
        return 2

    runs = json.loads(out or "[]")
    if not runs:
        print("ci-is-green-on-this-commit: FAIL")
        print(f"  - no ci.yml run for HEAD ({head}).")
        print("    Push HEAD and let CI run. The ship downloads the three .node")
        print("    addons and the CLI binaries from that run's artifacts, so")
        print("    there is nothing to publish until it exists.")
        return 1

    with open(os.path.join(root, ".github", "workflows", "ci.yml"), encoding="utf-8") as fh:
        macs = mac_jobs(fh.read())
    if not macs:
        print("ci-is-green-on-this-commit: CANNOT RUN")
        print("  - no job of ci.yml names a macOS image, so this cannot tell whether")
        print("    the macOS side ran.")
        return 2

    # Per job, never the run. A run carrying a continue-on-error job is
    # green at the run level with that job red inside it.
    #
    # A cancelled run is set aside: it says nothing about the code. GitHub
    # can start two push runs for one commit and the concurrency group
    # cancels one of them; reading that one first refused a commit whose
    # other run was green.
    judged = [r for r in runs if r.get("conclusion") != "cancelled"]
    partial = []
    for run in judged:
        rid = run["databaseId"]
        code, out, err = sh(
            "gh", "api", f"repos/{REPO}/actions/runs/{rid}/jobs",
            "--paginate", "-q",
            ".jobs[] | [.name, .conclusion] | @tsv",
        )
        if code != 0:
            print("ci-is-green-on-this-commit: CANNOT RUN")
            print(f"  - could not read the jobs of run {rid}: {err}")
            return 2

        # A job still running has a null conclusion, which @tsv renders as
        # an empty field — and a trailing empty field does not always
        # survive the trip. Parsed so that a missing verdict is read as
        # "no verdict" rather than raising: a red that is a traceback
        # carries no judgement.
        jobs = []
        for ln in out.splitlines():
            if not ln.strip():
                continue
            parts = ln.split("\t")
            jobs.append((parts[0], parts[1] if len(parts) > 1 else ""))
        if not jobs:
            print("ci-is-green-on-this-commit: FAIL")
            print(f"  - run {rid} reports no jobs at all. A run with nothing in")
            print("    it agrees with everything; refusing rather than reading")
            print("    its run-level conclusion.")
            return 1

        bad = [(n, c) for n, c in jobs if c != "success"]
        if bad and run.get("status") == "completed" and all(c == "skipped" for _, c in bad):
            partial.append((rid, [n for n, _ in bad]))
            continue
        if bad:
            if run.get("status") != "completed":
                print("ci-is-green-on-this-commit: FAIL")
                print(f"  - run {rid} for HEAD is still {run.get('status')}.")
                print("    Wait for it rather than publishing beside it.")
                return 1
            print("ci-is-green-on-this-commit: FAIL")
            print(f"  - run {rid} is for HEAD, and {len(bad)} of its {len(jobs)} "
                  f"jobs did not succeed:")
            for n, c in bad[:12]:
                print(f"      {c or 'no conclusion'}\t{n}")
            print("    The run-level conclusion is not consulted here: a job")
            print("    marked continue-on-error is red inside a green run.")
            return 1

        # A matrix job is listed as `name (values)`.
        absent = [m for m in macs if not any(n == m or n.startswith(f"{m} (") for n, _ in jobs)]
        if absent:
            print("ci-is-green-on-this-commit: FAIL")
            print(f"  - run {rid} is for HEAD and has no job named {', '.join(absent)},")
            print("    which ci.yml runs on a Mac. A job that is not there did not pass.")
            return 1

        print(f"ci-is-green-on-this-commit: clean — run {rid} on {head[:12]}, "
              f"all {len(jobs)} jobs green, worktree clean")
        print(rid)
        return 0

    if partial:
        print("ci-is-green-on-this-commit: FAIL")
        for rid, names in partial:
            print(f"  - run {rid} is for HEAD and skipped {', '.join(names)}.")
        print("    A skipped job judged nothing, though the run says success. The macOS")
        print("    jobs run on develop, master, release/* and hotfix/*: push HEAD there.")
        return 1

    print("ci-is-green-on-this-commit: FAIL")
    print(f"  - {len(runs)} ci.yml run(s) exist for HEAD, all of them cancelled.")
    print("    A cancelled run judged nothing; re-run CI for HEAD.")
    return 1


if __name__ == "__main__":
    sys.exit(main())
