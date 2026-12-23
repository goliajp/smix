#!/usr/bin/env python3
"""A wait that polls ends by when its last look began, not by the clock now.

Checking the clock before a look skips the look that would have seen the
change; checking it after lets a look that began in time and came back
late end the wait on a state that had already changed. On a loaded device
one look has taken seconds, and both spellings failed waits whose subject
had arrived. The wait is over only once a look that began after the
deadline still says "not yet" — `smix_adb::wait::Deadline` in synchronous
code, `smix_driver::poll::Budget` in the driver, a `began` taken before the
look where neither is in reach.

So no Rust source compares the current time with a deadline. The language
SDKs may ask in one place, as the first statement of the loop, bound to a
name: `val last = deadline.hasPassedNow()` in Kotlin, the same in TypeScript,
and in Swift the mark `let began = budget.look()` that `spent(by:)` takes.
"""

from __future__ import annotations

from bisect import bisect_right
import os
import re
import sys

ROOT = os.environ.get("SMIX_GATE_ROOT") or os.path.dirname(
    os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
)

DEADLINE = r"\b\w*[dD]eadline\b"


def now_vs_deadline(now: str) -> str:
    at = rf"(?:\*\s*)*{DEADLINE}"
    op = r"\s*[<>]=?\s*"
    return rf"{now}{op}{at}|{at}{op}{now}"


# language: (where its sources are, their suffix, what asks the clock about a deadline)
SOURCES = {
    "Rust": ("crates", ".rs", re.compile(now_vs_deadline(r"(?:std::time::|tokio::time::)?Instant::now\(\)"))),
    "Kotlin": (
        "android-runner/sdk/src/main",
        ".kt",
        re.compile(
            rf"{DEADLINE}\.(?:hasPassedNow|hasNotPassedNow|elapsedNow)\(\)|"
            + now_vs_deadline(r"(?:[\w.]+\.markNow|System\.\w+|SystemClock\.\w+)\(\)")
        ),
    ),
    "TypeScript": ("npm/smix-rn/src", ".ts", re.compile(now_vs_deadline(r"(?:Date|performance)\.now\(\)"))),
    "Swift": (
        "swift-bridge/Sources/SmixSDK",
        ".swift",
        re.compile(
            r"\b\w+\.look\(\)|\.spent\(by:\s*(?:Date\(\)|Date\.now|\.now)|"
            + now_vs_deadline(r"(?:Date\(\)|(?:Date|ContinuousClock|SuspendingClock)\.now)")
        ),
    ),
}

# the one place the SDKs may ask: a name bound by the loop's first statement
LOOP_BIND = r"\bwhile (?:\(true\)|true) \{\s*(?:val|const|let) \w+\s*"
BIND_VALUE = r"=\s*(?:!\s*)?(?:\(\s*)*"
NON_CODE = re.compile(
    r'//[^\n]*|/\*|\*/|\b(?:br?|r)(?P<hashes>\#*)"(?s:.*?)"(?P=hashes)'
    r'|"""(?s:.*?)"""|"(?:[^"\\]|\\.)*"|\x27(?:[^\x27\\\n]|\\.)*\x27'
    r'|`(?:[^`\\]|\\.)*`'
)
BLOCK_MARK = re.compile(r"/\*|\*/")
TS_NON_CODE = re.compile(NON_CODE.pattern + r"|/")
TS_REGEX_START = re.compile(r"(?<![\w$.])return$|(?:=>|[=([{,:?;])$")
TS_REGEX = re.compile(r"/(?:\\[^\n]|\[(?:\\[^\n]|[^\]\\\n])*\]|[^/\[\\\n])+/[a-zA-Z]*")


def code_only(source: str, language: str) -> str:
    """Mask comments and literals at their real boundaries, keeping offsets."""
    is_typescript = language == "TypeScript"
    tokens = TS_NON_CODE if is_typescript else NON_CODE
    parts = []
    end = 0
    preceding = ""
    while (token := tokens.search(source, end)) is not None:
        start = token.start()
        gap = source[end:start]
        parts.append(gap)
        preceding = gap.rstrip() or preceding
        end = token.end()
        if token[0] == "/":
            literal = TS_REGEX.match(source, start) if (
                not preceding or TS_REGEX_START.search(preceding)
            ) else None
            if literal is None:
                parts.append("/")
                preceding = "/"
                continue
            end = literal.end()
        if token[0] == "/*":
            depth = 1
            for mark in BLOCK_MARK.finditer(source, end):
                if mark[0] == "*/":
                    depth -= 1
                elif not is_typescript:
                    depth += 1
                if depth == 0:
                    end = mark.end()
                    break
            else:
                end = len(source)
        # a literal still occupies an expression's place
        marker = " " if token[0].startswith(("//", "/*")) else "@"
        parts.append(re.sub(r"[^\n]", marker, source[start:end]))
        if marker == "@":
            preceding = marker
    return "".join([*parts, source[end:]])


def asks_too_late(path: str, asks: re.Pattern[str], language: str) -> list[tuple[int, str]]:
    with open(path, encoding="utf-8") as fh:
        source = fh.read()
    code = code_only(source, language)
    allowed = set()
    if language != "Rust":
        annotation = r"(?::\s*boolean\s*)?" if language == "TypeScript" else ""
        binds = re.compile(LOOP_BIND + annotation + BIND_VALUE + rf"(?P<ask>{asks.pattern})")
        allowed = {m.start("ask") for m in binds.finditer(code)}

    lines = source.splitlines()
    breaks = [m.start() for m in re.finditer("\n", source)]
    found = []
    for m in asks.finditer(code):
        if m.start() not in allowed:
            i = bisect_right(breaks, m.start())
            found.append((i + 1, lines[i].strip()))
    return found


def main() -> int:
    read = dict.fromkeys(SOURCES, 0)
    problems = []
    for language, (where, suffix, asks) in SOURCES.items():
        for base, dirs, files in os.walk(os.path.join(ROOT, where)):
            dirs[:] = [d for d in dirs if d not in ("target", "__tests__")]
            for name in files:
                if not name.endswith(suffix):
                    continue
                path = os.path.join(base, name)
                read[language] += 1
                rel = os.path.relpath(path, ROOT)
                for n, line in asks_too_late(path, asks, language):
                    problems.append(f"{rel}:{n}: {line} — asks the clock about the deadline; judge by when the look began")
    for language, count in read.items():
        if count == 0:
            where = SOURCES[language][0]
            problems.append(
                f"no {language} source under {where} — this read nothing, which is not the same as finding nothing"
            )
    if problems:
        print("a-wait-ends-by-when-it-looked: FAIL")
        for p in problems:
            print(f"  - {p}")
        return 1
    counts = ", ".join(f"{count} {language}" for language, count in read.items())
    print(f"a-wait-ends-by-when-it-looked: clean — {counts} files, none asks the clock about a deadline after a look")
    return 0


if __name__ == "__main__":
    sys.exit(main())
