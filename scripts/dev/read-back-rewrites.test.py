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
mode = os.environ["MODE"]
ios = os.environ["PLATFORM"] == "IOS"
with (work / "smix.asked").open("a") as log:
    print(json.dumps(args), file=log)
if args[0] == "tree":
    value = (work / "field").read_text()
    if mode == "wrong-tree":
        value = value.lower()
    node = {"identifier": os.environ["FIELD"], "placeholderValue": "capitals", "value": value,
            "bounds": {"x": 0, "y": 0, "w": 9, "h": 9}}
    # iOS gives an empty field no value
    if ios and not value:
        del node["value"]
    elif mode == "stale-reset-text":
        node["text"] = node.pop("value")
    print(json.dumps({"root": {"identifier": "", "children": [node]}}))
elif args[0] == "fill":
    typed = args[args.index("--text") + 1]
    held = len((work / "field").read_text())
    before = None if ios and not held else {"chars": held}
    (work / "field").write_text(typed.upper())
    if mode == "old":
        print(json.dumps({"ok": True, "verified": False,
                          "why": "the field reads back 15 characters that are not the 15 typed, "
                                 "and read the same at two looks in a row"}))
    elif "--reads" in args and args[args.index("--reads") + 1] == typed.upper():
        print(json.dumps({"ok": True, "verified": True, "readOutcome": "matched"}))
    elif mode == "device-answer":
        print((work / "device-answer.json").read_text())
        sys.exit(1)
    else:
        answer = {"ok": False, "code": "ASSERTION_FAILED", "readOutcome": "differs",
                  "cause": "app", "read": typed.upper(), "before": before}
        answer.update(json.loads(os.environ["WRONG"]))
        print(json.dumps(answer))
        sys.exit(0 if mode == "exit-0" else 1)
else:
    if args[:2] == ["sim", "launch"] and not mode.startswith("stale-reset"):
        (work / "field").write_text("")
    print(json.dumps({"ok": True, "verified": True, "why": None}))
"""

# what the second fill answers in each mode, where it is not the right answer
WRONG = {
    "stale-reset-unread": {"before": None},
    "stale-reset-text": {"before": None},
    "before-held": {"before": {"chars": 15}},
    "before-null": {"before": None},
    "before-counted": {"before": {"chars": 0}},
    "other-outcome": {"readOutcome": "unread"},
    "read-lower": {"read": "read back lower"},
    "other-cause": {"cause": "smix"},
    "ok-true": {"ok": True},
}

# the second fill's answer on an iOS 27.0 simulator, as smix printed it but for the device id
DEVICE_ANSWER = r"""{
  "after": {
    "chars": 15,
    "masked": false
  },
  "before": null,
  "cause": "app",
  "code": "ASSERTION_FAILED",
  "device": {
    "id": "00000000-0000-4000-8000-000000000001",
    "kind": "simulator"
  },
  "focusJudged": "in",
  "hint": "a field that rewrites what it is given (capitals, separators, a length limit) reads other text than was typed: say what it will read with reads; keys lost on the way show as missing characters",
  "identifiedBy": "identifier",
  "message": "fill: the field reads \"READ BACK LOWER\" (15 characters), not the 15 characters typed, at two reads in a row",
  "ok": false,
  "read": "READ BACK LOWER",
  "readOutcome": "differs",
  "stepIndex": null,
  "suggestions": [
    "reads: \"READ BACK LOWER\""
  ],
  "verb": "fill",
  "visibleElements": null,
  "visibleTotal": null,
  "windows": null
}"""


def drive(platform: str, mode: str) -> tuple[str, list[list[str]]]:
    directory = tempfile.mkdtemp(dir=SCRATCH.name)
    fake_smix = os.path.join(directory, "smix")
    with open(fake_smix, "w") as script_file:
        script_file.write(SMIX)
    os.chmod(fake_smix, 0o755)
    with open(os.path.join(directory, "field"), "w"):
        pass
    with open(os.path.join(directory, "device-answer.json"), "w") as answer_file:
        answer_file.write(DEVICE_ANSWER)
    field = "fixture_rw_upper" if platform == "AND" else "rw-upper"
    env = dict(os.environ, SMIX=fake_smix, WORK=directory, FIELD=field, MODE=mode, PLATFORM=platform,
               WRONG=json.dumps(WRONG.get(mode, {})))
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
        ("AND", "fixture_rw_upper", ["tap", "id:fixture_open_rewriting"], [], ["before-null"]),
        ("IOS", "rw-upper", ["sim", "launch"], ["device-answer", "before-counted"],
         ["stale-reset-unread", "stale-reset-text", "before-held"]),
    )
    for platform, field, opened, right, wrong in platforms:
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
        for mode in right:
            stdout, _ = drive(platform, mode)
            assert verdicts(stdout) == {matched: "PASS", differs: "PASS", witness: "PASS"}, (mode, stdout)
        for mode in ["stale-reset", "other-outcome", "read-lower", "other-cause", "ok-true", "exit-0", *wrong]:
            stdout, _ = drive(platform, mode)
            assert verdicts(stdout) == {matched: "PASS", differs: "FAIL", witness: "PASS"}, (mode, stdout)
            print(f"{mode}:", next(line for line in stdout.splitlines() if line.startswith(f"C11 {differs} ")))
    print("read-back-rewrites.test: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
