#!/usr/bin/env python3
"""No Rust test names a serial a real emulator can hold, or dials a port one can hold.

An emulator takes an even console port from 5554 to 5682 and is addressed as
`emulator-<port>`; smix reaches its console by that port directly (the AVD
name, `sensor set acceleration` before a rotation). On a shared machine the
emulator on 5554 can be another team's, so a test that names
`emulator-5554` and gets as far as a console speaks to somebody else's
device. Tests use serials whose port no emulator takes (`emulator-5998`,
`emulator-5996`) or a listener they bound themselves.

Test code is: every `.rs` file under `crates/*/tests/` and
`crates/*/benches/`; every `.rs` file
under `crates/*/src/` that the crate's production modules (reached from
`src/lib.rs`, `src/main.rs`, `src/bin/*.rs` through `mod x;`, test items
left out) do not reach; and every `#[cfg(test)]` / `#[cfg(all(test, …))]`
item inside a production file. Comments are not read; string literals are.

Red, per line of test code:

* `emulator-<N>` with N even and 5554 <= N <= 5682;
* an address `127.0.0.1:<N>`, `localhost:<N>`, `0.0.0.0:<N>` or `[::1]:<N>`
  with 5554 <= N <= 5682;
* a line that mentions `connect`, `TcpStream` or `SocketAddr` and a number
  5554 <= N <= 5682.

A test about the range itself (console port candidates) may hold such a
number as a number on a line that does none of the above.

Count: every `#[test]` / `#[tokio::test]` attribute under `crates/` is read
a second time with a plain search over all `.rs` files; the number found
inside test code must equal it, and must not be zero. A reader that missed a
file, or read nothing, disagrees instead of passing.
"""

from __future__ import annotations

import argparse
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from _rust_production import balanced  # noqa: E402

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
LOW, HIGH = 5554, 5682
TEST_CFG = re.compile(r"#\[cfg\((?:test|all\([^()]*\btest\b[^()]*\))\)\]")
MODULE = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;", re.M)
TEST_ATTR = re.compile(r"^\s*#\[(?:tokio::)?test\b", re.M)
SERIAL = re.compile(r"emulator-(\d+)")
ADDRESS = re.compile(r"(?:127\.0\.0\.1|localhost|0\.0\.0\.0|\[::1\]):(\d+)")
DIAL = re.compile(r"\bconnect|TcpStream|SocketAddr")
NUMBER = re.compile(r"(?<![\w.])(\d{4})(?![\w.])")


def in_range(n: int) -> bool:
    return LOW <= n <= HIGH


def without_comments(src: str) -> str:
    """`src` with comments turned into spaces; strings and newlines kept."""
    out, i, n = [], 0, len(src)
    while i < n:
        if src.startswith("//", i):
            j = src.find("\n", i)
            j = n if j < 0 else j
        elif src.startswith("/*", i):
            depth, j = 1, i + 2
            while j < n and depth:
                if src.startswith("/*", j):
                    depth, j = depth + 1, j + 2
                elif src.startswith("*/", j):
                    depth, j = depth - 1, j + 2
                else:
                    j += 1
        elif (m := re.compile(r'b?r(#*)"').match(src, i)) and (i == 0 or not (src[i - 1].isalnum() or src[i - 1] == "_")):
            close = '"' + m.group(1)
            j = src.find(close, m.end())
            j = n if j < 0 else j + len(close)
            out.append(src[i:j])
            i = j
            continue
        elif src[i] == '"':
            j = i + 1
            while j < n and src[j] != '"':
                j += 2 if src[j] == "\\" else 1
            j += 1
            out.append(src[i:j])
            i = j
            continue
        elif src[i] == "'" and (m := re.compile(r"'(?:\\(?:u\{[0-9a-fA-F]+\}|x[0-9a-fA-F]{2}|.)|[^\\'\n])'").match(src, i)):
            out.append(m.group(0))
            i = m.end()
            continue
        else:
            out.append(src[i])
            i += 1
            continue
        out.append(re.sub(r"[^\n]", " ", src[i:j]))
        i = j
    return "".join(out)


def test_spans(text: str) -> list[tuple[int, int]]:
    """Each test-only item: to its `;` or the `}` closing its first `{`."""
    spans, at = [], 0
    for m in TEST_CFG.finditer(text):
        if m.start() < at:
            continue
        brace, semi = text.find("{", m.end()), text.find(";", m.end())
        if brace < 0 and semi < 0:
            end = len(text)
        elif brace < 0 or 0 <= semi < brace:
            end = semi + 1
        else:
            end = balanced(text, brace)
        spans.append((m.start(), end))
        at = end
    return spans


def blanked(text: str, spans: list[tuple[int, int]]) -> str:
    out, at = [], 0
    for s, e in spans:
        out += [text[at:s], re.sub(r"[^\n]", " ", text[s:e])]
        at = e
    return "".join(out + [text[at:]])


def production_files(crate: Path) -> set[Path]:
    roots = [crate / "src" / "lib.rs", crate / "src" / "main.rs", *sorted((crate / "src" / "bin").glob("*.rs"))]
    pending = [(r, r.parent) for r in roots if r.is_file()]
    seen: set[Path] = set()
    while pending:
        path, module_dir = pending.pop()
        if path in seen or not path.is_file():
            continue
        seen.add(path)
        original = path.read_text(encoding="utf-8")
        text = without_comments(original)
        text = blanked(text, test_spans(text))
        inline = [(m.end() - 1, balanced(text, m.end() - 1), m.group(1))
                  for m in re.finditer(r"\bmod\s+(\w+)\s*\{", text)]
        for m in MODULE.finditer(text):
            name = m.group(1)
            moved = re.search(r'#\[path\s*=\s*"([^"]+)"\]\s*$', text[max(0, m.start() - 200) : m.start()])
            if moved:
                target = path.parent / moved.group(1)
                pending.append((target, target.parent / target.stem))
                continue
            here = module_dir.joinpath(*[n for s, e, n in inline if s < m.start() < e])
            for child in (here / f"{name}.rs", here / name / "mod.rs"):
                if child.is_file():
                    pending.append((child, here / name))
    return seen


def offences(line: str) -> list[str]:
    found = [f"names the serial emulator-{m.group(1)}" for m in SERIAL.finditer(line)
             if in_range(int(m.group(1))) and int(m.group(1)) % 2 == 0]
    found += [f"dials the address {m.group(0)}" for m in ADDRESS.finditer(line) if in_range(int(m.group(1)))]
    if DIAL.search(line) and not found:
        found += [f"connects with the port {m.group(1)}" for m in NUMBER.finditer(line) if in_range(int(m.group(1)))]
    return found


def test_text(path: Path, crate: Path, production: set[Path]) -> str:
    """The test code of one file, everything else blanked."""
    text = without_comments(path.read_text(encoding="utf-8"))
    if not path.is_relative_to(crate / "src") or path not in production:
        return text
    spans = test_spans(text)
    keep, at = [], 0
    for s, e in spans:
        keep += [re.sub(r"[^\n]", " ", text[at:s]), text[s:e]]
        at = e
    return "".join(keep + [re.sub(r"[^\n]", " ", text[at:])])


def scan(root: Path) -> tuple[list[str], int, int, int]:
    """Offending lines, test files read, tests seen in test code, tests in all of `crates/`."""
    problems, files, seen, total = [], 0, 0, 0
    for crate in sorted(p for p in (root / "crates").iterdir() if (p / "Cargo.toml").is_file()):
        production = production_files(crate)
        read = [p for d in ("src", "tests", "benches") for p in (crate / d).rglob("*.rs")]
        for path in sorted(read):
            text = test_text(path, crate, production)
            if text.strip():
                files += 1
            seen += len(TEST_ATTR.findall(text))
            rel = path.relative_to(root)
            for n, line in enumerate(text.splitlines(), 1):
                problems += [f"{rel}:{n}: {what}: {line.strip()}" for what in offences(line)]
    for path in (root / "crates").rglob("*.rs"):
        if "target" not in path.relative_to(root).parts:
            total += len(TEST_ATTR.findall(without_comments(path.read_text(encoding="utf-8"))))
    return problems, files, seen, total


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", default=REPO)
    root = Path(ap.parse_args().root).resolve()
    problems, files, seen, total = scan(root)
    if seen != total:
        problems.append(f"{total} test attributes under crates/, {seen} of them inside the test code read here — "
                        "a test this scan does not read could name any port")
    if seen == 0:
        problems.append("no test attribute found in the test code read — a scan that read nothing is not clean")
    if problems:
        print(f"a-test-reaches-no-real-emulator-port: FAIL — {files} test files, {seen} tests, {len(problems)} problem(s)")
        for p in problems:
            print(f"  - {p}")
        return 1
    print(f"a-test-reaches-no-real-emulator-port: clean — {files} test files, {seen} of {total} tests read, "
          f"no serial or port in {LOW}..={HIGH}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
