#!/usr/bin/env python3
"""No script in this tree drives "whichever device happens to be there".

Two release gates took the first emulator adb listed, and one day that
was somebody else's; six smoke scripts defaulted to emulator-5554 and
stopped it on teardown. Nobody did anything wrong. Nothing asked whose
device it was, and the machine had two people on it.

The rule is the one pick-dev-sim.sh and pick-dev-emulator.sh embody:
a script that acts on a device either asks the ledger which one is
smix's, or is handed a serial by the caller and says so. It does not
scan `adb devices` for the first match, and it does not fall back to a
port number.

Two halves. Accidental selection must be absent; a deliberate resolver
or an explicit env must be present in every script that touches a
device. A script that touches no device is not this gate's business and
says so by not matching the touch patterns at all.
"""

from __future__ import annotations

import ast
import os
import re
import sys
from pathlib import Path

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from _shell_lines import code_lines, release_lines  # noqa: E402
# `SMIX_GATE_ROOT` lets the harness point this at a fixture tree. Without
# it the only tree this gate has ever judged is the one it lives in, and
# every accident it exists to catch has been removed from that tree.
REPO = os.path.abspath(os.environ.get("SMIX_GATE_ROOT") or os.path.join(HERE, "..", ".."))

SCAN_DIRS = ["scripts/dev", "scripts/release", "android-runner/scripts"]

# Touching an Android device.
# Two spellings. The shell one was the only one for a long time, and it
# reads `adb` and `shell` as neighbouring words -- which a Python argv list
# never is, because commas and quotes sit between them. Five scripts ran
# adb through subprocess and none of them was ever in this gate's sight;
# the one that was got there through a sentence in its docstring.
TOUCHES = re.compile(
    r"\badb\s+(-s\s+\S+\s+)?(shell|install|emu|forward|uninstall|push|pull)\b"
    r"""|\[\s*["']adb["']\s*,""")

# ...or importing something that does. Factoring three copies of an `adb`
# invocation into one helper took all three callers out of this gate's
# sight in the same move: they stopped spelling `adb`, so they stopped
# looking like scripts that touch a device. A set you walk cannot show you
# something leaving it.
# A shell line that only says something: the words may name a command
# without running it.
SPEECH = re.compile(r"^\s*(log|echo|printf|step|fail|bad|ok|cannot_judge|note|say|die|warn)\b")
# The subcommands that reach a device, for an argv written as a list.
ADB_VERBS = {"shell", "install", "emu", "forward", "uninstall", "push", "pull"}
# The calls that run a process from a command string.
RUNS_A_PROCESS = {"run", "Popen", "check_output", "check_call", "call", "system",
                  "popen", "getoutput", "getstatusoutput"}


def shell_touches(body: str) -> bool:
    """A command line that runs adb against a device: code, not words about it.

    Lines inside a string, a heredoc or a comment are not commands, and a
    `log` / `echo` of one is a sentence. The whole text used to be read, so
    a gate whose error message said "an adb forward can hold it" was taken
    for a script that drives a device.
    """
    return any(TOUCHES.search(ln) for _, ln in code_lines(body) if not SPEECH.match(ln))


def _text(node: ast.AST) -> str | None:
    if isinstance(node, ast.Constant) and isinstance(node.value, str):
        return node.value
    if isinstance(node, ast.JoinedStr):
        return "".join(v.value if isinstance(v, ast.Constant) else "X" for v in node.values)
    return None


def python_touches(body: str) -> bool:
    """An adb argv in the program, or an adb command line handed to a call.

    An argv is a list or tuple literal whose first element is "adb" and
    which names a device verb — wherever it is written, since it is built
    to be run (`cmd = ["adb", ...]; run(cmd)`). A string counts only as the
    command of a call that runs a process (`run("adb shell ...",
    shell=True)`): the same words in a docstring, or in a message handed to
    `print` or `append`, run nothing.
    """
    try:
        tree = ast.parse(body)
    except SyntaxError:
        return bool(TOUCHES.search(body))
    for node in ast.walk(tree):
        if isinstance(node, (ast.List, ast.Tuple)) and node.elts and _text(node.elts[0]) == "adb":
            words = {_text(e) for e in node.elts[1:]}
            if words & ADB_VERBS:
                return True
        if isinstance(node, ast.Call):
            fn = node.func
            name = fn.attr if isinstance(fn, ast.Attribute) else getattr(fn, "id", "")
            if name not in RUNS_A_PROCESS:
                continue
            for arg in [*node.args, *(k.value for k in node.keywords)]:
                t = _text(arg)
                if t is not None and TOUCHES.search(t):
                    return True
    return False


def touches(name: str, body: str) -> bool:
    return python_touches(body) if name.endswith(".py") else shell_touches(body)


IMPORTS_A_TOUCHER = re.compile(r"^\s*(?:from|import)\s+(_[a-z_]+)", re.M)

# A module with no entry point is imported, never run. It has no argv to
# take a serial from, so the serial is its parameter -- which is the
# caller's choice, the very thing this gate asks for. The accidents below
# are still checked against it: receiving a device is deliberate, reaching
# for one is not, and a library can do either.
IS_A_LIBRARY = re.compile(r'if\s+__name__\s*==\s*[\'"]__main__[\'"]')

# The accidents.
ACCIDENTS = [
    (re.compile(r"adb\s+devices[^\n]*\|\s*awk[^\n]*emulator"), "scans `adb devices` for the first emulator"),
    (re.compile(r"adb\s+devices[^\n]*\|\s*(head|grep)[^\n]*emulator"), "scans `adb devices` for an emulator"),
    (re.compile(r":-emulator-5554\b"), "falls back to emulator-5554"),
    # A registered alias is a better default than a slot, but nineteen
    # scripts each wrote their own copy of it; the default lives once, in
    # scripts/lib/e2e-devices.sh (not scanned — it is the one place).
    (re.compile(r":-sim-smix-[\w-]+"), "writes a default device alias of its own instead of scripts/lib/e2e-devices.sh's"),
    (re.compile(r"^\s*SERIAL=[\"']?emulator-\d+"), "hard-codes a serial"),
    # The same accident spelled in Python. A library takes its device from
    # the caller -- that is why it is excused from proving it -- so a serial
    # written into one is the accident, not the exception.
    (re.compile(r"[\"']emulator-\d+[\"']"), "hard-codes a serial"),
]

# The two accidents a file can commit on someone else's behalf: a serial it
# writes down is passed on to whatever it runs. Named here so the check
# below reads from the same words the table above uses.
HANDED_ON = {"falls back to emulator-5554", "hard-codes a serial"}

# What a deliberate choice looks like.
DELIBERATE = [
    re.compile(r"pick-dev-emulator\.sh"),
    re.compile(r"\bSMIX_ANDROID_SERIAL\b|\bANDROID_SERIAL\b|\bADB_SERIAL\b"),
    # `smix sim resolve --device <alias>` asks the registry; `"$SMIX" sim resolve`
    # is the same call through a variable, and the first version of this
    # pattern saw only the bare word and called the C1 e2e — which does
    # exactly the right thing — an accident.
    re.compile(r"sim\s+(boot|resolve)\s+\S"),
    # Sourcing the shared emulator lifecycle: its `smoke_emulator_up`
    # boots through smix on a registered alias and sets $SERIAL from
    # that. A script that takes its device from the lifecycle has
    # chosen it exactly as deliberately as one that calls smix itself.
    re.compile(r"lib/emulator-lifecycle\.sh"),
    # A Python entry point that declares the device as an argument takes it
    # from whoever ran it -- the same answer `$SERIAL` gives in a shell
    # script, spelled the way argparse spells it.
    re.compile(r'add_argument\(\s*[\'"]--device[\'"]'),
    # The shell spelling of the same thing: the serial is one of the
    # script's own arguments, so whoever ran it named the device.
    re.compile(r'^\s*SERIAL="\$\{?[1-9][:}"]', re.M),
]

# Scripts whose subject IS the accident — a guard test feeding it inputs
# is not committing it. Each says why.
NOT_A_SUBJECT = {
    "adb-guard.test.sh": "feeds adb command lines to the guard under test; it runs none of them",
    "an-e2e-leaves-the-phones-alone.test.py": "writes shell lines into scratch files for the phones gate to judge; it runs none of them",
    "hook-command.test.py": "same — the strings are the guard's inputs, not commands",
    "a-test-reaches-no-real-emulator-port.test.py": "writes Rust test files into scratch trees for the console-port gate to judge; the serials are text it must refuse, and nothing runs them",
    "no-script-picks-a-device-by-accident.test.py": "this gate's own harness: its fixtures ARE the accidents, written down to be refused",
    "no-script-picks-a-device-by-accident.py": "this gate: its patterns spell the accidents in order to find them",
    "smoke-chain-e2e.test.py": "its smix and xcrun are stand-ins, and emulator-5990 is what its stand-in `sim resolve` answers so the chain under test accepts it; nothing it runs reaches adb or a device",
    "v4.1-c1-android-payload-e2e.sh": "its serial is emulator-9999, one nobody can hold: the check is what smix says about a device that is not there",
    "v6.1-c5-two-devices-one-is-not-yours-e2e.sh": "two devices are its subject: it starts one by hand and reads `adb devices` to prove it stays up after a refusal, never to pick one to drive — ours comes from `sim resolve`",
}

# One serial in one file that only stand-ins answer to. Everything else in
# the file is judged as in any other, another serial too.
STAND_IN_SERIALS = {
    "scripts/dev/read-back-guest-measures.test.py": ("emulator-5610", "its smix and adb are stand-ins started by path"),
}


def main() -> int:
    problems, touched, careful = [], 0, 0
    # asked of the tree this gate is in: a fixture tree has none of these files
    for rel in STAND_IN_SERIALS:
        if not os.path.exists(os.path.join(HERE, "..", "..", rel)):
            problems.append(f"{rel} is gone — take its row out of STAND_IN_SERIALS")
    for d in SCAN_DIRS:
        base = os.path.join(REPO, d)
        if not os.path.isdir(base):
            continue
        for name in sorted(os.listdir(base)):
            if not (name.endswith(".sh") or name.endswith(".py")):
                continue
            if name in NOT_A_SUBJECT:
                continue
            path = os.path.join(base, name)
            locations = {}
            if d == "scripts/release" and name in {"ship.sh", "android-behaviour-gate.sh"}:
                lines = list(release_lines(Path(path)))
                body = "".join(line for _, _, line in lines)
                for source, number, line in lines:
                    if line.lstrip().startswith("#"):
                        continue
                    for pattern, why in ACCIDENTS:
                        if pattern.search(line):
                            locations.setdefault(why, f"{source.relative_to(REPO)}:{number}")
            else:
                with open(path, encoding="utf-8") as fh:
                    body = fh.read()
            code = "\n".join(l for l in body.splitlines() if not l.lstrip().startswith("#"))
            imported = {m for m in IMPORTS_A_TOUCHER.findall(code)
                        if os.path.exists(os.path.join(base, m + ".py"))
                        and python_touches(open(os.path.join(base, m + ".py"),
                                                encoding="utf-8").read())}
            rel = f"{d}/{name}"
            if rel in STAND_IN_SERIALS:
                serial = f'"{STAND_IN_SERIALS[rel][0]}"'
                if serial not in code:
                    problems.append(f"{rel} no longer names {serial} — take its row out of STAND_IN_SERIALS")
                code = code.replace(serial, '""')
            # A serial written as a default is a guess whether or not this
            # file drives the device itself. ship.sh never touched one, so
            # this scan skipped it -- and it handed `emulator-5554` down to
            # four gates that were right to take their device from the
            # caller. On 2026-09-24 that slot held a consumer's emulator.
            # The accident lives in whoever chose, so it is looked for in
            # every file, not only in the ones that go on to use it.
            handed_down = [why for pat, why in ACCIDENTS if why in locations or pat.search(code)]
            if not touches(name, body) and not imported:
                # Only a written-down serial is handed on. Listing what adb
                # sees is how the picker itself works before it asks the
                # ledger, and a file that does not drive a device is not
                # choosing one by reading that list.
                for why in (w for w in handed_down if w in HANDED_ON):
                    problems.append(f"{locations.get(why, rel)} {why}, and hands it to whatever it runs — a default serial is a slot, and a slot belongs to whoever booted into it")
                continue
            touched += 1
            hits = handed_down
            for why in hits:
                problems.append(f"{locations.get(why, rel)} {why} — a device is either the ledger's answer or the caller's, never the first one adb lists")
            if not hits and name.endswith(".py") and not IS_A_LIBRARY.search(code):
                careful += 1
            elif not hits and not any(p.search(code) for p in DELIBERATE):
                problems.append(f"{rel} touches a device and neither asks the ledger nor takes a serial from the caller — where does its device come from?")
            elif not hits:
                careful += 1

    if touched == 0:
        problems.append("no script touches a device — the touch pattern stopped matching and this gate is reading air")

    if problems:
        print("no-script-picks-a-device-by-accident: FAIL")
        for p in problems:
            print(f"  - {p}")
        return 1
    print(f"no-script-picks-a-device-by-accident: clean — {touched} scripts touch a device, all {careful} choose it deliberately")
    return 0


if __name__ == "__main__":
    sys.exit(main())
