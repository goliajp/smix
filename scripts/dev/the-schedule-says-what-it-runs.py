#!/usr/bin/env python3
"""The comment on ci.yml's schedule says what the scheduled run runs.

For a long time it said the nightly run went through the full stress
corpus, and no step in the workflow ever ran it. Two things are held
against the jobs:

* the jobs the comment names on a line `Not run on the schedule: a, b.`
  are exactly the jobs whose job-level `if:` leaves out the schedule
  event — both ways, so neither side can drift alone;
* every `scripts/...` path and `--tier <x>` the comment names, and every
  phrase in CLAIMS, appears in some step's `run:`.

    python3 scripts/dev/the-schedule-says-what-it-runs.py [ci.yml]
"""

import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
# phrases that promise a command without naming it
CLAIMS = {"runs the full corpus": "--tier all"}
SKIPPED = re.compile(r"not run on the schedule:\s*(.+?)\.?\s*$", re.I)
LEAVES_OUT = re.compile(r"github\.event_name\s*(?:!=\s*['\"]schedule|==\s*['\"]workflow_dispatch)['\"]")


def parse(text):
    lines = text.splitlines()
    comment, jobs, runs = [], {}, []
    in_schedule = in_jobs = False
    job = None
    for i, line in enumerate(lines):
        if re.match(r"^  schedule:\s*$", line):
            in_schedule = True
            continue
        if in_schedule:
            s = line.strip()
            if s.startswith("#"):
                comment.append(s.lstrip("#").strip())
                continue
            in_schedule = False
        if re.match(r"^jobs:\s*$", line):
            in_jobs = True
            continue
        if not in_jobs:
            continue
        m = re.match(r"^  ([A-Za-z0-9_-]+):\s*$", line)
        if m:
            job = m.group(1)
            jobs[job] = ""
            continue
        m = re.match(r"^    if:\s*(.+)$", line)
        if m and job:
            jobs[job] = m.group(1)
        m = re.match(r"^(\s*)(?:- )?run:\s*(.*)$", line)
        if m:
            indent = len(m.group(1))
            body = [m.group(2)]
            if m.group(2).strip() in ("|", ">", "|-", ">-"):
                for nxt in lines[i + 1:]:
                    if nxt.strip() and len(nxt) - len(nxt.lstrip()) <= indent:
                        break
                    body.append(nxt)
            runs.append("\n".join(body))
    return comment, jobs, runs


def judge(text):
    comment, jobs, runs = parse(text)
    if not jobs:
        return ["no job read from the workflow — this is reading air, not a pass"]
    if not comment:
        return ["the schedule carries no comment — say what the scheduled run runs"]
    problems = []
    said = set()
    for line in comment:
        m = SKIPPED.search(line)
        if m:
            said |= {n.strip() for n in re.split(r",|\s+and\s+", m.group(1)) if n.strip()}
    skipping = {j for j, cond in jobs.items() if LEAVES_OUT.search(cond)}
    for j in sorted(said - set(jobs)):
        problems.append(f"the comment says `{j}` is not run on the schedule, and there is no such job")
    for j in sorted((said & set(jobs)) - skipping):
        problems.append(f"the comment says `{j}` is not run on the schedule, and its `if:` "
                        f"does not leave the schedule out")
    for j in sorted(skipping - said):
        problems.append(f"`{j}` leaves the schedule out in its `if:`, and the comment does "
                        f"not say so")
    whole = " ".join(comment)
    run_text = "\n".join(runs)
    wanted = re.findall(r"scripts/[\w./-]+[\w]", whole) + re.findall(r"--tier \S+?(?=[\s.,;)]|$)", whole)
    wanted += [cmd for phrase, cmd in CLAIMS.items() if phrase in whole]
    for w in wanted:
        if w not in run_text:
            problems.append(f"the comment promises `{w}` and no step's `run:` has it")
    return problems


def main():
    path = sys.argv[1] if len(sys.argv) > 1 else os.path.join(ROOT, ".github", "workflows", "ci.yml")
    problems = judge(open(path, encoding="utf-8").read())
    if problems:
        print("the-schedule-says-what-it-runs: FAIL")
        for p in problems:
            print(f"  - {p}")
        return 1
    print("the-schedule-says-what-it-runs: clean — the schedule comment and the jobs agree")
    return 0


if __name__ == "__main__":
    sys.exit(main())
