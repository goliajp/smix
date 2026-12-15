#!/usr/bin/env python3
"""Guard the branch-only interval while other verbs' differing reads exit zero."""

import re
import subprocess
from pathlib import Path

from _rust_production import balanced

ROOT = Path(__file__).resolve().parents[2]
RESULT = "crates/smix-cli/src/outcome/result.rs"
OUTCOME = "crates/smix-cli/src/outcome.rs"
MCP = "crates/smix-mcp/src/read_back.rs"
WIRE = "docs/ai-guide/wire-format.md"
KEY = '"readOutcome"'


def production(path):
    result = path.read_text()
    boundary = next(
        (line for line in result.splitlines() if "#[cfg(test)]" in line), None
    )
    return result if boundary is None else result.split(boundary, 1)[0]


def exit_arms(root):
    outcome = (root / OUTCOME).read_text()
    signature = re.search(r"\bfn exit_code\([^)]*\)[^{]*\{", outcome)
    if signature is None:
        return 0
    start = signature.end() - 1
    return outcome[start:balanced(outcome, start)].count("=>")


def check(root):
    count = production(root / RESULT).count(KEY)
    if count != 1:
        raise SystemExit(f"{RESULT} prints readOutcome {count} times before its tests; expected 1")
    listed = subprocess.run(
        ["git", "grep", "-l", "readOutcome", "--", "docs", "CHANGELOG.md"],
        cwd=root, text=True, stdout=subprocess.PIPE,
    )
    if listed.returncode not in (0, 1):
        listed.check_returncode()
    pages = listed.stdout.splitlines()
    for page in pages:
        if page != WIRE:
            raise SystemExit(f"readOutcome is described in {page} while a result that differs still exits 0")
    if WIRE not in pages:
        raise SystemExit(f"{WIRE} does not hold readOutcome: the exclusion excludes nothing")
    if exit_arms(root) != 1:
        raise SystemExit(
            "a result that differs now fails its command: the interim is over, delete this gate "
            "and its lines in preflight.sh, ci.yml and preflight-parity-scan.py"
        )
    mcp = production(root / MCP).count(KEY)
    wire = sum("readOutcome" in line for line in (root / WIRE).read_text().splitlines())
    print(
        f"interim: readOutcome printed by the CLI ({count}), by the MCP ({mcp}), "
        f"described in 0 pages, named in the wire page ({wire} lines)"
    )


if __name__ == "__main__":
    check(ROOT)
