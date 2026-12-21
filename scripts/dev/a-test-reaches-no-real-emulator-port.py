#!/usr/bin/env python3
"""No Rust test names a serial or a port a real emulator can hold, or asks the machine's adb server.

An emulator takes a console port and the port after it (for adb) from
5554 to 5683 (console 5682, adb 5683) and is addressed as `emulator-<console port>`; smix reaches
its console by that port directly (the AVD name, `sensor set
acceleration` before a rotation). smix also asks the adb server on
`ANDROID_ADB_SERVER_PORT`, or 5037, which emulators there are, and then
dials each one's console. On a shared machine those emulators can be
another team's, so a test that gets as far as a console, or as the
machine's adb server, speaks to somebody else's device. Tests move a
serial or port up by 1000 (`emulator-6554`, `emulator-6998`), use a
listener they bound themselves, and start smix with
`ANDROID_ADB_SERVER_PORT` naming a port nobody listens on. A refused
server port alone is not enough: smix then runs the machine's `adb`
client (`$ANDROID_HOME`, `$ANDROID_SDK_ROOT`, the SDK under `$HOME`,
`PATH`, in that order), which starts a new server on that port, and the
new server finds the real emulators. So `ANDROID_HOME` names an SDK whose
`platform-tools/adb` is a stand-in the test wrote.

Test code is: every `.rs` file under `crates/*/tests/` and
`crates/*/benches/`; every `.rs` file
under `crates/*/src/` that the crate's production modules (reached from
`src/lib.rs`, `src/main.rs`, `src/bin/*.rs` through `mod x;`, test items
left out) do not reach; and every `#[cfg(test)]` / `#[cfg(all(test, …))]`
item inside a production file. Comments are not read; string literals are.

Red, per line of test code:

* `emulator-<N>` with 5554 <= N <= 5683, any case;
* an address `127.0.0.1:<N>`, `localhost:<N>`, `0.0.0.0:<N>` or `[::1]:<N>`
  with 5554 <= N <= 5683;
* any other integer literal 5554 <= N <= 5683 (a range bound `5554..5600`
  included). A file on the allow-list below, with the reason it may hold
  such a number, is spared this one rule only, and only on a line that
  does not also name `connect`, `TcpStream` or `SocketAddr`.

Red, per file of test code, unless it names `ANDROID_ADB_SERVER_PORT` and
`ANDROID_HOME` each at least as many times as it does the first two of
these (so every start sets both, or goes through the shared helper that
does), and each at least once when it does the third:

* it starts a binary of the workspace (`CARGO_BIN_EXE_smix`,
  `CARGO_BIN_EXE_smix-mcp`, `CARGO_BIN_EXE_smix-maestro`; each reaches
  smix-adb) itself, not through the shared helper;
* it clears the environment of a command it starts (`env_clear`), which
  drops what the helper set;
* it calls a public function of smix-adb that asks the adb server or runs
  the adb client. That list is read from smix-adb's source: every function
  whose body calls `host_query`, `std_command`, `device_command`, or starts
  `adb_path()`'s binary, or calls a function that does; a string literal
  that spells a call is not one. A call that reaches adb through another
  crate's code is not seen here;
* it calls `adb_path()` itself, to run the adb smix resolves.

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
LOW, HIGH = 5554, 5683
TEST_CFG = re.compile(r"#\[cfg\((?:test|all\([^()]*\btest\b[^()]*\))\)\]")
MODULE = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;", re.M)
TEST_ATTR = re.compile(r"^\s*#\[(?:tokio::)?test\b", re.M)
SERIAL = re.compile(r"emulator-(\d+)", re.I)
ADDRESS = re.compile(r"(?:127\.0\.0\.1|localhost|0\.0\.0\.0|\[::1\]):(\d+)")
# a range bound `5554..5600` counts on either side of the `..`; a version or decimal does not
NUMBER = re.compile(r"(?<![\w-])(?<!(?<!\.)\.)(\d{4})(?:_?(?:u16|u32|u64|i32|i64|usize))?(?![\w-]|\.(?!\.))")
DIALS = re.compile(r"\b(?:connect|TcpStream|SocketAddr)")
IMPL = re.compile(r"\bimpl\b(?:<[^>{]*>)?\s*(?:[\w:<>, ]+\s+for\s+)?(\w+)[^{;]*\{")
FN = re.compile(r"\b(pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+(\w+)\s*(?:<[^>{]*>)?\s*\(")
VARIABLES = ("ANDROID_ADB_SERVER_PORT", "ANDROID_HOME")
# a body that asks the server, or runs the adb client, which starts one where the server is missing
SEEDS = re.compile(r"\b(?:host_query|std_command|device_command)\s*\(|Command::new\(&(?:crate::)?adb_path\b|adb_path\(\)\.0")
# a test that runs the adb smix resolves itself, as `Command::new(&smix_adb::adb_path().0)`
RESOLVED = re.compile(r"\badb_path\s*\(\s*\)")
# every binary of the workspace: smix, smix-mcp and smix-maestro all reach smix-adb
BINARY = re.compile(r'CARGO_BIN_EXE_(smix[\w-]*)"')
# test files that may hold a number in the range: they are about the range itself
ALLOWED = {
    "crates/smix-adb/src/console_port_tests.rs":
        "the console port candidates are computed over 5554..=5682 and never dialled",
}


def in_range(n: int) -> bool:
    return LOW <= n <= HIGH


def without_comments(src: str, *, keep_literals: bool = True) -> str:
    """Replace comments and optionally literals with spaces, keeping newlines."""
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
            if keep_literals:
                out.append(src[i:j])
                i = j
                continue
        elif src[i] == '"':
            j = i + 1
            while j < n and src[j] != '"':
                j += 2 if src[j] == "\\" else 1
            j += 1
            if keep_literals:
                out.append(src[i:j])
                i = j
                continue
        elif src[i] == "'" and (m := re.compile(r"'(?:\\(?:u\{[0-9a-fA-F]+\}|x[0-9a-fA-F]{2}|.)|[^\\'\n])'").match(src, i)):
            j = m.end()
            if keep_literals:
                out.append(src[i:j])
                i = j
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
    if not found and (not allowed or DIALS.search(line)):
        found += [f"holds the number {m.group(1)}, a port an emulator can hold" for m in NUMBER.finditer(line)
                  if in_range(int(m.group(1)))]
    return found


def calling(name: str, owner: str | None, module: str, inside: bool) -> str:
    """The pattern a call to one function of smix-adb is found by, from outside it: `.name(` in a
    text that also names the method's type, `module::name(` or `smix_adb::name(` for a free
    function, or a bare `name(` after a `use smix_adb…` that names it. `inside` smix-adb a
    `crate::` or `super::` path counts too, and so does a bare `name(`. So a `Vec::push`, `fs::read` or `procinfo::list` is not taken
    for one."""
    if owner:
        return rf"\b{owner}\b[\s\S]*\.{name}\s*\(|\.{name}\s*\([\s\S]*\b{owner}\b|\b{owner}::{name}\s*\("
    if inside:
        return rf"\b(?:{module}|smix_adb|crate|super)::{name}\s*\(|(?<![.\w:]){name}\s*\("
    return (rf"\b(?:{module}|smix_adb)::{name}\s*\("
            rf"|\buse\s+smix_adb\b[^;]*\b{name}\b[^;]*;[\s\S]*(?<![.\w:]){name}\s*\(")


def seeded(body: str, built_with_binary: bool) -> bool:
    """Whether a body asks the server or runs the adb client itself. A body that runs
    `adb_path()` only as the fallback of `self.binary` runs the client's own binary instead when
    the client was built `with_binary`."""
    if not built_with_binary or "self.binary" not in body:
        return bool(SEEDS.search(body))
    return bool(SEEDS.search(re.sub(r"(?:crate::)?adb_path\(\)\.0", "", body)))


def asking_the_server(root: Path, built_with_binary: bool = False) -> dict[str, tuple[str, str]]:
    """Public functions of smix-adb whose bodies reach the adb server or the adb client, each with
    the patterns a call to it is found by from outside smix-adb and inside it (see `calling`).
    `built_with_binary`: as reached from an `AdbClient::with_binary`, see `seeded`."""
    found: list[tuple[str, tuple[str, str], str, bool]] = []  # name, patterns, body, public
    src = root / "crates" / "smix-adb" / "src"
    for path in sorted(src.rglob("*.rs")):
        text = without_comments(path.read_text(encoding="utf-8"), keep_literals=False)
        module = path.parent.name if path.name == "mod.rs" else path.stem
        impls = [(im.end() - 1, balanced(text, im.end() - 1), im.group(1)) for im in IMPL.finditer(text)]
        for m in FN.finditer(text):
            brace, semi = text.find("{", m.end()), text.find(";", m.end())
            if brace < 0 or 0 <= semi < brace:
                continue
            owner = next((t for b, e, t in impls if b < m.start() < e), None)
            method = re.match(r"\s*&?\s*(?:'\w+\s+)?(?:mut\s+)?self\b", text[m.end():])
            body = text[brace:balanced(text, brace)]
            # inside its own impl a method is reached as `self.name(` or `Self::name(`
            body = f"{owner} {body}" if owner else body
            patterns = tuple(calling(m.group(2), owner, module, inside) for inside in (False, True))
            found.append((m.group(2), patterns, body, bool(m.group(1))))
    reach = {i for i, (_, _, body, _) in enumerate(found) if seeded(body, built_with_binary)}
    while grown := {i for i, (_, _, body, _) in enumerate(found) if i not in reach
                    and any(re.search(found[r][1][1], body) for r in reach)}:
        reach |= grown
    asking: dict[str, tuple[str, str]] = {}
    for i in sorted(reach):
        name, patterns, _, public = found[i]
        if public:
            asking[name] = tuple(f"{a}|{p}" for a, p in zip(asking[name], patterns)) if name in asking else patterns
    return asking


def unsteered(text: str, asking: tuple[dict[str, tuple[str, str]], dict[str, tuple[str, str]]],
              inside: bool) -> list[str]:
    """Why a file of test code must name the adb server's port and a stand-in SDK, when it does not.
    `asking` is read as from a client built `with_binary` when every client the file builds is."""
    code = without_comments(text, keep_literals=False)
    started = [f"starts {m.group(1)}" for m in BINARY.finditer(text)]
    started += ["clears the environment of a command"] * code.count("env_clear(")
    every_with_binary = "AdbClient::with_binary(" in code and not re.search(r"AdbClient::(?!with_binary\b)\w+\(", code)
    # a function the test defines itself shadows the one of smix-adb with its name
    calls = [name for name, found in asking[every_with_binary].items()
             if re.search(found[inside], code) and not re.search(rf"\bfn\s+{name}\b", code)]
    calls += ["adb_path"] * bool(RESOLVED.search(code))
    out = []
    for variable in VARIABLES:
        named = text.count(variable)
        if named < len(started):
            out.append(f"names {variable} {named} time(s) for {len(started)} start(s) without the helper "
                       f"({', '.join(sorted(set(started)))})")
        if calls and not named:
            out += [f"does not name {variable}: calls {name}, which reaches adb" for name in calls]
    return out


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
    has_adb = (root / "crates" / "smix-adb" / "src").is_dir()
    asking = (asking_the_server(root), asking_the_server(root, True)) if has_adb else ({}, {})
    if has_adb and not asking[0]:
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
            problems += [f"{rel}: {why}" for why in unsteered(text, asking, crate.name == "smix-adb")]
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
