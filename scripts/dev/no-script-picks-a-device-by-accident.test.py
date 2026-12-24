#!/usr/bin/env python3
"""Every rule in the device-selection gate can still refuse something.

Fixture trees, because the gate's subject is how a script chooses a
device and half these cases need a script that chooses badly — which
the repository no longer contains. Both directions: each accident must
be refused, each deliberate form must be allowed, and a tree that
touches no device must not be counted as covered.

Each mutation asserts its edit landed before the verdict is read.
"""

import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = os.path.dirname(os.path.abspath(__file__))
GATE = os.path.join(HERE, "no-script-picks-a-device-by-accident.py")

DELIBERATE_SCRIPT = '''#!/usr/bin/env bash
SERIAL="$(bash scripts/dev/pick-dev-emulator.sh)" || exit 1
adb -s "$SERIAL" shell getprop ro.build.version.sdk
'''

CASES = [
    ("scans adb devices for the first emulator",
     'SERIAL="$(adb devices | awk \'/^emulator-[0-9]+/ {print $1; exit}\')"\nadb -s "$SERIAL" shell echo\n', True),
    ("falls back to emulator-5554",
     'SERIAL="${ADB_SERIAL:-emulator-5554}"\nadb -s "$SERIAL" shell echo\n', True),
    ("hard-codes a serial",
     'SERIAL="emulator-5554"\nadb -s "$SERIAL" shell echo\n', True),
    # The release script's shape: it drives no device itself, it picks a
    # slot and hands it to gates that are right to take their device
    # from the caller. Skipped as a non-toucher until 2026-09-24, when the
    # slot it named held a consumer's emulator.
    ("hands a default slot to what it runs, touching nothing itself",
     'DEVICE="${SMIX_V10_ANDROID:-emulator-5554}"\nbash ./some-gate.sh "$DEVICE"\n', True),
    # A registered alias is a better default than a slot, but written into
    # each script it is copied: nineteen of them held `sim-smix-android-01`,
    # and changing which device the e2e suite drives meant nineteen edits.
    # The default lives in scripts/lib/e2e-devices.sh.
    ("writes a default alias of its own",
     'ALIAS="${SMIX_CX_ANDROID:-sim-smix-android-01}"\nSERIAL="$("$SMIX" sim resolve --device "$ALIAS")"\nadb -s "$SERIAL" shell echo\n', True),
    ("takes its default alias from the shared file",
     'source "$ROOT/scripts/lib/e2e-devices.sh"\nALIAS="${SMIX_CX_ANDROID:-$E2E_ANDROID}"\nSERIAL="$("$SMIX" sim resolve --device "$ALIAS")"\nadb -s "$SERIAL" shell echo\n', False),
    ("touches a device with no source for it",
     'adb -s "$SOMETHING" shell echo\n', True),
    ("asks the ledger", DELIBERATE_SCRIPT, False),
    ("takes the serial from the caller",
     'SERIAL="${SMIX_ANDROID_SERIAL:?}"\nadb -s "$SERIAL" shell echo\n', False),
    ("takes the serial as an argument",
     'SERIAL="${2:-}"\nadb -s "$SERIAL" shell echo\n', False),
    ("an argument with a serial written in as its default is still a guess",
     'SERIAL="${2:-emulator-5554}"\nadb -s "$SERIAL" shell echo\n', True),
    ("resolves through smix",
     'SERIAL="$("$SMIX" sim resolve --device smoke-android)"\nadb -s "$SERIAL" shell echo\n', False),
    ("sources the lifecycle",
     '. "$(dirname "$0")/lib/emulator-lifecycle.sh"\nsmoke_emulator_up\nadb -s "$SERIAL" shell echo\n', False),
]


# A helper that touches a device, so a caller can reach one without ever
# spelling `adb`. Factoring three gates onto one of these took all three
# out of the gate's sight, and nothing said so: the count fell and the
# verdict stayed clean.
TOUCHING_MODULE = (
    "import subprocess\n"
    "def call(device):\n"
    "    subprocess.run(['adb', '-s', device, 'shell', 'echo'])\n"
)

IMPORT_CASES = [
    ("a caller that reaches for a device through a helper",
     "import _helper\n_helper.call('emulator-5554')\n", True),
    # The caller here is beyond reproach, so a refusal can only come from
    # the helper writing a serial into itself. Without that rule a library
    # is excused from proving anything, and this passes.
    ("a helper that writes a serial into itself",
     "import argparse, _helper\n"
     "ap = argparse.ArgumentParser()\nap.add_argument('--device')\n"
     "_helper.call(ap.parse_args().device)\n", True, "hardcoding"),
    ("a caller that passes the helper what it was given",
     "import argparse, _helper\n"
     "ap = argparse.ArgumentParser()\nap.add_argument('--device')\n"
     "_helper.call(ap.parse_args().device)\n", False),
]

HARDCODING_MODULE = (
    "import subprocess\n"
    "def call(device):\n"
    "    subprocess.run(['adb', '-s', 'emulator-5554', 'shell', 'echo'])\n"
)


def run_with(script_body, extra=None):
    with tempfile.TemporaryDirectory() as root:
        d = os.path.join(root, "scripts", "dev")
        os.makedirs(d)
        for n, b in (extra or {}).items():
            with open(os.path.join(d, n), "w") as fh:
                fh.write(b)
        with open(os.path.join(d, "probe.sh" if extra is None else "caller.py"),
                  "w") as fh:
            fh.write(script_body)
        # The gate reads REPO from its own location; point it at the fixture.
        env = dict(os.environ, SMIX_GATE_ROOT=root)
        return subprocess.run([sys.executable, GATE], capture_output=True, text=True, env=env)


# Words about a command are not the command. Each case sits beside a script
# that deliberately touches a device, so the floor rule is satisfied and a
# pass means the words were not read as a touch.
TOUCHES_NO_SOURCE = "touches a device and neither asks the ledger"
WORDS_CASES = [
    ("a shell message naming adb forward",
     {"probe.sh": 'fail "an adb forward can hold the port"\n'}, False, "clean"),
    ("a heredoc naming adb shell",
     {"probe.sh": 'cat <<EOF\nrun: adb -s X shell echo\nEOF\n'}, False, "clean"),
    ("a python message naming adb forward",
     {"probe.py": 'problems = []\nproblems.append(f"{p} pins a port. An adb forward or another checkout")\nif __name__ == "__main__":\n    pass\n'},
     False, "clean"),
    ("a python docstring naming an argv",
     {"probe.py": '"""Writes `subprocess.run(["adb", "-s", serial, "shell"])`."""\nif __name__ == "__main__":\n    pass\n'}, False, "clean"),
    ("a shell adb forward with no source for its device",
     {"probe.sh": 'adb -s "$X" forward tcp:1 tcp:2\n'}, True, TOUCHES_NO_SOURCE),
    ("a python argv built before it is run",
     {"probe.py": 'import subprocess\ncmd = ["adb", "-s", X, "forward", "tcp:1", "tcp:2"]\nsubprocess.run(cmd)\nif __name__ == "__main__":\n    pass\n'},
     True, TOUCHES_NO_SOURCE),
    ("a python command string run through a shell",
     {"probe.py": 'import subprocess\nsubprocess.run(f"adb -s {X} shell echo", shell=True)\nif __name__ == "__main__":\n    pass\n'},
     True, TOUCHES_NO_SOURCE),
    ("the serial a named test's stand-ins answer to",
     {"read-back-guest-measures.test.py": 'DEVICE = "emulator-5610"\n'}, False, "clean"),
    ("another serial in that test",
     {"read-back-guest-measures.test.py": 'DEVICE = "emulator-5610"\nOTHER = "emulator-5554"\n'}, True, "hard-codes a serial"),
    ("that serial in another file",
     {"another.test.py": 'DEVICE = "emulator-5610"\n'}, True, "hard-codes a serial"),
    ("that test without the serial",
     {"read-back-guest-measures.test.py": 'DEVICE = ""\n'}, True, "take its row out"),
]


def run_files(files):
    with tempfile.TemporaryDirectory() as root:
        d = os.path.join(root, "scripts", "dev")
        os.makedirs(d)
        for n, b in {"deliberate.sh": DELIBERATE_SCRIPT, **files}.items():
            with open(os.path.join(d, n), "w") as fh:
                fh.write(b)
        env = dict(os.environ, SMIX_GATE_ROOT=root)
        return subprocess.run([sys.executable, GATE], capture_output=True, text=True, env=env)


def check_release_stage():
    with tempfile.TemporaryDirectory() as tmp:
        release = Path(tmp) / "scripts/release"
        stage = release / "android-behaviour/cases.sh"
        stage.parent.mkdir(parents=True)
        entry = release / "android-behaviour-gate.sh"
        source = '. "$SCRIPT_DIR/android-behaviour/cases.sh"\n'
        entry.write_text(DELIBERATE_SCRIPT + source)
        stage.write_text('SERIAL="${ANDROID_SERIAL:-emulator-5554}"\n')
        for reachable in (True, False):
            if not reachable:
                entry.write_text(DELIBERATE_SCRIPT)
            run = subprocess.run([sys.executable, GATE], capture_output=True, text=True,
                                 env=dict(os.environ, SMIX_GATE_ROOT=tmp))
            assert run.returncode == int(reachable), run.stdout + run.stderr
            if reachable:
                assert "android-behaviour/cases.sh:1 falls back" in run.stdout, run.stdout


def check_a_row_whose_file_is_gone():
    with tempfile.TemporaryDirectory() as root:
        d = Path(root) / "scripts" / "dev"
        d.mkdir(parents=True)
        for n in (os.path.basename(GATE), "_shell_lines.py"):
            shutil.copy(os.path.join(HERE, n), d / n)
        (d / "deliberate.sh").write_text(DELIBERATE_SCRIPT)
        row = d / "read-back-guest-measures.test.py"
        for there in (True, False):
            row.write_text('DEVICE = "emulator-5610"\n') if there else row.unlink()
            env = {k: v for k, v in os.environ.items() if k != "SMIX_GATE_ROOT"}
            run = subprocess.run([sys.executable, str(d / os.path.basename(GATE))], capture_output=True, text=True, env=env)
            assert (run.returncode == 0) == there, run.stdout + run.stderr
            assert there or "is gone" in run.stdout, run.stdout + run.stderr


def main() -> int:
    check_release_stage()
    check_a_row_whose_file_is_gone()
    failures = []
    for name, body, must_refuse in CASES:
        r = run_with(body)
        refused = r.returncode != 0
        if must_refuse and not refused:
            failures.append(f"{name}: allowed — nothing depends on that rule\n{r.stdout}")
        elif not must_refuse and refused:
            failures.append(f"{name}: refused a deliberate choice\n{r.stdout}")
        else:
            print(f"  {name} → {'refused' if refused else 'allowed'}")

    for name, files, must_refuse, expected in WORDS_CASES:
        r = run_files(files)
        said = r.stdout + r.stderr
        if (r.returncode != 0) != must_refuse or expected not in said:
            failures.append(f"{name}: expected {'a refusal' if must_refuse else 'a pass'} "
                            f"saying {expected!r}\n{said}")
        else:
            print(f"  {name} → {'refused' if must_refuse else 'allowed'}")

    # The floor: a tree that touches nothing must not read as clean.
    r = run_with("#!/usr/bin/env bash\necho hello\n")
    if r.returncode == 0:
        failures.append("a tree touching no device passed — the gate is reading air")
    else:
        print("  a tree touching no device → refused (reading air)")

    if failures:
        print("no-script-picks-a-device-by-accident.test: FAILED")
        for f in failures:
            print(f"  - {f}")
        return 1
    for case in IMPORT_CASES:
        name, body, must_refuse = case[0], case[1], case[2]
        helper = HARDCODING_MODULE if len(case) > 3 else TOUCHING_MODULE
        r = run_with(body, extra={"_helper.py": helper})
        if (r.returncode != 0) != must_refuse:
            failures.append(
                f"{name}: expected {'a refusal' if must_refuse else 'a pass'}, "
                f"got {(r.stdout + r.stderr).strip().splitlines()[-1][:90]}")
    if failures:
        print("no-script-picks-a-device-by-accident.test: FAIL")
        for f in failures:
            print(f"  - {f}")
        return 1
    print(f"no-script-picks-a-device-by-accident.test: "
          f"{len(CASES) + len(IMPORT_CASES) + len(WORDS_CASES) + 1} cases pass")
    return 0


if __name__ == "__main__":
    sys.exit(main())
