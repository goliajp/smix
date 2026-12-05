#!/usr/bin/env python3
"""Read a named view from the flat Swift source set compiled into the demo app."""

import argparse
import re
from pathlib import Path

from _runner_sources import blank, closing_brace


def view(directory, name):
    declaration = re.compile(rf"^struct\s+{re.escape(name)}\s*:\s*View\s*\{{", re.M)
    matches = []
    for path in sorted(directory.glob("*.swift")):
        source = path.read_text(encoding="utf-8")
        code = blank(source, ".swift")
        for match in declaration.finditer(code):
            end = closing_brace(code, match.end() - 1) + 1
            matches.append((source[match.start():end], code[match.start():end]))
    if len(matches) != 1:
        raise ValueError(f"expected one {name} declaration in {directory}, found {len(matches)}")
    return matches[0]


def first_text(source, code):
    for call in re.finditer(r"\bText\(", code):
        literal = re.match(r'"([^"\\]+)"\)', source[call.end():])
        if literal:
            return literal[1]
    raise ValueError("view contains no static Text literal")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("name")
    parser.add_argument("--first-text", action="store_true")
    args = parser.parse_args()
    try:
        source, code = view(args.directory, args.name)
        print(first_text(source, code) if args.first_text else source)
    except (ValueError, OSError) as error:
        parser.exit(1, f"{error}\n")
