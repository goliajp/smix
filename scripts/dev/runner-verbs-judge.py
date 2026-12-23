#!/usr/bin/env python3
"""Hold what a device script wrote down, step by step, against what was wanted.

Reads a file of JSON lines, one per step, as `say` in
scripts/lib/runner-verbs.sh leaves them: `{"step": name, "exit": n, "said":
{...}}`, where `said` is a command's `--json` result or what the script read
beside it. A step is wrong when its command failed, when its check says so, and
when it is not there at all: no answer is not a pass.

Usage: runner-verbs-judge.py <session> <steps.jsonl>

Exit: 0 every step is as wanted, 1 one is not, 2 there is nothing to judge.
"""

import json
import sys


def verified(said, _seen):
    if said.get("ok") is True and said.get("verified") is True:
        return None
    return f"is not verified: ok {said.get('ok')}, verified {said.get('verified')}: {said.get('why') or said.get('message')}"


def ok(said, _seen):
    return None if said.get("ok") is True else f"is not ok: {said.get('message')}"


def start_of(said):
    return (said.get("after") or {}).get("startedAtMs")


def cycled(said, seen):
    was = (said.get("before") or {}).get("startedAtMs")
    now = start_of(said)
    if not was or not now or now <= was:
        return f"the runner's start was {was} before and is {now} after: that is no later start"
    return verified(said, seen)


def ended(said, _seen):
    if "pidAfter" not in said:
        return "whether the runner's process is still there was not read"
    if not said.get("pidBefore"):
        return "the runner had no process before it was ended"
    if said.get("pidAfter") == said["pidBefore"]:
        return f"the runner's process {said['pidBefore']} is still there"
    return None


def came_back(said, seen):
    if said.get("answers") is not True:
        return f"nothing answers /health {said.get('afterS')} s after the runner was ended"
    was, now = start_of(seen["cycle"]), said.get("startedAtMs")
    if not now or now <= was:
        return f"/health says start {now}, and the runner that was ended had started at {was}"
    return None


def cycled_once(said, _seen):
    return None if said.get("cycles") == 1 else f"the supervisor restarted the runner {said.get('cycles')} times, not once"


def there(said, _seen):
    return None if len(said.get("apps") or []) == 2 else f"the runner's two apps were not both installed: {said.get('apps')}"


def not_there(said, _seen):
    if not isinstance(said.get("apps"), list):
        return "which of the runner's apps are there was not read"
    if not said.get("listed"):
        return "simctl listed no app at all, so none can be said to be gone"
    return f"still installed: {said['apps']}" if said.get("apps") else None


def checkout_unread(said):
    return None if isinstance(said.get("checkout"), list) else "what is in the checkout was not read"


def recorded(said, _seen):
    if said.get("record") is not True:
        return "this machine has no record of the capsule"
    return checkout_unread(said) or (f"the checkout changed: {said['checkout']}" if said["checkout"] else None)


def unrecorded(said, _seen):
    if said.get("record") is not False:
        return "this machine still has a record of the capsule"
    return checkout_unread(said) or (f"the checkout changed: {said['checkout']}" if said["checkout"] else None)


SESSIONS = {
    "android-family": (
        ("up", verified), ("cycle", cycled), ("tap", ok), ("ended", ended), ("back", came_back),
        ("supervisor", cycled_once), ("down", verified),
    ),
    "ios-uninstall": (
        ("up", verified), ("installed", there), ("uninstall", verified), ("gone", not_there),
    ),
    "capsule-record": (
        ("up", verified), ("recorded", recorded), ("down", verified), ("unrecorded", unrecorded),
    ),
}


def steps_of(path):
    """Each step's rows, and the lines that are no step."""
    seen, broken = {}, []
    with open(path, encoding="utf-8") as lines:
        for n, line in enumerate(lines, 1):
            try:
                row = json.loads(line)
                seen.setdefault(row["step"], []).append(row)
            except (ValueError, KeyError, TypeError):
                broken.append(f"line {n} is no step: {line.strip()[:80]!r}")
    return seen, broken


def judge(session, path):
    seen, wrong = steps_of(path)
    right, last = [], {}
    for name, check in SESSIONS[session]:
        rows = seen.pop(name, [])
        if len(rows) != 1:
            wrong.append(f"{name}: no answer" if not rows else f"{name}: written down {len(rows)} times")
            continue
        said = rows[0].get("said")
        if isinstance(said, dict):
            last[name] = said
        if rows[0].get("exit") != 0:
            wrong.append(f"{name}: exit {rows[0].get('exit')}: {json.dumps(said)[:300]}")
        elif not isinstance(said, dict):
            wrong.append(f"{name}: no answer: exit 0 and nothing was said")
        else:
            try:
                why = check(said, last)
            except KeyError as earlier:
                why = f"cannot be held against {earlier}, which has no answer"
            wrong.append(f"{name}: {why}") if why else right.append(name)
    wrong += [f"{name}: is no step of this session" for name in seen]
    return right, wrong


def main(argv):
    if len(argv) != 2 or argv[0] not in SESSIONS:
        print(__doc__, file=sys.stderr)
        return 2
    try:
        right, wrong = judge(*argv)
    except FileNotFoundError:
        print(f"{argv[1]} was not written: nothing was driven")
        return 2
    for name in right:
        print(f"  ok    {name}")
    for line in wrong:
        print(f"  WRONG {line}")
    print(f"{argv[0]}: {len(right)} of {len(SESSIONS[argv[0]])} steps are as wanted")
    return 1 if wrong else 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
