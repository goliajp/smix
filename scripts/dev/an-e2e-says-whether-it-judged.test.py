#!/usr/bin/env python3
"""The scan above can go red, and for the reasons it claims.

Five cases: the two defects it exists for, the shape that is fine, a
subject it cannot find, and two defects at once. Which binary a script
drives is `a-script-drives-this-tree.test.py`'s now.
"""

import os
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
GATE = os.path.join(ROOT, "scripts", "dev", "an-e2e-says-whether-it-judged.py")

GOOD = """#!/usr/bin/env bash
set -euo pipefail
source "$ROOT/scripts/lib/e2e-binary.sh"
cannot_judge() { printf 'no emulator: %s\\n' "$*" >&2; exit 2; }
fail() { printf 'FAIL: %s\\n' "$*" >&2; exit 1; }
command -v adb >/dev/null || cannot_judge "no adb"
"$SMIX" tap --device "$SERIAL" id:ok || fail "the tap did not land"
echo PASS
"""

SKIPS_WITH_ZERO = GOOD.replace("exit 2; }", "exit 0; }")
# The defect I wrote into three scripts while converting them: the call
# without the definition. It only fires on the path nothing exercises.
CALLS_UNDEFINED = GOOD.replace(
    'cannot_judge() { printf \'no emulator: %s\\n\' "$*" >&2; exit 2; }\n', ""
)

# The picker exits 2 when there is no emulator to drive; `|| exit 1` turns
# that into a failure.
PICKS_AND_FAILS = GOOD.replace(
    "echo PASS\n",
    'SERIAL="$(bash "$ROOT/scripts/dev/pick-dev-emulator.sh")" || exit 1\necho PASS\n',
)
PICKS_AND_PASSES_ON = GOOD.replace(
    "echo PASS\n",
    'SERIAL="$(bash "$ROOT/scripts/dev/pick-dev-emulator.sh")" || exit $?\necho PASS\n',
)


def run(files, expect_rc, expect_in, label):
    """Build a git tree with a scripts/dev of our own and judge it."""
    fails = []
    with tempfile.TemporaryDirectory() as tmp:
        dev = os.path.join(tmp, "scripts", "dev")
        os.makedirs(dev)
        for name, body in files.items():
            os.makedirs(os.path.dirname(os.path.join(dev, name)), exist_ok=True)
            with open(os.path.join(dev, name), "w") as fh:
                fh.write(body)
        subprocess.run(["git", "init", "-q", tmp], check=True)
        subprocess.run(["git", "-C", tmp, "add", "-A"], check=True)
        r = subprocess.run(
            [sys.executable, GATE, tmp], capture_output=True, text=True
        )
    if r.returncode != expect_rc:
        fails.append(f"{label}: exit {r.returncode}, wanted {expect_rc}")
    if expect_in not in r.stdout:
        fails.append(f"{label}: output lacks {expect_in!r}\n{r.stdout}")
    return fails


def main():
    fails = []
    fails += run({"a-e2e.sh": GOOD}, 0, "clean", "a script that answers 0/1/2")
    fails += run(
        {"a-e2e.sh": SKIPS_WITH_ZERO},
        1,
        "exits 0",
        "the defect: a skip that reads like a pass",
    )
    fails += run(
        {"a-e2e.sh": CALLS_UNDEFINED},
        1,
        "and does not define it",
        "the defect: standing aside through a function that is not there",
    )
    fails += run(
        {"a-e2e.sh": PICKS_AND_FAILS},
        1,
        "a-e2e.sh:8: `|| exit 1` after pick-dev-emulator.sh",
        "the picker's exit 2 turned into a failure",
    )
    fails += run(
        {"a-e2e.sh": PICKS_AND_PASSES_ON}, 0, "clean", "the picker's exit code passed on"
    )

    # The scan's own failure modes.
    fails += run({}, 1, "reading air", "a directory with no e2e script in it")
    # The second reader: git's list of e2e scripts. One the glob cannot
    # see is one this scan never judged.
    fails += run(
        {"a-e2e.sh": GOOD, "sub/x-e2e.sh": SKIPS_WITH_ZERO},
        1,
        "scripts/dev/sub/x-e2e.sh is tracked and this scan did not read it",
        "an e2e script the glob does not reach",
    )
    fails += run(
        {"a-e2e.sh": SKIPS_WITH_ZERO, "b-e2e.sh": CALLS_UNDEFINED},
        1,
        "b-e2e.sh",
        "both defects are named, not just the first",
    )

    if fails:
        print("an-e2e-says-whether-it-judged.test: FAIL")
        for f in fails:
            print(f"  - {f}")
        return 1
    print(
        "an-e2e-says-whether-it-judged.test: a skip that exits 0, a call to "
        "an undefined excuse, a picker exit swallowed, a lost subject, and "
        "two defects at once are each judged as they should be"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
