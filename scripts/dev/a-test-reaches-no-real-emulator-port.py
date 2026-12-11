#!/usr/bin/env python3
"""No Rust test names a serial or a port a real emulator can hold, or asks the machine's adb server.

An emulator takes a console port and the port after it (for adb) from
5554 to 5683 and is addressed as `emulator-<console port>`; smix reaches
its console by that port directly (the AVD name, `sensor set
acceleration` before a rotation). smix also asks the adb server on
`ANDROID_ADB_SERVER_PORT`, or 5037, which emulators there are, and then
dials each one's console. On a shared machine those emulators can be
another team's, so a test that gets as far as a console, or as the
machine's adb server, speaks to somebody else's device. Tests move a
serial or port up by 1000 (`emulator-6554`, `emulator-6998`), use a
listener they bound themselves, and start smix with
`ANDROID_ADB_SERVER_PORT` naming a port nobody listens on.

Test code is: every `.rs` file under `crates/*/tests/` and
`crates/*/benches/`; every `.rs` file
under `crates/*/src/` that the crate's production modules (reached from
`src/lib.rs`, `src/main.rs`, `src/bin/*.rs` through `mod x;`, test items
left out) do not reach; and every `#[cfg(test)]` / `#[cfg(all(test, …))]`
item inside a production file. Comments are not read; string literals are.

Red, per line of test code:

* `emulator-<N>` with 5554 <= N <= 5682, odd or even;
* an address `127.0.0.1:<N>`, `localhost:<N>`, `0.0.0.0:<N>` or `[::1]:<N>`
  with 5554 <= N <= 5682;
* any other integer literal 5554 <= N <= 5682, unless the file is on the
  allow-list below with the reason it may hold one.

Red, per file of test code that does not name `ANDROID_ADB_SERVER_PORT`:

* it starts a binary of the workspace (`CARGO_BIN_EXE_smix`,
  `CARGO_BIN_EXE_smix-mcp`, `CARGO_BIN_EXE_smix-maestro`; each reaches
  smix-adb) itself, not through the shared helper that sets the variable;
* it clears the environment of a command it starts (`env_clear`), which
  drops the variable the helper set;
* it calls a public function of smix-adb that asks the adb server. That
  list is read from smix-adb's source: every function whose body calls
  `host_query`, or calls a function that does. A call that reaches the
  server through another crate's code is not seen here.

Count: every `#[test]` / `#[tokio::test]` attribute under `crates/` is read
a second time with a plain search over all `.rs` files; the number found
inside test code must equal it, and must not be zero. The derived list of
server-asking functions must not be empty when smix-adb exists. A reader
that missed a file, or read nothing, disagrees instead of passing.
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
SERIAL = re.compile(r"emulator-(\d+)", re.I)
ADDRESS = re.compile(r"(?:127\.0\.0\.1|localhost|0\.0\.0\.0|\[::1\]):(\d+)")
NUMBER = re.compile(r"(?<![\w.-])(\d{4})(?:_?(?:u16|u32|u64|i32|i64|usize))?(?![\w.-])")
FN = re.compile(r"\b(pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+(\w+)\s*(?:<[^>{]*>)?\s*\(")
VARIABLE = "ANDROID_ADB_SERVER_PORT"
# every binary of the workspace: smix, smix-mcp and smix-maestro all reach smix-adb
BINARY = re.compile(r'CARGO_BIN_EXE_(smix[\w-]*)"')
# test files that may hold a number in the range: they are about the range itself
ALLOWED = {
    "crates/smix-adb/src/console_port_tests.rs":
        "the console port candidates are computed over 5554..=5682 and never dialled",
}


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


def offences(line: str, allowed: bool) -> list[str]:
    found = [f"names the serial {m.group(0)}" for m in SERIAL.finditer(line) if in_range(int(m.group(1)))]
    found += [f"dials the address {m.group(0)}" for m in ADDRESS.finditer(line) if in_range(int(m.group(1)))]
    if not found and not allowed:
        found += [f"holds the number {m.group(1)}, a port an emulator can hold" for m in NUMBER.finditer(line)
                  if in_range(int(m.group(1)))]
    return found


def asking_the_server(root: Path) -> set[str]:
    """Public functions of smix-adb whose bodies reach `host_query`."""
    bodies: dict[str, list[str]] = {}
    public: set[str] = set()
    for path in sorted((root / "crates" / "smix-adb" / "src").rglob("*.rs")):
        text = without_comments(path.read_text(encoding="utf-8"))
        for m in FN.finditer(text):
            brace, semi = text.find("{", m.end()), text.find(";", m.end())
            if brace < 0 or 0 <= semi < brace:
                continue
            bodies.setdefault(m.group(2), []).append(text[brace:balanced(text, brace)])
            if m.group(1):
                public.add(m.group(2))
    reach = {name for name, found in bodies.items() if any("host_query(" in b for b in found)}
    while grown := {name for name, found in bodies.items() if name not in reach
                    and any(re.search(rf"\b{r}\s*\(", b) for b in found for r in reach)}:
        reach |= grown
    return reach & public


def unsteered(text: str, asking: set[str]) -> list[str]:
    """Why a file of test code must name the adb server's port, when it does not."""
    if VARIABLE in text:
        return []
    why = [f"starts {m.group(1)} without the helper that sets it" for m in BINARY.finditer(text)][:1]
    why += ["clears the environment of a command"] if "env_clear(" in text else []
    why += [f"calls {name}, which asks the adb server" for name in sorted(asking)
            if re.search(rf"(?:\.|::){name}\s*\(", text)]
    return [f"does not name {VARIABLE}: {w}" for w in why]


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
    asking = asking_the_server(root) if (root / "crates" / "smix-adb" / "src").is_dir() else set()
    if (root / "crates" / "smix-adb" / "src").is_dir() and not asking:
        problems.append("no function of smix-adb found to ask the adb server — the reader of its source read nothing")
    for crate in sorted(p for p in (root / "crates").iterdir() if (p / "Cargo.toml").is_file()):
        production = production_files(crate)
        read = [p for d in ("src", "tests", "benches") for p in (crate / d).rglob("*.rs")]
        for path in sorted(read):
            text = test_text(path, crate, production)
            if text.strip():
                files += 1
            seen += len(TEST_ATTR.findall(text))
            rel = path.relative_to(root)
            problems += [f"{rel}: {why}" for why in unsteered(text, asking)]
            for n, line in enumerate(text.splitlines(), 1):
                problems += [f"{rel}:{n}: {what}: {line.strip()}" for what in offences(line, rel.as_posix() in ALLOWED)]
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
