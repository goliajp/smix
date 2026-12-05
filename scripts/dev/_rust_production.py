"""Rust production code as the gates read it: comments out, `#[cfg(test)]` items blanked.

Three gates used to cut each file at its first `#[cfg(test)]`, so a file that
declares `#[cfg(test)] mod tests;` near its top was read as ending there.
Blanking each test item instead keeps every production line, at its own line
number.
"""

from __future__ import annotations

import re
from pathlib import Path


def strip_comments(src: str) -> str:
    src = re.sub(r"/\*.*?\*/", lambda m: re.sub(r"[^\n]", " ", m.group(0)), src, flags=re.S)
    return re.sub(r"//[^\n]*", "", src)


def balanced(src: str, open_at: int) -> int:
    """Index just past the `)` closing the `(` at `open_at`."""
    depth, i, sq, dq = 0, open_at, False, False
    while i < len(src):
        c = src[i]
        if dq:
            if c == "\\":
                i += 2
                continue
            if c == '"':
                dq = False
        elif c == '"':
            dq = True
        elif c in "([{":
            depth += 1
        elif c in ")]}":
            depth -= 1
            if depth == 0:
                return i + 1
        i += 1
    return i


def without_test_items(src: str) -> str:
    """`src` with every `#[cfg(test)]` item blanked, line numbers kept.

    The item runs to its `;` or to the `}` closing its first `{`, whichever
    comes first; production code after it is still read.
    """
    out, at = [], 0
    for m in re.finditer(r"#\[cfg\(test\)\]", src):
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

def declaration_source(entry, declaration):
    """Original source from the unique matching declaration in a crate's modules."""
    entry = Path(entry)
    pending = [(entry, entry.parent)]
    matches = []
    while pending:
        path, module_dir = pending.pop()
        source = path.read_text(encoding="utf-8")
        original = source.splitlines(keepends=True)
        production = without_test_items(strip_comments(source)).splitlines()
        for index, line in enumerate(production):
            if re.match(declaration, line.lstrip()):
                matches.append((path, index, original))
            module = re.fullmatch(r"(?:pub(?:\([^)]*\))? )?mod (\w+);\s*", line)
            if module:
                name = module[1]
                for child in (module_dir / (name + ".rs"), module_dir / name / "mod.rs"):
                    if child.is_file():
                        pending.append((child, module_dir / name))
    if len(matches) != 1:
        places = ", ".join(f"{p}:{i + 1}" for p, i, _ in matches)
        raise ValueError(f"{entry}: expected one {declaration}, found {len(matches)} ({places})")
    _, index, original = matches[0]
    return "".join(original[index:])
