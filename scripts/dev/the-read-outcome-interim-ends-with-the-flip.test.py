#!/usr/bin/env python3
"""Prove the interim gate reads production code, docs and the exit arm."""

import shutil
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parents[2]
GATE = "scripts/dev/the-read-outcome-interim-ends-with-the-flip.py"
RESULT = "crates/smix-cli/src/outcome/result.rs"
OUTCOME = "crates/smix-cli/src/outcome.rs"
MCP = "crates/smix-mcp/src/read_back.rs"
WIRE = "docs/ai-guide/wire-format.md"
NEW_DOC = "docs/x.md"
TEST_BOUNDARY = "#[cfg(test)]"
EXIT_ARM = "ReadOutcome::Matched | ReadOutcome::Unread | ReadOutcome::Differs => 0,"
FLIPPED = "ReadOutcome::Matched | ReadOutcome::Unread => 0, ReadOutcome::Differs => 1,"
KEY = '"readOutcome"'


def fixture(root):
    for path in (GATE, "scripts/dev/_rust_production.py", RESULT, OUTCOME, MCP, WIRE):
        dest = root / path
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(ROOT / path, dest)
    subprocess.run(["git", "init", "-q", root], check=True)
    subprocess.run(["git", "-C", root, "add", "docs"], check=True)


def replace_once(path, old, new):
    text = path.read_text()
    assert text.count(old) == 1, (path, old)
    path.write_text(text.replace(old, new, 1))


def new_doc(root):
    (root / NEW_DOC).write_text("readOutcome\n")
    subprocess.run(["git", "-C", root, "add", NEW_DOC], check=True)


def check(root, status, message):
    out = subprocess.run(
        [sys.executable, root / GATE], cwd=root, text=True, capture_output=True,
    )
    assert out.returncode == status, (out.returncode, status, out.stdout, out.stderr)
    assert (out.stdout if status == 0 else out.stderr).strip() == message, (out.stdout, out.stderr)


def main():
    wire = sum("readOutcome" in line for line in (ROOT / WIRE).read_text().splitlines())
    source = (ROOT / MCP).read_text()
    mcp = source.split("#[cfg(test)]", 1)[0].count(KEY)
    green = (
        f"interim: readOutcome printed by the CLI (1), by the MCP ({mcp}), "
        f"described in 0 pages, named in the wire page ({wire} lines)"
    )
    duplicate = f"{RESULT} prints readOutcome 2 times before its tests; expected 1"
    cases = {
        "untouched": [(None, 0, green)],
        "missing serializer entry": [(
            lambda root: replace_once(root / RESULT, KEY, '"other"'), 1,
            f"{RESULT} prints readOutcome 0 times before its tests; expected 1",
        )],
        "first test boundary": [
            (lambda root: replace_once(root / RESULT, TEST_BOUNDARY, f"{KEY}\n{TEST_BOUNDARY}"), 1, duplicate),
            (lambda root: replace_once(root / RESULT, TEST_BOUNDARY, f"{TEST_BOUNDARY}\n{KEY}"), 0, green),
        ],
        "user documentation": [(
            new_doc, 1, f"readOutcome is described in {NEW_DOC} while a result that differs still exits 0",
        )],
        "empty wire exclusion": [(
            lambda root: (root / WIRE).write_text("wire format\n"), 1,
            f"{WIRE} does not hold readOutcome: the exclusion excludes nothing",
        )],
        "exit semantics flipped": [(
            lambda root: replace_once(root / OUTCOME, EXIT_ARM, FLIPPED), 1,
            "a result that differs now fails its command: the interim is over, delete this gate "
            "and its lines in preflight.sh, ci.yml and preflight-parity-scan.py",
        )],
    }
    ran_cases = ran_checks = 0
    for variants in cases.values():
        for mutate, status, message in variants:
            with TemporaryDirectory() as tmp:
                root = Path(tmp)
                fixture(root)
                if mutate is not None:
                    mutate(root)
                check(root, status, message)
            ran_checks += 1
        ran_cases += 1
    assert (ran_cases, ran_checks) == (6, 7), (ran_cases, ran_checks)
    print(f"the read-outcome interim gate: {ran_cases} cases ({ran_checks} invocations)")


if __name__ == "__main__":
    main()
