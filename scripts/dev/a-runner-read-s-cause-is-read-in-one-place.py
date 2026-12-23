#!/usr/bin/env python3
"""Whose failure a runner read that failed is comes from one place.

`smix_driver::transport_cause` reads a runner client's error and names
whose failure it is. A read that timed out on every try is the machine's
there; a command that wrote its own `Cause::Smix` over the same error said
the read was smix's, and another said `Cause::Host` over an error the
runner answered with. So every read's error is handed to that one
function, or to a translation built on it, and no handler of a read's
error writes a cause of its own.

Read from the code:
- the reads: each `pub async fn` of `crates/smix-runner-client/src` that
  returns a `RunnerTransportError` and sends a GET (`json_get`,
  `Replay::Safe`, or `.get(`)
- each call of one of those outside the runner client, and in the
  statement around it, each handler of its error: a `map_err(` closure or
  an `Err(..) =>` arm. A handler that names `Cause::<Variant>` is a read
  that sets its own cause.
- outside the runner client and `smix-driver` (where the translation
  lives), each function that takes a `RunnerTransportError` and names
  `Cause::<Variant>`.

    python3 scripts/dev/a-runner-read-s-cause-is-read-in-one-place.py [--root DIR]
"""

from __future__ import annotations

import argparse
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from _rust_production import balanced, strip_comments, without_test_items  # noqa: E402

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
CLIENT = "crates/smix-runner-client/src"
ONE_PLACE = "crates/smix-driver/src/transport_cause.rs"
LITERAL = re.compile(r"\bCause::[A-Z]\w*")
PUB_FN = re.compile(r"pub async fn (\w+)\s*(?:<[^{]*?>)?\s*\(")
GETS = re.compile(r"json_get|Replay::Safe|\.get\(&|\.get\(self\.url")
HANDLER = re.compile(r"\.map_err\(|\bErr\(\s*\w+\s*\)\s*(?:if\b[^=]*)?=>")
TAKES = re.compile(r"\bfn\s+\w+\s*(?:<[^>]*>)?\s*\(")
# where these must be seen, or the scan is reading air
MUST_SEE = ("crates/smix-sdk/src/app/connect.rs", "crates/smix-cli/src/tree_cmd.rs")


def production(path: Path) -> str:
    return without_test_items(strip_comments(path.read_text()))


def sources(root: Path, under: str) -> list[Path]:
    return sorted(p for p in (root / under).glob("**/*.rs") if p.is_file()
                  and "/tests/" not in str(p) and p.name != "tests.rs")


def body_after(src: str, at: int) -> tuple[int, int]:
    """The `{ … }` that follows `at`."""
    brace = src.find("{", at)
    return brace, balanced(src, brace)


def reads(root: Path) -> set[str]:
    found = set()
    for path in sources(root, CLIENT):
        src = production(path)
        for m in PUB_FN.finditer(src):
            sig_end = src.find("{", m.end())
            if "RunnerTransportError" not in src[m.end():sig_end]:
                continue
            start, end = body_after(src, m.end())
            if GETS.search(src[start:end]):
                found.add(m.group(1))
    return found


def statement(src: str, at: int) -> str:
    """From `at` to the `;` ending its statement, or the `}` closing it."""
    depth, i = 0, at
    while i < len(src):
        c = src[i]
        if c in "([{":
            depth += 1
        elif c in ")]}":
            depth -= 1
            if depth < 0:
                break
        elif c == ";" and depth == 0:
            break
        i += 1
    return src[at:i]


def handler(span: str, m: re.Match) -> str:
    if m.group(0).startswith(".map_err"):
        return span[m.start():balanced(span, m.end() - 1)]
    rest = span[m.end():].lstrip()
    if rest.startswith("{"):
        return rest[:balanced(rest, 0)]
    return rest.split("\n", 1)[0]


def line_of(src: str, at: int) -> int:
    return src.count("\n", 0, at) + 1


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", default=REPO)
    root = Path(ap.parse_args().root)
    names = reads(root)
    call = re.compile(r"\.(" + "|".join(sorted(names)) + r")\(") if names else None
    problems, calls, handlers, seen = [], 0, 0, set()
    for path in sources(root, "crates"):
        rel = str(path.relative_to(root))
        if rel.startswith(CLIENT) or rel == ONE_PLACE:
            continue
        src = production(path)
        for m in call.finditer(src) if call else ():
            if re.search(r"fn\s+$", src[max(0, m.start() - 40):m.start() + 1]):
                continue
            calls += 1
            span = statement(src, m.start())
            for h in HANDLER.finditer(span):
                handlers += 1
                seen.add(rel)
                own = LITERAL.search(handler(span, h))
                if own:
                    at = m.start() + h.start()
                    problems.append(f"{rel}:{line_of(src, at)}: a handler of `{m.group(1)}`'s "
                                    f"error sets `{own.group(0)}` itself")
        if rel.startswith("crates/smix-driver/"):
            continue
        for f in TAKES.finditer(src):
            open_at = src.find("{", f.end())
            if open_at < 0 or "RunnerTransportError" not in src[f.end():open_at]:
                continue
            start, end = body_after(src, f.end())
            own = LITERAL.search(src[start:end])
            if own:
                problems.append(f"{rel}:{line_of(src, f.start())}: a function given a runner error "
                                f"sets `{own.group(0)}` itself")
    if len(names) < 5:
        problems.append(f"only {len(names)} runner reads found in {CLIENT} — reading air")
    if handlers == 0:
        problems.append("no handler of a runner read's error was found — reading air")
    for must in MUST_SEE:
        if (root / must).exists() and must not in seen:
            problems.append(f"{must}: no handler of a runner read's error was seen there")
    print(f"a-runner-read-s-cause-is-read-in-one-place: {len(names)} reads, {calls} calls, "
          f"{handlers} handlers of their errors read")
    if problems:
        print(f"a-runner-read-s-cause-is-read-in-one-place: FAIL — {len(problems)}")
        for p in problems:
            print(f"  {p}")
        return 1
    print("a-runner-read-s-cause-is-read-in-one-place: clean")
    return 0


if __name__ == "__main__":
    sys.exit(main())
