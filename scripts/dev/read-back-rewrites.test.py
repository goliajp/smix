#!/usr/bin/env python3
"""Drive the capitals field check against a stand-in for both platforms."""

import json
import os
import subprocess
import sys
import tempfile

SCRATCH = tempfile.TemporaryDirectory(prefix="smix-read-back-rewrites-test-")
HERE = os.path.dirname(os.path.abspath(__file__))
CHECKS = os.path.join(HERE, "lib", "read-back-checks.sh")
DEADLINE = os.path.join(HERE, "..", "lib", "deadline.sh")

SMIX = r"""#!/usr/bin/env python3
import json, os, sys
from pathlib import Path

args = sys.argv[1:]
work = Path(os.environ["WORK"])
with (work / "smix.asked").open("a") as log:
    print(json.dumps(args), file=log)
if args[0] == "tree":
    value = (work / "field").read_text()
    if os.environ["MODE"] == "wrong-tree":
        value = value.lower()
    node = {"identifier": os.environ["FIELD"], "value": value, "bounds": {"x": 0, "y": 0, "w": 9, "h": 9}}
    print(json.dumps({"root": {"identifier": "", "children": [node]}}))
elif args[0] == "fill":
    typed = args[args.index("--text") + 1]
    before = len((work / "field").read_text())
    (work / "field").write_text(typed.upper())
    if os.environ["MODE"] == "old":
        print(json.dumps({"ok": True, "verified": False,
                          "why": "the field reads back 15 characters that are not the 15 typed, "
                                 "and read the same at two looks in a row"}))
    elif "--reads" in args and args[args.index("--reads") + 1] == typed.upper():
        print(json.dumps({"ok": True, "verified": True, "readOutcome": "matched"}))
    else:
        print(json.dumps({"ok": False, "code": "ASSERTION_FAILED", "readOutcome": "differs",
                          "cause": "app", "read": typed.upper(), "before": {"chars": before}}))
        sys.exit(1)
else:
    if args[:2] == ["sim", "launch"] and os.environ["MODE"] != "stale-reset":
        (work / "field").write_text("")
    print(json.dumps({"ok": True, "verified": True, "why": None}))
"""


def drive(platform: str, mode: str) -> tuple[str, list[list[str]]]:
    directory = tempfile.mkdtemp(dir=SCRATCH.name)
    fake_smix = os.path.join(directory, "smix")
    with open(fake_smix, "w") as script_file:
        script_file.write(SMIX)
    os.chmod(fake_smix, 0o755)
    with open(os.path.join(directory, "field"), "w"):
        pass
    field = "fixture_rw_upper" if platform == "AND" else "rw-upper"
    env = dict(os.environ, SMIX=fake_smix, WORK=directory, FIELD=field, MODE=mode)
    env.pop("SMIX_E2E_EVIDENCE", None)
    # use the same two commands as the iOS gate's launch_fresh
    script = (f'set -uo pipefail\nsource "{DEADLINE}"\nsource "$1"\n: >"$WORK/verbs"\n'
              'DEV=dev-1 PORT=1 UDID=dev-1 AND_APPID=dev.smix.fixture IOS_APPID=jp.golia.smix.fixture\n'
              'launch_fresh() { ask "$1-TERMINATE" 90 sim terminate --device "$UDID" --app "$IOS_APPID"; '
              'tag="$1"; shift; ask "$tag" 120 sim launch --device "$UDID" --app "$IOS_APPID" "$@"; }\n'
              f'rewrites_check {platform}\necho "FAILS=$FAILS PASSES=$PASSES"\n')
    out = subprocess.run(["bash", "-c", script, "drive", CHECKS], capture_output=True, text=True, env=env,
                         timeout=120, check=True)
    with open(os.path.join(directory, "smix.asked")) as asked:
        return out.stdout, [json.loads(line) for line in asked]


def verdicts(stdout: str) -> dict[str, str]:
    return {tag: verdict for _, tag, verdict, _ in
            (line.split(maxsplit=3) for line in stdout.splitlines() if line.startswith("C11 "))}


def main() -> int:
    platforms = (
        ("AND", "fixture_rw_upper", ["tap", "id:fixture_open_rewriting"]),
        ("IOS", "rw-upper", ["sim", "launch"]),
    )
    for platform, field, opened in platforms:
        matched = f"{platform}-REWRITE"
        differs = f"{platform}-REWRITE-DIFFERS"
        witness = f"{platform}-REWRITE-WITNESS-TREE"
        stdout, asked = drive(platform, "current")
        assert verdicts(stdout) == {matched: "PASS", differs: "PASS", witness: "PASS"}, stdout
        fills = [args for args in asked if args[0] == "fill"]
        prefix = ["fill", f"id:{field}", "--text"]
        suffix = ["--device", "dev-1", "--runner-port", "1", "--json"]
        assert fills == [
            prefix + ["read back lower", "--reads", "READ BACK LOWER"] + suffix,
            prefix + ["read back lower"] + suffix,
        ], asked
        assert any(args[:2] == opened for args in asked[:asked.index(fills[0])]), asked
        between = asked[asked.index(fills[0]) + 1:asked.index(fills[1])]
        reset = [["sim", "terminate"], ["sim", "launch"]]
        if platform == "AND":
            reset.append(opened)
        assert [args[:2] for args in between if args[0] != "tree"] == reset, asked
        assert asked[-1][:2] == ["sim", "terminate"], asked

        stdout, _ = drive(platform, "old")
        assert verdicts(stdout) == {matched: "FAIL", differs: "FAIL", witness: "PASS"}, stdout
        for line in stdout.splitlines():
            if line.startswith((f"C11 {matched} FAIL ", f"C11 {differs} FAIL ")):
                print(line)
        stdout, _ = drive(platform, "wrong-tree")
        assert verdicts(stdout) == {matched: "PASS", differs: "PASS", witness: "FAIL"}, stdout
        stdout, _ = drive(platform, "stale-reset")
        assert verdicts(stdout) == {matched: "PASS", differs: "FAIL", witness: "PASS"}, stdout
    print("read-back-rewrites.test: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
