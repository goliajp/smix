#!/usr/bin/env python3
"""Whether an iOS app's preferences are written again after `sim clear-data`.

  read-back-measure-clear-data.py run     rounds until MEASURE_END_AT, then the verdict
  read-back-measure-clear-data.py judge <rounds.jsonl>

Once reported: after a clear the app started and worked, and its container's
Library/Preferences never came back until the app was installed again; on a
machine under load, not on an idle one. So every round keeps load1.

The fixture app started with `-write-pref` writes one preference, a value new
at every launch, and shows in a label what it reads back. A round: the app
runs or is ended, `sim clear-data`, a wait, a launch with `-write-pref`, then
two readings until both say the label's value or PREFS_S is over: the plist in
the container, and `defaults read` inside the simulator. The first round is
the control, with no clear: when the two do not say the label's value there,
nothing after it says anything about the clear.

A round whose plist is absent is looked at again LATE_S later and after one
more launch without a clear; then the app is installed again and the control
is taken again. It shows the defect only when the plist was still absent at
the later look and that next control held: a plist that came late, one that
says another value, and a simulator that writes nobody's preferences are
counted apart.

Exits: 0 judged, whichever way; 4 not measured. Needs SMIX, OUT, UDID, PORT
(the runner), APP and APP_PATH; the device is booted and the app installed.
"""

import os
import plistlib
import re
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from read_back_rounds import (  # noqa: E402
    ask, keep, load1, node_of, now_ms, out_path, reading, rows_of, seconds_left, smix, unjudged, words_of)

KEY, LABEL, SWITCH = "fixture-written", "pref-read-back", "-write-pref"
ROUNDS = "rounds.jsonl"
ABSENT, UNREAD = "absent", "unread"
# a label is waited for this long, then the two readings
LABEL_S, PREFS_S, LATE_S = (float(os.environ.get(f"CLEAR_DATA_{n}", v)) for n, v in (("LABEL_S", 40), ("PREFS_S", 20), ("LATE_S", 30)))
MOST_ROUNDS = int(os.environ.get("CLEAR_DATA_MOST_ROUNDS", "40"))
# the seconds between the clear and the launch, in turn
GAPS = (0, 0, 3, 3)


def on_disk(container: str, app: str) -> str:
    """the key's value in the container's plist, `absent`, `no-key`, or `unread: <why>`"""
    try:
        with open(f"{container}/Library/Preferences/{app}.plist", "rb") as f:
            said = plistlib.load(f)
    except FileNotFoundError:
        return ABSENT
    except Exception as e:  # a plist caught half written is no reading
        return f"{UNREAD}: {type(e).__name__}"
    return str(said.get(KEY, "no-key"))


def by_defaults(tag: str) -> str:
    a = ask(tag, 20, ["xcrun", "simctl", "spawn", os.environ["UDID"], "defaults", "read", os.environ["APP"], KEY])
    if a.rc == 0:
        return a.out.strip()
    return ABSENT if "does not exist" in a.err else f"{UNREAD}: exit {a.rc}"


def runs(tag: str):
    """True or False; None when launchd's list was not read"""
    a = ask(tag, 20, ["xcrun", "simctl", "spawn", os.environ["UDID"], "launchctl", "list"])
    if a.rc != 0 or "Label" not in a.out:
        return None
    return re.search(rf"^\d+\s+\S+\s+UIKitApplication:{re.escape(os.environ['APP'])}\[", a.out, re.M) is not None


def container(tag: str) -> str:
    a = ask(tag, 20, ["xcrun", "simctl", "get_app_container", os.environ["UDID"], os.environ["APP"], "data"])
    return a.out.strip() if a.rc == 0 else ""


def on_app(tag: str, secs: float, *words: str):
    return smix(tag, secs, "sim", words[0], "--device", os.environ["UDID"], "--app", os.environ["APP"], *words[1:])


def label(tag: str, since: str) -> str:
    """what the app says it reads back, once that is another value than `since`; empty when it never was"""
    end = time.time() + LABEL_S
    while time.time() < end:
        a = smix(tag, min(20, end - time.time()), "tree", "--device", os.environ["UDID"], "--runner-port", os.environ["PORT"])
        said = words_of(node_of(a.said, LABEL))
        if said.startswith("written-") and said != since:
            return said
        time.sleep(0.3)
    return ""


def look(tag: str, home: str, want: str) -> dict:
    """both readings, again until each says `want` or PREFS_S is over"""
    began, seen = now_ms(), {}
    while True:
        # the disk last: `defaults` may take seconds, and the plist may come in them
        defaults, disk = by_defaults(f"{tag}-defaults"), on_disk(home, os.environ["APP"])
        for name, said in (("disk", disk), ("defaults", defaults)):
            if said == want:
                seen.setdefault(f"{name}_ms", now_ms() - began)
        if disk == defaults == want or now_ms() - began >= PREFS_S * 1000:
            return {"disk": disk, "defaults": defaults, **seen}
        time.sleep(0.5)


def launch_and_look(tag: str, row: dict, since: str, end_first: bool) -> None:
    if end_first:  # a launch of a running app would bring the old screen forward
        on_app(f"{tag}-end", 60, "terminate")
    a = on_app(f"{tag}-launch", 90, "launch", "--", SWITCH)
    row.update(launch=a.rc, launch_ms=a.took_ms)
    row["label"] = label(f"{tag}-tree", since) if a.rc == 0 else ""
    # the container is asked for again: the path of a cleared app is a reading too
    home = container(f"{tag}-container")
    row["container"] = home
    if row["label"] and home:
        row.update(look(tag, home, row["label"]))


def one_round(n: int, kind: str, since: str) -> dict:
    """kind is control, running or stopped"""
    tag, row = f"r{n:02d}", {"n": n, "kind": kind, "at_ms": now_ms(), "load1": load1()}
    if kind != "control":
        if kind == "stopped":
            row["terminate"] = on_app(f"{tag}-terminate", 60, "terminate").rc
        row["ran"] = runs(f"{tag}-runs")
        row["load1"] = load1()
        a = on_app(f"{tag}-clear", 90, "clear-data")
        home = container(f"{tag}-cleared")
        row.update(clear=a.rc, clear_ms=a.took_ms, verified=a.said.get("verified"),
                   after_clear=on_disk(home, os.environ["APP"]) if home else UNREAD, cleared_container=home)
        gap = GAPS[n % len(GAPS)]
        time.sleep(gap)
        row["gap_s"] = gap
    launch_and_look(tag, row, since, kind == "control")
    row["load1_end"] = load1()
    return row


def why_unjudged(row: dict) -> str:
    """why a round says nothing of the preferences; empty when it was judged"""
    if row["kind"] != "control":
        if row.get("ran") is not (row["kind"] == "running"):
            return f"the app was to be {row['kind']} and launchd said running={row.get('ran')}"
        if row.get("clear") != 0:
            return f"sim clear-data ended {row.get('clear')}"
        if row.get("after_clear") != ABSENT:
            return f"after the clear the plist read {row.get('after_clear')}"
    if row.get("launch") != 0:
        return f"sim launch ended {row.get('launch')}"
    if not row.get("label"):
        return "the app never showed what it reads back"
    for name in ("disk", "defaults"):
        if str(row.get(name, UNREAD)).startswith(UNREAD):
            return f"{name} was not read: {row.get(name)}"
    return ""


def written(row: dict) -> bool:
    return row.get("disk") == row.get("defaults") == row["label"]


def outcome(row: dict, late: dict, control) -> tuple:
    """(back | late | missing | differs | unjudged, why) of a round after a clear; `control` is the next one taken"""
    why = why_unjudged(row)
    if why:
        return "unjudged", why
    if written(row):
        return "back", ""
    if row["disk"] != ABSENT:
        return "differs", f"label={row['label']} disk={row['disk']} defaults={row['defaults']}"
    if not late or late["disk"].startswith(UNREAD):
        return "unjudged", "the plist was absent and not read again later"
    if late["disk"] != ABSENT:
        return "late", f"the plist came between {PREFS_S:g} s and {late['after_s']:.0f} s"
    if control is None or why_unjudged(control) or not written(control):
        return "unjudged", "the plist stayed absent and no control after it held"
    return "missing", ""


def judge(rows: list) -> tuple:
    """(exit status, the lines that say it)"""
    controls = [r for r in rows if r["kind"] == "control"]
    rounds = [r for r in rows if r["kind"] in ("running", "stopped")]
    if not controls or why_unjudged(controls[0]) or not written(controls[0]):
        why = "no control round" if not controls else why_unjudged(controls[0]) or f"disk={controls[0]['disk']} defaults={controls[0]['defaults']} label={controls[0]['label']}"
        return 4, [f"MEASURE-UNJUDGED clear-data the control did not hold: {why}",
                   f"MEASURE-END kind=measure-clear-data-prefs verdict=not-measured control=no rounds={len(rounds)}"]
    lines, count, looked = [], {}, {r["n"]: r for r in rows if r["kind"] == "late"}
    for r in rounds:
        what, why = outcome(r, looked.get(r["n"], {}), next((c for c in controls if c["n"] > r["n"]), None))
        count[r["kind"], what] = count.get((r["kind"], what), 0) + 1
        if why:
            lines.append(f"MEASURE-{'UNJUDGED' if what == 'unjudged' else 'NOTE'} clear-data round={r['n']} {what}: {why}")

    def of(what, kinds=("running", "stopped")):
        return sum(count.get((k, what), 0) for k in kinds)
    answered = {k: of("back", (k,)) + of("late", (k,)) + of("missing", (k,)) for k in ("running", "stopped")}
    verdict = "reproduced" if of("missing") else "not-reproduced" if all(answered.values()) else "not-measured"
    held = all(not why_unjudged(c) and written(c) for c in controls)
    loads = [r["load1"] for r in rounds]
    lines.append(
        f"MEASURE-END kind=measure-clear-data-prefs verdict={verdict} control={'yes' if held else 'not-every-time'} rounds={len(rounds)} unjudged={of('unjudged')} "
        f"running={of('missing', ('running',))}/{answered['running']} stopped={of('missing', ('stopped',))}/{answered['stopped']} late={of('late')} differs={of('differs')} "
        f"load1={min(loads) if loads else '-'}..{max(loads) if loads else '-'}")
    return (4 if verdict == "not-measured" else 0), lines


def say(row: dict) -> None:
    reading("clear-data " + " ".join(f"{k}={row[k]}" for k in (
        "n", "kind", "load1", "ran", "clear", "clear_ms", "verified", "gap_s", "launch", "launch_ms", "label", "disk", "disk_ms", "defaults", "defaults_ms", "load1_end") if k in row))


def evidence(row: dict) -> None:
    """the later look, then what the simulator and the disk show while the preferences are missing"""
    tag, udid, app = f"r{row['n']:02d}-missing", os.environ["UDID"], os.environ["APP"]

    def bound(secs: float) -> float:
        return max(1, min(secs, seconds_left()))
    began = time.time()
    time.sleep(bound(LATE_S))
    defaults, disk = by_defaults(f"{tag}-late"), on_disk(row["container"], app)
    late = {"kind": "late", "n": row["n"], "disk": disk, "defaults": defaults, "after_s": PREFS_S + time.time() - began}
    keep(ROUNDS, late)
    reading(f"clear-data-missing n={row['n']} after_s={late['after_s']:.0f} disk={disk} defaults={defaults}")
    ask(f"{tag}-files", bound(20), ["ls", "-laR", f"{row['container']}/Library"])
    ask(f"{tag}-launchd", bound(20), ["xcrun", "simctl", "spawn", udid, "launchctl", "list"])
    ask(f"{tag}-domain", bound(20), ["xcrun", "simctl", "spawn", udid, "defaults", "read", app])
    ask(f"{tag}-log", bound(60), ["xcrun", "simctl", "spawn", udid, "log", "show", "--last", "2m", "--style", "compact",
                                  "--predicate", f'process == "cfprefsd" OR (subsystem == "com.apple.defaults" AND eventMessage CONTAINS "{app}")'])
    if seconds_left() < PREFS_S + LABEL_S:
        return
    again = {}
    launch_and_look(f"{tag}-again", again, row["label"], True)
    reading(f"clear-data-next-launch n={row['n']} label={again.get('label') or '-'} disk={again.get('disk', '-')} defaults={again.get('defaults', '-')}")


def run() -> int:
    n, since, turn, longest = 0, "", 0, 0.0
    kind = "control"
    while n < MOST_ROUNDS:
        # a round that would not end in time is not begun
        if n and seconds_left() < max(longest * 1.25, 30):
            reading(f"clear-data stopped=time rounds_done={n} left_s={seconds_left():.0f}")
            break
        began = time.time()
        row = one_round(n, kind, since)
        longest = max(longest, time.time() - began)
        keep(ROUNDS, row)
        say(row)
        since = row.get("label") or since
        bad = why_unjudged(row)
        if kind == "control" and (bad or not written(row)):
            break
        n += 1
        kind = ("running", "stopped")[turn % 2]
        turn += 1
        if row["kind"] != "control" and not bad and row["disk"] == ABSENT:
            evidence(row)
            # without the time for the control nothing after this would count
            if seconds_left() < max(longest, 30):
                reading(f"clear-data stopped=time rounds_done={n} left_s={seconds_left():.0f}")
                break
            on_app(f"r{n:02d}-uninstall", 60, "uninstall")
            smix(f"r{n:02d}-install", 120, "sim", "install", "--device", os.environ["UDID"], os.environ["APP_PATH"])
            kind, turn = "control", turn - 1
    rc, lines = judge(rows_of(out_path(ROUNDS)))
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
