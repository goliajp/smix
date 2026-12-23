#!/usr/bin/env python3
"""Every flag on the CLI's surface says what it does.

A consumer read `smix tap --help` and found `--ocr-locale` described with
`--port`'s sentence while `--port` itself was blank. It was not a typo:
`--port`'s doc comment sat above the field *before* it, because somebody
inserted a new field between the comment and the field it described, and
clap read the comment as the new field's. The same shape was on fifteen
fields; the consumer saw the four on commands they happened to run.

A flag with no description on the surface is a sentence nobody wrote, and
nothing was looking at that axis.

Hidden flags are exempt by name: `#[arg(hide = true)]` keeps something off
the surface deliberately, and there is nothing for a reader to read. So is
`#[command(subcommand)]`, which is a dispatch point rather than something
typed — clap renders no description for it.

**Positionals count.** The first draft of this scan looked for `#[arg(`,
which is how flags are written and how positionals usually are not: it
called a file clean while `smix fill --help` rendered `<SELECTOR>` with
nothing after it. Thirty-nine fields were undescribed once it asked about
every field that reaches the surface rather than every field with an
attribute — and the axis this gate exists for is exactly the one where a
reader sees a blank.
"""

import os
import re
import subprocess
import sys

ROOT = (
    sys.argv[1]
    if len(sys.argv) > 1
    else os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
)
SRC = os.path.join("crates", "smix-cli", "src")

# Every field this scan judges, counted when it was widened from `main.rs` to
# the whole crate: described and exempt apart. A split that only moves code
# leaves both numbers where they are, so a change here means a field came or
# went, and which one is the first thing to find out.
# 373 -> 374: `capsule down` gained `runner_port_from_env`, the field that
# carries whether its port was typed or came from SMIX_RUNNER_PORT. It is set
# after parsing and described where it is declared, as the same field of
# `runner down` and `runner cycle` is.
# 374 -> 375, hidden 13 -> 17: `--timeout-ms`, how long `sim notification
# tap` and `system-popup-action` look for what they act on, is one described
# field flattened into both (two hidden flatten points), `system-popup-action`
# takes its two ids and that field as one flattened struct (a third), and
# `find` has a hidden `--timeout-ms` that is there only to be refused by name.
# 375 -> 376: `tap --timeout-ms`, how long `tap` looks for its element; left
# out, the wait it always had for the selector.
# 376 -> 377: `sim revoke-destructive --device`, which device loses the consent
# 377 -> 379: `fill --reads` and `fill --reads-env` name the expected reading
# directly or through an environment variable.
# 379 -> 385: `fill --force-key-events`, and `clear` with its selector, that flag,
# `--runner-port`, `--device` and `--platform`.
# 385 -> 386: `sim terminate --signal`, the signal an app is ended with.
# 386 -> 388: `runner supervise --device`, the device whose runner it watches, and
# `runner_port_from_env` beside it, as `runner cycle` has.
# 388 -> 389: `sim launch --front`, the app expected in front after the launch.
EXPECTED_FIELDS = (389, 4)
EXPECTED_HIDDEN = 17

# Fields that reach the surface blank today, by `<file>::<type>::<variant>::<field>`
# (`-` for a struct's own field). Describing them changes `--help`, and the
# split that widened this scan must leave `--help` byte for byte as it was,
# so the descriptions wait for the checkpoint that derives `--help` from code.
# Each entry must still name a real field, and the table holds exactly four.
BLANK_UNTIL_C12 = {
    "lease_action.rs::LeaseAction::Release::device": "`lease release --device <DEVICE>` has no description",
    "lease_action.rs::LeaseAction::Renew::scope": "`lease renew --scope` has no description",
    "lease_action.rs::LeaseAction::Renew::holder": "`lease renew --holder` has no description",
    "lease_action.rs::LeaseAction::Scope::devices": (
        "`lease scope --device` is described, but its `#[arg(...)]` spans several "
        "lines and this scan's upward walk stops at the attribute's last line"
    ),
}
EXEMPT_COUNT = 4

ATTR = re.compile(r"^\s*#\[")
DOC = re.compile(r"^\s*///")
# A field of a clap variant: eight spaces in, `name: Type`; or a field of a
# clap struct: four spaces in, optionally `pub` / `pub(crate)`.
#
# Indentation alone is not the predicate. A struct literal inside a
# function body is indented the same way, and the first draft judged six
# of them — `RunLease { leases, device_id: … }` is not a command-line
# argument and has no surface to be blank on. What decides is which
# definition the line is inside, so the scan tracks that and this pattern
# only shapes what a field looks like once we are in one.
VARIANT_FIELD = re.compile(r"^        ([a-z_][a-z0-9_]*)\s*:\s*[A-Za-z]")
STRUCT_FIELD = re.compile(r"^    (?:pub(?:\([a-z]+\))? )?([a-z_][a-z0-9_]*)\s*:\s*[A-Za-z]")
# Where clap's surface is declared. Anything outside these is code.
DERIVE = re.compile(r"^#\[derive\([^)]*\b(Parser|Subcommand|Args)\b")
HEAD = re.compile(r"^(?:pub(?:\([a-z]+\))? )?(enum|struct) ([A-Z]\w*)")
VARIANT = re.compile(r"^    ([A-Z]\w*)")


def sources() -> list[str]:
    if os.path.isdir(os.path.join(ROOT, ".git")):
        names = subprocess.run(
            ["git", "-C", ROOT, "ls-files", SRC], capture_output=True, text=True, check=True
        ).stdout.split()
    else:
        names = [
            os.path.relpath(os.path.join(d, f), ROOT)
            for d, _, fs in os.walk(os.path.join(ROOT, SRC))
            for f in fs
        ]
    return sorted(n for n in names if n.endswith(".rs"))


problems = []
flags = 0
hidden = 0
exempt_seen = set()
files = sources()
regions_total = 0

if not files:
    print("every-flag-says-what-it-does: FAIL")
    print(f"  - no .rs file under {SRC} — this scan has nothing to read")
    sys.exit(1)

for rel in files:
    lines = open(os.path.join(ROOT, rel), encoding="utf-8").read().splitlines()
    short = os.path.relpath(rel, SRC)
    # Which line ranges are clap definitions: from a qualifying `#[derive(...)]`
    # to the closing brace at column 0, with the type's kind and name.
    regions = []
    for i, line in enumerate(lines):
        if not DERIVE.match(line):
            continue
        j = i + 1
        while j < len(lines) and ATTR.match(lines[j]):
            j += 1
        head = HEAD.match(lines[j]) if j < len(lines) else None
        k = j
        while k < len(lines) and not lines[k].startswith("}"):
            k += 1
        if head:
            regions.append((j, k, head.group(1), head.group(2)))
    regions_total += len(regions)

    for a, b, kind, name in regions:
        variant = "-"
        for i in range(a + 1, b):
            line = lines[i]
            if kind == "enum":
                v = VARIANT.match(line)
                if v:
                    variant = v.group(1)
                    continue
                m = VARIANT_FIELD.match(line)
            else:
                m = STRUCT_FIELD.match(line)
            if not m:
                continue
            field = m.group(1)
            # Walk up past this field's own attribute lines, however many, to
            # whatever precedes them.
            k = i - 1
            while k >= 0 and ATTR.match(lines[k]):
                k -= 1
            attrs = "\n".join(lines[k + 1 : i])
            if "hide = true" in attrs or "command(subcommand)" in attrs or "command(flatten)" in attrs:
                hidden += 1
                continue
            flags += 1
            if k >= 0 and DOC.match(lines[k]):
                continue
            key = f"{short}::{name}::{variant}::{field}"
            if key in BLANK_UNTIL_C12:
                exempt_seen.add(key)
                continue
            problems.append(
                f"{short}:{i + 1} `{field}` reaches the surface with no "
                "description. clap reads the `///` directly above the field's "
                "attributes; a field with none renders blank, and a field "
                "inserted between a comment and what it described takes the "
                "comment with it and leaves the next one bare"
            )

if regions_total == 0:
    problems.append(
        f"no clap definitions found under {SRC} — the derive pattern stopped "
        "matching and this scan would pass by reading nothing"
    )

for key in sorted(set(BLANK_UNTIL_C12) - exempt_seen):
    problems.append(
        f"{key} is exempt as blank until C12 and no such blank field is in the "
        "source any more. An exemption that excludes nothing reads like a "
        "considered decision; take it out of BLANK_UNTIL_C12"
    )
if len(BLANK_UNTIL_C12) != EXEMPT_COUNT:
    problems.append(
        f"BLANK_UNTIL_C12 holds {len(BLANK_UNTIL_C12)} entries, expected exactly "
        f"{EXEMPT_COUNT}: descriptions wait for C12, because adding one now changes `--help`"
    )

described = flags - len(exempt_seen)
if (described, len(exempt_seen), hidden) != EXPECTED_FIELDS + (EXPECTED_HIDDEN,) and not problems:
    problems.append(
        f"found {described} described, {len(exempt_seen)} exempt and {hidden} hidden "
        f"field(s); expected {EXPECTED_FIELDS[0]}, {EXPECTED_FIELDS[1]} and {EXPECTED_HIDDEN}. "
        "A field came or went: find which one first, then change this number"
    )

if problems:
    print("every-flag-says-what-it-does: FAIL")
    for p in problems:
        print(f"  - {p}")
    sys.exit(1)

print(
    f"every-flag-says-what-it-does: clean — {flags} flags in {len(files)} files, "
    f"{described} described, {len(exempt_seen)} blank until C12, {hidden} hidden"
)
