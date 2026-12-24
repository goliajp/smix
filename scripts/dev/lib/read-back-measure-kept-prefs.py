#!/usr/bin/env python3
"""What an iOS app finds of its old preferences after its data was taken away, and whether what it writes then reaches the disk.

  read-back-measure-kept-prefs.py run     cycles until MEASURE_END_AT, then the verdict
  read-back-measure-kept-prefs.py judge <rounds.jsonl>

The fixture started with `-write-pref -pref-value <v>` reads its preference, writes v, reads it back, and leaves both
readings in Documents/pref-seen.json. A round: such a launch with a value of the round's own (the prime), the app is
ended, one way of taking its data, then such a launch again, writing the same value or another. Read are what the app
found before it wrote, and the plist in its container until it holds what was written or PREFS_S is over.

  reinstall   `sim uninstall`, `sim install` of the same app
  clear       `sim clear-data`
  path        `defaults delete` of the plist's full path in the simulator, then `sim clear-data`
  none        nothing: the control. The old value must be found and what is written must be on the disk
  key         `defaults delete <bundle> <key>` in the simulator, the files left alone
  path-key    `defaults delete` of the plist's full path and that key, the files left alone; the second key should stay
  clear-path  `sim clear-data`, and once the plist is gone from the disk `defaults delete` of its path
  clear-read  `sim clear-data`, then one `defaults read` of the path

A read of the path alone made an old value go, which is what is looked for. clear-read was the one way that reads through
`defaults`; a smix that ends its own clear with such a read makes clear, path, clear-path and clear-read alike.
Once, after the first round of each: the app sets its own AppleLanguages, and `defaults` is asked for them by the
bundle's name and by the path.
The answers to every `defaults delete`, those smix sends too, are kept with the round.

Exits: 0 read, whatever it shows; 4 not measured. Needs SMIX, OUT, UDID, APP and APP_PATH; no runner. The device is booted
and the app installed.
"""

import json
import os
import plistlib
import re
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from read_back_rounds import ask, keep, load1, now_ms, out_path, reading, rows_of, says_absent, seconds_left, smix, with_deletes_kept  # noqa: E402

KEY, ROUNDS = "fixture-written", "rounds.jsonl"
SEEN_S, PREFS_S = (float(os.environ.get(f"KEPT_PREFS_{n}", v)) for n, v in (("SEEN_S", 30), ("PREFS_S", 10)))
MOST_CYCLES = int(os.environ.get("KEPT_PREFS_MOST_CYCLES", "20"))
# one round of each and then again, so a short time costs rounds and not cells; what matters most stands first
CELLS = [("reinstall", "same"), ("key", "new"), ("clear", "same"), ("path", "same"), ("path-key", "new"), ("clear-path", "new"), ("none", "same")]
CELLS += [(way, "new") for way in ("none", "clear", "reinstall", "path", "clear-read")]
FILES_STAY = ("none", "key", "path-key")


class OutOfTime(Exception):
    pass


def bound(secs: float) -> float:
    """no command goes past the end, and none is begun after it"""
    left = seconds_left()
    if left <= 0:
        raise OutOfTime
    return min(secs, left)


def sim(tag: str, secs: float, verb: str, *words: str):
    return smix(tag, bound(secs), "sim", verb, "--device", os.environ["UDID"], *words)


def on_app(tag: str, secs: float, verb: str, *words: str):
    return sim(tag, secs, verb, "--app", os.environ["APP"], *words)


def container(tag: str) -> str:
    a = ask(tag, bound(20), ["xcrun", "simctl", "get_app_container", os.environ["UDID"], os.environ["APP"], "data"])
    return a.out.strip() if a.rc == 0 else ""


def plist(home: str) -> str:
    """as `defaults` takes a path: without the ending"""
    return f"{home}/Library/Preferences/{os.environ['APP']}"


def on_disk(home: str) -> str:
    try:
        with open(f"{plist(home)}.plist", "rb") as f:
            return str(plistlib.load(f).get(KEY, "no-key"))
    except FileNotFoundError:
        return "absent"
    except Exception as e:  # a plist caught half written is no reading
        return f"unread: {type(e).__name__}"


def seen_since(home: str, since_ms: int):
    """what the app launched since then says it read; None when it never did"""
    end = time.time() + min(SEEN_S, seconds_left())
    while time.time() < end:
        try:
            with open(f"{home}/Documents/pref-seen.json") as f:
                said = json.load(f)
            if int(said["at"]) >= since_ms:
                return said
        except (FileNotFoundError, ValueError, KeyError):
            pass
        time.sleep(0.1)
    return None


def written(tag: str, value: str, *more: str) -> dict:
    """one launch that writes `value`: what the app found, and what the disk holds afterwards"""
    since = now_ms()
    a = on_app(f"{tag}-launch", 90, "launch", "--", "-write-pref", "-pref-value", value, *more)
    row = {"launch": a.rc, "home": container(f"{tag}-home")}
    said = seen_since(row["home"], since) if a.rc == 0 and row["home"] else None
    if said is None:
        return {**row, "seen": False}
    row.update(seen=True, before=said.get("before"), read_back=said.get("readBack"), second=said.get("secondBefore"))
    began = now_ms()
    while True:
        row.update(disk=on_disk(row["home"]), disk_ms=now_ms() - began)
        if row["disk"] == value or now_ms() - began >= PREFS_S * 1000:
            return row
        if seconds_left() <= 0:  # a look cut short did not see that nothing was written
            raise OutOfTime
        time.sleep(0.2)


def defaults(tag: str, *words: str):
    return ask(tag, bound(20), ["xcrun", "simctl", "spawn", os.environ["UDID"], "defaults", *words])


def answered(tag: str, *words: str):
    """0 when `defaults` answered, that there is nothing there included: that word is a reading, kept with the round"""
    a = defaults(tag, *words)
    return 0 if says_absent(a.err) else a.rc


def gone_from_disk(home: str):
    end = time.time() + bound(PREFS_S)
    while on_disk(home) != "absent":
        if time.time() >= end:
            return "the plist is still there"
        time.sleep(0.2)
    return 0


def taken(tag: str, way: str, home: str) -> list:
    """the exits of the steps that take the data away"""
    if way == "reinstall":
        return [on_app(f"{tag}-uninstall", 60, "uninstall").rc, sim(f"{tag}-install", 120, "install", os.environ["APP_PATH"]).rc]
    if way == "key":
        return [answered(f"{tag}-delete", "delete", os.environ["APP"], KEY)]
    if way == "path-key":
        return [answered(f"{tag}-delete", "delete", plist(home), KEY)]
    if way == "none":
        return []
    steps = [answered(f"{tag}-delete", "delete", plist(home))] if way == "path" else []
    steps.append(on_app(f"{tag}-clear", 90, "clear-data").rc)
    if way == "clear-path":
        steps += [gone_from_disk(home), answered(f"{tag}-delete", "delete", plist(home))]
    if way == "clear-read":
        steps.append(answered(f"{tag}-read", "read", plist(home)))
    return steps


def one_round(n: int, way: str, write: str) -> dict:
    tag, old = f"r{n:02d}", f"old-{n}"
    row = {"n": n, "way": way, "write": write, "old": old, "value": old if write == "same" else f"new-{n}", "load1": load1()}
    on_app(f"{tag}-end-before", 60, "terminate")
    row["prime"] = written(f"{tag}-prime", old)
    row["ended"] = on_app(f"{tag}-end", 60, "terminate").rc
    row["steps"], row["deletes"] = with_deletes_kept(lambda: taken(tag, way, row["prime"]["home"]))
    row["after"] = on_disk(row["prime"]["home"])
    row["then"] = written(tag, row["value"])
    return row


def languages(n: int) -> dict:
    """what `defaults` says of the languages the app set for itself, asked by the bundle's name and by the path"""
    tag = f"r{n:02d}-languages"
    on_app(f"{tag}-end", 60, "terminate")
    row = {"n": n, "way": "languages", **written(tag, f"old-{n}", "-pref-language", "ja")}
    for by, where in (("by_name", os.environ["APP"]), ("by_path", plist(row["home"]))):
        a = defaults(f"{tag}-{by}", "read", where, "AppleLanguages")
        row[by] = "value" if a.rc == 0 and re.search(r"\bja\b", a.out) else "absent" if says_absent(a.err) else f"unread: {a.rc} {a.last_words}"
    on_app(f"{tag}-clear", 90, "clear-data")
    return row


def flaw(row: dict) -> str:
    """why a round says nothing; empty when it does"""
    prime, then = row["prime"], row["then"]
    if not prime["seen"] or prime["disk"] != row["old"]:
        return f"the old value was not on the disk before: {prime.get('disk', 'the app was not seen')}"
    if row["ended"] != 0:
        return f"sim terminate ended {row['ended']}"
    if any(row["steps"]):
        return f"a step ended {row['steps']}"
    if row["way"] not in FILES_STAY and row["after"] != "absent":
        return f"the old plist was still there: {row['after']}"
    if not then["seen"]:
        return f"the app was not seen after its launch, which ended {then['launch']}"
    if then["disk"].startswith("unread"):
        return f"the plist was not read: {then['disk']}"
    return ""


def found(row: dict) -> str:
    before = row["then"]["before"]
    return "gone" if before is None else "kept" if before == row["old"] else "other"


def disk(row: dict) -> str:
    said = row["then"]["disk"]
    return "written" if said == row["value"] else "absent" if said == "absent" else "other"


def judge(rows: list) -> tuple:
    """(exit status, the lines that say it)"""
    lines, good, short = [], {c: [] for c in CELLS}, []
    for r in rows:
        if r["way"] == "languages":
            lines.append(f"MEASURE kept-prefs-languages set_by_the_app={'yes' if r['seen'] else 'no'} by_name={r['by_name']} by_path={r['by_path']}")
            continue
        why = flaw(r)
        if why:
            lines.append(f"MEASURE-UNJUDGED kept-prefs round={r['n']} way={r['way']} write={r['write']}: {why}")
        else:
            good[r["way"], r["write"]].append(r)
    for (way, write), mine in good.items():
        olds, disks = [found(r) for r in mine], [disk(r) for r in mine]
        lines.append(f"MEASURE kept-prefs way={way} write={write} rounds={len(mine)} old_value " + " ".join(f"{w}={olds.count(w)}" for w in ("kept", "gone", "other"))
                     + " plist " + " ".join(f"{w}={disks.count(w)}" for w in ("written", "absent", "other"))
                     + f" second_key_kept={sum(1 for r in mine if r['then']['second'])}")
        short.append(f"{way}_{write}=kept{olds.count('kept')}/{len(mine)},unwritten{len(mine) - disks.count('written')}/{len(mine)}")
    controls = good["none", "same"] + good["none", "new"]
    held = all(good["none", w] for w in ("same", "new")) and all(found(r) == "kept" and disk(r) == "written" for r in controls)
    missing = [f"{way}-{write}" for (way, write), mine in good.items() if not mine]
    verdict = "read" if held and not missing else "not-measured"
    lines.append(f"MEASURE-END kind=measure-kept-prefs verdict={verdict} control={'yes' if held else 'no'} {' '.join(short)}" + (f" without={','.join(missing)}" if missing else ""))
    return (0 if verdict == "read" else 4), lines


def cycles() -> None:
    n, longest = 0, 0.0
    for cycle in range(MOST_CYCLES):
        for way, write in CELLS:
            # a round that would not end in time is not begun
            if seconds_left() < max(longest * 1.25, 15):
                reading(f"kept-prefs stopped=time rounds_done={n} left_s={seconds_left():.0f}")
                return
            n += 1
            began = time.time()
            row = one_round(n, way, write)
            longest = max(longest, time.time() - began)
            keep(ROUNDS, row)
            then = row["then"]
            reading(f"kept-prefs n={n} way={way} write={write} load1={row['load1']} old={row['old']} value={row['value']} after={row['after']} "
                    f"before={then.get('before')} read_back={then.get('read_back')} disk={then.get('disk')} disk_ms={then.get('disk_ms')} deletes={row['deletes']!r}")
        if cycle == 0 and seconds_left() >= max(longest * 1.25, 15):
            n += 1
            keep(ROUNDS, languages(n))


def run() -> int:
    try:
        cycles()
    except OutOfTime:  # that round is no row: what was not finished says nothing
        reading("kept-prefs stopped=time in a round")
    rc, lines = judge(rows_of(out_path(ROUNDS)))
    print("\n".join(lines), flush=True)
    return rc


if __name__ == "__main__":
    if sys.argv[1:] == ["run"]:
        sys.exit(run())
    if len(sys.argv) == 3 and sys.argv[1] == "judge":
        status, said_ = judge(rows_of(sys.argv[2]))
        print("\n".join(said_))
        sys.exit(status)
    sys.exit(__doc__)
