#!/usr/bin/env python3
"""Read one thing again and again after a command answered, for the device
measurements: what a route or a tool reads at each moment, so a value that
changes back after the first read is seen.

  read-back-measure-poll.py route <port> <bundle> <path> <what> <every-ms> <for-ms> [<mark>]
  read-back-measure-poll.py cmd <regexp> <every-ms> <for-ms> [<mark>] -- <argv…>
  read-back-measure-poll.py judge <poll file> <t0> <ended-ms>

`route` asks the runner on 127.0.0.1:<port> with GET <path>, as smix does
(App-Bundle-Id names the app). <what> picks what a read says:
`focused` (/keyboard-state: the focused element's identifier, or none) or
`value:<id>` (/tree: the value of the first element whose identifier ends
in <id>). `cmd` runs the command and says `yes` when a line of its stdout
matches <regexp>, `no` otherwise.

The first line is `start_ms=<wall-clock ms>`, the start the reads count
from; one line a read, `read t=<ms since start> took=<ms> said=<value>`, then
`reads=<n> first=<value> changed=<reads saying a value other than first>
first_change_ms=<t or -> back=<reads after the first change saying first again>`.
A read that was unanswered, refused or found nothing to say it of is no
value: never the first value (the first read that said one; `-` when none
did) and never a change. <mark>, when
given, is a file written once the first read is in, for a script that acts
on the device after the first read.

`judge` reads a poll file against a command that ran while the reads went
on, from <t0> to its answer at <ended-ms> (wall-clock ms), and prints one
line (judge_round).
"""

import json
import re
import subprocess
import sys
import time
import urllib.error
import urllib.request


def ident_tail(node: dict) -> str:
    return (node.get("identifier") or "").split("/")[-1]


def value_of(node: dict, want: str):
    if ident_tail(node) == want:
        return node.get("value") if node.get("value") is not None else node.get("text")
    for child in node.get("children") or []:
        found = value_of(child, want)
        if found is not None:
            return found
    return None


def route_reader(port: str, bundle: str, path: str, what: str):
    url = f"http://127.0.0.1:{port}{path}"

    def read() -> str:
        req = urllib.request.Request(url, headers={"App-Bundle-Id": bundle})
        try:
            with urllib.request.urlopen(req, timeout=5) as res:
                body = json.loads(res.read())
        except urllib.error.HTTPError as e:
            return f"http-{e.code}"
        except (urllib.error.URLError, TimeoutError, ConnectionError) as e:
            return "unanswered:" + type(e).__name__
        if what == "focused":
            if not body.get("focusRead"):
                return "focus-unread"
            return ident_tail(body.get("focused") or {}) or "none"
        root = body.get("root", body)
        v = value_of(root, what.split(":", 1)[1])
        return "absent" if v is None else json.dumps(v, ensure_ascii=False)

    return read


def cmd_reader(pattern: str, argv: list):
    rx = re.compile(pattern, re.M)

    def read() -> str:
        out = subprocess.run(argv, capture_output=True, text=True, stdin=subprocess.DEVNULL)
        if out.returncode != 0:
            return f"exit-{out.returncode}"
        return "yes" if rx.search(out.stdout) else "no"

    return read


# what a read says when it read no value; the shell's poll_first skips the same
NO_VALUE = re.compile(r"(unanswered:.*|http-[0-9]+|exit-[-0-9]+|focus-unread|absent)")


def poll(read, every_ms: int, for_ms: int, mark) -> None:
    # one wall-clock sample, taken before the monotonic start; every read is timed by the monotonic clock
    # from it, so a step of the wall clock during the reads moves none of them against another
    start_ms = int(time.time() * 1000)
    start = time.monotonic()
    print(f"start_ms={start_ms}", flush=True)
    said = []
    while True:
        before = time.monotonic()
        t = int((before - start) * 1000)
        if said and t > for_ms:
            break
        s = read()
        took = int((time.monotonic() - before) * 1000)
        said.append((t, s))
        print(f"read t={t} took={took} said={s}", flush=True)
        if mark and len(said) == 1:
            open(mark, "w").close()
        rest = every_ms / 1000 - (time.monotonic() - before)
        if rest > 0:
            time.sleep(rest)
    values = [(t, s) for t, s in said if not NO_VALUE.fullmatch(s)]
    first = values[0][1] if values else "-"
    changed = [t for t, s in values if s != first]
    back = [t for t, s in values if changed and t > changed[0] and s == first]
    print(f"reads={len(said)} first={first} changed={len(changed)} "
          f"first_change_ms={changed[0] if changed else '-'} back={len(back)}", flush=True)


def judge_round(said: list, start_ms: int, t0: int, ended_ms: int) -> str:
    """The reads <said> (t, took, value) against a command that ran from t0 to its answer at ended_ms.

    The round starts from the last value read that ended before the command began, and is judged on the
    value reads that began once it had answered; a read overlapping the command is in neither set. t,
    took and start_ms are each cut down to a whole ms, so a read may have ended up to 3 ms after
    start_ms + t + took: it is before the command only when that is 3 ms short of t0."""
    values = [(t, took, s) for t, took, s in said if not NO_VALUE.fullmatch(s)]
    before = [s for t, took, s in values if start_ms + t + took + 3 <= t0]
    after = [(t, s) for t, _, s in values if start_ms + t >= ended_ms]
    start = before[-1] if before else "-"
    seen = [s for i, (_, s) in enumerate(after) if i == 0 or after[i - 1][1] != s]
    after_text = "|" + "|".join(seen).replace(" ", "_") + "|" if seen else "-"
    start_text = start.replace(" ", "_")
    tail = f"after_reads={len(after)} after={after_text}"
    if not after or not before:
        why = "no-after" if not after else "no-start"
        return f"reads={len(said)} start={start_text} changed=- change_ms=- back=- {tail} judged={why}"
    changed = [t for t, s in after if s != start]
    back = [t for t, s in after if changed and t > changed[0] and s == start]
    change_ms = start_ms + changed[0] - t0 if changed else "-"
    return f"reads={len(said)} start={start_text} changed={len(changed)} change_ms={change_ms} back={len(back)} {tail} judged=yes"


def judge(path: str, t0: int, ended_ms: int) -> str:
    text = open(path).read()
    start_ms = int(re.search(r"^start_ms=([0-9]+)$", text, re.M)[1])
    said = [(int(t), int(took), s) for t, took, s in re.findall(r"^read t=([0-9]+) took=([0-9]+) said=(.*)$", text, re.M)]
    return judge_round(said, start_ms, t0, ended_ms)


def main(argv: list) -> int:
    if argv[0] == "route":
        port, bundle, path, what, every, dur = argv[1:7]
        poll(route_reader(port, bundle, path, what), int(every), int(dur), argv[7] if len(argv) > 7 else None)
        return 0
    if argv[0] == "cmd":
        cut = argv.index("--")
        head = argv[1:cut]
        poll(cmd_reader(head[0], argv[cut + 1:]), int(head[1]), int(head[2]), head[3] if len(head) > 3 else None)
        return 0
    if argv[0] == "judge":
        print(judge(argv[1], int(argv[2]), int(argv[3])))
        return 0
    print(__doc__, file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
