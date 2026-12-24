#!/usr/bin/env python3
"""What `sim launch` and `sim lock` say while an emulator's guest is up in adb
and its system services are not.

  read-back-measure-reboot-back.py run     guest reboots until MEASURE_END_AT, then the verdict
  read-back-measure-reboot-back.py judge <answers.jsonl>

A round: the two commands before the reboot (`when=before`; the launch that
answers ok is the round's control), `adb reboot`, and from the moment adb
lists the serial again the two in turn (`when=back`) until the user is
unlocked and a launch answers ok, 240 s at most. Around every command the
guest is read: adb's word, `dumpsys user`, `sys.boot_completed`.

Every answer is held to that state, whichever moment it was given:
  - `has no MAIN activity` while the app is installed
  - `is locked` while the device has no credential
  - `not running` while adb has the serial or its emulator process lives
  - cause `app` or `unknown` for a guest that was still starting
A sentence is wrong only when it is wrong in the state read before the
command and in the one read after it. A device without a credential passes
through RUNNING_LOCKED while it starts, so `is locked` there is wrong too.

Exits: 0 measured and every sentence true; 3 measured and some are not;
4 not measured (fewer than two rounds whose control held and which met both
commands while the guest was starting). Needs SMIX, OUT, DEVICE, AVD, APP.
"""

import os
import re
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from read_back_device import bound, guest, guest_state, now_ms, on, seconds_left, why_of  # noqa: E402
from read_back_rounds import ask, keep, out_path, reading, rows_of, unjudged  # noqa: E402

ANSWERS = "answers.jsonl"
UP = "RUNNING_UNLOCKED"
WATCH_S = float(os.environ.get("REBOOT_BACK_WATCH_S", "240"))
MOST_ROUNDS = int(os.environ.get("REBOOT_BACK_MOST_ROUNDS", "8"))
WANTED_ROUNDS = 2


def starting(state: dict) -> bool:
    """the serial is in adb and the guest was read as not up yet"""
    return state["adb"] == "device" and (state["booted"] is False or state["user"] not in (None, UP))


def unread(state: dict) -> bool:
    """neither that it is starting nor that it is up"""
    return state["adb"] == "unread" or state["adb"] == "device" and not starting(state) and None in (state["user"], state["booted"])


def states_of(row: dict) -> list:
    return [row["state_before"], row["state_after"]]


def undecided(row: dict) -> str:
    """what was not read and the answer cannot be held to; empty when it can be"""
    if row["exit"] == 0:
        return ""
    words = row["words"] or ""
    if re.search(r"no MAIN activity", words) and row["installed"] is None:
        return "whether the app is installed"
    if re.search(r"\bis locked\b", words) and row["credential"] is None:
        return "whether there is a credential"
    states = [s["adb"] for s in states_of(row)]
    if re.search(r"\bnot running\b", words) and not row["emulator"] and "device" not in states and (row["emulator"] is None or "unread" in states):
        return "whether the emulator runs"
    if row["cause"] in ("app", "unknown") and unread(row["state_before"]) and unread(row["state_after"]):
        return "how far the guest was"
    # wrong in the state that was read: whether it was in the other one too is not known
    for one, other in (states_of(row), states_of(row)[::-1]):
        if unread(one) and not wrong_in(row, one) and wrong_in(row, other):
            return "how far the guest was"
    return ""


def wrong_in(row: dict, state: dict) -> str:
    """what is not true of `state` in the answer; empty when nothing is"""
    if row["exit"] == 0:
        return ""
    words = row["words"] or ""
    if re.search(r"no MAIN activity", words) and row["installed"]:
        return "no-main-activity-while-installed"
    if re.search(r"\bis locked\b", words) and row["credential"] is False:
        return "locked-without-a-credential"
    if re.search(r"\bnot running\b", words) and (state["adb"] == "device" or row["emulator"]):
        return "not-running-while-it-runs"
    if row["cause"] in ("app", "unknown") and (starting(state) or state["adb"] not in ("device", "unread")):
        return f"cause-{row['cause']}-while-starting"
    return ""


def wrong(row: dict) -> str:
    return wrong_in(row, row["state_before"]) and wrong_in(row, row["state_after"])


def judge(rows: list) -> tuple:
    """(exit status, the lines that say it)"""
    lines, good = [], 0
    # a command that did not end in its time answered nothing
    answers = [r for r in rows if r.get("command") and not r.get("not_sent") and r["exit"] != "timeout"]
    for n in sorted({r["round"] for r in rows}):
        mine = [r for r in answers if r["round"] == n]
        control = any(r["when"] == "before" and r["command"] == "launch" and r["exit"] == 0 for r in mine)
        met = {r["command"] for r in mine if r["when"] == "back" and (starting(r["state_before"]) or starting(r["state_after"]))}
        why = [] if control else ["the launch before the reboot did not answer ok"]
        why += [f"no {c} was answered while the guest was starting" for c in ("launch", "lock") if c not in met]
        why += sorted({f"{r['command']} said {r['words']!r} and {undecided(r)} was not read" for r in mine if undecided(r)})
        if why:
            lines.append(f"MEASURE-UNJUDGED reboot-back round={n} {'; '.join(why)}")
        else:
            good += 1
    counts = {}
    for when in ("before", "back"):
        here = [r for r in answers if r["when"] == when]
        bad = [(r, wrong(r)) for r in here if wrong(r)]
        counts[when] = (len(bad), len(here))
        for r, what in bad:
            s = r["state_before"]
            lines.append(f"MEASURE reboot-back-wrong round={r['round']} when={when} command={r['command']} what={what} cause={r['cause']} "
                         f"user={s['user']} booted={s['booted']} said={r['words']!r}")
    locked = sum(1 for r in answers if wrong(r) == "locked-without-a-credential")
    measured = good >= WANTED_ROUNDS
    any_wrong = counts["before"][0] + counts["back"][0]
    verdict = "not-measured" if not measured else "sentences-wrong" if any_wrong else "sentences-true"
    lines.append(f"MEASURE-END kind=measure-reboot-back verdict={verdict} rounds_judged={good} "
                 f"before_wrong={counts['before'][0]}/{counts['before'][1]} back_wrong={counts['back'][0]}/{counts['back'][1]} locked_said_without_credential={locked}")
    return (4 if not measured else 3 if any_wrong else 0), lines


class Round:
    def __init__(self, n: int):
        self.n, self.asked, self.credential, self.installed = n, 0, None, None

    def read_the_device(self) -> None:
        a = guest(f"r{self.n}-lock-settings", 15, "shell", "dumpsys lock_settings")
        kinds = set(re.findall(r"CredentialType: *(\S+)", a.out))
        self.credential = None if not kinds else kinds != {"NONE"}
        a = guest(f"r{self.n}-packages", 15, "shell", "pm list packages")
        self.installed = f"package:{os.environ['APP']}" in a.out.split() if a.rc == 0 and "package:" in a.out else None

    def command(self, when: str, what: str) -> dict:
        self.asked += 1
        tag = f"r{self.n}-{when}-{self.asked:02d}-{what}"
        before = guest_state(f"{tag}-0")
        a = on(tag, 60, "sim", what, *(["--app", os.environ["APP"]] if what == "launch" else []))
        after = guest_state(f"{tag}-1")
        row = {"round": self.n, "when": when, "command": what, "at_ms": a.start_ms, "took_ms": a.took_ms, "exit": a.rc,
               **why_of(a), "state_before": before, "state_after": after, "emulator": emulator_lives(tag),
               "credential": self.credential, "installed": self.installed}
        if "[c10-wrapper] refused" in a.err:  # the job's own guard answered, not smix
            row["not_sent"] = True
        keep(ANSWERS, row)
        reading(f"reboot-back round={self.n} when={when} command={what} exit={a.rc} cause={row['cause']} adb={before['adb']} user={before['user']} "
                f"booted={before['booted']} user_after={after['user']} booted_after={after['booted']} said={(row['words'] or '')[:160]!r}")
        return row


def emulator_lives(tag: str):
    """None: not read"""
    a = ask(f"{tag}-ps", bound(5), ["ps", "-axo", "command="])
    if a.rc != 0:
        return None
    return any("qemu-" "system" in line and f" -avd {os.environ['AVD']} " in f"{line} " for line in a.out.splitlines())


def one_round(n: int) -> bool:
    """False when the guest did not come back: no further round is begun"""
    r = Round(n)
    r.read_the_device()
    for what in ("launch", "lock"):
        r.command("before", what)
    # without it the old guest could not be told from the new one
    first = next((s for s in (guest_state(f"r{n}-first")["boot_id"] for _ in range(5)) if s), None)
    if not first:
        unjudged(f"reboot-back round={n} the boot id was not read: not rebooted")
        return False
    a = guest(f"r{n}-reboot", 30, "reboot")
    began, away, turn = time.time(), False, 0
    reading(f"reboot-back round={n} reboot exit={a.rc} boot_id={first}")
    while time.time() - began < WATCH_S and seconds_left() > 30:
        # adb may still list the old guest for a moment
        state = guest_state(f"r{n}-wait")
        if state["adb"] not in ("device", "unread") or (state["boot_id"] and state["boot_id"] != first):
            away = True
        if not away or state["adb"] != "device":
            time.sleep(0.2)
            continue
        row = r.command("back", ("launch", "lock")[turn % 2])
        turn += 1
        s = row["state_before"]
        if row["command"] == "launch" and row["exit"] == 0 and s["user"] == UP and s["booted"]:
            reading(f"reboot-back round={n} up after_s={time.time() - began:.0f}")
            on(f"r{n}-wake", 60, "sim", "wake")
            return True
    unjudged(f"reboot-back round={n} the guest was not up again in {time.time() - began:.0f} s")
    return False


def run() -> int:
    n, longest = 0, 0.0
    while n < MOST_ROUNDS and seconds_left() > max(longest * 1.2, 60):
        n += 1
        began = now_ms()
        keep(ANSWERS, {"round": n})
        if not one_round(n):
            break
        longest = max(longest, (now_ms() - began) / 1000)
    rc, lines = judge(rows_of(out_path(ANSWERS)))
    print("\n".join(lines), flush=True)
    return rc


if __name__ == "__main__":
    if sys.argv[1:] == ["run"]:
        sys.exit(run())
    if len(sys.argv) == 3 and sys.argv[1] == "judge":
        status, said = judge(rows_of(sys.argv[2]))
        print("\n".join(said))
        sys.exit(status)
    sys.exit(__doc__)
