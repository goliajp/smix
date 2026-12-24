"""The cells of docs/ai-guide/capability-matrix.md, "Verbs by operating
system": what a device's readings are held against. The page is generated
from the platform table the drivers refuse by, so it is that table."""

import os
import re

PAGE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "docs", "ai-guide", "capability-matrix.md")
SECTION = "## Verbs by operating system"


def cells_of_line(line: str) -> list:
    return [c.strip() for c in line.strip().strip("|").split("|")]


def verb_table(path: str = PAGE) -> tuple:
    """({(verb, system): the cell's words}, {(verb, system): why it is refused})"""
    with open(path) as f:
        text = f.read()
    if SECTION not in text:
        raise ValueError(f"{path} has no section {SECTION!r}")
    lines = [x for x in text.split(SECTION, 1)[1].split("\n## ", 1)[0].splitlines() if x.startswith("|")]
    cells, why, head = {}, {}, []
    for line in lines:
        row = cells_of_line(line)
        if row[0] in ("Method", "Refused"):
            head = row
        elif not set(row[0]) <= set("-: "):
            verb = row[0].strip("`")
            if head[0] == "Method":
                cells.update({(verb, system): row[head.index(system)] for system in head[3:]})
            else:
                why.update({(verb, system.strip()): row[2] for system in row[1].split(",")})
    refused = {k for k, v in cells.items() if v.startswith("refused")}
    if not cells or refused != set(why):
        raise ValueError(f"{path}: the cells that refuse and the reasons given do not name the same verbs: {sorted(refused ^ set(why))}")
    return cells, why


def plain(words: str) -> str:
    return re.sub(r"\s+", " ", words.replace("`", "")).strip()
