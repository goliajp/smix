#!/usr/bin/env python3
"""Read one thing again and again after a command answered, for the device
measurements: what a route or a tool reads at each moment, so a value that
changes back after the first read is seen.

  read-back-measure-poll.py route <port> <bundle> <path> <what> <every-ms> <for-ms> [<mark>]
  read-back-measure-poll.py cmd <regexp> <every-ms> <for-ms> [<mark>] -- <argv…>

`route` asks the runner on 127.0.0.1:<port> with GET <path>, as smix does
(App-Bundle-Id names the app). <what> picks what a read says:
`focused` (/keyboard-state: the focused element's identifier, or none) or
`value:<id>` (/tree: the value of the first element whose identifier ends
in <id>). `cmd` runs the command and says `yes` when a line of its stdout
matches <regexp>, `no` otherwise.

One line a read, `read t=<ms since start> took=<ms> said=<value>`, then
`reads=<n> first=<value> changed=<reads not saying first> first_change_ms=<t or ->
back=<reads after the first change saying first again>`. <mark>, when
given, is a file written once the first read is in, for a script that acts
on the device after the first read.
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


def poll(read, every_ms: int, for_ms: int, mark) -> None:
    start = time.monotonic()
    said = []
    while True:
        t = int((time.monotonic() - start) * 1000)
        if said and t > for_ms:
            break
        before = time.monotonic()
        s = read()
        took = int((time.monotonic() - before) * 1000)
        said.append((t, s))
        print(f"read t={t} took={took} said={s}", flush=True)
        if mark and len(said) == 1:
            open(mark, "w").close()
        rest = every_ms / 1000 - (time.monotonic() - before)
        if rest > 0:
            time.sleep(rest)
    first = said[0][1]
    changed = [t for t, s in said if s != first]
    back = [t for t, s in said if changed and t > changed[0] and s == first]
    print(f"reads={len(said)} first={first} changed={len(changed)} "
          f"first_change_ms={changed[0] if changed else '-'} back={len(back)}", flush=True)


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
    print(__doc__, file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
