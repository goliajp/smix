#!/usr/bin/env python3
"""smix-shell.dex is checked in built; its source's digest is recorded beside it.

smix-adb embeds the dex and runs it on emulators, so an edit to
SmixShell.java that was not followed by scripts/dev/build-shell-dex.sh
would ship the old behaviour under the new source. The build writes the
digest of the source it compiled; this compares it with the source now.

    the-shell-dex-is-built-from-its-source.py [--write] [--root DIR]

Exit: 0 current, 1 not (naming why).
"""

import argparse
import hashlib
import os
import sys

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--write", action="store_true")
    ap.add_argument("--root", default=REPO)
    a = ap.parse_args()
    shell = os.path.join(a.root, "crates", "smix-adb", "shell")
    src = os.path.join(shell, "SmixShell.java")
    dex = os.path.join(shell, "smix-shell.dex")
    stamp = dex + ".source.sha256"
    with open(src, "rb") as fh:
        digest = hashlib.sha256(fh.read()).hexdigest()
    if a.write:
        with open(stamp, "w", encoding="utf-8") as fh:
            fh.write(digest + "\n")
        print(f"shell-dex: recorded {digest[:12]} for {os.path.relpath(src, a.root)}")
        return 0
    problems = []
    if not os.path.isfile(dex) or os.path.getsize(dex) == 0:
        problems.append(f"{os.path.relpath(dex, a.root)} is missing or empty")
    if not os.path.isfile(stamp):
        problems.append(f"{os.path.relpath(stamp, a.root)} is missing")
    else:
        with open(stamp, encoding="utf-8") as fh:
            built = fh.read().strip()
        if built != digest:
            problems.append(
                f"SmixShell.java is {digest[:12]} but the dex was built from {built[:12]}: "
                "run scripts/dev/build-shell-dex.sh"
            )
    for p in problems:
        print(f"shell-dex: RED {p}")
    if problems:
        return 1
    print(f"shell-dex: GREEN the dex is built from SmixShell.java ({digest[:12]})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
