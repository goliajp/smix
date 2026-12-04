#!/usr/bin/env python3
"""Every `let _ =` and `.ok()` in production code has a line in the
discard ledger, and every line in the ledger is still in the code.

Production code is `crates/*/src/**.rs` with the file's trailing
`#[cfg(test)] mod tests` block removed; files that are only test modules
(`tests.rs`, anything under a `tests/` directory inside `src`) are left out.

The ledger is `scripts/dev/discards.tsv`, one row per
site: file, the line's source with surrounding whitespace removed,
category, reason. Rows are compared by count per (file, text).

    python3 scripts/dev/discard-ledger.py            # check the tree
    python3 scripts/dev/discard-ledger.py --list     # print the sites as TSV
    python3 scripts/dev/discard-ledger.py --self-test
"""

import collections
import os
import re
import subprocess
import sys
import tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
LEDGER = os.path.join(ROOT, "scripts", "dev", "discards.tsv")
CATEGORIES = {"fmt", "optional", "best-effort", "reaped", "fixed-later"}
HIT = re.compile(r"\blet _ =|\.ok\(\)")
TRAILING_TESTS = re.compile(r"^#\[cfg\(test\)\]\n(?:#\[[^\n]*\]\n)*mod tests \{\n", re.M)


def production(text):
    m = None
    for m in TRAILING_TESTS.finditer(text):
        pass
    return text[: m.start()] if m else text


def test_only(path):
    parts = path.split("/")
    inside = parts[parts.index("src") + 1 :] if "src" in parts else parts
    return parts[-1] == "tests.rs" or "tests" in inside[:-1]


def sites(root, files):
    found = collections.Counter()
    for rel in files:
        if test_only(rel):
            continue
        with open(os.path.join(root, rel), encoding="utf-8") as f:
            body = production(f.read())
        for line in body.splitlines():
            text = line.strip()
            if text.startswith("//") or not HIT.search(text):
                continue
            found[(rel, text)] += 1
    return found


def ledger(path):
    rows = collections.Counter()
    bad = []
    with open(path, encoding="utf-8") as f:
        for n, line in enumerate(f, 1):
            line = line.rstrip("\n")
            if not line or line.startswith("#"):
                continue
            cols = line.split("\t")
            if len(cols) != 4 or cols[2] not in CATEGORIES or not cols[3].strip():
                bad.append(f"{path}:{n}: needs file, text, one of {sorted(CATEGORIES)}, reason")
                continue
            rows[(cols[0], cols[1])] += 1
    return rows, bad


def check(root, files, ledger_path):
    found = sites(root, files)
    if sum(found.values()) == 0:
        print("reading air: no `let _ =` or `.ok()` found in production code")
        return 1
    rows, bad = ledger(ledger_path)
    for b in bad:
        print(b)
    missing = found - rows
    stale = rows - found
    for (f, t), n in sorted(missing.items()):
        print(f"not in the ledger ({n}): {f}\t{t}")
    for (f, t), n in sorted(stale.items()):
        print(f"in the ledger, not in the code ({n}): {f}\t{t}")
    print(f"{sum(found.values())} sites in {len({f for f, _ in found})} files; "
          f"{sum(rows.values())} ledger rows; {sum(missing.values())} unclassified, "
          f"{sum(stale.values())} stale")
    return 1 if bad or missing or stale else 0


def tracked():
    out = subprocess.run(
        ["git", "ls-files", "crates/*/src/**.rs"],
        cwd=ROOT, check=True, capture_output=True, text=True,
    ).stdout
    return [l for l in out.splitlines() if l]


def self_test():
    with tempfile.TemporaryDirectory() as d:
        os.makedirs(os.path.join(d, "crates/a/src"))
        files = ["crates/a/src/one.rs", "crates/a/src/two.rs"]
        with open(os.path.join(d, files[0]), "w") as f:
            f.write("fn f() {\n    let _ = g();\n}\n#[cfg(test)]\nmod tests {\n    let _ = h();\n}\n")
        with open(os.path.join(d, files[1]), "w") as f:
            f.write("fn k() -> Option<u8> {\n    \"1\".parse().ok()\n}\n")
        led = os.path.join(d, "discards.tsv")
        with open(led, "w") as f:
            f.write("crates/a/src/one.rs\tlet _ = g();\tbest-effort\tg is said again by k\n")
        failures = []
        if check(d, files, led) != 1:
            failures.append("an unregistered site passed")
        with open(led, "a") as f:
            f.write('crates/a/src/two.rs\t"1".parse().ok()\toptional\tan absent number is none\n')
        if check(d, files, led) != 0:
            failures.append("a ledger naming every site failed")
        with open(led, "a") as f:
            f.write("crates/a/src/two.rs\tlet _ = gone();\treaped\tremoved since\n")
        if check(d, files, led) != 1:
            failures.append("a row for a site no longer in the code passed")
        if check(d, [], led) != 1:
            failures.append("a scan that read nothing passed")
    for f in failures:
        print(f"self-test: {f}")
    print("self-test: " + ("FAILED" if failures else "ok"))
    return 1 if failures else 0


def main():
    if "--self-test" in sys.argv:
        return self_test()
    files = tracked()
    if "--list" in sys.argv:
        for (f, t), n in sorted(sites(ROOT, files).items()):
            for _ in range(n):
                print(f"{f}\t{t}")
        return 0
    return check(ROOT, files, LEDGER)


if __name__ == "__main__":
    sys.exit(main())
