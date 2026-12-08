#!/usr/bin/env python3
"""The reference lists the keys the parser reads, and no others.

`docs/ai-guide/02-yaml-reference.md` ends with tables of every key a flow
file takes: the header's, a selector's, each verb's value forms and keys,
the forms of `expect`, the mappings nested inside a step, and the keys
refused by name with the sentence each is refused with. The parser reads
the same tables as data (`smix-verbs`), and an example of that crate prints
them. A key the page lists and the parser refuses fails a reader's flow; a
key the parser reads and the page omits is one nobody can find. So the two
are compared cell by cell, in both directions, sentences included.

  verb-keys-match-the-reference.py                 ask cargo for the parser's tables
  verb-keys-match-the-reference.py --table FILE    read them from FILE (`KEYS …` / `SAYS …` lines)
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
# a crate with no dependencies: nothing but it is compiled
PRINT = ["cargo", "run", "--locked", "--quiet", "-p", "smix-verbs", "--example", "flow_keys"]
KINDS = ("takes", "key", "refused")
FORMS = ("nothing", "scalar", "list", "mapping", "selector", "open")
# the page's word for where a refused key is refused -> the parser's group
PLACES = {"header": "HEADER", "selector": "SELECTOR", "any step": "STEP"}


def empty():
    return {kind: set() for kind in KINDS}


def parser_table(lines):
    """`KEYS <group> | <kind> <name>… | …` lines -> {group: {kind: names}},
    and `SAYS <group>\\t<key>\\t<sentence>` lines -> {(group, key): sentence}."""
    table, says = {}, {}
    for line in lines:
        if line.startswith("SAYS "):
            group, key, sentence = line[len("SAYS "):].split("\t")
            says[(group, key)] = sentence
        if not line.startswith("KEYS "):
            continue
        group, *parts = [p.strip() for p in line[len("KEYS "):].split("|")]
        cells = table.setdefault(group, empty())
        for part in parts:
            kind, *names = part.split()
            if kind not in KINDS:
                raise SystemExit(f"verb-keys: the parser printed a part this scan does not know: {part!r}")
            cells[kind].update(names)
    return table, says


def ask_cargo():
    run = subprocess.run(PRINT, cwd=ROOT, capture_output=True, text=True)
    if run.returncode != 0:
        sys.stderr.write(run.stdout[-3000:] + run.stderr[-3000:])
        raise SystemExit("verb-keys: the example that prints the parser's tables did not run")
    return run.stdout.splitlines()


def ticked(cell):
    return re.findall(r"`([^`]+)`", cell)


def rows(block):
    """The body rows of the first table in `block`, each a list of cells."""
    out = []
    for line in block.splitlines():
        if not line.startswith("|") or re.match(r"^\|[\s:|-]+\|$", line):
            continue
        cells = re.split(r"(?<!\\)\|", line.strip().strip("|"))
        out.append([c.strip().replace("\\|", "|") for c in cells])
    return out[1:]


def doc_table(text):
    """The page's tables -> {group: {kind: names}}, {(group, key): sentence},
    and what could not be read."""
    problems = []
    if SECTION not in text:
        return {}, {}, [f"the page has no `{SECTION}` section"]
    section = text.split(SECTION, 1)[1]
    section = re.split(r"(?m)^## ", section, maxsplit=1)[0]
    parts = {}
    for chunk in re.split(r"(?m)^### ", section)[1:]:
        title, _, body = chunk.partition("\n")
        parts[title.strip()] = body
    table, says = {}, {}

    def part(title, columns, what):
        if title not in parts:
            problems.append(f"the section has no `### {title}` table")
            return
        for row in rows(parts[title]):
            if len(row) < columns or len(ticked(row[0])) > 1:
                problems.append(f"a row of the {what} table cannot be read: {' | '.join(row)}")
            else:
                yield row

    def forms_and_keys(group, row):
        forms = [w for w in re.split(r"[,\s]+", row[1]) if w]
        if [w for w in forms if w not in FORMS]:
            return False
        cells = table.setdefault(group, empty())
        cells["takes"].update(forms)
        cells["key"].update(ticked(row[2]))
        return True

    for row in part("Header", 1, "header"):
        table.setdefault("HEADER", empty())["key"].update(ticked(row[0]))
    for row in rows(parts.get("Selector", "")):
        table.setdefault("SELECTOR", empty())["key"].update(ticked(row[0]))
    if "Selector" not in parts:
        problems.append("the section has no `### Selector` table")
    for title, prefix, what in (("Verbs", "VERB", "verb"), ("Nested mappings", "NESTED", "nested-mappings")):
        for row in part(title, 3, what):
            named = ticked(row[0])
            if not named or not forms_and_keys(f"{prefix} {named[0]}", row):
                problems.append(f"a row of the {what} table cannot be read: {' | '.join(row)}")
    for row in part("Forms of expect", 2, "forms-of-expect"):
        named = ticked(row[0])
        if not named:
            problems.append(f"a row of the forms-of-expect table cannot be read: {' | '.join(row)}")
            continue
        table.setdefault(f"FORM expect.{named[0]}", empty())["key"].update(ticked(row[1]))
    for row in part("Keys refused by name", 3, "refused-keys"):
        where, keys = row[0].strip(), ticked(row[1])
        named = ticked(where)
        group = PLACES.get(where)
        if group is None and named:
            nested = f"NESTED {named[0]}"
            group = nested if nested in table else f"VERB {named[0]}"
        if group is None or len(keys) != 1 or not row[2]:
            problems.append(f"a row of the refused-keys table cannot be read: {' | '.join(row)}")
            continue
        table.setdefault(group, empty())["refused"].add(keys[0])
        says[(group, keys[0])] = row[2]
    return table, says, problems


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


def said_differently(parser, doc):
    """A refused key the page gives another sentence for than the parser's."""
    out = []
    for at in sorted(set(parser) & set(doc)):
        if parser[at] != doc[at]:
            group, key = at
            out.append(f"{group}: `{key}` is refused with one sentence and the reference has another:\n"
                       f"      parser    {parser[at]}\n      reference {doc[at]}")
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
    parser, parser_says = parser_table(lines)
    with open(args.doc, encoding="utf-8") as f:
        doc, doc_says, problems = doc_table(f.read())
    verbs = [g for g in parser if g.startswith("VERB ")]
    if not verbs:
        problems.append("the parser's table has no verb in it")
    if not [g for g in doc if g.startswith("VERB ")]:
        problems.append("the reference's table has no verb in it")
    problems += differences(parser, doc)
    problems += said_differently(parser_says, doc_says)
    if problems:
        print(f"verb-keys-match-the-reference: {len(problems)} difference(s)")
        for p in problems:
            print(f"  {p}")
        return 1
    print(f"verb-keys-match-the-reference: clean — {len(verbs)} verbs, {cells(parser)} cells, "
          f"{len(parser_says)} sentences, the same on both sides")
    return 0


if __name__ == "__main__":
    sys.exit(main())
