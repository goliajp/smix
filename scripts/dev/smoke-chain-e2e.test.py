#!/usr/bin/env python3
"""The smoke chain keeps what each link answered, and says where.

`smoke-chain-e2e.sh` is run whole from a scratch tree against a stand-in
smix and xcrun: no device. Every link leaves one file, and the directory is
named at the end of a run that passed and of one that failed.
"""

import json
import os
import re
import shutil
import subprocess
import sys
import tempfile

SCRATCH = tempfile.TemporaryDirectory(prefix="smix-smoke-chain-test-")
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
UDID = "5EED0000-0000-4000-8000-00000000C0DE"
CHAIN = ["sim boot", "sim install", "runner up", "run", "runner down", "sim shutdown"]

SMIX = r"""#!/usr/bin/env python3
import json, os, sys
from pathlib import Path

args = sys.argv[1:]
here = Path(os.environ["STAND_IN"])
with (here / "asked").open("a") as log:
    print(json.dumps(args), file=log)
verb = args[0] if args[0] == "run" else " ".join(args[:2])
device = args[args.index("--device") + 1]
android = "android" in device or device.startswith("emulator-")
booted = here / "android-booted"
if verb == "sim resolve":
    if android and not booted.exists():
        sys.exit(1)
    print("emulator-5990" if android else os.environ["UDID"])
    sys.exit(0)
if verb == "sim boot" and android:
    booted.touch()
failing = os.environ["FAILS"] == ("android " if android else "ios ") + verb
answer = {"ok": not failing, "verb": verb}
if verb != "run":
    answer["readOutcome"] = "differs" if failing else "matched"
print(json.dumps(answer, indent=2))
print("a line on stderr", file=sys.stderr)
sys.exit(1 if failing else 0)
"""
XCRUN = """#!/bin/sh
echo '{"devices": {"iOS": [{"udid": "%s", "state": "Shutdown"}]}}'
""" % UDID


def executable(path: str, text: str) -> None:
    with open(path, "w") as f:
        f.write(text)
    os.chmod(path, 0o755)


def drive(fails: str) -> tuple[subprocess.CompletedProcess, str, list[list[str]]]:
    tree = tempfile.mkdtemp(dir=SCRATCH.name)
    shutil.copytree(os.path.join(ROOT, "scripts", "lib"), os.path.join(tree, "scripts", "lib"))
    os.makedirs(os.path.join(tree, "scripts", "dev"))
    chain = shutil.copy(os.path.join(ROOT, "scripts", "dev", "smoke-chain-e2e.sh"), os.path.join(tree, "scripts", "dev"))
    apk = os.path.join(tree, "test-fixtures/android-app/app/build/outputs/apk/debug")
    os.makedirs(apk)
    open(os.path.join(apk, "app-debug.apk"), "w").close()
    os.makedirs(os.path.join(tree, "test-fixtures/demo-app/build/SmixFixture.app"))
    bin_dir, temp = os.path.join(tree, "bin"), os.path.join(tree, "tmp")
    os.makedirs(bin_dir)
    os.makedirs(temp)
    executable(os.path.join(bin_dir, "smix"), SMIX)
    executable(os.path.join(bin_dir, "xcrun"), XCRUN)
    env = dict(os.environ, PATH=f"{bin_dir}:{os.environ['PATH']}", SMIX_BIN=os.path.join(bin_dir, "smix"),
               TMPDIR=temp, STAND_IN=tree, UDID=UDID, FAILS=fails,
               SMIX_SMOKE_ANDROID="stand-in-android", SMIX_SMOKE_IOS="stand-in-ios")
    for k in ("SMIX_RUNNER_PORT", "SMIX_MCP_BIN"):
        env.pop(k, None)
    out = subprocess.run(["bash", chain], capture_output=True, text=True, env=env, timeout=120)
    named = re.findall(r"^\[smoke-chain\] what each link answered: (.+)$", out.stderr, re.M)
    assert len(named) == 1, f"the directory is named {len(named)} time(s): {out.stderr}"
    with open(os.path.join(tree, "asked")) as asked:
        return out, named[0], [json.loads(line) for line in asked]


def names(platform: str, verbs: list[str]) -> list[str]:
    return [f"{platform}-{n:02d}-{verb.replace(' ', '-')}.out" for n, verb in enumerate(verbs, 1)]


def main() -> int:
    # passed: a file a link, each holding the result and stderr of its own command
    out, kept, asked = drive("nothing")
    assert out.returncode == 0 and "SMOKE-CHAIN-PASS" in out.stderr, out.stderr
    links = [args for args in asked if args[:2] != ["sim", "resolve"]]
    assert len(links) == 12 and all(args[-1] == "--json" for args in links), links
    want = names("android", CHAIN) + names("ios", CHAIN)
    assert sorted(os.listdir(kept)) == sorted(want), os.listdir(kept)
    assert len(want) == len(links), links
    for name, verb in zip(want, CHAIN * 2):
        text = open(os.path.join(kept, name)).read()
        assert f'"verb": "{verb}"' in text and "a line on stderr" in text, (name, text)
        outcome = "not said" if verb == "run" else "matched"
        assert f"{name}: readOutcome {outcome}\n" in out.stderr, out.stderr
    assert os.listdir(os.path.dirname(kept)) == ["results"], os.listdir(os.path.dirname(kept))

    # failed: the links up to the one that failed, that one among them
    out, kept, _ = drive("ios runner up")
    assert out.returncode == 1 and "FAIL: ios: runner up" in out.stderr, out.stderr
    want = names("android", CHAIN) + names("ios", CHAIN[:3])
    assert sorted(os.listdir(kept)) == sorted(want), os.listdir(kept)
    assert "ios-03-runner-up.out: readOutcome differs\n" in out.stderr, out.stderr
    print("smoke-chain-e2e.test: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
