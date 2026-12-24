#!/usr/bin/env python3
"""Whether an iOS app's preferences are written again after `sim clear-data`.

  read-back-measure-clear-data.py run     rounds until MEASURE_END_AT, then the verdict
  read-back-measure-clear-data.py judge <rounds.jsonl>

Once reported: after a clear the app started and worked, and its container's
Library/Preferences never came back until the app was installed again; on a
machine under load, not on an idle one. So every round keeps load1.

The fixture app started with `-write-pref` writes one preference, a value new
at every launch. One label shows what it read before it wrote, another what it
reads back. A round: the app runs or is ended, `sim clear-data`, a wait, a
launch with `-write-pref`, then the plist in the container until it holds the
value the app reads back or PREFS_S is over. The first round is the control,
with no clear: when the plist does not hold that value there, nothing after it
says anything about the clear.

Kept beside it and judged by nobody:
- before=: what the app read before it wrote. The value of the launch before,
  after a clear: something still served what the clear was to take away.
- delete=: what `defaults delete` answered the clear, word for word in
  deletes.jsonl, taken by an `xcrun` that stands before the real one.
- `defaults read` in the simulator, of the app's domain and of the plist's
  path: a value, no-key, absent (no such domain) or unread. After the launch in
  every round; on both sides of the clear only where asked=yes, half of the
  rounds, since asking cfprefsd may itself change what it holds.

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
import shutil
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from read_back_rounds import (  # noqa: E402
    ask, keep, load1, node_of, now_ms, out_path, reading, rows_of, says_absent, seconds_left, smix, words_of)

KEY, LABEL, BEFORE, SWITCH = "fixture-written", "pref-read-back", "pref-before-write", "-write-pref"
ROUNDS, DELETES = "rounds.jsonl", "deletes.jsonl"
ABSENT, NO_KEY, UNREAD, NOTHING = "absent", "no-key", "unread", "nothing read back"
# a label is waited for this long, then the plist
LABEL_S, PREFS_S, LATE_S = (float(os.environ.get(f"CLEAR_DATA_{n}", v)) for n, v in (("LABEL_S", 40), ("PREFS_S", 20), ("LATE_S", 30)))
MOST_ROUNDS = int(os.environ.get("CLEAR_DATA_MOST_ROUNDS", "40"))
# the seconds between the clear and the launch, in turn
GAPS = (0, 0, 3, 3)

# passes everything on as it came; of `defaults delete` it keeps the answer too
XCRUN = r'''#!/usr/bin/python3
import json, os, subprocess, sys
real, kept, argv = {real!r}, {kept!r}, sys.argv[1:]
if "defaults" not in argv or "delete" not in argv:
    os.execv(real, [real, *argv])
p = subprocess.run([real, *argv], capture_output=True)
with open(kept, "a") as f:
    f.write(json.dumps({{"argv": argv, "rc": p.returncode, "out": p.stdout.decode(errors="replace"), "err": p.stderr.decode(errors="replace")}}) + "\n")
sys.stdout.buffer.write(p.stdout)
sys.stderr.buffer.write(p.stderr)
sys.exit(p.returncode)
'''


class OutOfTime(Exception):
    pass


def bound(secs: float) -> float:
    """no command goes past the end, and none is begun after it"""
    left = seconds_left()
    if left <= 0:
        raise OutOfTime
    return min(secs, left)


def on_disk(container: str) -> str:
    """the key's value in the container's plist, `absent`, `no-key`, or `unread: <why>`"""
    try:
        with open(f"{plist(container)}.plist", "rb") as f:
            said = plistlib.load(f)
    except FileNotFoundError:
        return ABSENT
    except Exception as e:  # a plist caught half written is no reading
        return f"{UNREAD}: {type(e).__name__}"
    return str(said.get(KEY, NO_KEY))


def plist(container: str) -> str:
    """as `defaults` takes a path: without the ending"""
    return f"{container}/Library/Preferences/{os.environ['APP']}"


def by_defaults(tag: str, domain: str) -> str:
    a = ask(tag, bound(20), ["xcrun", "simctl", "spawn", os.environ["UDID"], "defaults", "read", domain, KEY])
    if a.rc == 0:
        return a.out.strip()
    if a.rc == "timeout" or not says_absent(a.err):
        return f"{UNREAD}: exit {a.rc}"
    return NO_KEY if "Could not find key" in a.err or "domain/default pair" in a.err else ABSENT


def both(tag: str, home: str) -> dict:
    return {"domain": by_defaults(f"{tag}-domain", os.environ["APP"]),
            "path": by_defaults(f"{tag}-path", plist(home)) if home else UNREAD}


def runs(tag: str):
    """True or False; None when launchd's list was not read"""
    a = ask(tag, bound(20), ["xcrun", "simctl", "spawn", os.environ["UDID"], "launchctl", "list"])
    if a.rc != 0 or "Label" not in a.out:
        return None
    return re.search(rf"^\d+\s+\S+\s+UIKitApplication:{re.escape(os.environ['APP'])}\[", a.out, re.M) is not None


def container(tag: str) -> str:
    a = ask(tag, bound(20), ["xcrun", "simctl", "get_app_container", os.environ["UDID"], os.environ["APP"], "data"])
    return a.out.strip() if a.rc == 0 else ""


def on_app(tag: str, secs: float, *words: str):
    return smix(tag, bound(secs), "sim", words[0], "--device", os.environ["UDID"], "--app", os.environ["APP"], *words[1:])


def clear(tag: str, row: dict) -> None:
    """`sim clear-data`, with what its `defaults delete` was answered"""
    aside, old = out_path("xcrun-kept"), os.environ["PATH"]
    if not os.path.exists(aside):
        os.mkdir(aside)
        with open(f"{aside}/xcrun", "w") as f:
            f.write(XCRUN.format(real=shutil.which("xcrun"), kept=out_path(DELETES)))
        os.chmod(f"{aside}/xcrun", 0o755)
    known = len(rows_of(out_path(DELETES)))
    os.environ["PATH"] = f"{aside}:{old}"
    try:
        a = on_app(f"{tag}-clear", 90, "clear-data")
    finally:
        os.environ["PATH"] = old
    said = rows_of(out_path(DELETES))[known:]
    row.update(clear=a.rc, clear_ms=a.took_ms, verified=a.said.get("verified"),
               delete=[{"rc": s["rc"], "words": (s["err"].strip() or s["out"].strip())[:300]} for s in said])


def labels(tag: str, since: str) -> tuple:
    """(what the app says it reads back, what it read before it wrote), once the first is another value than `since`; empty when it never was"""
    end = time.time() + min(LABEL_S, seconds_left())
    while time.time() < end:
        a = smix(tag, bound(min(20, max(end - time.time(), 1))), "tree", "--device", os.environ["UDID"], "--runner-port", os.environ["PORT"])
        said = words_of(node_of(a.said, LABEL))
        if said.startswith("written-") and said != since:
            return said, words_of(node_of(a.said, BEFORE)) or UNREAD
        time.sleep(0.3)
    return "", UNREAD


def launch_and_look(tag: str, row: dict, since: str, end_first: bool) -> None:
    if end_first:  # a launch of a running app would bring the old screen forward
        on_app(f"{tag}-end", 60, "terminate")
    a = on_app(f"{tag}-launch", 90, "launch", "--", SWITCH)
    row.update(launch=a.rc, launch_ms=a.took_ms)
    row["label"], row["before"] = labels(f"{tag}-tree", since) if a.rc == 0 else ("", UNREAD)
    # the container is asked for again: the path of a cleared app is a reading too
    home = container(f"{tag}-container")
    row["container"] = home
    if not row["label"] or not home:
        return
    row["look_ms"] = began = now_ms()
    while True:
        row["disk"] = on_disk(home)
        row["looked_s"] = (now_ms() - began) / 1000
        if row["disk"] == row["label"]:
            row["disk_ms"] = now_ms() - began
            break
        if now_ms() - began >= min(PREFS_S, seconds_left()) * 1000:
            break
        time.sleep(0.2)
    row["defaults"] = both(f"{tag}-after-launch", home)


def one_round(n: int, kind: str, since: str, asked: bool) -> dict:
    """kind is control, running or stopped"""
    tag, row = f"r{n:02d}", {"n": n, "kind": kind, "at_ms": now_ms(), "load1": load1(), "since": since}
    if kind != "control":
        if kind == "stopped":
            row["terminate"] = on_app(f"{tag}-terminate", 60, "terminate").rc
        row["asked"] = "yes" if asked else "no"
        if asked:
            row["defaults_before_clear"] = both(f"{tag}-before-clear", container(f"{tag}-home"))
        row["ran"] = runs(f"{tag}-runs")
        row["load1"] = load1()
        clear(tag, row)
        home = container(f"{tag}-cleared")
        row.update(after_clear=on_disk(home) if home else UNREAD, cleared_container=home)
        if asked:
            row["defaults_after_clear"] = both(f"{tag}-after-clear", home)
        gap = GAPS[n % len(GAPS)]
        time.sleep(bound(gap))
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
    if str(row.get("disk", UNREAD)).startswith(UNREAD):
        return f"the plist was not read: {row.get('disk')}"
    return ""


def written(row: dict) -> bool:
    return row.get("disk") == row["label"]


def old_value(row: dict) -> str:
    """what the app found after a clear, before it wrote: kept | gone | other | unread"""
    before = row.get("before", UNREAD)
    if before == UNREAD or not row.get("since"):
        return UNREAD
    return "gone" if before == NOTHING else "kept" if before == row["since"] else "other"


def outcome(row: dict, late: dict, control) -> tuple:
    """(back | late | missing | differs | unjudged, why) of a round after a clear; `control` is the next one taken"""
    why = why_unjudged(row)
    if why:
        return "unjudged", why
    if written(row):
        return "back", ""
    if row["disk"] != ABSENT:
        return "differs", f"label={row['label']} disk={row['disk']}"
    if not late or late["disk"].startswith(UNREAD):
        return "unjudged", "the plist was absent and not read again later"
    if late["disk"] != ABSENT:
        return "late", f"the plist came between {row.get('looked_s', PREFS_S):.0f} s and {late['after_s']:.0f} s"
    if control is None or why_unjudged(control) or not written(control):
        return "unjudged", "the plist stayed absent and no control after it held"
    return "missing", ""


def judge(rows: list) -> tuple:
    """(exit status, the lines that say it)"""
    controls = [r for r in rows if r["kind"] == "control"]
    rounds = [r for r in rows if r["kind"] in ("running", "stopped")]
    if not controls or why_unjudged(controls[0]) or not written(controls[0]):
        why = "no control round" if not controls else why_unjudged(controls[0]) or f"disk={controls[0]['disk']} label={controls[0]['label']}"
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
    loads = [x for r in rounds for x in (r["load1"], r.get("load1_end")) if x is not None]
    for asked in ("no", "yes"):
        olds = [old_value(r) for r in rounds if r.get("asked") == asked]
        lines.append(f"MEASURE-NOTE clear-data asked={asked} rounds={len(olds)} old_value " + " ".join(f"{w}={olds.count(w)}" for w in ("kept", "gone", "other", UNREAD)))
    lines.append(
        f"MEASURE-END kind=measure-clear-data-prefs verdict={verdict} control={'yes' if held else 'not-every-time'} rounds={len(rounds)} unjudged={of('unjudged')} "
        f"running={of('missing', ('running',))}/{answered['running']} stopped={of('missing', ('stopped',))}/{answered['stopped']} late={of('late')} differs={of('differs')} "
        f"load1={min(loads) if loads else '-'}..{max(loads) if loads else '-'}")
    return (4 if verdict == "not-measured" else 0), lines


def say(row: dict) -> None:
    reading("clear-data " + " ".join(f"{k}={row[k]!r}" if isinstance(row[k], (dict, list)) else f"{k}={row[k]}" for k in (
        "n", "kind", "load1", "asked", "ran", "defaults_before_clear", "clear", "clear_ms", "verified", "delete", "defaults_after_clear", "gap_s",
        "launch", "launch_ms", "since", "before", "label", "disk", "disk_ms", "defaults", "load1_end") if k in row))


def evidence(row: dict) -> None:
    """the later look, then what the simulator and the disk show while the preferences are missing"""
    tag, udid, app = f"r{row['n']:02d}-missing", os.environ["UDID"], os.environ["APP"]
    time.sleep(bound(LATE_S))
    late = {"kind": "late", "n": row["n"], "disk": on_disk(row["container"]), "after_s": (now_ms() - row["look_ms"]) / 1000}
    late["defaults"] = both(f"{tag}-late", row["container"])
    keep(ROUNDS, late)
    reading(f"clear-data-missing n={row['n']} after_s={late['after_s']:.0f} disk={late['disk']} defaults={late['defaults']!r}")
    ask(f"{tag}-files", bound(20), ["ls", "-laR", f"{row['container']}/Library"])
    ask(f"{tag}-launchd", bound(20), ["xcrun", "simctl", "spawn", udid, "launchctl", "list"])
    ask(f"{tag}-log", bound(60), ["xcrun", "simctl", "spawn", udid, "log", "show", "--last", "2m", "--style", "compact",
                                  "--predicate", f'process == "cfprefsd" OR (subsystem == "com.apple.defaults" AND eventMessage CONTAINS "{app}")'])
    if seconds_left() < PREFS_S + LABEL_S:
        return
    again = {}
    launch_and_look(f"{tag}-again", again, row["label"], True)
    reading(f"clear-data-next-launch n={row['n']} before={again.get('before')} label={again.get('label') or '-'} disk={again.get('disk', '-')} defaults={again.get('defaults', '-')!r}")


def run() -> int:
    try:
        rounds()
    except OutOfTime:  # that round is no row: what was not finished says nothing
        reading("clear-data stopped=time in a round")
    rc, lines = judge(rows_of(out_path(ROUNDS)))
    print("\n".join(lines), flush=True)
    return rc


def rounds() -> None:
    n, since, turn, longest = 0, "", 0, 0.0
    kind = "control"
    while n < MOST_ROUNDS:
        # a round that would not end in time is not begun
        if seconds_left() < max(longest * 1.25, 30):
            reading(f"clear-data stopped=time rounds_done={n} left_s={seconds_left():.0f}")
            break
        began = time.time()
        row = one_round(n, kind, since, turn // len(GAPS) % 2 == 1)
        longest = max(longest, time.time() - began)
        keep(ROUNDS, row)
        say(row)
        since = row.get("label") or since
        bad = why_unjudged(row)
        if kind == "control" and (bad or not written(row)):
            break
        turn += kind != "control"
        n += 1
        kind = ("running", "stopped")[turn % 2]
        if row["kind"] != "control" and not bad and row["disk"] == ABSENT:
            evidence(row)
            # without the time for the control nothing after this would count
            if seconds_left() < max(longest, 30):
                reading(f"clear-data stopped=time rounds_done={n} left_s={seconds_left():.0f}")
                break
            on_app(f"r{n:02d}-uninstall", 60, "uninstall")
            smix(f"r{n:02d}-install", bound(120), "sim", "install", "--device", os.environ["UDID"], os.environ["APP_PATH"])
            kind = "control"


if __name__ == "__main__":
    if sys.argv[1:] == ["run"]:
        sys.exit(run())
    if len(sys.argv) == 3 and sys.argv[1] == "judge":
        status, said = judge(rows_of(sys.argv[2]))
        print("\n".join(said))
        sys.exit(status)
    sys.exit(__doc__)
