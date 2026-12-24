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
UNREAD = os.path.join(ROOT, "crates/smix-input/src/unread.rs")
CHANGES = os.path.join(ROOT, "crates/smix-cli/src/outcome/changes.rs")

# a stand-in for `ask`: the next answer written for the tag, and its exit code
DRIVE = r"""set -uo pipefail
source "$ROOT/scripts/lib/deadline.sh"
source "$ROOT/scripts/dev/lib/read-back-checks.sh"
source "$ROOT/scripts/dev/lib/read-back-android-turn.sh"
source "$ROOT/scripts/dev/lib/read-back-ios.sh"
source "$ROOT/scripts/dev/lib/read-back-android-launch.sh"
: >"$WORK/verbs"
DEV=dev-1 PORT=4001 UDID=dev-1 IOS_PORT=4001 IOS_APPID=app AND_APPID=app AND_TURNED=0
SERIAL=dev-1 AND_PORT=4001 POPUP=p BUTTON=b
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
    same = said("matched", (41, None), (41, 9))
    held("cycle of an ended runner, the same process", drive("ios_runner_cycle", {tag: soft, hard: (0, same)}), {hard: "FAIL"})
    return len(not_obtained) + len(cases) + 2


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


def without(said: dict, key: str, within: str | None = None) -> dict:
    said = copy.deepcopy(said)
    del (said[within] if within else said)[key]
    return said


def after(said: dict, **more: object) -> dict:
    return {**said, "after": {**said["after"], **more}}


WINDOWS = "the runner's window list"
DUMPSYS_AND_WINDOWS = f"adb dumpsys activity, {WINDOWS}"
LAUNCHD = "the simulator's launchd"
SETTINGS = "com.android.settings"


def launched_in_a_window() -> int:
    """Twenty launches a run, each given its own answer and trees."""
    good = answer("matched", after={"front": "app", "readThrough": DUMPSYS_AND_WINDOWS, "running": "app"}, readOnce=True)
    wrong = [(0, after(good, readThrough=WINDOWS)), (0, after(good, readThrough="adb dumpsys activity")),
             (0, without(good, "readThrough", "after")), (1, good), (0, {**good, "verified": False}),
             (0, {**answer("unread", "x"), "after": good["after"]})]
    trees = ("and_sh() { :; }; tree_counts() { case $LAST_ASKED in AND-LAUNCH-19 | *TERMINATE-[1-9] | *TERMINATE-1[0-9]) "
             'echo "0 1 0" ;; *) echo "1 1 0" ;; esac; }; and_launch_window')
    answers = {f"AND-LAUNCH-{i}": (0, good) for i in range(1, 21)}
    answers.update({f"AND-LAUNCH-{i}": said for i, said in enumerate(wrong, 2)})
    want = {f"AND-LAUNCH-WIN-{i}": "PASS" for i in range(1, 19)}
    # 19: no element of the app after the launch; 20: one left after the terminate
    want.update({f"AND-LAUNCH-WIN-{i}": "FAIL" for i in [*range(2, 2 + len(wrong)), 19, 20]})
    held("launch, a window", drive(trees, answers), {**want, "AND-LAUNCH-READ-ONCE": "PASS"})
    for once in (without(good, "readOnce"), {**good, "readOnce": False}):
        got = drive(trees, {**answers, "AND-LAUNCH-1": (0, once)})
        held("launch, readOnce", got, {"AND-LAUNCH-WIN-1": "PASS", "AND-LAUNCH-READ-ONCE": "FAIL"})
    return len(want) + 2


def handed_over() -> int:
    tag = "AND-LAUNCH-HANDS-OVER"
    good = differs(f"{SETTINGS} has been resumed for 2 s after the launch drew", read={"resumed": SETTINGS},
                   after={"front": SETTINGS, "readThrough": DUMPSYS_AND_WINDOWS, "running": "app"})
    old = answer("unread", f"no window of app was listed; {SETTINGS} is resumed",
                 after={"readThrough": WINDOWS, "running": "app"})
    unlooked = answer("matched", after=good["after"], readOnce=True)
    wrong = [(0, old), (0, unlooked), (0, after(unlooked, front="app")), (0, {**unlooked, "read": good["read"]}),
             (1, {**good, "verified": True, "readOutcome": "matched"}),
             (0, good), (1, {**good, "ok": True}), (1, {**good, "verified": True}),
             (1, {**good, "readOutcome": "unread"}), (1, without(good, "readOutcome")),
             (1, {**good, "read": {"resumed": "com.example.other"}}), (1, {**good, "read": {"resumed": "app"}}),
             (1, {**good, "read": {"resumed": None}}), (1, without(good, "read")),
             (1, {**good, "cause": "app"}), (1, without(good, "cause")),
             (1, without(good, "front", "after")), (1, after(good, front="app")), (1, after(good, over=SETTINGS))]
    armed = {f"{tag}-ARM": (0, answer("matched"))}
    for rc, said, verdict in [(1, good, "PASS"), *((rc, said, "FAIL") for rc, said in wrong)]:
        got = drive("and_launch_hands_over", {**armed, tag: (rc, said)})
        held(f"launch, handed over, exit {rc} {said}", got, {tag: verdict})
    got = drive("and_launch_hands_over", {**armed, tag: (0, good)})[tag]
    for part in ("expected exit 1", '"cause": "device"', '"read": {"resumed": "com.android.settings"}'):
        assert part in got, f"the line of a hand-over that fails does not say {part}: {got}"
    return 1 + len(wrong)


def launched_with_words() -> int:
    """The arguments a launch is given are the ones the app's label must show, each as it was given."""
    tag = "AND-LAUNCH-WORDS"
    call = ('ask() { LAST_ASKED="$1"; RC=0; echo 0.1 >"$WORK/$1.took"; : >"$WORK/$1.err"; cp "$WORK/good.kept" "$WORK/$1.json"; }; '
            'witness() { local t="$1"; shift 4; SAW=""; if "$@"; then pass "$t" "$SAW"; else flunk "$t" "$SAW"; fi; }; and_launch_words')
    source = function(os.path.join(HERE, "lib/read-back-android-launch.sh"), "and_launch_words")
    given = subprocess.run(["bash", "-c", 'ask() { [ "$1" != AND-LAUNCH-WORDS ] || { while [ "$1" != -- ]; do shift; done; shift; printf "%s\\n" "$@"; }; }; '
                            'verified() { :; }; witness() { :; }; SERIAL=s AND_APPID=a\n' + source + "\nand_launch_words"],
                           capture_output=True, text=True, check=True).stdout.splitlines()
    pairs = dict(zip(given[::2], given[1::2], strict=True))
    assert pairs == {"word.space": "two words", "word.single": "it's", "word.double": 'say "hi"', "word.dollar": "$HOME"}, pairs

    def label(**of: str) -> str:
        shown = {**{k.removeprefix("word."): v for k, v in pairs.items()}, **of}
        return " | ".join(f"{k}={shown[k]}" for k in sorted(shown))

    wrong = [label(space="two"), label(single="its"), label(double="say hi"), label(dollar="/data"), label(dollar=""), "null", ""]
    for text, verdict in [(label(), "PASS"), *((text, "FAIL") for text in wrong)]:
        got = drive(call, {"good": (0, answer("matched"))}, {"identifier": "app:id/fixture_given_words", "label": text})
        held(f"launch arguments shown as {text}", got, {tag: "PASS", f"{tag}-WITNESS": verdict, f"{tag}-BACK": "PASS"})
    got = drive(call, {"good": (0, answer("matched"))})
    held("launch arguments, no such label", got, {f"{tag}-WITNESS": "FAIL"})
    return 2 + len(wrong)


def launched_without_a_runner() -> int:
    """`sim launch` on a simulator before `runner up`, in both places it is asked."""
    good = answer("unread", f"app has a process ({LAUNCHD}); whether it is in front was not read: no runner is up for the device",
                  after={"readThrough": LAUNCHD, "running": "app"})
    old = answer("matched", after=good["after"])
    both, only, fields = ("FAIL", "FAIL"), ("FAIL", "PASS"), ("PASS", "FAIL")
    cases = [(0, good, ("PASS", "PASS")), (0, old, only), (0, without(old, "readOutcome"), only), (1, good, only),
             (0, {**good, "ok": False}, only), (0, {**good, "verified": True}, only),
             (0, {**good, "readOutcome": "matched"}, only), (0, without(good, "readOutcome"), only),
             (0, {**good, "why": "whether app has a process was not read"}, only), (0, {**good, "why": None}, only),
             (1, {**differs("app has no process"), "after": {"readThrough": LAUNCHD}}, both),
             (0, after(good, running="other"), fields), (0, without(good, "running", "after"), fields),
             (0, after(good, readThrough=f"{LAUNCHD}, XCUITest"), fields)]
    calls = ["runner_fields() { :; }; ios_permission_and_launch", 'wants() { [ "$1" = launch ]; }; ios_families']
    for call in calls:
        for rc, said, (one, two) in cases:
            held(f"launch without a runner, exit {rc} {said}, by {call}", drive(call, {"IOS-LAUNCH": (rc, said)}),
                 {"IOS-LAUNCH": one, "IOS-LAUNCH-FIELDS": two})
    return len(calls) * len(cases)


def launched_with_a_runner() -> int:
    """`sim launch` on a simulator whose runner is up: XCUITest sees the app in front."""
    tag = "IOS-LAUNCH-ASK"
    good = answer("matched", after={"front": "app", "readThrough": f"{LAUNCHD}, XCUITest", "running": "app"}, readOnce=True)
    old = answer("matched", after={"readThrough": LAUNCHD, "running": "app"})
    unread = answer("unread", "whether it is in front was not read: no runner is up for the device", after=old["after"])
    wrong = [(0, old), (0, unread), (1, good), (0, {**good, "ok": False}), (0, {**good, "verified": False}),
             (0, {**good, "readOutcome": "unread"}), (0, without(good, "readOutcome")), (0, without(good, "readOnce")),
             (0, {**good, "readOnce": False}), (0, without(good, "front", "after")), (0, after(good, front="other")),
             (0, after(good, readThrough=LAUNCHD)), (0, {**good, "why": "x"})]
    for rc, said, verdict in [(0, good, "PASS"), *((rc, said, "FAIL") for rc, said in wrong)]:
        held(f"launch with a runner, exit {rc} {said}", drive("ios_ask", {tag: (rc, said)}), {tag: verdict})
    return 1 + len(wrong)


def key_pressed() -> int:
    """The script's own lines around `press-key tab` on Android."""
    tag = "AND-PRESS-KEY-TAB"
    lines = re.findall(rf"^  on {tag} .*?(?=^  if until_ok)", open(E2E).read(), re.M | re.S)
    assert len(lines) == 1, lines
    why = re.findall(r'pub const PRESS_KEY: &str =\s*"([^"]*)"', open(UNREAD).read())
    assert len(why) == 1, why
    good = answer("unread", why[0])
    wrong = [(0, answer("matched", readOnce=True)), (1, good), (0, {**good, "verified": True}), (1, differs(why[0])),
             (0, {**good, "ok": False}), (0, without(good, "readOutcome")), (0, {**good, "why": "x"})]
    for rc, said, verdict in [(0, good, "PASS"), *((rc, said, "FAIL") for rc, said in wrong)]:
        held(f"press-key tab, exit {rc} {said}", drive(lines[0], {tag: (rc, said)}), {tag: verdict})
    return 1 + len(wrong)


def main() -> int:
    ran = [never_read(), reconciled(), cycled(), placeholders(), turned(), returned(), launched_in_a_window(),
           handed_over(), launched_with_words(), launched_without_a_runner(), launched_with_a_runner(), key_pressed()]
    assert ran == [5, 13, 14, 9, 6, 4, 22, 20, 9, 28, 14, 8], ran
    print(f"read-back-outcomes.test: ok ({sum(ran)} answers)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
