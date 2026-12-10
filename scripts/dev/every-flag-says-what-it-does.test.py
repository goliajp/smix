#!/usr/bin/env python3
"""The flag-description gate can still go red.

A fixture tree (`main.rs`, a clap struct in `args/run.rs`, a blank field in
`lease_action.rs` exempt until C12), each case one thing away from the
complete tree, run against a copy of the gate holding the fixture's own
counts. Some have to be refused and some have to pass — a gate that cannot
be made to fail is indistinguishable from one that always passes, and one
that refuses correct code is worse than none.

Case 2 is the shape this gate was written for and the one a reader would
never guess from the symptom: the description is present, correct, and
attached to the wrong flag, because a field was inserted between a `///`
and the field it described. On the surface that reads as one flag
carrying another's sentence and the second carrying nothing.

Case 5 was added after removing the upward walk left this harness green.
A rule with no case is not a rule, and that one guards the direction that
would make the gate refuse code that is fine.
"""

import os
import re
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
GATE = os.path.join(HERE, "every-flag-says-what-it-does.py")

# Enough fields that a count off by a few is visible, written the way main.rs writes them.
FILLER = "\n".join(
    f"""        /// What flag{i} does.
        #[arg(long)]
        flag{i}: Option<String>,"""
    for i in range(45)
)

MAIN_RS = f"""\
#[derive(Subcommand, Debug)]
enum Cmd {{
    /// Tap an element.
    Tap {{
        /// Selector in `<kind>:<value>` shorthand.
        selector: String,
        /// Which language to read an `ocrText:` selector in.
        #[arg(long = "ocr-locale")]
        ocr_locale: Vec<String>,
        /// Runner port override.
        #[arg(long)]
        port: Option<u16>,
        /// An internal switch nobody should reach for.
        #[arg(long, hide = true)]
        secret: bool,
{FILLER}
    }},
}}
"""


LEASE_RS = """\
#[derive(clap::Subcommand, Debug)]
pub enum LeaseAction {
    /// Renew a scope.
    Renew {
        #[arg(long)]
        scope: String,
        /// Who renews it.
        #[arg(long)]
        holder: String,
    },
}
"""

RUN_RS = """\
#[derive(clap::Args, Debug)]
pub struct RunArgs {
    /// The flow files to run.
    pub flows: Vec<String>,
    /// Stop at the first failure.
    #[arg(long)]
    pub(crate) fail_fast: bool,
}

pub fn not_clap(x: Foo) -> Bar {
    Bar {
        value: x,
    }
}
"""

# The fixture's own numbers, written into a copy of the gate: the complete
# tree has 48 described fields in main.rs, 2 in args/run.rs and 1 in
# lease_action.rs, 1 blank-until-C12 field and 1 hidden one. Each constant
# is found by its name, whatever the real tree's count is today: a copy of
# that count here went stale the first time a field left the surface.
CONFIG = [
    (r"(?m)^EXPECTED_FIELDS = \(\d+, \d+\)$", "EXPECTED_FIELDS = (51, 1)"),
    (r"(?m)^EXPECTED_HIDDEN = \d+$", "EXPECTED_HIDDEN = 1"),
    (r"(?m)^EXEMPT_COUNT = \d+$", "EXEMPT_COUNT = 1"),
]


def stop(why):
    print("every-flag-says-what-it-does.test: FAILED")
    print(f"  - {why}")
    sys.exit(1)


def configured_gate(dest):
    text = open(GATE, encoding="utf-8").read()
    for pattern, after in CONFIG:
        text, replaced = re.subn(pattern, after, text)
        if replaced != 1:
            stop(
                f"the gate assigns `{after.split(' = ')[0]}` {replaced} time(s); the "
                "fixture's count is written over exactly one assignment"
            )
    a = text.find("BLANK_UNTIL_C12 = {")
    if a < 0:
        stop("the gate has no `BLANK_UNTIL_C12` table to put the fixture's one exemption in")
    b = text.index("}\n", a) + 2
    text = text[:a] + (
        "BLANK_UNTIL_C12 = {\n"
        '    "lease_action.rs::LeaseAction::Renew::scope": "fixture",\n'
        "}\n"
    ) + text[b:]
    with open(dest, "w", encoding="utf-8") as fh:
        fh.write(text)


def run(edits, files=None):
    tree = {"main.rs": MAIN_RS, "lease_action.rs": LEASE_RS, "args/run.rs": RUN_RS}
    for name, text in (files or {}).items():
        if text is None:
            tree.pop(name, None)
        else:
            tree[name] = text
    with tempfile.TemporaryDirectory() as root:
        body = tree["main.rs"]
        for before, after in edits:
            assert before in body, f"fixture edit no longer applies: {before!r}"
            body = body.replace(before, after, 1)
        tree["main.rs"] = body
        for name, text in tree.items():
            path = os.path.join(root, "crates", "smix-cli", "src", name)
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, "w", encoding="utf-8") as fh:
                fh.write(text)
        gate = os.path.join(root, "gate.py")
        configured_gate(gate)
        return subprocess.run(
            [sys.executable, gate, root], capture_output=True, text=True
        )


CASES = [
    (
        "a flag with no description at all",
        [("        /// Runner port override.\n", "")],
        False,
        "`port` reaches the surface with no description",
    ),
    (
        "the description sits on the field before it",
        [
            (
                """        /// Which language to read an `ocrText:` selector in.
        #[arg(long = "ocr-locale")]
        ocr_locale: Vec<String>,
        /// Runner port override.
        #[arg(long)]
        port: Option<u16>,""",
                """        /// Runner port override.
        /// Which language to read an `ocrText:` selector in.
        #[arg(long = "ocr-locale")]
        ocr_locale: Vec<String>,
        #[arg(long)]
        port: Option<u16>,""",
            )
        ],
        False,
        "`port` reaches the surface with no description",
    ),
    (
        "a hidden flag needs no description",
        [
            (
                """        /// An internal switch nobody should reach for.
        #[arg(long, hide = true)]""",
                """        #[arg(long, hide = true)]""",
            )
        ],
        True,
        "1 hidden",
    ),
    (
        "a file with almost no flags in it",
        [(FILLER, "")],
        False,
        "A field came or went",
    ),
    (
        "a flag whose attribute spans several lines",
        [
            (
                """        /// Runner port override.
        #[arg(long)]
        port: Option<u16>,""",
                """        /// Runner port override.
        #[arg(long)]
        #[arg(value_name = "PORT")]
        port: Option<u16>,""",
            )
        ],
        # Clean: the doc is there, two attribute lines away. Without the
        # upward walk the reader stops at the second `#[arg]` and calls a
        # described flag undescribed — which is how a gate starts refusing
        # correct code, and why removing that rule has to break something.
        True,
        "51 described",
    ),
    (
        "a positional with no description",
        [("        /// Selector in `<kind>:<value>` shorthand.\n", "")],
        False,
        "`selector` reaches the surface with no description",
    ),
    (
        "a struct literal in a function body is not a surface",
        [
            (
                "}\n",
                """}

fn build() -> RunLease {
    Ok(Some(RunLease {
        leases,
        device_id: udid.to_string(),
    }))
}
""",
            )
        ],
        # Clean: those are locals in a function, not command-line
        # arguments, and the first draft judged six of them because it
        # matched on indentation alone.
        True,
        "51 described",
    ),
    (
        "a file with no clap definition in it",
        ([("#[derive(Subcommand, Debug)]\n", "")], {"lease_action.rs": None, "args/run.rs": None}),
        # Without the derive there is no surface, and every field falls
        # outside every region — so the per-field rules all pass
        # vacuously. Only the "did I find any definitions at all" floor
        # can refuse this, which is why removing it has to break here.
        False,
        "reading nothing",
    ),
    ("the complete file", [], True, "51 described"),
    (
        "a clap struct field with no description",
        ([], {"args/run.rs": RUN_RS.replace("    /// Stop at the first failure.\n", "")}),
        False,
        "args/run.rs:6 `fail_fast` reaches the surface with no description",
    ),
    (
        "a struct literal in a function body next to a clap struct",
        ([], {"args/run.rs": RUN_RS}),
        True,
        "51 described",
    ),
    (
        "an exemption whose field is described now",
        ([], {"lease_action.rs": LEASE_RS.replace(
            "        #[arg(long)]\n        scope", "        /// The scope.\n        #[arg(long)]\n        scope")}),
        False,
        "no such blank field is in the source any more",
    ),
    (
        "a field leaves the surface",
        ([], {"args/run.rs": None}),
        False,
        "A field came or went",
    ),
]

failures = []
for name, edits, want_clean, marker in CASES:
    result = run(*edits) if isinstance(edits, tuple) else run(edits)
    clean = result.returncode == 0
    output = result.stdout + result.stderr
    if clean != want_clean:
        failures.append(
            f"{name}: expected {'clean' if want_clean else 'FAIL'}, got "
            f"{'clean' if clean else 'FAIL'}\n{output}"
        )
    elif marker not in output:
        failures.append(f"{name}: verdict is right and says nothing about why\n{output}")
    if "Traceback" in output:
        failures.append(f"{name}: the gate crashed rather than judging\n{output}")

if failures:
    print("every-flag-says-what-it-does.test: FAILED")
    for failure in failures:
        print(f"  - {failure}")
    sys.exit(1)

print(f"every-flag-says-what-it-does.test: {len(CASES)} cases pass")
