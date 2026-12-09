#!/usr/bin/env python3
"""The line-joins gate can still go red, and only on a sentence it breaks."""

import os
import subprocess
import sys
import tempfile

# everything this script makes goes under one directory, removed when it ends
SCRATCH = tempfile.TemporaryDirectory(prefix="smix-a-message-keeps-its-line-joins-test-")

GATE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "a-message-keeps-its-line-joins.py")

FILLER = "\n".join(f'fn f{i}() -> &\'static str {{ "line {i}" }}' for i in range(12))


def tree(extra: str, at: str = "lib.rs") -> str:
    root = tempfile.mkdtemp(dir=SCRATCH.name)
    for i in range(120):
        d = os.path.join(root, "crates", f"c{i}", "src")
        os.makedirs(d)
        with open(os.path.join(d, "lib.rs"), "w") as fh:
            fh.write(FILLER + ("\n" + extra if i == 0 and at == "lib.rs" else ""))
    if at != "lib.rs":
        p = os.path.join(root, "crates", "c0", "src", at)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "w") as fh:
            fh.write(extra)
    return root


def run(extra: str, at: str = "lib.rs") -> tuple[int, str]:
    out = subprocess.run([sys.executable, GATE, "--root", tree(extra, at)], capture_output=True, text=True)
    return out.returncode, out.stdout


YAML = 'fn y() -> &\'static str { "- tapOn:\n    id: login\n    text: go" }\n'

CASES = [
    ("a sentence broken without a backslash is red",
     'fn e() -> String { "cannot tell which device this is — it is not in the\n             registry".to_string() }', 1),
    ("the same sentence joined with a backslash is clean",
     'fn e() -> String { "cannot tell which device this is — it is not in the \\\n             registry".to_string() }', 0),
    ("a list laid out under a colon is clean",
     'fn h() -> &\'static str { "Options:\n    --device  the device\n    --port    the port" }', 0),
    ("a raw string is clean",
     'fn r() -> &\'static str { r"one\n         two" }', 0),
    ("production code after a test module declaration is read",
     '#[cfg(test)]\nmod t;\nfn e() -> String { "cannot tell which device this is — it is not in the\n             registry".to_string() }', 1),
    ("a test module is not read",
     '#[cfg(test)]\nmod tests { fn t() -> &\'static str { "broken in the\n        middle" } }', 0),
    ("a YAML literal in a module's test submodule file is not read",
     YAML, 0, "x/tests/parse.rs"),
    ("the same literal in a file whose name only looks like a test is read",
     YAML, 1, "x/testing.rs"),
]

failed = 0
for name, src, want, *at in CASES:
    got, out = run(src, *at)
    ok = got == want
    failed += not ok
    print(f"{'ok  ' if ok else 'FAIL'} {name}: exit {got}, wanted {want}")
    if not ok:
        print("     " + out.strip().replace("\n", "\n     "))
if failed:
    print(f"line-joins.test: FAIL — {failed} case(s)")
    sys.exit(1)
print(f"line-joins.test: clean — {len(CASES)} cases")
