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

import os
import re
import sys

ROOT = os.environ.get("SMIX_GATE_ROOT") or os.path.dirname(
    os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
)

DEADLINE = r"\b\w*[dD]eadline\b"


def now_vs_deadline(now: str) -> str:
    return rf"{now}\s*(?:<=?|>=?)\s*{DEADLINE}|{DEADLINE}\s*(?:<=?|>=?)\s*{now}"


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
LOOP_OPENS = re.compile(r"\bwhile (?:\(true\)|true) \{$")
BOUND = re.compile(r"^(?:val|const|let) \w+ = ")
# a block comment's lines; a Rust line that opens with a dereference is not one
COMMENT = re.compile(r"^(?:\*(?:$|[\s/])|/\*(?:(?!\*/).)*(?:\*/)?$)")


def asks_too_late(path: str, asks: re.Pattern[str], may_bind: bool) -> list[tuple[int, str]]:
    found = []
    before = ""
    with open(path, encoding="utf-8") as fh:
        for n, line in enumerate(fh, 1):
            code = line.split("//", 1)[0].strip()
            if not code or COMMENT.match(code):
                continue
            if asks.search(code) and not (may_bind and LOOP_OPENS.search(before) and BOUND.match(code)):
                found.append((n, line.strip()))
            before = code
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
                for n, line in asks_too_late(path, asks, language != "Rust"):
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
