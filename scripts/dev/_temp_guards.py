"""The forms that give up a `tempfile` guard's removal, or hand an install
the guard's own directory, as far as one line of Rust text shows them.
Read by `a-test-leaves-nothing-in-the-temp-directory.py`."""

from __future__ import annotations

import re

from _rust_production import balanced

OWNED = r"(?:tempfile\s*::\s*)?(?:TempDir|NamedTempFile|TempPath)\b"
# a guard where it is made or named: the crate, a type of it, its maker
MADE = re.compile(rf"\btempfile\s*::|{OWNED}|\btempdir\s*\(")
LEAK = re.compile(r"\bBox\s*::\s*leak\s*\(|\bManuallyDrop\s*::\s*new\s*\(")
UNDROPPED = re.compile(rf"\bManuallyDrop\s*<[^;{{}}]*?{OWNED}")
RENAMED = re.compile(r"\b(TempDir|NamedTempFile|TempPath)\s+as\s+(\w+)")
ENDS_IN_PATH = re.compile(r"\.\s*path\s*\(\s*\)\s*$")


def own_root(argument: str) -> bool:
    """Whether a destination is a `tempfile` directory itself: an
    expression that ends in `.path()`, or one that makes the guard."""
    return bool(ENDS_IN_PATH.search(argument) or MADE.search(argument))


def given_up(src: str) -> list[tuple[int, str]]:
    """(offset, what is wrong) for each form in `src`."""
    out = []
    for m in LEAK.finditer(src):
        if MADE.search(src[m.end() : balanced(src, m.end() - 1)]):
            out.append((m.start(), "gives a `tempfile` value to `Box::leak` or `ManuallyDrop::new`: "
                        "it is then never dropped, and what it made stays. Keep the value for the "
                        "length of the test, or let the tests share one through a `Weak`."))
    for m in UNDROPPED.finditer(src):
        out.append((m.start(), "holds a `tempfile` value in a `ManuallyDrop`, which never drops it, "
                    "so what it made stays. Hold the value itself."))
    for m in RENAMED.finditer(src):
        out.append((m.start(), f"imports `{m.group(1)}` as `{m.group(2)}`. The rule that keeps a "
                    f"`tempfile` value out of a `static` reads the type's own name; import it as "
                    f"`{m.group(1)}`."))
    return out
