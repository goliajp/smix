#!/usr/bin/env python3
"""The device checks that accept an unverified answer say which kind it is.

The script's own functions are driven with the answer of each command
written here: the answer smix gives passes, and each change of it that a
device run must not accept fails. No device is asked.
"""

from __future__ import annotations

import copy
import json
import os
import re
import subprocess
import sys
import tempfile

SCRATCH = tempfile.TemporaryDirectory(prefix="smix-read-back-outcomes-test-")
HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
E2E = os.path.join(HERE, "v27.0-c11-what-a-command-says-is-read-back-e2e.sh")
KEYS = os.path.join(HERE, "hardware-keys-follow-the-setting-e2e.sh")
CYCLE = os.path.join(ROOT, "crates/smix-cli/src/cmd/host_read_back/runner/cycle.rs")
CHANGES = os.path.join(ROOT, "crates/smix-cli/src/outcome/changes.rs")

# a stand-in for `ask`: the next answer written for the tag, and its exit code
DRIVE = r"""set -uo pipefail
source "$ROOT/scripts/lib/deadline.sh"
source "$ROOT/scripts/dev/lib/read-back-checks.sh"
source "$ROOT/scripts/dev/lib/read-back-android-turn.sh"
source "$ROOT/scripts/dev/lib/read-back-ios.sh"
: >"$WORK/verbs"
DEV=dev-1 PORT=4001 UDID=dev-1 IOS_PORT=4001 IOS_APPID=app AND_APPID=app AND_TURNED=0
ask() {
  LAST_ASKED="$1"
  cp "$WORK/$1.kept" "$WORK/$1.json"; : >"$WORK/$1.err"; echo 0.1 >"$WORK/$1.took"
  RC="$(cat "$WORK/$1.rc")"
}
on() { ask "$@"; }
witness() { :; }
until_ok() { :; }
kill() { :; }
look() { cp "$WORK/tree.kept" "$WORK/tree.json"; }
turn_trace() { TRACE=" a stand-in" UNREAD=0 WIDE=$((6 - ${TALL:-0})); }
table_read "$CHANGES"
eval "$RECONCILE"
look
"""

PLACEHOLDER = ("the field reads its placeholder's own text (9 characters): the runner could not tell this value "
               "from the placeholder, so what was typed cannot be told from nothing typed. Type text that differs "
               "from the placeholder, or read the field yourself afterwards")
NO_VALUE = "the field has no value the runner can read"
OLD_RUNNER = "does not say when its service started"


def function(path: str, name: str) -> str:
    found = re.findall(rf"^{name}\(\) \{{\n.*?^\}}$", open(path).read(), re.M | re.S)
    assert len(found) == 1, (path, name, len(found))
    return found[0]


def answer(outcome: str, why: str | None = None, **more: object) -> dict:
    return {"ok": True, "verified": outcome == "matched", "readOutcome": outcome, "why": why,
            "before": None, "after": None, **more}


def differs(why: str = "it was read otherwise", **more: object) -> dict:
    return {**answer("differs", why), "ok": False, "cause": "device", "read": "x", **more}


def drive(call: str, answers: dict[str, tuple[int, dict]], tree: dict | None = None, **env: str) -> dict[str, str]:
    work = tempfile.mkdtemp(dir=SCRATCH.name)
    for tag, (rc, said) in answers.items():
        with open(os.path.join(work, f"{tag}.kept"), "w") as f:
            json.dump(said, f)
        with open(os.path.join(work, f"{tag}.rc"), "w") as f:
            f.write(str(rc))
    field = {"identifier": "fixture-input", "bounds": {"x": 0, "y": 0, "w": 9, "h": 9}, **(tree or {})}
    with open(os.path.join(work, "tree.kept"), "w") as f:
        json.dump({"root": {"children": [field]}}, f)
    full = {**os.environ, "ROOT": ROOT, "WORK": work, "SMIX": "/nonexistent", "CHANGES": CHANGES,
            "RECONCILE": function(E2E, "reconcile"), **env}
    full.pop("SMIX_E2E_EVIDENCE", None)
    out = subprocess.run(["bash", "-c", DRIVE + call], capture_output=True, text=True, env=full, timeout=60)
    assert out.returncode == 0, (call, out.stdout, out.stderr)
    # each tag's verdict, then what its line says
    return {tag: f"{verdict} {rest}" for _, tag, verdict, rest in
            (line.split(maxsplit=3) for line in out.stdout.splitlines() if line.startswith("C11 "))}


def held(what: str, got: dict[str, str], want: dict[str, str]) -> None:
    seen = {tag: got[tag].split(" ", 1)[0] if tag in got else None for tag in want}
    assert seen == want, f"{what}: {seen}, not {want}"


def never_read() -> int:
    """The commands nothing reads back: unread, exit 0, the table's why."""
    table = dict(re.findall(r'Unread\(\s*"([^"]+)",\s*"([^"]+)"', open(CHANGES).read()))
    push = table["sim push"]
    good = (0, answer("unread", push))
    cases = {
        "PASS": [good],
        "FAIL": [(0, {k: v for k, v in good[1].items() if k != "readOutcome"}),
                 (0, {**good[1], "readOutcome": "differs"}), (1, differs(push)), (0, answer("matched"))],
    }
    for verdict, answers in cases.items():
        for rc, said in answers:
            held("unverified", drive('ask T; unverified T "sim push" "sim push"', {"T": (rc, said)}), {"T": verdict})
    return sum(map(len, cases.values()))


def reconciled() -> int:
    runner = {"device": "dev-1", "kind": "runner", "pid": 41, "port": 4001, "startedAtMs": 1765500000000,
              "why": "a runner left serving, for the next command to adopt"}
    booted = {"device": "dev-1", "kind": "booted", "pid": None, "port": None, "startedAtMs": None,
              "why": "a record of the device's state, not something to close"}
    good = answer("matched", after={"ledger": "adoptable", "owed": 0}, kept=[booted, runner])
    both = {"T": "PASS", "T-KEPT": "PASS"}
    held("reconcile", drive("reconcile T runner", {"T": (0, good)}), both)
    android = {**good, "kept": [{**runner, "kind": "androidRunner"}]}
    held("reconcile", drive("reconcile T androidRunner", {"T": (0, android)}), both)
    old = answer("unread", "a runner left serving is recorded", after=good["after"])
    held("reconcile, unread", drive("reconcile T runner", {"T": (0, old)}), {"T": "FAIL", "T-KEPT": "FAIL"})
    wrong = [[], [booted], [{**runner, "kind": "androidRunner"}], [{**runner, "device": "dev-2"}],
             [{**runner, "port": 4002}], [{**runner, "pid": None}], [{**runner, "startedAtMs": None}],
             [{**runner, "why": ""}], [runner, {**booted, "why": ""}]]
    for kept in wrong:
        got = drive("reconcile T runner", {"T": (0, {**good, "kept": kept})})
        held(f"reconcile, kept {kept}", got, {"T": "PASS", "T-KEPT": "FAIL"})
    free = {**good, "after": {"ledger": "free", "owed": 0}}
    held("reconcile, free", drive("reconcile T runner", {"T": (0, free)}), {"T": "PASS", "T-KEPT": "FAIL"})
    return 4 + len(wrong)


def cycled() -> int:
    tag, fields, hard = "IOS-RUNNER-CYCLE", "IOS-RUNNER-CYCLE-FIELDS", "IOS-RUNNER-CYCLE-HARD"
    assert OLD_RUNNER in open(CYCLE).read(), f"smix no longer says `{OLD_RUNNER}`"

    def said(outcome: str, before: tuple, after: tuple, why: str | None = None, answers: bool = True) -> dict:
        one = {"pid": before[0], "startedAt": "a", "startedAtMs": before[1]}
        two = {"pid": after[0], "startedAt": "a", "startedAtMs": after[1], "port": 4001, "answers": answers}
        made = differs(why or "x") if outcome == "differs" else answer(outcome, why)
        return {**made, "before": one, "after": two}

    again = (0, said("matched", (41, None), (42, 9)))
    old = f"the runner on port 4001 {OLD_RUNNER}: it is older than this smix"
    back = ("the runner on port 4001 answered /health before the cycle and had not come back within the 8 s "
            "bound, and its process (pid 41) still runs: it may still be restarting")
    probed = ("the runner on port 4001 had not come back within the 8 s bound, and whether its process (pid 41) "
              "still runs could not be read: EPERM")
    ledger = ("the ledger could not be read before the cycle, so the runner there now cannot be told from the "
              "one before: EIO")
    for part in ("still runs: it may still be restarting", "still runs could not be read",
                 "the ledger could not be read before the cycle"):
        assert part in open(CYCLE).read(), f"smix no longer says `{part}`"
    not_obtained = [
        ("the service is not back and its process still runs", said("unread", (41, 1), (41, None), back, False), "FAIL"),
        ("whether the process still runs was not read", said("unread", (41, 1), (41, None), probed, False), "FAIL"),
        ("the ledger was not read before the cycle", said("unread", (41, None), (41, None), ledger), "FAIL"),
        ("the runner does not say its start", said("unread", (41, None), (41, None), old), "FAIL"),
    ]
    for kind, first, two in not_obtained:
        got = drive("ios_runner_cycle", {tag: (0, first), hard: again})
        held(f"cycle, {kind}", got, {tag: "FAIL", fields: two, hard: "PASS"})
        assert f"not obtained ({kind})" in got[tag], got[tag]
    no_start = "not obtained (the runner does not say its start)"
    assert no_start in got[fields], got[fields]
    cases = [
        ("another start", 0, said("matched", (41, 1), (41, 2)), "PASS", "PASS"),
        ("another process", 0, said("matched", (40, 1), (41, 2)), "PASS", "PASS"),
        ("another process saying no start", 0, said("matched", (40, None), (41, None)), "PASS", "FAIL"),
        ("the same start", 1, said("differs", (41, 1), (41, 1)), "FAIL", "FAIL"),
        ("the same start, exit 0", 0, {**said("differs", (41, 1), (41, 1)), "ok": True}, "FAIL", "FAIL"),
        ("matched with nothing changed", 0, said("matched", (41, 1), (41, 1)), "FAIL", "PASS"),
        ("unread where the start was said", 0, said("unread", (41, 1), (41, 2), old), "FAIL", "FAIL"),
        ("unread for another reason", 0, said("unread", (41, 1), (41, 1), "cut short"), "FAIL", "FAIL"),
    ]
    for what, rc, first, one, two in cases:
        got = drive("ios_runner_cycle", {tag: (rc, first), hard: again})
        held(f"cycle, {what}", got, {tag: one, fields: two, hard: "PASS"})
    assert "not obtained" not in got[tag], got[tag]
    got = drive("ios_runner_cycle", {tag: (0, said("matched", (40, None), (41, None))), hard: again})
    assert no_start in got[fields], got[fields]
    soft = (0, cases[0][2])
    lost = copy.deepcopy(again[1])
    lost["readOutcome"] = "unread"
    held("cycle of an ended runner", drive("ios_runner_cycle", {tag: soft, hard: (0, lost)}), {hard: "FAIL"})
    return len(not_obtained) + len(cases) + 1


def placeholders() -> int:
    tag = "IOS-Q-PLACEHOLDER-FILL"
    ran = 0
    for rc, said, verdict in [
        (0, answer("unread", PLACEHOLDER), "PASS"),
        (0, answer("unread", NO_VALUE), "FAIL"),
        (0, answer("matched"), "FAIL"),
        (1, differs(PLACEHOLDER), "FAIL"),
    ]:
        held(tag, drive(f"ask {tag}; ios_placeholder_filled", {tag: (rc, said)}), {tag: verdict})
        ran += 1
    tag = "IOS-Q-PLACEHOLDER-CLEAR"
    for rc, said, tree, verdict in [
        (0, answer("matched"), {}, "PASS"),
        (0, answer("unread", NO_VALUE), {}, "PASS"),
        (0, answer("matched"), {"value": "type here"}, "FAIL"),
        (0, answer("unread", "the field could not be read"), {}, "FAIL"),
        (1, differs(NO_VALUE), {}, "FAIL"),
    ]:
        held(tag, drive(f"ask {tag}; ios_placeholder_cleared", {tag: (rc, said)}, tree), {tag: verdict})
        ran += 1
    return ran


def turned() -> int:
    unread = answer("unread", "the display still changed")
    cases = [(0, answer("matched"), "0", "PASS"), (0, answer("matched"), "2", "FAIL"),
             (0, unread, "2", "RECORD"), (0, unread, "0", "FAIL"),
             (1, differs(), "2", "FAIL"), (0, {**differs(), "ok": True}, "2", "FAIL")]
    for rc, said, tall, verdict in cases:
        got = drive("turn_rounds 1", {"AND-TURN-1": (rc, said), "AND-TURN-1-BACK": (0, answer("matched"))}, TALL=tall)
        held(f"turn, {said['readOutcome']} with {tall} tall", got, {"AND-TURN-1": verdict})
    return len(cases)


def returned() -> int:
    """`press-key return` that moved no focus, as the keyboard script holds it."""
    source = open(KEYS).read()
    check = re.findall(r'^\[ "\$\(field [^\n]*readOutcome[^\n]*\n[^\n]*a Return that moved no focus[^\n]*$', source, re.M)
    assert len(check) == 1, check
    script = 'fail() { echo "FAIL: $1"; exit 1; }\n' + re.findall(r"^field\(\) \{.*\}$", source, re.M)[0] + "\n" + check[0]
    cases = [(answer("unread", "x"), 0), (answer("matched"), 1), ({**differs(), "ok": True}, 1), (differs(), 1)]
    for said, rc in cases:
        work = tempfile.mkdtemp(dir=SCRATCH.name)
        with open(os.path.join(work, "key.json"), "w") as f:
            json.dump(said, f)
        out = subprocess.run(["bash", "-c", script], capture_output=True, text=True, env={**os.environ, "WORK": work})
        assert out.returncode == rc, (said, out.stdout, out.stderr)
    return len(cases)


def main() -> int:
    ran = [never_read(), reconciled(), cycled(), placeholders(), turned(), returned()]
    assert ran == [5, 13, 13, 9, 6, 4], ran
    print(f"read-back-outcomes.test: ok ({sum(ran)} answers)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
