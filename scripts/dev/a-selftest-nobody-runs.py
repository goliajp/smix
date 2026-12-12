#!/usr/bin/env python3
"""Every gate self-test is invoked by something.

A `*.test.py` beside a gate exists to prove the gate can still go red:
it mutates the gate's input and demands a sentence back. That proof is
worth exactly as much as the last time it ran.

This repository has been here before with other things — fifteen fuzz
targets with nothing running them, a hygiene scan named only in two
comments — and it happened again the same day this file was written: a
gate written that morning, mutation-swept by hand once, and wired
nowhere. Its five mutations had been true for an hour and would have
gone on reading as true forever.

A self-test nobody runs is a claim about the past.

It happened again in a shape this file could not see: `scripts/release/
device-e2e-tier.sh --selftest`, six cases proving the tier can still
report NOTHING DRIVEN, invoked by nothing — and the tier itself invoked
by nothing either. This file only looked for `*.test.py`, so a self-test
written as a flag on a shell script was outside what it judged. Both
shapes are read now.

Usage:
  scripts/dev/a-selftest-nobody-runs.py [repo-root]
"""

import os
import re
import sys

from _shell_lines import release_text

ROOT = (
    sys.argv[1]
    if len(sys.argv) > 1
    else os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
)
DEV = os.path.join("scripts", "dev")

# Where a self-test may be invoked from. Three, for the reason
# workflow-scan gives about gates: preflight is the local habit, CI is
# the branch, the ship is the release.
CALLERS = [
    os.path.join("scripts", "dev", "preflight.sh"),
    os.path.join(".github", "workflows", "ci.yml"),
    os.path.join("scripts", "release", "ship.sh"),
]

# Self-tests driven by something other than a named call — each with
# the reason, because silence must not be how one becomes exempt.
#
# Empty, and checked for still being warranted below. An exemption list
# is the hatch that becomes a hiding place: whoever adds an entry has a
# reason that day, and nobody reads it again. So an entry naming a file
# that no longer exists is itself a failure — the exemption outlived
# its subject and would go on excusing a name that means nothing.
DRIVEN_ELSEWHERE: dict[str, str] = {}

MIN_SELFTESTS = 10

# Gates and self-tests that must run in CI itself: preflight and the ship
# alone do not count, because neither runs on every push. Each name has
# to appear in a step's `run:` in ci.yml; the dependency audit is an
# action, so it has to appear in a `uses:`.
CI_REQUIRED = {
    "three-readers-agree.test.py": "run",
    # a standalone selftest script this scan does not discover on its own
    "simctl-list-answers-in-time.selftest.sh": "run",
    "plugin-structure.test.py": "run",
    "plugin-capability-parity.test.py": "run",
    "discard-ledger.py": "run",
    "discard-ledger.py --self-test": "run",
    "sizes-only-shrink.py": "run",
    "sizes-only-shrink.test.py": "run",
    "wiremock-only-shrinks.py": "run",
    "wiremock-only-shrinks.test.py": "run",
    "hygiene-scan.test.py": "run",
    "the-schedule-says-what-it-runs.py": "run",
    "the-schedule-says-what-it-runs.test.py": "run",
    "fact-scan.test.py": "run",
    "teardown-restores-scan.test.py": "run",
    "perf-gate-release.sh --selftest": "run",
    "perf-baseline-on-temp-devices.sh --selftest": "run",
    "cargo-deny-action": "uses",
}

# Shell scripts carrying their own self-test as a flag, rather than as a
# `*.test.py` beside them. Same claim, same expiry, different spelling.
SELFTEST_FLAG = re.compile(r'(?:=\s*"--selftest"|^\s*--selftest\))', re.M)
# `scripts/lib` too: the shared helpers there are sourced by every gate,
# and one that answers `--selftest` with nothing calling it was invisible
# to this scan until `deadline.sh` arrived (2026-09-24).
SELFTEST_DIRS = [
    os.path.join("scripts", "dev"),
    os.path.join("scripts", "release"),
    os.path.join("scripts", "lib"),
]
MIN_FLAG_SELFTESTS = 2


def callers_text(root: str) -> str:
    out = []
    for rel in CALLERS:
        path = os.path.join(root, rel)
        if os.path.isfile(path):
            if rel == "scripts/release/ship.sh":
                out.append(release_text(path))
            else:
                out.append(open(path, encoding="utf-8").read())
    # Plus any e2e script, which may drive a self-test as a step.
    dev = os.path.join(root, DEV)
    for name in sorted(os.listdir(dev)):
        if name.endswith(".sh"):
            out.append(open(os.path.join(dev, name), encoding="utf-8").read())
    return "\n".join(out)


def ci_steps(root: str) -> dict[str, str]:
    """The text of every `run:` and every `uses:` in ci.yml, by kind."""
    path = os.path.join(root, ".github", "workflows", "ci.yml")
    lines = open(path, encoding="utf-8").read().splitlines() if os.path.isfile(path) else []
    found = {"run": [], "uses": []}
    for i, line in enumerate(lines):
        m = re.match(r"^(\s*)(?:- )?(run|uses):\s*(.*)$", line)
        if not m:
            continue
        found[m.group(2)].append(m.group(3))
        if m.group(2) == "run" and m.group(3).strip() in ("|", ">", "|-", ">-"):
            for nxt in lines[i + 1:]:
                if nxt.strip() and len(nxt) - len(nxt.lstrip()) <= len(m.group(1)):
                    break
                found["run"].append(nxt)
    return {k: "\n".join(v) for k, v in found.items()}


def main() -> int:
    dev = os.path.join(ROOT, DEV)
    if not os.path.isdir(dev):
        print("a-selftest-nobody-runs: CANNOT RUN")
        print(f"  - {DEV} is not in this tree")
        return 2

    text = callers_text(ROOT)
    selftests = sorted(n for n in os.listdir(dev) if n.endswith(".test.py"))
    problems: list[str] = []

    for name in selftests:
        stem = name[: -len(".py")]  # e.g. all-gates.test
        if stem in text or name in text:
            continue
        if name in DRIVEN_ELSEWHERE:
            continue
        problems.append(
            f"{DEV}/{name} is invoked by nothing. It exists to prove its gate can "
            f"still go red, and that proof is worth what it was worth the last time "
            f"it ran — which, wired nowhere, is the day somebody ran it by hand."
        )

    # The other spelling: a shell script whose self-test is a flag.
    flag_selftests = []
    for rel in SELFTEST_DIRS:
        d = os.path.join(ROOT, rel)
        if not os.path.isdir(d):
            continue
        for name in sorted(os.listdir(d)):
            if not name.endswith(".sh"):
                continue
            body = open(os.path.join(d, name), encoding="utf-8").read()
            if not SELFTEST_FLAG.search(body):
                continue
            flag_selftests.append(os.path.join(rel, name))
            if f"{name} --selftest" not in text:
                problems.append(
                    f"{rel}/{name} answers `--selftest` and nothing calls it with "
                    f"that flag. A proof that the script can still go red is worth "
                    f"what it was worth the last time somebody typed it."
                )
    if len(flag_selftests) < MIN_FLAG_SELFTESTS:
        problems.append(
            f"only {len(flag_selftests)} shell self-tests found, fewer than the "
            f"{MIN_FLAG_SELFTESTS} this repository has — this half has stopped "
            f"finding its subject, which reads exactly like finding it clean."
        )

    steps = ci_steps(ROOT)
    for name, kind in CI_REQUIRED.items():
        if not re.search(rf"(?<![\w-]){re.escape(name)}(?![\w.-])", steps[kind]):
            problems.append(
                f"{name} must run in CI: ci.yml has no `{kind}:` that calls it. "
                f"preflight and the ship do not run on every push."
            )

    # The exemptions, checked against reality. An entry for a file that
    # is gone excuses nothing and hides that it excuses nothing.
    for name, reason in DRIVEN_ELSEWHERE.items():
        if not os.path.isfile(os.path.join(dev, name)):
            problems.append(
                f"{DEV}/{name} is exempt (\"{reason}\") and does not exist. An "
                f"exemption that outlived its subject reads as a considered "
                f"decision and is a leftover."
            )
        elif not reason.strip():
            problems.append(
                f"{DEV}/{name} is exempt with no reason given. An exemption "
                f"nobody can read is indistinguishable from an oversight."
            )

    if len(selftests) < MIN_SELFTESTS:
        problems.append(
            f"only {len(selftests)} self-test(s) found in {DEV}. Below "
            f"{MIN_SELFTESTS} this is not reading the directory, and finding none "
            f"to complain about is not the same as there being none."
        )

    if problems:
        print("a-selftest-nobody-runs: FAIL")
        for p in problems:
            print(f"  - {p}")
        return 1

    print(
        f"a-selftest-nobody-runs: clean — {len(selftests)} self-test(s), each "
        f"invoked by preflight, CI, the ship, or a named e2e"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
