#!/usr/bin/env python3
"""The key-table gate goes red for a cell missing on either side, and for an empty table.

Runs the gate on a small page and a small parser table written here, so it
needs no cargo: the half that asks cargo for the table runs in the gate.
"""

import os
import subprocess
import sys
import tempfile

# everything this script makes goes under one directory, removed when it ends
SCRATCH = tempfile.TemporaryDirectory(prefix="smix-verb-keys-match-the-reference-test-")

HERE = os.path.dirname(os.path.abspath(__file__))
GATE = os.path.join(HERE, "verb-keys-match-the-reference.py")

TABLE = """KEYS HEADER | key appId app | refused tags
KEYS SELECTOR | key id text | refused css
KEYS STEP | refused label
KEYS VERB tapOn | takes scalar selector | key point retries | refused waitUntilVisible
KEYS VERB scroll | takes nothing
KEYS VERB setPermissions | takes open
KEYS FORM expect.signal | key signal window
KEYS NESTED condition | takes mapping | key visible true | refused optional
SAYS HEADER\ttags\tpass the paths
SAYS SELECTOR\tcss\tname the element
SAYS STEP\tlabel\tdrop the key
SAYS VERB tapOn\twaitUntilVisible\tdrop the key, or write `a|b`
SAYS NESTED condition\toptional\tput it on the step
"""

DOC = """# reference

## Every key a flow file takes

### Header

| Key | What it is |
|---|---|
| `appId` | the bundle id |
| `app` | a logical key |

### Selector

| Keys | What they say |
|---|---|
| `id` `text` | what the element is |

### Verbs

| Verb | Value | Keys |
|---|---|---|
| `tapOn` | scalar, selector | `point` `retries` |
| `scroll` | nothing | — |
| `setPermissions` | open | — |

### Forms of expect

| Form | Keys |
|---|---|
| `signal` | `signal` `window` |

### Nested mappings

| Mapping | Value | Keys |
|---|---|---|
| `condition` | mapping | `visible` `true` |

### Keys refused by name

| Where | Keys | Write instead |
|---|---|---|
| header | `tags` | pass the paths |
| selector | `css` | name the element |
| any step | `label` | drop the key |
| `tapOn` | `waitUntilVisible` | drop the key, or write `a\\|b` |
| `condition` | `optional` | put it on the step |

## Exit codes
"""


def run(table, doc):
    d = tempfile.mkdtemp(dir=SCRATCH.name)
    tp, dp = os.path.join(d, "table.txt"), os.path.join(d, "doc.md")
    with open(tp, "w", encoding="utf-8") as f:
        f.write(table)
    with open(dp, "w", encoding="utf-8") as f:
        f.write(doc)
    r = subprocess.run([sys.executable, GATE, "--table", tp, "--doc", dp], capture_output=True, text=True)
    return r.returncode, r.stdout + r.stderr


def cut(text, piece):
    assert text.count(piece) == 1, piece
    return text.replace(piece, "")


CASES = [
    ("the two agree", TABLE, DOC, 0, "clean — 3 verbs, 20 cells, 5 sentences"),
    ("a key gone from the page", TABLE, cut(DOC, " `retries`"), 1,
     "VERB tapOn: key `retries` is in the parser and not in the reference"),
    ("a key gone from the parser", cut(TABLE, " retries"), DOC, 1,
     "VERB tapOn: key `retries` is in the reference and not in the parser"),
    ("a value form gone from the page", TABLE, DOC.replace("scalar, selector", "selector"), 1,
     "VERB tapOn: takes `scalar` is in the parser and not in the reference"),
    ("a refused key gone from the page", TABLE, cut(DOC, "| `tapOn` | `waitUntilVisible` | drop the key, or write `a\\|b` |\n"), 1,
     "VERB tapOn: refused `waitUntilVisible` is in the parser and not in the reference"),
    ("a refused key gone from the parser", cut(TABLE, " | refused css"), DOC, 1,
     "SELECTOR: refused `css` is in the reference and not in the parser"),
    ("a header key gone from the page", TABLE, cut(DOC, "| `app` | a logical key |\n"), 1,
     "HEADER: key `app` is in the parser and not in the reference"),
    ("a verb gone from the page", TABLE, cut(DOC, "| `scroll` | nothing | — |\n"), 1,
     "VERB scroll: the parser has it and the reference does not"),
    ("a verb gone from the parser", cut(TABLE, "KEYS VERB scroll | takes nothing\n"), DOC, 1,
     "VERB scroll: the reference has it and the parser does not"),
    ("an empty parser table", "", DOC, 1, "the parser's table has no verb in it"),
    ("a page without the section", TABLE, "# reference\n", 1, "the page has no `## Every key a flow file takes` section"),
    ("a row of the verb table with one cell", TABLE, DOC.replace("| `scroll` | nothing | — |", "| `scroll` |"), 1,
     "a row of the verb table cannot be read"),
    ("a row of the refused-keys table with one cell", TABLE, DOC.replace("| header | `tags` | pass the paths |", "| header |"), 1,
     "a row of the refused-keys table cannot be read"),
    ("a refused key the page gives another sentence for", TABLE, DOC.replace("| name the element |", "| name it |"), 1,
     "SELECTOR: `css` is refused with one sentence and the reference has another"),
    ("two refused keys in one row", TABLE, DOC.replace("| `tags` |", "| `tags` `env` |"), 1,
     "a row of the refused-keys table cannot be read"),
    ("a key gone from a nested mapping on the page", TABLE, cut(DOC, " `true`"), 1,
     "NESTED condition: key `true` is in the parser and not in the reference"),
    ("a nested mapping's refused key gone from the page", TABLE, cut(DOC, "| `condition` | `optional` | put it on the step |\n"), 1,
     "NESTED condition: refused `optional` is in the parser and not in the reference"),
    ("a key gone from a form of expect in the parser", cut(TABLE, " window"), DOC, 1,
     "FORM expect.signal: key `window` is in the reference and not in the parser"),
    ("a page without the nested table", TABLE, DOC.replace("### Nested mappings", "### Nested"), 1,
     "the section has no `### Nested mappings` table"),
    ("a refused key with nothing to write instead", TABLE, DOC.replace("| pass the paths |", "| |"), 1,
     "a row of the refused-keys table cannot be read"),
]


def main():
    failed = 0
    for name, table, doc, code, says in CASES:
        got, out = run(table, doc)
        if got != code or says not in out:
            failed += 1
            print(f"  FAIL {name}: exit {got}, wanted {code} saying {says!r}\n{out}")
    if failed:
        print(f"verb-keys-match-the-reference.test: {failed} of {len(CASES)} cases failed")
        return 1
    print(f"verb-keys-match-the-reference.test: {len(CASES)} cases, each read as it should")
    return 0


if __name__ == "__main__":
    sys.exit(main())
