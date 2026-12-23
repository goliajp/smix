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
2. every job of ci.yml that needs no Mac is in it and concluded `success`
   — read per job, never from the run;
3. the macOS side is proved by the manifest scripts/release/mac-side.py
   wrote for HEAD: every step ci.yml gives a Mac at 0, every file as built.
   GitHub has too few Macs to wait for one, so those jobs run there only
   when whoever starts the run asks for them. One not asked for is
   skipped, one that got no machine is cancelled, and neither says
   anything; one that failed is a red, whatever the manifest says;
4. the worktree is clean.

A push to develop starts a run by itself. A commit on any other branch, as
a release branch, has none until somebody starts one there, and this says
how. Every run for HEAD is read, so a red one is not hidden by a green one.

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

from _ci_jobs import jobs_in, mac_jobs

sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "release"))
import mac_side_manifest  # noqa: E402

REPO = "goliajp/smix"
# what a macOS job came to in the runs that were read, the first that holds of
# any of them; every other word is a red above
SAID_OF_A_MAC = {"success": "green too", "cancelled": "asked for and cancelled", "skipped": "not asked for"}


def sh(*args, cwd=None):
    p = subprocess.run(args, capture_output=True, text=True, cwd=cwd)
    return p.returncode, p.stdout.strip(), p.stderr.strip()


def came_to(on_macs):
    words = {n: next((w for c, w in SAID_OF_A_MAC.items() if c in seen), "still going") for n, seen in on_macs.items()}
    return [(w, [n for n in words if words[n] == w]) for w in dict.fromkeys(words.values())]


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
        print("    A push to develop starts one. On any other branch push HEAD, then:")
        print("      gh workflow run ci.yml --ref <the branch HEAD is on>")
        print("    The ship downloads the Linux .node addon and CLI binaries from")
        print("    that run's artifacts, so there is nothing to publish until then.")
        return 1

    with open(os.path.join(root, ".github", "workflows", "ci.yml"), encoding="utf-8") as fh:
        workflow = fh.read()
    macs = mac_jobs(workflow)
    others = [j for j in jobs_in(workflow) if j not in macs]
    if not macs:
        print("ci-is-green-on-this-commit: CANNOT RUN")
        print("  - no job of ci.yml names a macOS image, so this cannot tell whether")
        print("    the macOS side ran.")
        return 2

    # Per job, never the run. A run carrying a continue-on-error job is
    # green at the run level with that job red inside it.
    #
    # A cancelled run is set aside once its jobs are read: it says nothing
    # about the code unless a job of it failed first. GitHub can start two
    # push runs for one commit and the concurrency group cancels one.
    green = []
    on_macs: dict[str, set[str]] = {}
    for run in runs:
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
        if not jobs and run.get("conclusion") == "cancelled":
            continue
        if not jobs:
            print("ci-is-green-on-this-commit: FAIL")
            print(f"  - run {rid} reports no jobs at all. A run with nothing in")
            print("    it agrees with everything; refusing rather than reading")
            print("    its run-level conclusion.")
            return 1

        def is_job(name, job):
            # a matrix job is listed as `name (values)`
            return name == job or name.startswith(f"{job} (")

        on_mac = [(n, c) for n, c in jobs if any(is_job(n, m) for m in macs)]
        for n, c in on_mac:
            on_macs.setdefault(n, set()).add(c)
        if run.get("conclusion") == "cancelled" and all(
                c in ("success", "skipped", "cancelled", "") for _, c in jobs):
            continue
        bad = [(n, c) for n, c in jobs if c != "success"
               and not ((n, c) in on_mac and c in ("skipped", "cancelled"))]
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

        absent = [o for o in others if not any(is_job(n, o) for n, _ in jobs)]
        if absent:
            print("ci-is-green-on-this-commit: FAIL")
            print(f"  - run {rid} is for HEAD and has no job named {', '.join(absent)},")
            print("    which ci.yml has. A job that is not there did not pass.")
            return 1
        green.append((rid, len(jobs) - len(on_mac)))

    if green:
        problems = mac_side_manifest.check(root, head)
        if problems:
            print("ci-is-green-on-this-commit: FAIL")
            print("  - the macOS side of HEAD is not proved:")
            for p in problems[:12]:
                print(f"      {p}")
            return 1
        rid, n = green[0]
        print(f"ci-is-green-on-this-commit: clean — run {rid} on {head[:12]}, "
              f"all {n} jobs that need no Mac green, worktree clean")
        print("the macOS side: proved on a Mac of our own; on GitHub "
              + "; ".join(f"{', '.join(names)} {word}" for word, names in came_to(on_macs)))
        print(rid)
        return 0

    print("ci-is-green-on-this-commit: FAIL")
    print(f"  - {len(runs)} ci.yml run(s) exist for HEAD, all of them cancelled.")
    print("    A cancelled run judged nothing; re-run CI for HEAD.")
    return 1


if __name__ == "__main__":
    sys.exit(main())
