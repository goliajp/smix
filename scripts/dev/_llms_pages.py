"""Which pages of `docs/` go into llms-full.txt, and what is wrong with that list.

An agent that reads smix through llms-full.txt sees nothing else, so a page
that is left out is left out by name and with a reason: every migration page,
and every page `docs/README.md` links, is in the full text or in EXCLUDED.
"""

import glob
import os
import re

INDEX = "docs/README.md"

# how many docs/migrating-to-*.md there are: one that is deleted takes its
# line and its link with it, and nothing else would notice
MIGRATION_PAGES = 12

GUIDES = [
    "docs/ai-guide/01-quickstart.md",
    "docs/ai-guide/02-yaml-reference.md",
    "docs/ai-guide/03-selectors.md",
    "docs/ai-guide/04-actions.md",
    "docs/ai-guide/05-cli.md",
    # the flags are in no other page
    "docs/ai-guide/cli-reference.md",
    "docs/ai-guide/capability-matrix.md",
    "docs/ai-guide/06-fixtures.md",
    "docs/ai-guide/07-errors.md",
    "docs/ai-guide/08-cookbook.md",
    "docs/ai-guide/09-sessions.md",
    "docs/ai-guide/10-ai-assertions.md",
    "docs/ai-guide/11-mcp.md",
    "docs/ai-guide/12-authoring.md",
    "docs/ai-guide/wire-format.md",
    "docs/ai-guide/abi-stability.md",
    "docs/ai-guide/verb-parity.md",
    "docs/ai-guide/activate-header-lifetime.md",
]

# major version of each docs/migrating-to-<major>.md: its line in llms.txt.
# An agent holding flows or an integration written for an older major learns
# from these lines, and from nothing else in the file, that something moved.
UPGRADING = {
    27: (
        "commands and flags have new names, `smix swipe` and the SDKs' swipe go "
        "the way the finger moves, `--json` prints one object, exit codes 6 and "
        "7 say more, and a change that is not read back is not reported as done. "
        "Start at its command table."
    ),
    20: "Rust API only: a public struct gained two fields.",
    19: "Rust API only: two public traits gained a method.",
    18: (
        "on Android a View laid over a Compose screen is in the tree; two "
        "public Rust structs gained a field."
    ),
    17: "Rust API only: two public traits gained a method.",
    14: (
        "a covered page of an Android app is not on screen; a public Rust enum "
        "gained variants."
    ),
    13: (
        "an Android emulator's animation scales are put back when a run ends; "
        "a public Rust enum gained a variant."
    ),
    12: "`hideKeyboard` on iOS uses other gestures; two Rust API changes.",
    11: (
        "an unread key in a flow is a parse error, and a step that silently "
        "failed now fails."
    ),
    8: (
        "a port is checked against the device you named, and `inputText` with "
        "nothing focused fails; four Rust signatures changed."
    ),
    4: (
        "device records and leases moved to the machine; `smix lease migrate` "
        "copies the old ones over. Two Rust signatures changed."
    ),
    3: "`fill` replaces the field it names, and two other behaviours changed.",
}

# page: why llms-full.txt does not carry it
EXCLUDED = {
}


def migration(major):
    return f"docs/migrating-to-{major}.md"


def full_text():
    """The pages of llms-full.txt, in order: the guides, then the newest migration first."""
    return GUIDES + [migration(m) for m in sorted(UPGRADING, reverse=True)]


def linked_pages(root):
    """The pages docs/README.md links. A directory and a part of a page are not pages."""
    with open(os.path.join(root, INDEX), encoding="utf-8") as fh:
        targets = re.findall(r"\]\(([^)\s]+)\)", fh.read())
    local = {t.split("#")[0] for t in targets if "://" not in t}
    return {
        os.path.normpath(os.path.join("docs", t)) for t in local if t and not t.endswith("/")
    }


def migration_pages(root):
    return {
        os.path.relpath(p, root) for p in glob.glob(os.path.join(root, "docs", "migrating-to-*.md"))
    }


def problems(root):
    """What the lists above say that the tree does not, one sentence each."""
    there = migration_pages(root)
    linked = linked_pages(root)
    if not there:
        return ["read no docs/migrating-to-*.md"]
    if not linked:
        return [f"read no link from {INDEX}"]
    carried = set(full_text())
    listed = {migration(m) for m in UPGRADING}
    said = []
    if len(there) != MIGRATION_PAGES:
        said.append(f"{len(there)} docs/migrating-to-*.md are there, and MIGRATION_PAGES says {MIGRATION_PAGES}")
    said += [
        f"{p} has no line in UPGRADING, so neither llms.txt nor llms-full.txt has it"
        for p in sorted(there - listed - set(EXCLUDED))
    ]
    said += [f"UPGRADING has a line for {p}, which is not there" for p in sorted(listed - there)]
    for p in sorted(linked - there):
        if not os.path.isfile(os.path.join(root, p)):
            said.append(f"{INDEX} links {p}, which is not there")
        elif p not in carried and p not in EXCLUDED:
            said.append(f"{p} is linked from {INDEX} and is neither in the full text nor in EXCLUDED")
    for p, why in sorted(EXCLUDED.items()):
        if not os.path.isfile(os.path.join(root, p)):
            said.append(f"EXCLUDED names {p}, which is not there")
        elif p in carried:
            said.append(f"{p} is both in the full text and in EXCLUDED")
        elif p not in linked | there:
            said.append(f"EXCLUDED names {p}, which nothing asks for")
        if not why.strip():
            said.append(f"EXCLUDED gives no reason for {p}")
    return said
