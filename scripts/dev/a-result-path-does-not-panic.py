#!/usr/bin/env python3
"""Every place that can panic on a command's way to its result has a reason it cannot.

A panic does not answer: the caller reads no JSON object, no `cause`, only a
dead process. `sim permission` once changed a permission and then panicked
on its own result, with every unit test and gate green.

Scanned: the production code of smix-cli, smix-mcp, smix-capsule,
smix-simctl, smix-lease and smix-sdk — the files reached from `src/lib.rs`,
`src/main.rs` and `src/bin/*.rs` through `mod x;` declarations, with every
item under `#[cfg(test)]` (or `#[cfg(all(test, …))]`) blanked, so the code
after a test module in the middle of a file is read again. `tests/`,
`benches/`, `examples/`, `build.rs` and modules only a test declares are not
read. Comments, string and char literals are blanked before matching.

A place is one of:

* `unreachable!`, `panic!`, `todo!`, `unimplemented!`, `assert!`,
  `assert_eq!`, `assert_ne!` (not `debug_assert*`);
* `.unwrap()` and `.expect(`;
* indexing: `[` straight after a name, `)` or `]` (a full-range `[..]`
  cannot panic and is not a place);
* division and remainder: `/`, `%`, `/=`, `%=`, and the calls `.div(`,
  `.rem(`, `.div_euclid(`, `.rem_euclid(`, `.div_ceil(`. Not a place: a
  divisor that is a nonzero numeric literal, and an operand that is a
  float (`… as f64`, `…_f64()`, a float literal) — neither can panic.

Each place has one line in `a-result-path-does-not-panic.reasons.tsv`:
path, item (`Type::fn` around it), kind, the code line, and the reason it
cannot be reached or cannot panic. The key does not hold a line number, so
moving code does not stale it; an identical code line in the same item
gets ` #2`, ` #3`. Red: a place with no line, a line with no place, and a
line with an empty reason. The number of lines and of places must be equal.

Limits: this is text matching, not type checking. A `/` between two floats
the matcher cannot recognise is listed with the reason "float". A division
inside a function of a crate not scanned here (a dependency, or a crate
outside the six) is not seen at its call site; a division inside a helper
function of a scanned crate is seen once, in the helper.
"""

from __future__ import annotations

import argparse
import os
import re
import sys
from collections import Counter
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from _rust_production import balanced  # noqa: E402

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
CRATES = ("smix-cli", "smix-mcp", "smix-capsule", "smix-simctl", "smix-lease", "smix-sdk")
LIST = "scripts/dev/a-result-path-does-not-panic.reasons.tsv"
TEST_CFG = re.compile(r"#\[cfg\((?:test|all\([^()]*\btest\b[^()]*\))\)\]")
MODULE = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;", re.M)
MACRO = re.compile(r"\b(unreachable|panic|todo|unimplemented|assert|assert_eq|assert_ne)!")
UNWRAP = re.compile(r"\.unwrap\(\s*\)")
EXPECT = re.compile(r"\.expect\(")
INDEX = re.compile(r"(?<=[\w)\]?])\[")
DIV_CALL = re.compile(r"\.(div|rem|div_euclid|rem_euclid|div_ceil)\(")
DIV_OP = re.compile(r"(?<![/*])[/%](?![/*])")
NONZERO_LITERAL = re.compile(r"=?\s*(\d[\d_]*(?:\.\d+)?(?:e\d+)?)(?:[iuf](?:8|16|32|64|128|size))?\b(?!\s*\.)")
FLOAT_RIGHT = re.compile(r"=?\s*(?:\d[\d_]*\.\d|[\w.()]+\s+as\s+f(?:32|64)\b|[\w.]+_f(?:32|64)\(\))")
FLOAT_LEFT = re.compile(r"(?:as\s+f(?:32|64)|_f(?:32|64)\(\)|\d\.\d+(?:f(?:32|64))?)\)?\s*$")


def blank(src: str) -> str:
    """`src` with comments, strings and char literals turned into spaces, newlines kept."""
    out, i, n = [], 0, len(src)

    def gap(j: int) -> None:
        out.append(re.sub(r"[^\n]", " ", src[i:j]))

    while i < n:
        c = src[i]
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
        elif c == '"' or (c == "b" and src.startswith('b"', i) and not (src[i - 1].isalnum() or src[i - 1] == "_")):
            j = i + (2 if c == "b" else 1)
            while j < n and src[j] != '"':
                j += 2 if src[j] == "\\" else 1
            j += 1
        elif c == "'" and (m := re.compile(r"'(?:\\(?:u\{[0-9a-fA-F]+\}|x[0-9a-fA-F]{2}|.)|[^\\'\n])'").match(src, i)):
            j = m.end()
        else:
            out.append(c)
            i += 1
            continue
        gap(j)
        i = j
    return "".join(out)


def without_tests(src: str) -> str:
    """Blank each test-only item: to its `;` or the `}` closing its first `{`."""
    out, at = [], 0
    for m in TEST_CFG.finditer(src):
        if m.start() < at:
            continue
        brace, semi = src.find("{", m.end()), src.find(";", m.end())
        if brace < 0 and semi < 0:
            end = len(src)
        elif brace < 0 or 0 <= semi < brace:
            end = semi + 1
        else:
            end = balanced(src, brace)
        out += [src[at : m.start()], re.sub(r"[^\n]", " ", src[m.start() : end])]
        at = end
    return "".join(out + [src[at:]])


def production_files(crate: Path) -> dict[Path, str]:
    """Each production file of `crate`, as cleaned text."""
    roots = [crate / "src" / "lib.rs", crate / "src" / "main.rs", *sorted((crate / "src" / "bin").glob("*.rs"))]
    pending = [(r, r.parent) for r in roots if r.is_file()]
    seen: dict[Path, str] = {}
    while pending:
        path, module_dir = pending.pop()
        if path in seen:
            continue
        original = path.read_text(encoding="utf-8")
        text = seen[path] = without_tests(blank(original))
        inline = [(m.end() - 1, balanced(text, m.end() - 1), m.group(1))
                  for m in re.finditer(r"\bmod\s+(\w+)\s*\{", text)]
        for m in MODULE.finditer(text):
            name = m.group(1)
            moved = re.search(r'#\[path\s*=\s*"([^"]+)"\]\s*$', original[max(0, m.start() - 200) : m.start()])
            if moved:
                target = path.parent / moved.group(1)
                pending.append((target, target.parent / target.stem))
                continue
            here = module_dir.joinpath(*[n for s, e, n in inline if s < m.start() < e])
            for child in (here / f"{name}.rs", here / name / "mod.rs"):
                if child.is_file():
                    pending.append((child, here / name))
    return seen


def body_start(text: str, at: int) -> int:
    """The `{` opening a fn's body, or -1 for a declaration: the first `{`
    or `;` outside the signature's brackets (`[u8; 4]` is no end)."""
    depth = 0
    for i in range(at, len(text)):
        c = text[i]
        if c in "([":
            depth += 1
        elif c in ")]":
            depth -= 1
        elif depth == 0 and c == "{":
            return i
        elif depth == 0 and c == ";":
            return -1
    return -1


def items(text: str) -> list[tuple[int, int, str]]:
    """(start, end, name) of each fn body, `Type::fn` inside an impl."""
    impls = []
    for m in re.finditer(r"\bimpl\b([^{;]*)\{", text):
        head = re.sub(r"<[^<>]*(?:<[^<>]*>[^<>]*)*>", "", m.group(1))
        head = head.split(" for ", 1)[-1]
        name = re.search(r"\w+", head.replace("dyn ", ""))
        impls.append((m.end() - 1, balanced(text, m.end() - 1), name.group(0) if name else "impl"))
    out = []
    for m in re.finditer(r"\bfn\s+(\w+)", text):
        brace = body_start(text, m.end())
        if brace < 0:
            continue
        owner = [n for s, e, n in impls if s < m.start() < e]
        out.append((brace, balanced(text, brace), "::".join(owner[-1:] + [m.group(1)])))
    return out


def places_in(text: str) -> list[tuple[int, str]]:
    found = [(m.start(), m.group(1) + "!") for m in MACRO.finditer(text)]
    found += [(m.start(), "unwrap") for m in UNWRAP.finditer(text)]
    found += [(m.start(), "expect") for m in EXPECT.finditer(text)]
    found += [(m.start(), "index") for m in INDEX.finditer(text) if not text.startswith("[..]", m.start())]
    found += [(m.start(), "division") for m in DIV_CALL.finditer(text)]
    for m in DIV_OP.finditer(text):
        right, left = text[m.end() : m.end() + 80], text[max(0, m.start() - 80) : m.start()]
        lit = NONZERO_LITERAL.match(right)
        if lit and float(lit.group(1).replace("_", "")) != 0:
            continue
        if FLOAT_RIGHT.match(right) or FLOAT_LEFT.search(left):
            continue
        found.append((m.start(), "division"))
    return sorted(found)


def scan(root: Path) -> tuple[list[tuple[tuple[str, str, str, str], int]], list[str], int]:
    """Each place as (key, line number), problems with the tree itself, files read."""
    places, problems, files = [], [], 0
    for name in CRATES:
        crate = root / "crates" / name
        read = production_files(crate)
        if not read:
            problems.append(f"crates/{name}: no production file found — a scan that read nothing is not clean")
        files += len(read)
        for path, text in sorted(read.items()):
            rel = str(path.relative_to(root))
            original = path.read_text(encoding="utf-8").splitlines()
            spans = items(text)
            seen: Counter = Counter()
            for at, kind in places_in(text):
                line = text.count("\n", 0, at)
                inside = [(e - s, n) for s, e, n in spans if s < at < e]
                item = min(inside)[1] if inside else "<top>"
                code = " ".join(original[line].split())
                seen[(item, kind, code)] += 1
                nth = seen[(item, kind, code)]
                places.append(((rel, item, kind, code + (f" #{nth}" if nth > 1 else "")), line + 1))
    return places, problems, files


def read_list(path: Path) -> tuple[Counter, list[str]]:
    listed, problems = Counter(), []
    if not path.is_file():
        return listed, [f"{path.name} is missing"]
    for n, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        if not line.strip() or line.startswith("#"):
            continue
        cols = line.split("\t")
        if len(cols) != 5 or not cols[4].strip():
            problems.append(f"{LIST}:{n}: want path, item, kind, code and a reason, tab-separated: {line}")
            continue
        listed[tuple(cols[:4])] += 1
    return listed, problems


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", default=REPO)
    root = Path(ap.parse_args().root).resolve()
    places, problems, files = scan(root)
    listed, list_problems = read_list(root / LIST)
    problems += list_problems
    found = Counter(key for key, _ in places)
    for key, line in places:
        if found[key] > listed[key]:
            problems.append(f"no reason for this place: {key[0]}:{line}: {key[1]} | {key[2]} | {key[3]}")
    for key, count in sorted(listed.items()):
        for _ in range(count - found[key]):
            problems.append(f"a reason for a place that is not there (stale): {' | '.join(key)}")
    lines = sum(listed.values())
    if problems:
        print(f"a-result-path-does-not-panic: FAIL — {len(places)} places, {lines} reasons, {len(problems)} problem(s)")
        for p in problems:
            print(f"  - {p}")
        return 1
    print(f"a-result-path-does-not-panic: clean — {files} files, {len(places)} places, {lines} reasons, one each")
    return 0


if __name__ == "__main__":
    sys.exit(main())
