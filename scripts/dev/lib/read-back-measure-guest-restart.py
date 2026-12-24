#!/usr/bin/env python3
"""Whether an emulator's guest starts again by itself after `sim boot`, from a
snapshot and from a cold start.

  read-back-measure-guest-restart.py run     boots in turn until MEASURE_END_AT, then the count
  read-back-measure-guest-restart.py judge <boots.jsonl>

Each boot is this measurement's own: `sim boot` (every second one with
`--cold`), then the guest is read once a second for WATCH_S: a boot id other
than the first, or a serial gone from adb, is a restart. The guest's own
record is read right after the boot and at the end of the watch: the
SYSTEM_BOOT entries of its dropbox, its uptime and `ro.boot.bootreason`.
The emulator's console file, where the job names its directory in CONSOLES,
says `Boot completed` at each start of the guest, but not when it was restored
from a snapshot: one line more than that is a restart, one inside `sim boot`'s
own wait included, which no reading after it can see. A boot asked for from a
snapshot that loaded none is counted as a cold one.

Exits: 0 counted; 4 not measured (a way of booting with no boot read to its
end). Needs SMIX, OUT, AVD; DEVICE is set here from each boot's answer.
"""

import glob
import os
import re
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from read_back_device import guest, guest_state, seconds_left  # noqa: E402
from read_back_rounds import keep, load1, out_path, reading, rows_of, smix, unjudged  # noqa: E402

BOOTS = "boots.jsonl"
WATCH_S = float(os.environ.get("GUEST_RESTART_WATCH_S", "25"))
# kept free at the end of the time for the shutdown, which is sent whatever came before
OFF_S = 60
MOST_BOOTS = int(os.environ.get("GUEST_RESTART_MOST_BOOTS", "12"))


def record(tag: str) -> dict:
    """what the guest keeps of its own starts; None: not read"""
    a = guest(tag, 12, "shell", "dumpsys dropbox; echo; echo UPTIME $(cat /proc/uptime); echo REASON $(getprop ro.boot.bootreason) $(getprop sys.boot.reason)")
    read = a.rc == 0 and "UPTIME" in a.out
    up = re.search(r"UPTIME ([0-9.]+)", a.out)
    why = re.search(r"REASON (.*)", a.out)
    return {"system_boots": len(re.findall(r"^\S+ \S+ SYSTEM_BOOT\b", a.out, re.M)) if read else None,
            "uptime_s": float(up.group(1)) if up else None, "reason": why.group(1).strip() if why else None}


def consoles() -> set:
    where = os.environ.get("CONSOLES")
    return set(glob.glob(f"{where}/{os.environ['AVD']}-*.log")) if where else set()


def console_boots(before: set) -> dict:
    """what the console file of this boot says of its starts; None without one such file"""
    new = consoles() - before
    if len(new) != 1:
        return {"console_boots": None, "from_snapshot": None}
    with open(new.pop(), errors="replace") as f:
        said = f.read()
    return {"console_boots": said.count("Boot completed in"), "from_snapshot": "Successfully loaded snapshot" in said}


def one_boot(n: int, how: str) -> dict:
    tag, before, row = f"b{n:02d}-{how}", consoles(), {"n": n, "how": how, "load1": load1()}
    a = smix(f"{tag}-boot", max(1, min(300, seconds_left(WATCH_S + OFF_S))), "sim", "boot", "--device", os.environ["AVD"], *(["--cold"] if how == "cold" else []))
    row.update(boot=a.rc, boot_ms=a.took_ms)
    serial = (a.said.get("device") or {}).get("id") or ""
    if a.rc == 0 and re.fullmatch(r"emulator-\d+", serial):
        os.environ["DEVICE"] = serial
        first = guest_state(f"{tag}-first")["boot_id"]
        row.update(first=first, record_after_boot=record(f"{tag}-record-0"))
        began, looks, away, ids, read = time.time(), 0, None, [first] if first else [], False
        while time.time() - began < WATCH_S and seconds_left(OFF_S) > 0:
            s = guest_state(f"{tag}-look")
            read = bool(s["boot_id"])
            looks += read
            if s["adb"] not in ("device", "unread") and away is None:
                away = round(time.time() - began, 1)
            if s["boot_id"] and s["boot_id"] not in ids:
                ids.append(s["boot_id"])
                row["back_s"] = round(time.time() - began, 1)
            time.sleep(1)
        # a watch cut short did not see that nothing happened
        read = read and time.time() - began >= WATCH_S
        row.update(looks=looks, end_read=read, away_s=away, boot_ids=len(ids), record_at_end=record(f"{tag}-record-1"))
    row["off"] = smix(f"{tag}-shutdown", 120, "sim", "shutdown", "--device", os.environ["AVD"]).rc
    row.update(console_boots(before))
    return row


def restarted(row: dict):
    """True or False; None when the boot was not read to its end"""
    if row.get("boot") != 0 or not row.get("first"):
        return None
    if row["boot_ids"] > 1 or row.get("away_s") is not None:
        return True
    if not row["end_read"]:
        return None
    # a guest restored from a snapshot has booted already and the console says nothing; a cold one says it once
    return (row.get("console_boots") or 0) > (0 if row.get("from_snapshot") else 1)


def judge(rows: list) -> tuple:
    lines, count = [], {}
    for how in ("snapshot", "cold"):
        mine = [(r, restarted(r)) for r in rows if ("cold" if r.get("from_snapshot") is False else r["how"]) == how]
        lines += [f"MEASURE-UNJUDGED guest-restart boot={r['n']} how={how} sim boot ended {r.get('boot')}, first boot id {r.get('first')}" for r, x in mine if x is None]
        read = [r for r, x in mine if x is not None]
        # what the guest's own record adds in the watch is a witness that does not come from adb's list
        added = sum(1 for r in read if None not in (r["record_after_boot"]["system_boots"], r["record_at_end"]["system_boots"])
                    and r["record_at_end"]["system_boots"] > r["record_after_boot"]["system_boots"])
        count[how] = (sum(1 for _, x in mine if x), len(read), added)
    measured = all(n for _, n, _ in count.values())
    lines.append("MEASURE-END kind=measure-guest-restart verdict=" + ("counted " if measured else "not-measured ") + " ".join(
        f"{how}_restarted={x}/{n} {how}_record_grew={g}" for how, (x, n, g) in count.items()))
    return (0 if measured else 4), lines


def run() -> int:
    longest, n = 0.0, 0
    while n < MOST_BOOTS and seconds_left() > max(longest * 1.2, WATCH_S + 60 + OFF_S):
        began = time.time()
        row = one_boot(n + 1, ("snapshot", "cold")[n % 2])
        n += 1
        longest = max(longest, time.time() - began)
        keep(BOOTS, row)
        reading("guest-restart " + " ".join(f"{k}={v}" for k, v in row.items() if not isinstance(v, dict)) + f" restarted={restarted(row)}")
        if row["off"] != 0:
            unjudged(f"guest-restart boot={n} sim shutdown ended {row['off']}: no further boot")
            break
    rc, lines = judge(rows_of(out_path(BOOTS)))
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
