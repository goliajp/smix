#!/usr/bin/env python3
"""wiremock is on its way out of the tests: its counts may only go down.

Three counts over the tracked files under `crates/`, each held to the
ceiling written below:

* LINES — lines in `.rs` files that name `wiremock`;
* MANIFESTS — `Cargo.toml` files that declare a wiremock dependency;
* SERVERS — `MockServer::start` calls in `.rs` files.

A count above its ceiling is new mocking and is red. A count below it is
red too, until the ceiling here is lowered to match: a ceiling that stays
high after the tree shrank would let the mocking grow back unnoticed.

    python3 scripts/dev/wiremock-only-shrinks.py
"""

import os
import re
import subprocess
import sys

LINES = 52
MANIFESTS = 5
SERVERS = 108

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
DECLARES = re.compile(r"^\s*(?:wiremock\s*[=.]|\[(?:dev-|build-)?dependencies\.wiremock\])", re.M)


def tracked(pattern):
    out = subprocess.run(["git", "ls-files", pattern], cwd=ROOT, capture_output=True,
                         text=True, check=True).stdout
    return [f for f in out.splitlines() if f]


def read(rel):
    with open(os.path.join(ROOT, rel), encoding="utf-8") as f:
        return f.read()


def main():
    sources = tracked("crates/*.rs")
    if not sources:
        print("wiremock-only-shrinks: no .rs file under crates/ — this is reading air, not a pass")
        return 1
    texts = [read(f) for f in sources]
    counts = {
        "LINES": sum(1 for t in texts for line in t.splitlines() if "wiremock" in line),
        "MANIFESTS": sum(1 for f in tracked("crates/*Cargo.toml") if DECLARES.search(read(f))),
        "SERVERS": sum(t.count("MockServer::start") for t in texts),
    }
    ceilings = {"LINES": LINES, "MANIFESTS": MANIFESTS, "SERVERS": SERVERS}
    problems = []
    for name, n in counts.items():
        if n > ceilings[name]:
            problems.append(f"{name} grew: {n}, ceiling {ceilings[name]} — no new wiremock; "
                            f"test against the real runner or a fixture instead")
        elif n < ceilings[name]:
            problems.append(f"{name} is {n}, below its ceiling of {ceilings[name]} — lower "
                            f"`{name} = {ceilings[name]}` to {n} in this file")
    if problems:
        print("wiremock-only-shrinks: FAIL")
        for p in problems:
            print(f"  - {p}")
        return 1
    print(f"wiremock-only-shrinks: clean — {counts['LINES']} lines, {counts['MANIFESTS']} "
          f"manifests, {counts['SERVERS']} servers, each at its ceiling")
    return 0


if __name__ == "__main__":
    sys.exit(main())
