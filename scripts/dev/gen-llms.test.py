#!/usr/bin/env python3
"""The index generator refuses to leave a page out without saying so.

Each case is a copy of this tree's own docs and sources with one thing
changed, so what is judged is the generator and the pages it reads here.
"""

import glob
import os
import re
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
SCRATCH = tempfile.TemporaryDirectory(prefix="smix-gen-llms-test-")

COPIED = [
    "Cargo.toml",
    "llms.txt",
    "llms-full.txt",
    "scripts/dev/gen-llms.py",
    "scripts/dev/_llms_pages.py",
    "scripts/dev/_rust_production.py",
]
INDEX = "docs/README.md"
PAGES = "scripts/dev/_llms_pages.py"
WANTED = 14


def tree():
    d = tempfile.mkdtemp(dir=SCRATCH.name)
    for rel in ("docs", "crates/smix-verbs/src", "crates/smix-selector/src"):
        shutil.copytree(os.path.join(ROOT, rel), os.path.join(d, rel))
    for rel in COPIED:
        if os.path.isfile(os.path.join(ROOT, rel)):
            os.makedirs(os.path.dirname(os.path.join(d, rel)), exist_ok=True)
            shutil.copy(os.path.join(ROOT, rel), os.path.join(d, rel))
    return d


def write(d, rel, text):
    with open(os.path.join(d, rel), "w", encoding="utf-8") as fh:
        fh.write(text)


def edit(d, rel, pattern, new):
    """Replace the one match of `pattern`; False when there is not one."""
    path = os.path.join(d, rel)
    if not os.path.isfile(path):
        return False
    with open(path, encoding="utf-8") as fh:
        text, n = re.subn(pattern, lambda _: new, fh.read(), flags=re.M)
    write(d, rel, text)
    return n == 1


def generated(d, *args):
    p = subprocess.run(
        [sys.executable, os.path.join(d, "scripts/dev/gen-llms.py"), *args],
        capture_output=True,
        text=True,
    )
    return p.returncode, p.stdout + p.stderr


def judged(name, landed, d, want_rc, must_say):
    if not landed:
        print(f"  FAIL {name}: the change did not land")
        return False
    rc, out = generated(d, "--check")
    if "Traceback" in out:
        print(f"  FAIL {name}: red by raising, not by judging\n{out}")
        return False
    if rc != want_rc or must_say not in out:
        print(f"  FAIL {name}: exit {rc}, wanted {want_rc} and {must_say!r}\n{out}")
        return False
    print(f"  ok   {name}")
    return True


def cases():
    with open(os.path.join(ROOT, INDEX), encoding="utf-8") as fh:
        linked = set(re.findall(r"\./([\w./-]+\.md)", fh.read()))
    d = tree()
    yield (
        "this tree",
        bool(linked),
        d,
        0,
        f"12 migration pages, {len(linked)} pages of {INDEX}",
    )

    d = tree()
    write(d, "docs/migrating-to-28.md", "# Migrating to smix 28\n")
    yield "a migration page nobody listed", True, d, 1, "docs/migrating-to-28.md has no line in UPGRADING"

    d = tree()
    landed = edit(d, PAGES, r"^    27: \(\n(?:        .*\n)+    \),\n", "")
    yield "the 27 line out of the list", landed, d, 1, "docs/migrating-to-27.md has no line in UPGRADING"

    d = tree()
    landed = edit(d, "llms.txt", r"^- \[To 27\.0\]\(docs/migrating-to-27\.md\).*\n", "")
    yield "the 27 line out of llms.txt", landed, d, 1, "llms.txt is stale"

    d = tree()
    os.remove(os.path.join(d, "docs/migrating-to-20.md"))
    yield "a listed migration page that is gone", True, d, 1, "UPGRADING has a line for docs/migrating-to-20.md, which is not there"

    # taken out of the directory, the list and the index, and generated again
    d = tree()
    os.remove(os.path.join(d, "docs/migrating-to-14.md"))
    landed = edit(d, PAGES, r"^    14: \(\n(?:        .*\n)+    \),\n", "")
    landed = edit(d, INDEX, r"^.*migrating-to-14\.md.*\n", "") and landed
    generated(d)
    yield "a migration page gone from everywhere", landed, d, 1, "11 docs/migrating-to-*.md are there, and MIGRATION_PAGES says 12"

    def with_row(row):
        d = tree()
        return edit(d, PAGES, r"^EXCLUDED = \{\n", "EXCLUDED = {\n" + row), d

    landed, d = with_row('    "docs/ai-guide/nowhere.md": "a page of nothing",\n')
    yield "a row for a file that is not there", landed, d, 1, "EXCLUDED names docs/ai-guide/nowhere.md, which is not there"

    landed, d = with_row('    "docs/ai-guide/05-cli.md": "too long",\n')
    yield "a row for a page that is in", landed, d, 1, "docs/ai-guide/05-cli.md is both in the full text and in EXCLUDED"

    landed, d = with_row('    "docs/README.md": "an index",\n')
    yield "a row that leaves nothing out", landed, d, 1, "EXCLUDED names docs/README.md, which nothing asks for"

    landed, d = with_row('    "docs/ai-guide/activate-header-lifetime.md": "",\n')
    landed = landed and edit(d, PAGES, r'^    "docs/ai-guide/activate-header-lifetime\.md",\n', "")
    yield "a row without a reason", landed, d, 1, "EXCLUDED gives no reason for docs/ai-guide/activate-header-lifetime.md"

    def with_link(target):
        d = tree()
        with open(os.path.join(d, INDEX), "a", encoding="utf-8") as fh:
            fh.write(f"\n[another page](./{target})\n")
        return d

    d = with_link("ai-guide/13-new.md")
    write(d, "docs/ai-guide/13-new.md", "# 13\n")
    yield "a linked page in neither place", True, d, 1, "docs/ai-guide/13-new.md is linked from docs/README.md and is neither in the full text nor in EXCLUDED"

    d = with_link("ai-guide/14-gone.md#a-part")
    yield "a link to a page that is not there", True, d, 1, "docs/README.md links docs/ai-guide/14-gone.md, which is not there"

    d = tree()
    write(d, INDEX, "# smix documentation\n")
    yield "an index that links nothing", True, d, 1, "read no link from docs/README.md"

    d = tree()
    for page in glob.glob(os.path.join(d, "docs", "migrating-to-*.md")):
        os.remove(page)
    yield "no migration page at all", True, d, 1, "read no docs/migrating-to-*.md"


def main():
    said = [judged(*c) for c in cases()]
    if len(said) != WANTED or not all(said):
        print(f"gen-llms.test: {sum(said)} of {len(said)} cases pass, {WANTED} wanted")
        return 1
    print(f"gen-llms.test: {len(said)} cases pass")
    return 0


if __name__ == "__main__":
    sys.exit(main())
