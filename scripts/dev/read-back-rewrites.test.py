#!/usr/bin/env python3
"""The device check's capitals field passes only on the settled answer.

`rewrites_check` (scripts/dev/lib/read-back-rewrites.sh, sourced through
read-back-checks.sh) driven against a stand-in `smix` written into a
temporary directory: the stand-in answers `fill` as told, and its tree
holds the field with the text the test chose. No device is asked.

Checked for both platforms: the settled answer with the field in capitals
passes both lines; a `verified: true` answer, or a `why` that does not say
the field settled, fails the check; a field that does not hold the
capitals fails the witness; the screen is opened the platform's way and
the app is ended afterwards.
"""

import os
import subprocess
import sys
import tempfile

SCRATCH = tempfile.TemporaryDirectory(prefix="smix-read-back-rewrites-test-")
HERE = os.path.dirname(os.path.abspath(__file__))
CHECKS = os.path.join(HERE, "lib", "read-back-checks.sh")
DEADLINE = os.path.join(HERE, "..", "lib", "deadline.sh")
SETTLED = ("the field reads back 15 characters that are not the 15 typed, and read the same at "
           "two looks in a row")

SMIX = r"""#!/usr/bin/env python3
import json, os, sys
a = sys.argv[1:]
open(os.environ["D"] + "/smix.asked", "a").write(" ".join(a) + "\n")
if a[0] == "tree":
    node = {"identifier": os.environ["FIELD"], "value": os.environ["HOLDS"], "bounds": {"x": 0, "y": 0, "w": 9, "h": 9}}
    print(json.dumps({"root": {"identifier": "", "children": [node]}}))
elif a[0] == "fill":
    print(os.environ["FILL"])
else:
    print(json.dumps({"ok": True, "verified": True, "why": None}))
"""


def drive(p: str, fill: str, holds: str) -> tuple[subprocess.CompletedProcess, list[str]]:
    d = tempfile.mkdtemp(dir=SCRATCH.name)
    with open(os.path.join(d, "smix"), "w") as f:
        f.write(SMIX)
    os.chmod(os.path.join(d, "smix"), 0o755)
    field = "fixture_rw_upper" if p == "AND" else "rw-upper"
    env = dict(os.environ, D=d, SMIX=os.path.join(d, "smix"), WORK=d, FIELD=field, FILL=fill, HOLDS=holds)
    env.pop("SMIX_E2E_EVIDENCE", None)
    # launch_fresh is read-back-ios.sh's; the stand-in here asks the same two commands
    script = (f'set -uo pipefail\nsource "{DEADLINE}"\nsource "$1"\n: >"$WORK/verbs"\n'
              'DEV=dev-1 PORT=1 UDID=dev-1 AND_APPID=dev.smix.fixture IOS_APPID=jp.golia.smix.fixture\n'
              'launch_fresh() { ask "$1-TERMINATE" 90 sim terminate --device "$UDID" --app "$IOS_APPID"; '
              'shift; ask "IOS-REWRITE-OPEN" 120 sim launch --device "$UDID" --app "$IOS_APPID" "$@"; }\n'
              f'rewrites_check {p}\necho "FAILS=$FAILS PASSES=$PASSES"\n')
    out = subprocess.run(["bash", "-c", script, "drive", CHECKS], capture_output=True, text=True, env=env,
                         timeout=120)
    return out, open(os.path.join(d, "smix.asked")).read().splitlines()


def verdicts(out: subprocess.CompletedProcess) -> dict[str, str]:
    return {l.split()[1]: l.split()[2] for l in out.stdout.splitlines() if l.startswith("C11 ")}


def main() -> int:
    import json
    settled = json.dumps({"ok": True, "verified": False, "why": SETTLED})
    for p, field, opened, end in (("AND", "fixture_rw_upper", "tap id:fixture_open_rewriting", "sim terminate"),
                                  ("IOS", "rw-upper", "sim launch", "sim terminate")):
        out, asked = drive(p, settled, "READ BACK LOWER")
        assert verdicts(out) == {f"{p}-REWRITE": "PASS", f"{p}-REWRITE-WITNESS-TREE": "PASS"}, out.stdout
        fills = [c for c in asked if c.startswith("fill ")]
        assert fills == [f"fill id:{field} --text read back lower --device dev-1 --runner-port 1 --json"], asked
        assert any(c.startswith(opened) for c in asked[:asked.index(fills[0])]), asked
        assert asked[-1].startswith(end), asked

        # an answer that says the text is there, or a why of another kind, is a failure
        for wrong in ({"ok": True, "verified": True, "why": None},
                      {"ok": True, "verified": False, "why": "the field reads back 15 characters that are not "
                       "the 15 typed, after looking until the 3 s bound"}):
            out, _ = drive(p, json.dumps(wrong), "READ BACK LOWER")
            assert verdicts(out)[f"{p}-REWRITE"] == "FAIL", out.stdout
        # the field holds the lower-case text: the witness fails
        out, _ = drive(p, settled, "read back lower")
        assert verdicts(out) == {f"{p}-REWRITE": "PASS", f"{p}-REWRITE-WITNESS-TREE": "FAIL"}, out.stdout
    print("read-back-rewrites.test: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
