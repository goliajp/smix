#!/usr/bin/env python3
"""What the wire says `--force-key-events` did, in one of three runs.

The flag changes how the characters are sent and never which field they
go to. It once did the opposite on Android: it made the driver skip
looking for a named field and type into whatever held focus, so a flow
naming a field that was not there passed with the flag and failed
without it, and the gate proved the flag by exactly that.

Usage: android-a1-verdict.py <wire.jsonl> <first row of this run> <case>
       android-a1-verdict.py <wire.jsonl> <first row> absent-field <run log> <flow>

  with-flag     a flow typing where focus is, run with the flag: exactly one
                /input-text, and it carried Input-Dispatch-Mode: key-events
  without-flag  the same flow without it: exactly one /input-text, and it
                did not carry key-events
  absent-field  a flow naming a field that is not there, with the flag: the
                typing step itself ran and failed as ELEMENT_NOT_FOUND (the
                run log names the field the flow's inputText step names), the
                field was looked for (at least one /tree) and nothing was
                sent that types or clears (zero /input-text, /clear-text).
                A run that stopped at an earlier step never reached the step
                this case is about, so it cannot judge it either way.

Rows before <first row of this run> belong to earlier runs and are skipped.
"""

import json
import re
import sys

TYPING = ("/input-text", "/clear-text")


def rows_of_this_run(path: str, first: int) -> list[dict]:
    """The recorded requests from row `first` on, or exit 1 saying which
    row is not one: a recorder that died mid-line writes half a row."""
    with open(path, encoding="utf-8") as f:
        lines = [line for line in f.read().splitlines() if line.strip()]
    rows = []
    for n, line in enumerate(lines[first:], first + 1):
        try:
            row = json.loads(line)
        except json.JSONDecodeError:
            row = None
        if not isinstance(row, dict) or not isinstance(row.get("path"), str):
            print(f"A1: row {n} of {path} is not a recorded request: {line[:80]!r}", file=sys.stderr)
            sys.exit(1)
        rows.append(row)
    return rows


def route(row: dict) -> str:
    return row["path"].split("?", 1)[0]


def mode(row: dict):
    return (row.get("request_headers") or {}).get("Input-Dispatch-Mode")


def named_field(flow: str) -> str:
    """The id the flow's one `inputText: { id: ... }` step names, or exit 1."""
    with open(flow, encoding="utf-8") as f:
        ids = re.findall(r'inputText:\s*\{\s*id:\s*"([^"]+)"', f.read())
    if len(ids) != 1:
        print(f"A1c: {flow} has {len(ids)} inputText step(s) naming an id, not 1", file=sys.stderr)
        sys.exit(1)
    return ids[0]


def typing_step_failed(log: str, field: str) -> tuple[bool, str]:
    """Did the step that names `field` run, and was the run's failure not found?

    The step's start line names the field; so does a not-found line about
    it. A failure at an earlier step, as not found or otherwise, names
    neither."""
    lines = log.splitlines()
    if not any("ELEMENT_NOT_FOUND" in line for line in lines):
        return False, "A1c: the flow failed, but not as ELEMENT_NOT_FOUND"
    started = any(re.match(r"STEP \d+: inputText into ", line) and field in line for line in lines)
    missed = any("ELEMENT_NOT_FOUND" in line and field in line for line in lines)
    if not (started or missed):
        return False, (
            f"A1c cannot judge: the typing step did not run (the run log never names "
            f"{field!r}), so the run stopped before the step this case is about"
        )
    return True, ""


def judge(rows: list[dict], case: str, log: str = "", field: str = "") -> tuple[bool, str]:
    if not rows:
        return False, (
            f"A1 {case}: no request of this run reached the recorder, so this proves nothing"
        )
    typed = [r for r in rows if route(r) == "/input-text"]
    if case == "with-flag":
        if len(typed) != 1:
            return False, f"A1a: {len(typed)} /input-text request(s) in this run, not 1"
        if mode(typed[0]) != "key-events":
            return False, (
                f"A1a: /input-text carried Input-Dispatch-Mode {mode(typed[0])!r}, not "
                f"'key-events': the flag did not reach the runner"
            )
        return True, "A1a: the one /input-text carried Input-Dispatch-Mode: key-events"
    if case == "without-flag":
        if len(typed) != 1:
            return False, f"A1b: {len(typed)} /input-text request(s) in this run, not 1"
        if mode(typed[0]) == "key-events":
            return False, (
                "A1b: /input-text carried Input-Dispatch-Mode: key-events without the "
                "flag, so the flag is not what decides the mode"
            )
        return True, f"A1b: the one /input-text carried Input-Dispatch-Mode {mode(typed[0])!r}"
    if case == "absent-field":
        ran, said = typing_step_failed(log, field)
        if not ran:
            return False, said
        looked = sum(1 for r in rows if route(r) == "/tree")
        sent = [route(r) for r in rows if route(r) in TYPING]
        if looked == 0:
            return False, "A1c: no /tree in this run, so the field was never looked for"
        if sent:
            return False, (
                f"A1c: {len(sent)} request(s) that type or clear ({sorted(set(sent))}) for a "
                f"field that is not there: the text went wherever focus was"
            )
        return True, f"A1c: {looked} look(s) at the tree, 0 requests that type or clear"
    return False, f"A1: unknown case {case!r}"


def main() -> int:
    path, first, case = sys.argv[1], int(sys.argv[2]), sys.argv[3]
    log, field = "", ""
    if case == "absent-field":
        with open(sys.argv[4], encoding="utf-8", errors="replace") as f:
            log = f.read()
        field = named_field(sys.argv[5])
    ok, said = judge(rows_of_this_run(path, first), case, log, field)
    print(f"  {said}" if ok else said, file=sys.stdout if ok else sys.stderr)
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
