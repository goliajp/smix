#!/usr/bin/env python3
"""No run asks for a hosted Mac unless whoever starts it says so.

GitHub has too few of them: 59 of the 72 macOS jobs that got no machine
over sixty runs were given up by GitHub itself, "not acquired by Runner of
type hosted even after multiple attempts". A gate that waits for one waits
on luck. Four things are held:

* every job that names a macOS image runs when the workflow is started by
  hand with `hosted_macs` ticked, which it is not by itself: a release
  branch is started by hand too, and a Mac that never comes can end as a
  failure there;
* there are at most three, each without a matrix;
* `macos-side` needs exactly those jobs, so one that is skipped is named;
* no other workflow asks for a Mac.

    python3 scripts/dev/hosted-macs-are-few.py [repo-root]
"""

import os
import re
import sys

from _ci_jobs import jobs_in, mac_jobs, mac_lines

ROOT = (
    sys.argv[1]
    if len(sys.argv) > 1
    else os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
)
WORKFLOWS = os.path.join(ROOT, ".github", "workflows")
MOST = 3
NAMER = "macos-side"
WHEN = "inputs.hosted_macs"
INPUT = re.compile(r"^      hosted_macs:\n(?:        .*\n)*", re.M)


def judge(text: str) -> list[str]:
    jobs = jobs_in(text)
    macs = mac_jobs(text)
    if not macs:
        return ["no job names a macOS image — the Mac side is judged nowhere, or this is reading air"]
    problems = []
    read = sum(len(mac_lines(jobs[j])) for j in macs)
    there = len(mac_lines(text.splitlines()))
    if read != there:
        problems.append(f"{there} line(s) name a macOS image and {read} of them are inside a job this reads")
    if len(macs) > MOST:
        problems.append(f"{len(macs)} jobs ask for a hosted Mac ({', '.join(macs)}), at most {MOST} may")
    for j in macs:
        if any(re.match(r"^\s+matrix:", ln) for ln in jobs[j]):
            problems.append(f"`{j}` has a matrix, so it asks for more Macs than the one counted here")
        said = [m.group(1).strip() for ln in jobs[j] if (m := re.match(r"^    if:\s*(.+)$", ln))]
        if said != [WHEN]:
            problems.append(f"`{j}` asks for a hosted Mac when nobody asked for one: its `if:` is "
                            f"{said[0] if said else 'missing'}, expected {WHEN}")
    asked = INPUT.search(text)
    said = asked.group(0).splitlines() if asked else []
    if not {"        type: boolean", "        default: false"} <= set(said):
        problems.append("`hosted_macs` is not a yes-or-no input that starts as no")
    needs = [m.group(1) for ln in jobs.get(NAMER, []) if (m := re.match(r"^    needs:\s*\[(.*)\]\s*$", ln))]
    named = {n.strip() for n in needs[0].split(",")} if needs else set()
    if named != set(macs):
        problems.append(
            f"`{NAMER}` names {', '.join(sorted(named)) or 'no job'} and the macOS jobs are "
            f"{', '.join(sorted(macs))}; one it leaves out is skipped without a word"
        )
    return problems


def main() -> int:
    problems = []
    seen = False
    for name in sorted(os.listdir(WORKFLOWS)) if os.path.isdir(WORKFLOWS) else []:
        if not name.endswith((".yml", ".yaml")):
            continue
        with open(os.path.join(WORKFLOWS, name), encoding="utf-8") as fh:
            text = fh.read()
        if name == "ci.yml":
            seen = True
            problems += judge(text)
        elif mac_lines(text.splitlines()):
            problems.append(f"{name} asks for a hosted Mac; only ci.yml may")
    if not seen:
        problems.append("there is no .github/workflows/ci.yml to read")
    if problems:
        print("hosted-macs-are-few: FAIL")
        for p in problems:
            print(f"  - {p}")
        return 1
    print(f"hosted-macs-are-few: clean — {len(mac_jobs(text_of_ci()))} jobs ask for a hosted Mac, "
          "only when whoever starts the run asks")
    return 0


def text_of_ci() -> str:
    with open(os.path.join(WORKFLOWS, "ci.yml"), encoding="utf-8") as fh:
        return fh.read()


if __name__ == "__main__":
    sys.exit(main())
