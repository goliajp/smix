#!/usr/bin/env python3
"""No Rust code takes a port from the system, lets it go and goes on using its number.

A port given back is free for the next `bind` to port 0, and the stand-in
runners of the tests beside it bind exactly so: measured on Linux, 44 of 3000
such ports went to one of the next hundred listeners. A test that calls the
port dead is then answered by another test's runner, once in a few hundred
runs. Hold the port instead: a client socket connected to a listener keeps its
own port, and nobody listens there.

Read: every tracked `crates/**/*.rs`, for a listener bound to port 0 that is
gone before anybody could have connected to it:
- its port is read in the expression that binds it,
- the block it is made in does nothing more than end with its port,
- it is dropped with nothing between but the reading of its port.

Any other way is not read: a block that ends with something made from the port,
or a listener let go after it was asked something, may be right, and the text
does not tell.
"""

import re
import subprocess
import sys

BIND = r'TcpListener::bind\(\s*(?:"127\.0\.0\.1:0"|"localhost:0"|\(\s*"127\.0\.0\.1",\s*0\s*\)|\(\s*Ipv4Addr::LOCALHOST,\s*0\s*\))\s*\)'
TYPE = r"(?:\s*:\s*[\w:]+)?"
LET = r"let\s+(?P<l>\w+)" + TYPE + r"\s*=\s*[\w:]*" + BIND + r"[^;{}]*;\s*"
READS = r"(?P=l)\s*\.local_addr\(\)[^;{}]*"
SHAPES = (
    ("its port is read in the expression that binds it", re.compile(BIND + r"[^;,{}]*?\.port\(\)")),
    ("the block ends with its port", re.compile(LET + READS + r"\}")),
    ("the block ends with its port", re.compile(
        LET + r"let\s+(?P<p>\w+)" + TYPE + r"\s*=\s*" + READS + r";\s*(?P=p)\s*\}")),
    ("it is dropped at once", re.compile(
        LET + r"(?:let\s+(?P<a>\w+)" + TYPE + r"\s*=\s*" + READS + r";\s*"
        r"(?:let\s+\w+" + TYPE + r"\s*=\s*(?P=a)\.port\(\);\s*)?)?[\w:]*drop\((?P=l)\)")),
)
# fewer means the list of files was lost, not that nobody binds
FEWEST = 20


def let_go(text):
    """The lines where a port is let go, each with how."""
    return sorted({(text.count("\n", 0, m.start()) + 1, how)
                   for how, shape in SHAPES for m in shape.finditer(text)})


def main():
    files = subprocess.run(["git", "ls-files", "-z", "crates/*.rs"], check=True,
                           capture_output=True, text=True).stdout.split("\0")
    bound, found = 0, []
    for path in filter(None, files):
        with open(path, encoding="utf-8") as f:
            text = f.read()
        bound += len(re.findall(BIND, text))
        found += [(path, line, how) for line, how in let_go(text)]
    if bound < FEWEST:
        print(f"a-port-a-test-lets-go: read {bound} listener(s) on port 0 in {len(files)} files: "
              "too few to judge by")
        return 1
    for path, line, how in found:
        print(f"a-port-a-test-lets-go: {path}:{line}: a listener on port 0 is let go ({how}); the "
              "system may give the port to another test's: hold it with a connected socket")
    if not found:
        print(f"a-port-a-test-lets-go: clean — {bound} listener(s) on port 0, none let go at once")
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
