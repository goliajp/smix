#!/usr/bin/env python3
"""The reference lists the keys the parser reads, and no others.

`docs/ai-guide/02-yaml-reference.md` ends with tables of every key a flow
file takes: the header's, a selector's, each verb's value forms and keys,
and the keys refused by name. The parser holds the same table as data and
prints it from a test. A key the page lists and the parser refuses fails a
reader's flow; a key the parser reads and the page omits is one nobody can
find. So the two are compared cell by cell, in both directions.

  verb-keys-match-the-reference.py                 ask cargo for the parser's table
  verb-keys-match-the-reference.py --table FILE    read it from FILE (`KEYS …` lines)
  verb-keys-match-the-reference.py --doc FILE      compare another page

exit 0 the tables agree · 1 they differ, or either is empty
"""

import argparse
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
DOC = os.path.join(ROOT, "docs", "ai-guide", "02-yaml-reference.md")
SECTION = "## Every key a flow file takes"
PRINT = [
    "cargo", "test", "--locked", "-p", "smix-adapter-maestro", "--test", "it", "--",
    "--nocapture", "--exact", "every_key_is_read_or_refused::print_the_table",
]
KINDS = ("takes", "key", "refused")
FORMS = ("nothing", "scalar", "list", "mapping", "selector", "open")
# the page's word for where a refused key is refused -> the parser's group
PLACES = {"header": "HEADER", "selector": "SELECTOR", "any step": "STEP"}


def empty():
    return {kind: set() for kind in KINDS}


def parser_table(lines):
    """`KEYS <group> | <kind> <name>… | …` lines -> {group: {kind: names}}."""
    table = {}
    for line in lines:
        if not line.startswith("KEYS "):
            continue
        group, *parts = [p.strip() for p in line[len("KEYS "):].split("|")]
        cells = table.setdefault(group, empty())
        for part in parts:
            kind, *names = part.split()
            if kind not in KINDS:
                raise SystemExit(f"verb-keys: the parser printed a part this scan does not know: {part!r}")
            cells[kind].update(names)
    return table


def ask_cargo():
    run = subprocess.run(PRINT, cwd=ROOT, capture_output=True, text=True)
    if run.returncode != 0:
        sys.stderr.write(run.stdout[-3000:] + run.stderr[-3000:])
        raise SystemExit("verb-keys: the test that prints the parser's table did not pass")
    return run.stdout.splitlines()


def ticked(cell):
    return re.findall(r"`([^`]+)`", cell)


def rows(block):
    """The body rows of the first table in `block`, each a list of cells."""
    out = []
    for line in block.splitlines():
        if not line.startswith("|") or re.match(r"^\|[\s:|-]+\|$", line):
            continue
        out.append([c.strip() for c in line.strip().strip("|").split("|")])
    return out[1:]


def doc_table(text):
    """The page's tables -> {group: {kind: names}}, and what could not be read."""
    problems = []
    if SECTION not in text:
        return {}, [f"the page has no `{SECTION}` section"]
    section = text.split(SECTION, 1)[1]
    section = re.split(r"(?m)^## ", section, maxsplit=1)[0]
    parts = {}
    for chunk in re.split(r"(?m)^### ", section)[1:]:
        title, _, body = chunk.partition("\n")
        parts[title.strip()] = body
    table = {}

    def part(title):
        if title not in parts:
            problems.append(f"the section has no `### {title}` table")
            return []
        return rows(parts[title])

    for row in part("Header"):
        table.setdefault("HEADER", empty())["key"].update(ticked(row[0]))
    for row in part("Selector"):
        table.setdefault("SELECTOR", empty())["key"].update(ticked(row[0]))
    for row in part("Verbs"):
        verbs = ticked(row[0])
        forms = [w for w in re.split(r"[,\s]+", row[1]) if w]
        unknown = [w for w in forms if w not in FORMS]
        if len(verbs) != 1 or unknown or len(row) < 3:
            problems.append(f"a row of the verb table cannot be read: {' | '.join(row)}")
            continue
        cells = table.setdefault(f"VERB {verbs[0]}", empty())
        cells["takes"].update(forms)
        cells["key"].update(ticked(row[2]))
    for row in part("Keys refused by name"):
        where = row[0].strip()
        named = ticked(where)
        group = PLACES.get(where) or (f"VERB {named[0]}" if len(named) == 1 else None)
        if group is None or len(row) < 3 or not row[2]:
            problems.append(f"a row of the refused-keys table cannot be read: {' | '.join(row)}")
            continue
        table.setdefault(group, empty())["refused"].update(ticked(row[1]))
    return table, problems


def differences(parser, doc):
    out = []
    for group in sorted(set(parser) | set(doc)):
        if group not in doc:
            out.append(f"{group}: the parser has it and the reference does not")
            continue
        if group not in parser:
            out.append(f"{group}: the reference has it and the parser does not")
            continue
        for kind in KINDS:
            for name in sorted(parser[group][kind] - doc[group][kind]):
                out.append(f"{group}: {kind} `{name}` is in the parser and not in the reference")
            for name in sorted(doc[group][kind] - parser[group][kind]):
                out.append(f"{group}: {kind} `{name}` is in the reference and not in the parser")
    return out


def cells(table):
    return sum(len(names) for group in table.values() for names in group.values())


def main():
    args = argparse.ArgumentParser()
    args.add_argument("--table")
    args.add_argument("--doc", default=DOC)
    args = args.parse_args()
    if args.table:
        with open(args.table, encoding="utf-8") as f:
            lines = f.read().splitlines()
    else:
        lines = ask_cargo()
    parser = parser_table(lines)
    with open(args.doc, encoding="utf-8") as f:
        doc, problems = doc_table(f.read())
    verbs = [g for g in parser if g.startswith("VERB ")]
    if not verbs:
        problems.append("the parser's table has no verb in it")
    if not [g for g in doc if g.startswith("VERB ")]:
        problems.append("the reference's table has no verb in it")
    problems += differences(parser, doc)
    if problems:
        print(f"verb-keys-match-the-reference: {len(problems)} difference(s)")
        for p in problems:
            print(f"  {p}")
        return 1
    print(f"verb-keys-match-the-reference: clean — {len(verbs)} verbs, {cells(parser)} cells, the same on both sides")
    return 0


if __name__ == "__main__":
    sys.exit(main())
