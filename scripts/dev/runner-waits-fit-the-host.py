#!/usr/bin/env python3
"""No runner route can take longer than the host waits for it.

The host waited 15 s for every route while some routes' own waits added up
to more: an Android `/input-text` of long text, an iOS `/hide-keyboard` on a
slow simulator, an iOS `/back` with 20.5 s of settles. Each time the host
gave up while the runner was still working and reported a step that "may
have acted". Three times, found one at a time, in CI.

So each route's longest wait is written once, in
`crates/smix-runner-client/src/route_limits.rs`, and the host's wait is
derived from it. Each runner states the same number beside the route:

    // LONGEST WAIT /back: 20500 ms — ...
    // LONGEST WAIT /input-text: from the request — ...

This gate holds the three against each other:

- every route a runner registers carries exactly one statement, and every
  statement names a route that runner registers;
- the table has the route for that platform, with the same number (or
  both say "from the request");
- the table lists nothing a runner does not register;
- every route the host calls is in the table;
- a route whose wait the request sets is sent by a method that passes its
  own wait (`json_post_within`), since the table gives it none;
- the burst defaults the host assumes are the runners' own;
- the iOS server's own handler limit is the table's, which the table's
  tests hold above every wait the host makes;
- an Android route that polls is allowed one look past each poll
  (`.looks(n)`, `ANDROID_LOOK_MS` each), and n is the number of polls its
  handler reaches: `Poll.until` returns only after a look begun past its
  budget, and on a loaded emulator one look has taken seconds. The runner's
  statement is the total, and so is the limit it keeps to itself
  (`RouteLimits`), for every route that keeps one;
- what `/tap-by-id` waits for once its look is over is the same on both
  sides, though the request sets the look: the Android runner's is the one
  its `RouteLimits.tapById` adds to the bound, and the iOS runner stops
  swiping an element into view, and waiting for it to rest, by the table's
  numbers. A swipe limit that is not set, or is marked as not measured, is
  red;
- what a tap looks for when the request names no bound is the same in the
  table and on iOS, and on Android no longer than the table's;
- how long past its bound an iOS `/tap-by-id` goes on before it presses is
  one number, `IOS_TAP_BY_ID_PAST_BOUND_MS` in the table and
  `PastBound.pastBoundMs` in the runner, the host's `tap_by_id_longest`
  waits by it, and the host's wait past the bound (the larger of it and
  Android's, plus the stall and `ANSWER_MARGIN` the host adds) holds it
  and the room kept for the press, `IOS_TAP_BY_ID_PRESS_ROOM_MS`: the
  press has no limit the runner can read, and once sent it is not cut;
- the parts `/clear-text`'s wait is built from are named on both sides
  and equal pair by pair, so a part changed on one side is named as the
  part, not only as a total that moved.

A statement can still be wrong about its handler; the number is read from
the code by a person. What this makes impossible is the host and the
runner disagreeing about it without a red.
"""

from __future__ import annotations

import argparse
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from _android_routes import android_dispatch
from _kotlin_reading import code_only, kotlin_consts, kotlin_functions, polls_in, resolve, route_limits
from _runner_sources import source_texts
from _rust_production import without_test_items  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

TABLE = "crates/smix-runner-client/src/route_limits.rs"
HOST_DIR = "crates/smix-runner-client/src"
# every .swift / .kt in each directory: a route moved to another file is still read
IOS = "swift-bridge/Sources/SmixRunnerCore"
ANDROID = "android-runner/app/src/androidTest/kotlin/dev/smix/runner"
TIMELINE = "swift-bridge/Sources/SmixRunnerCore/TouchTimeline.swift"
BURST = "android-runner/app/src/main/kotlin/dev/smix/runner/TapBurst.kt"
ANDROID_MAIN = "android-runner/app/src/main/kotlin/dev/smix/runner"
ROUTE_LIMITS = ANDROID_MAIN + "/RouteLimits.kt"
STAYS_RULE = ANDROID_MAIN + "/StaysRule.kt"
TAP_BY_ID = ANDROID_MAIN + "/TapById.kt"
SCROLL = IOS + "/ScrollIntoView.swift"
LOOK = IOS + "/TargetLook.swift"
PAST_BOUND = IOS + "/PastBound.swift"
WAITS = HOST_DIR + "/route_limits/waits.rs"
MARGIN = HOST_DIR + "/input_text/timed.rs"

STATEMENT = re.compile(r"//\s*LONGEST WAIT (/[^:\s]+):\s*(from the request|(\d+) ms)")


def read(root: str, rel: str) -> str:
    path = os.path.join(root, rel)
    if os.path.isdir(path):
        return "\n".join(source_texts(path, ".swift" if rel == IOS else ".kt"))
    with open(path, encoding="utf-8") as fh:
        return fh.read()


def statements(text: str) -> tuple[dict[str, str], list[str]]:
    """Each stated route → "req" or its milliseconds; and repeats."""
    said: dict[str, str] = {}
    twice: list[str] = []
    for m in STATEMENT.finditer(text):
        path, value = m.group(1), ("req" if m.group(3) is None else m.group(3))
        if path in said:
            twice.append(path)
        said[path] = value
    return said, twice


def ios_routes(text: str) -> set[str]:
    code = code_only(text)
    found = set(re.findall(r'appendRoute\("(?:GET|POST) (/[^"]+)"\)', code))
    # routes registered from a list of ("METHOD /path", …) pairs
    found |= set(re.findall(r'\("(?:GET|POST) (/[^"]+)",', code))
    return found


def table_consts(text: str) -> dict[str, int]:
    """Every `pub const NAME: u64 = expr;` of the table, resolved in file order."""
    code = code_only(without_test_items(text))
    return resolve(re.findall(r"\bpub const ([A-Z][A-Z0-9_]*): u64 =\s*([^;]+);", code), False)


def table(text: str) -> dict[str, dict]:
    """path → {"ios": "req"/ms/None, "android": …, "looks": n}."""
    consts = table_consts(text)
    rows: dict[str, dict] = {}

    def side(expr: str) -> str | None:
        expr = expr.strip()
        if expr == "NONE":
            return None
        if expr == "REQ":
            return "req"
        m = re.fullmatch(r"ms\((.+)\)", expr)
        if not m:
            raise ValueError(f"cannot read {expr!r}")
        inner = re.sub(r"\b[A-Z][A-Z0-9_]*\b", lambda n: str(consts.get(n.group(0), "?")), m.group(1))
        inner = inner.replace("_", "")
        if not re.fullmatch(r"[\d\s*+]+", inner):
            raise ValueError(f"cannot read {expr!r}")
        return str(eval(inner))  # digits, * and + only, checked above

    # rustfmt wraps a long row over several lines, so whitespace is free
    row = r'\br\(\s*"(/[^"]+)",\s*([^,]+?),\s*([^,]+?),\s*(true|false),?\s*\)(?:\s*\.looks\(\s*(\d+)\s*\))?'
    # a test may build a row of its own; only the table's are the table
    for m in re.finditer(row, code_only(without_test_items(text))):
        rows[m.group(1)] = {
            "ios": side(m.group(2)),
            "android": side(m.group(3)),
            "looks": int(m.group(5) or 0),
        }
    return rows


def look_ms(text: str) -> int:
    m = re.search(r"ANDROID_LOOK_MS: u64 = ([\d_]+)", text)
    if not m:
        raise ValueError("ANDROID_LOOK_MS is not there")
    return int(m.group(1).replace("_", ""))


def android_total(row: dict, look: int) -> str | None:
    """What the Android runner states: its own waits and one look per poll."""
    own = row["android"]
    if own is None or own == "req":
        return own
    return str(int(own) + row["looks"] * look)


def android_polls(root, entries):
    """Each Android route → the polls its handler reaches through calls; and
    the handlers that were not found.

    Poll.kt is left out: its loop is the one each `Poll.until` stands for."""
    text = code_only(read(root, ANDROID))
    funcs = kotlin_functions(text)
    main = os.path.join(root, ANDROID_MAIN)
    for path in sorted(Path(main).rglob("*.kt")):
        if path.name != "Poll.kt":
            for k, v in kotlin_functions(code_only(path.read_text())).items():
                funcs.setdefault(k, v)
                # two objects can each have a function of one name
                funcs[f"{path.stem}.{k}"] = v

    def called(f: str) -> list[str]:
        """The functions `f` calls, the ones of a named object or of its own first."""
        own = f.rpartition(".")[0]
        names = []
        for of, name in re.findall(r"\b(?:([A-Z]\w*)\.)?([a-z]\w*)\s*\(", funcs[f]):
            whole = f"{of or own}.{name}"
            names.append(whole if whole in funcs else name)
        return [n for n in names if n in funcs]

    at_once = frozenset(
        name for name, ms in kotlin_consts(read(root, STAYS_RULE)).items()
        if name.endswith("_STAYS_MS") and ms == 0
    )

    def reached(start: str) -> set[str]:
        seen: set[str] = set()
        todo = [start]
        while todo:
            f = todo.pop()
            if f in seen or f not in funcs:
                continue
            seen.add(f)
            todo += called(f)
        return seen

    out: dict[str, int] = {}
    lost: list[str] = []
    clocked = set()
    for path, _, handler, _ in entries:
        if handler not in funcs:
            lost.append(f"android: {path} is served by handler {handler} not found in {ANDROID} or {ANDROID_MAIN}")
        calls = reached(handler)
        out[path] = sum(polls_in(funcs[f], at_once) for f in calls)
        for fn in calls:
            for clock in re.findall(r'\brouteClock\("/([^"]+)"\)', funcs[fn]):
                clock = "/" + clock
                if clock != path:
                    lost.append(f"android: {path} keeps the clock for {clock}")
                clocked.add(clock)
    return out, clocked, lost


# The parts of /clear-text's wait, each named once on each side: the host's
# total and the runner's are built from them, so a part changed on one side
# moves one total and is named here too.
PARTS = [
    ("ANDROID_FOCUS_SETTLE_MS", "FOCUS_SETTLE_MS"),
    ("ANDROID_DELETE_KEYS_MS", "DELETE_KEYS_MS"),
    ("CLEAR_BOUND_MS", "CLEAR_BOUND_MAX_MS"),
    ("CLEAR_RUNS", "CLEAR_RUNS"),
    ("ANDROID_LOOK_MS", "LOOK_MS"),
]


def parts(table_text: str, limits_text: str) -> tuple[int, list[str]]:
    """How many pairs were compared equal, and what differs or is missing."""
    host, runner = table_consts(table_text), kotlin_consts(limits_text)
    problems: list[str] = []
    equal = 0
    for h, k in PARTS:
        if h not in host:
            problems.append(f"clear-text parts: {h} is missing from {TABLE}")
        elif k not in runner:
            problems.append(f"clear-text parts: {k} is missing from {ROUTE_LIMITS}")
        elif host[h] != runner[k]:
            problems.append(
                f"clear-text parts: {TABLE} has {h} = {host[h]} and {ROUTE_LIMITS} has {k} = {runner[k]}"
            )
        else:
            equal += 1
    # the five parts written out: a pair dropped from PARTS is a part no longer compared
    if not problems and equal != 5:
        problems.append(f"clear-text parts: {equal} pairs compared, wanted 5")
    return equal, problems


def swift_number(root: str, rel: str, name: str) -> int | str | None:
    """`static let name: Int = n` read to the end of its line: the number,
    "nil", or None when it is written any other way or not once."""
    found = re.findall(
        rf"^\s*(?:public )?static let {name}: Int\?? = (nil|\d[\d_]*)[ \t]*$", code_only(read(root, rel)), re.M
    )
    if len(found) != 1:
        return None
    return "nil" if found[0] == "nil" else int(found[0].replace("_", ""))


def tap_parts(root: str) -> list[str]:
    """What differs between the table's numbers for a tap and the runners'."""
    gone = [
        rel for rel in (SCROLL, LOOK, TAP_BY_ID, PAST_BOUND, WAITS, MARGIN)
        if not os.path.isfile(os.path.join(root, rel))
    ]
    if gone:
        return [f"tap parts: {', '.join(gone)} missing"]
    table_text = read(root, TABLE)
    host = table_consts(table_text)
    spans = r"\bpub const ([A-Z_]+): Duration = Duration::from_secs\(([\d\s+]+)\);"
    for name, secs in re.findall(spans, code_only(without_test_items(table_text))):
        host[name] = 1000 * sum(int(s) for s in secs.split("+"))
    wanted = ("SCROLL_INTO_VIEW_MS", "SCROLL_SETTLE_MS", "ANDROID_TAP_AFTER_POLL_MS", "ANDROID_LOOK_MS",
              "TAP_LOOK_WITHOUT_A_BOUND", "TAP_BY_ID_LOOK_WITHOUT_A_BOUND", "IOS_TAP_BY_ID_PAST_BOUND_MS",
              "IOS_TAP_BY_ID_PRESS_ROOM_MS", "XCUI_STALL_MS")
    missing = [n for n in wanted if n not in host]
    if missing:
        return [f"tap parts: {', '.join(missing)} could not be read from {TABLE}"]
    problems: list[str] = []

    if re.search(r"NOT MEASURED[^\n]*\n(?:///[^\n]*\n)*pub const SCROLL_INTO_VIEW_MS\b", table_text):
        problems.append(f"tap parts: SCROLL_INTO_VIEW_MS of {TABLE} is marked NOT MEASURED")
    for rel, names, part in (
        (SCROLL, ("limitMs",), "SCROLL_INTO_VIEW_MS"),
        (SCROLL, ("settleMs",), "SCROLL_SETTLE_MS"),
        (LOOK, ("unboundedTapMs",), "TAP_LOOK_WITHOUT_A_BOUND"),
        (LOOK, ("unboundedButtonMs", "unboundedAnyMs"), "TAP_BY_ID_LOOK_WITHOUT_A_BOUND"),
    ):
        said = [swift_number(root, rel, n) for n in names]
        what = " + ".join(names)
        if None in said:
            problems.append(f"tap parts: {what} of {rel} could not be read")
        elif "nil" in said:
            problems.append(f"tap parts: {what} of {rel} is not set (nil)")
        elif sum(said) != host[part]:
            problems.append(f"tap parts: {rel} has {what} = {sum(said)} and {TABLE} has {part} = {host[part]}")

    problems += past_bound(root, host)

    names = {f"TapById.{n}": v for n, v in kotlin_consts(read(root, TAP_BY_ID)).items()}
    unbounded, most = names.get("TapById.LOOK_BOUND_MS"), host["TAP_BY_ID_LOOK_WITHOUT_A_BOUND"]
    if unbounded is None:
        problems.append(f"tap parts: LOOK_BOUND_MS of {TAP_BY_ID} could not be read")
    elif unbounded > most:
        problems.append(
            f"tap parts: {TAP_BY_ID} looks for {unbounded} ms without a bound and {TABLE} allows "
            f"TAP_BY_ID_LOOK_WITHOUT_A_BOUND = {most}"
        )
    limits_text = code_only(read(root, ROUTE_LIMITS))
    names |= kotlin_consts(limits_text)
    added = re.search(r"fun tapById\(boundMs: Long\): Long = boundMs \+ ([^\n]+)", limits_text)
    terms = [t.strip() for t in added.group(1).split("+")] if added else []
    worth = [int(t[:-1].replace("_", "")) if re.fullmatch(r"[\d_]+L", t) else names.get(t) for t in terms]
    after = host["ANDROID_TAP_AFTER_POLL_MS"] + host["ANDROID_LOOK_MS"]
    if not worth or None in worth:
        problems.append(f"tap parts: {ROUTE_LIMITS} tapById could not be read")
    elif sum(worth) != after:
        problems.append(f"tap parts: {ROUTE_LIMITS} adds {sum(worth)} ms to the bound and {TABLE} says {after}")
    return problems


def past_bound(root: str, host: dict[str, int]) -> list[str]:
    """The iOS cut past a tap by id's bound, against the runner and the host's wait."""
    limit, room = host["IOS_TAP_BY_ID_PAST_BOUND_MS"], host["IOS_TAP_BY_ID_PRESS_ROOM_MS"]
    said = swift_number(root, PAST_BOUND, "pastBoundMs")
    if said is None or said == "nil":
        return [f"tap parts: pastBoundMs of {PAST_BOUND} could not be read"]
    if said != limit:
        return [f"tap parts: {PAST_BOUND} has pastBoundMs = {said} and {TABLE} has IOS_TAP_BY_ID_PAST_BOUND_MS = {limit}"]
    body = re.search(r"pub fn tap_by_id_longest\([^)]*\) -> Duration \{(.*?)\n\}", code_only(read(root, WAITS)), re.S)
    waited = body and re.search(r"IOS_TAP_BY_ID_PAST_BOUND_MS\s*\.max\(\s*ANDROID_TAP_AFTER_POLL_MS\s*\)", body.group(1))
    if not waited:
        return [f"tap parts: tap_by_id_longest of {WAITS} does not wait by IOS_TAP_BY_ID_PAST_BOUND_MS"]
    margin = re.search(r"const ANSWER_MARGIN: Duration = Duration::from_secs\((\d+)\);", read(root, MARGIN))
    if not margin:
        return [f"tap parts: ANSWER_MARGIN of {MARGIN} could not be read"]
    past = max(limit, host["ANDROID_TAP_AFTER_POLL_MS"]) + host["XCUI_STALL_MS"] + 1000 * int(margin.group(1))
    if past < limit + room:
        return [
            f"tap parts: the host waits {past} ms past a tap by id's bound and the iOS runner may go on "
            f"for IOS_TAP_BY_ID_PAST_BOUND_MS = {limit} and its press for IOS_TAP_BY_ID_PRESS_ROOM_MS = {room}"
        ]
    return []


def host_calls(root: str) -> dict[str, str]:
    """Each path the host sends to → the text of the file that sends it."""
    calls: dict[str, str] = {}
    d = os.path.join(root, HOST_DIR)
    for name in sorted(os.path.relpath(os.path.join(p, n), d) for p, _, ns in os.walk(d) for n in ns):
        if not name.endswith(".rs") or name == os.path.basename(TABLE):
            continue
        text = code_only(without_test_items(read(root, os.path.join(HOST_DIR, name))))
        for path in re.findall(r'"(/[a-z][a-zA-Z0-9/_-]*)"', text):
            calls.setdefault(path, text)
    return calls


def sent_with_its_own_wait(path: str, text: str) -> bool:
    for m in re.finditer(re.escape(f'"{path}"'), text):
        before = text[max(0, m.start() - 200) : m.start()]
        call = re.findall(r"\.(json_post_within(?:_recorded)?|json_post|json_get|send_with_retry)\s*\(", before)
        if call and call[-1] in ("json_post_within", "json_post_within_recorded"):
            return True
    return False


def judge(root: str) -> list[str]:
    problems: list[str] = []
    try:
        rows = table(read(root, TABLE))
        look = look_ms(read(root, TABLE))
    except (ValueError, AttributeError) as e:
        return [f"{TABLE} could not be read: {e}"]
    if not rows:
        return [f"{TABLE}: no route read — this is reading air, not a pass"]
    try:
        entries, android = android_dispatch(Path(root) / ANDROID)
    except (OSError, ValueError) as error:
        return [f"android: {error}"]
    ios = read(root, IOS)
    sides = {"ios": (ios, ios_routes(ios)), "android": (android, {row[0] for row in entries})}
    for platform, (text, registered) in sides.items():
        said, twice = statements(text)
        if not registered:
            problems.append(f"{platform}: no registered route read — this is reading air, not a pass")
        for p in twice:
            problems.append(f"{platform}: {p} states its longest wait twice")
        for p in sorted(registered - set(said)):
            problems.append(f"{platform}: {p} is registered and states no longest wait")
        for p in sorted(set(said) - registered):
            problems.append(f"{platform}: states a longest wait for {p}, which it does not register")
        for p in sorted(registered):
            row = rows.get(p)
            if row is None:
                problems.append(f"{platform}: {p} is registered and missing from {TABLE}")
                continue
            want = row[platform] if platform == "ios" else android_total(row, look)
            if want is None:
                problems.append(f"{TABLE}: {p} says {platform} has no such route, and it does")
            elif p in said and said[p] != want:
                problems.append(
                    f"{p}: {platform} says {said[p]} and {TABLE} says {want} — the host "
                    f"derives its wait from the table"
                )
        for p, row in sorted(rows.items()):
            if row[platform] is not None and p not in registered:
                problems.append(f"{TABLE}: {p} is listed for {platform}, which does not register it")

    polls, clocked, lost = android_polls(root, entries)
    problems += lost
    for p, n in sorted(polls.items()):
        row = rows.get(p)
        if row is not None and row["android"] is not None and row["looks"] != n:
            problems.append(
                f"{p}: the android handler reaches {n} poll(s) and {TABLE} allows "
                f"{row['looks']} look(s) past them — each poll can finish one look "
                f"after its budget"
            )

    limits_text = read(root, ROUTE_LIMITS)
    limits = route_limits(limits_text)
    problems += parts(read(root, TABLE), limits_text)[1]
    problems += tap_parts(root)
    if not clocked:
        problems.append("android: no route keeps a clock (routeClock) — the reading broke")
    for p in sorted(clocked - set(limits)):
        problems.append(f"android: {p} keeps a clock and {ROUTE_LIMITS} gives it no limit")
    for p in sorted(set(limits) - clocked):
        problems.append(f"{ROUTE_LIMITS}: {p} has a limit no route keeps")
    for p, v in sorted(limits.items()):
        row = rows.get(p)
        want = android_total(row, look) if row else None
        if want != v:
            problems.append(
                f"{p}: {ROUTE_LIMITS} keeps to {v} ms and {TABLE} says {want} — the "
                f"runner would stop on another limit than the host waits by"
            )

    for path, text in sorted(host_calls(root).items()):
        row = rows.get(path)
        if row is None:
            problems.append(f"the host calls {path}, which {TABLE} does not list")
            continue
        if "req" in (row["ios"], row["android"]) and not sent_with_its_own_wait(path, text):
            problems.append(
                f"{path}: its wait is set by the request, and the host sends it without "
                f"one of its own (json_post_within) — it would get the plain 15 s"
            )

    table_text = read(root, TABLE)
    # The iOS server answers 500 in a handler's place at its own limit; the
    # table's figure is checked there against every wait the host makes.
    server_rust = re.search(r"SERVER_HANDLER_TIMEOUT_MS: u64 = ([\d_]+)", table_text)
    server_swift = re.search(r"handlerTimeoutSeconds: TimeInterval = ([\d.]+)", read(root, IOS))
    if not server_rust or not server_swift:
        problems.append("could not read the iOS server's handler limit from the table or the Swift server")
    elif int(server_rust.group(1).replace("_", "")) != int(float(server_swift.group(1)) * 1000):
        problems.append(
            f"the iOS server lets a handler run {server_swift.group(1)} s and the table says "
            f"{server_rust.group(1)} ms — the server would cut off waits the host is still making"
        )
    host_interval = re.search(r"BURST_INTERVAL_MS: u32 = (\d+)", table_text)
    host_hold = re.search(r"BURST_HOLD_MS: u32 = (\d+)", table_text)
    ios_interval = re.search(r"defaultIntervalMs: Int = (\d+)", read(root, TIMELINE))
    ios_hold = re.search(r"defaultHoldMs: Int = (\d+)", read(root, TIMELINE))
    android_interval = re.search(r"INTERVAL_MS: Long = (\d+)", read(root, BURST))
    pairs = [
        ("burst interval", host_interval, ios_interval, "iOS TouchTimeline"),
        ("burst interval", host_interval, android_interval, "Android TapBurst"),
        ("burst hold", host_hold, ios_hold, "iOS TouchTimeline"),
    ]
    for what, host, runner, where in pairs:
        if not host or not runner:
            problems.append(f"could not read the {what} from the host or {where}")
        elif host.group(1) != runner.group(1):
            problems.append(f"{what}: the host assumes {host.group(1)} ms and {where} uses {runner.group(1)} ms")
    return problems


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", default=ROOT)
    args = ap.parse_args()
    problems = judge(args.root)
    if problems:
        print("runner-waits-fit-the-host: FAIL")
        for p in problems:
            print(f"  - {p}")
        return 1
    rows = table(read(args.root, TABLE))
    equal, _ = parts(read(args.root, TABLE), read(args.root, ROUTE_LIMITS))
    print(
        f"runner-waits-fit-the-host: clean — {len(rows)} routes, each runner's statement matches the table "
        f"the host waits by; clear-text parts: {equal} pairs equal"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
