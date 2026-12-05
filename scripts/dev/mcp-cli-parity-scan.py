#!/usr/bin/env python3
"""Every MCP tool names the CLI command that does the same thing.

The plugin adds initiative, not capability: it must not be able to do
something `smix` on its own cannot. `plugin-capability-parity` checks
that rule in one direction — a skill may not name a command the CLI
lacks. Nothing checked the other, and `smix_swipe` sat in the tool list
for the whole life of the MCP server with no `smix swipe` behind it.
`smix_assert_not_visible` was the same: the CLI could wait for an
element to appear and had no way to wait for one to go.

The mapping cannot be derived. Nine of sixteen tools have no
same-named subcommand and seven of those nine are only renames —
`smix_devices` is `smix sim list`, `smix_use` is `smix runner up`. A
scan that diffs names reports those seven as missing capabilities, and a
gate that cries wolf seven times teaches people to skip it.

So each tool declares its own counterpart, in a `/// CLI:` line directly
above it, and this asks the binary whether that command exists. The
declaration lives with the tool on purpose: a central table would go
stale exactly the way the route list, the fast-path modifier list and
three copies of "are these modifiers empty" all did.

A tool with no counterpart writes `/// CLI: none — <reason>`. Saying
nothing is not an option; that is how the two above stayed missing.
"""

# `X | None` in an annotation is evaluated at definition time on
# Python 3.9, which is the interpreter a login shell finds first here
# (Xcode's, 3.9.6) — while preflight runs under whichever python3 is
# on the interactive PATH (3.14 here). This scan passed every local
# run and died in the ship, which starts with `bash -lc`. Deferring
# annotations makes the file mean the same thing under both.
from __future__ import annotations


from pathlib import Path
import os
import re
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import _e2e_binary  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
MCP = os.path.join(ROOT, "crates", "smix-mcp", "src")

problems: list[str] = []


def smix_binary() -> str | None:
    """The CLI to ask, from the one resolver, or None when none is built.

    This tree's debug build unless SMIX_BIN names another — the same
    answer every script gets from `scripts/lib/e2e-binary.sh`. It used to
    pick the newer of the two builds, after an earlier draft preferred
    release and reported two commands missing minutes after they were
    added: the release build predated them. The resolver answers that
    too — the debug build is what a checkout builds, and the ship, which
    builds release first, names it.
    """
    try:
        return _e2e_binary.this_tree_smix()
    except SystemExit:
        return None


def declarations() -> dict[str, str]:
    """Each `async fn smix_*` and the `/// CLI:` line above it."""
    out: dict[str, str] = {}
    for path in sorted(Path(MCP).rglob("*.rs")):
        pending: str | None = None
        for line in path.read_text(encoding="utf-8").splitlines():
            m = re.match(r"\s*///\s*CLI:\s*(.+?)\s*$", line)
            if m:
                pending = m.group(1)
                continue
            fn = re.match(r"\s*async fn (smix_[a-z_0-9]+)\s*\(", line)
            if fn:
                out[fn.group(1)] = pending or ""
                pending = None
    return out


tools = declarations()

# A parser that finds nothing agrees with any server at all.
if len(tools) < 10:
    problems.append(
        f"only {len(tools)} MCP tools parsed — the tool shape changed and this "
        "scan is now reading air"
    )

binary = smix_binary()
if tools and binary is None:
    problems.append(
        "no built smix binary — this scan asks the CLI itself whether a "
        "command exists, and cannot take the source's word for it. "
        "`cargo build -p smix-cli` first."
    )

checked = 0
excused = 0
for tool, decl in sorted(tools.items()):
    if not decl:
        problems.append(
            f"{tool} does not say which CLI command does the same thing. Add "
            f"`/// CLI: smix <command>` above it, or `/// CLI: none — <reason>` "
            f"if there genuinely is none — silence is how smix_swipe stayed "
            f"missing for a whole major version"
        )
        continue
    if decl.startswith("none"):
        if not re.match(r"none\s*[—-]\s*\S", decl):
            problems.append(
                f"{tool} declares `none` with no reason. Say why the CLI cannot "
                f"do this, so the next reader can tell a decision from an omission"
            )
        else:
            excused += 1
        continue
    words = decl.split()
    if not words or words[0] != "smix":
        problems.append(
            f"{tool} declares {decl!r}, which does not start with `smix`. The "
            f"declaration is a command someone can type"
        )
        continue
    if binary is None:
        continue
    argv = [binary, *words[1:], "--help"]
    result = subprocess.run(argv, capture_output=True, text=True, check=False)
    if result.returncode == 0:
        checked += 1
        continue
    # A declaration ending in a flag that takes a value cannot be checked
    # by appending `--help`: clap reads the `--help` as the flag's value
    # and then fails on the missing positional. Ask the command itself
    # instead, and require the flag to be listed — which is a stricter
    # question than "does this run", not a looser one.
    if words[-1].startswith("--"):
        parent = subprocess.run(
            [binary, *words[1:-1], "--help"], capture_output=True, text=True, check=False
        )
        if parent.returncode == 0 and words[-1] in parent.stdout:
            checked += 1
            continue
    problems.append(
        f"{tool} declares `{decl}` and that command does not exist — "
        f"`{' '.join(words)} --help` exited {result.returncode}, and "
        f"`{' '.join(words[:-1])} --help` does not list {words[-1]!r} either. "
        f"Either the CLI is missing a capability the MCP server has, or the "
        f"declaration is out of date"
    )

if problems:
    print("mcp-cli-parity-scan: FAIL")
    for p in problems:
        print(f"  - {p}")
    sys.exit(1)

print(
    f"mcp-cli-parity-scan: clean — {checked} MCP tools name a CLI command that "
    f"exists, {excused} declare none with a reason"
)
