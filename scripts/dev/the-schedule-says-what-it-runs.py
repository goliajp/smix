#!/usr/bin/env python3
"""CI runs for a push to develop and when somebody starts it, and at no other time.

A scheduled run goes red with nobody there: six of the last thirteen did,
none for a change made that day. A run per branch pushed spent most of its
reds on work in progress. What is held:

* ci.yml is started by a push to develop and by hand, and by nothing else.
  A tag is something else: it names a commit already judged;
* no job of it asks which of the two it was, nor for a branch. A release
  whose commit is not a push to develop is judged by a run started by hand,
  and a job left out of that run would be missed there;
* no other workflow has a schedule.

    python3 scripts/dev/the-schedule-says-what-it-runs.py [repo-root]
"""

import os
import re
import sys

from _ci_jobs import jobs_in

ROOT = (
    sys.argv[1]
    if len(sys.argv) > 1
    else os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
)
WORKFLOWS = os.path.join(ROOT, ".github", "workflows")
BRANCH = "develop"
ASKS = re.compile(r"github\.(event_name|event\b|ref|ref_name|ref_type|head_ref|base_ref)")


def events_in(text: str) -> dict[str, list[str]] | None:
    """Each event of `on:` with the lines under it; None when it is not a block."""
    found: dict[str, list[str]] = {}
    lines = [ln for ln in text.splitlines() if ln.strip() and not ln.lstrip().startswith("#")]
    at = next((i for i, ln in enumerate(lines) if ln.rstrip() == "on:"), None)
    if at is None:
        return None
    for line in lines[at + 1:]:
        if not line.startswith("  "):
            break
        if m := re.match(r"^  ([a-z_]+):\s*(?:#.*)?$", line):
            under = found.setdefault(m.group(1), [])
        elif line.startswith("    ") and found:
            under.append(line)
        else:
            return None
    return found or None


def judge_push(under: list[str]) -> list[str]:
    if not under:
        return ["a push to every branch and tag starts it"]
    problems = []
    for line in under:
        m = re.match(r"^    ([a-z-]+):\s*(?:\[(.*)\])?\s*$", line)
        if not m or m.group(2) is None:
            return [f"cannot read `{line.strip()}` of `push`; name the branch as [{BRANCH}]"]
        said = [b.strip().strip("\"'") for b in m.group(2).split(",")]
        if m.group(1) != "branches":
            problems.append(f"`push` also has `{m.group(1)}`")
        elif said != [BRANCH]:
            problems.append(f"a push to `{', '.join(said)}` starts it, and only one to `{BRANCH}` may")
    return problems


def judge(text: str) -> list[str]:
    events = events_in(text)
    if events is None:
        return ["cannot read what starts ci.yml — `on:` is not a block of events"]
    problems = [f"`{e}` starts it, and only a push to {BRANCH} or a person may"
                for e in events if e not in ("push", "workflow_dispatch")]
    if "push" in events:
        problems += judge_push(events["push"])
    else:
        problems.append("no push starts it, so nothing judges develop")
    if "workflow_dispatch" not in events:
        problems.append("it cannot be started by hand, so a release branch gets no run")
    jobs = jobs_in(text)
    if not jobs:
        problems.append("no job read from the workflow — this is reading air, not a pass")
    for job, body in jobs.items():
        for line in body:
            m = re.match(r"^    if:\s*(.+)$", line)
            if m and ASKS.search(m.group(1)):
                problems.append(f"`{job}` runs only if {m.group(1)}, so one of the two runs has no such job")
    return problems


def main() -> int:
    problems = []
    names = sorted(os.listdir(WORKFLOWS)) if os.path.isdir(WORKFLOWS) else []
    if "ci.yml" not in names:
        problems.append("there is no .github/workflows/ci.yml to read")
    for name in names:
        if not name.endswith((".yml", ".yaml")):
            continue
        with open(os.path.join(WORKFLOWS, name), encoding="utf-8") as fh:
            text = fh.read()
        if name == "ci.yml":
            problems += judge(text)
        elif re.search(r"^\s+schedule:", text, re.M):
            problems.append(f"{name} runs on a `schedule`")
    if problems:
        print("the-schedule-says-what-it-runs: FAIL")
        for p in problems:
            print(f"  - {p}")
        return 1
    print(f"the-schedule-says-what-it-runs: clean — CI runs for a push to {BRANCH} and when started by hand")
    return 0


if __name__ == "__main__":
    sys.exit(main())
