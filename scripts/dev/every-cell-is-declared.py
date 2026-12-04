#!/usr/bin/env python3
"""The table agrees with the code, not only with itself.

`selector_support.rs` says, cell by cell, whether a verb reads a
selector form it cannot get from the accessibility tree. Two ways that
table can be true of nothing:

  * `Slot::ALL` is written by hand next to `slots()`, which is derived
    from `Step`. A slot handed out by `slots()` and missing from `ALL`
    is one the tests walk right past.
  * A cell can claim `Dispatched` while the runtime has no path that
    reads the form. That is the shape of the defect the table exists
    for: `matches_base` asserted for four releases that the adapter
    dispatched `Fallback`, three verbs did, and nothing compared the
    sentence with the call sites.

So both directions are checked from the source. This reads files and
runs nothing.
"""

import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import _step_arms  # noqa: E402
from _rust_production import without_test_items  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
def read_table(root: str = ROOT) -> str:
    """selector_support.rs and every .rs under selector_support/, joined."""
    base = os.path.join(root, "crates", "smix-adapter-maestro", "src", "selector_support")
    paths = [base + ".rs"] + [os.path.join(d, n) for d, _, ns in sorted(os.walk(base)) for n in sorted(ns) if n.endswith(".rs")]
    return "".join("\n" + open(p, encoding="utf-8").read() for p in paths)

# What counts as reading each form, in the runtime. Named by the call
# that does the reading rather than by a verb, so a rename of the verb
# cannot quietly satisfy this.
# `find_text_by_ocr` is the driver trait's spelling and `find_by_text_ocr`
# the SDK's; the two layers read the same thing under names that differ by
# one word, and a slot whose loop moved down a layer reads the lower one.
READS = {
    "OcrText": ("find_by_text_ocr", "find_text_by_ocr", "wait_for_visible_with_ocr"),
    "LocalizedText": ("desugar_localized_text",),
    "AnchorRelative": ("find_norm_coord",),
}

# Which run_step arm serves which slot. The runtime dispatches by Step,
# the table decides by slot, and this is the join — kept here because
# neither side can derive it: a slot is a position inside a verb.
# A slot's dispatch can live one call down: `Step::TapOn`'s arm calls
# `run_tap`, which is where the OCR and the anchor shift are read. So
# the join names whatever actually serves the slot — arm or helper —
# and a scanner that only read arms reported TapOn as claiming a
# dispatch it does not perform, which is a false alarm that teaches
# people to ignore the check.
SLOT_HELPERS = {
    "TapOnTarget": ("run_tap",),
    "DoubleTapTarget": ("point_for_unreadable", "point_for_unreadable_once"),
    "LongPressTarget": ("point_for_unreadable", "point_for_unreadable_once"),
    "FillTarget": ("point_for_unreadable", "point_for_unreadable_once"),
    "AssertVisibleTarget": ("point_for_unreadable", "point_for_unreadable_once"),
    "AnnotationAnchor": ("point_for_unreadable", "point_for_unreadable_once"),
    "RepeatTapTarget": ("point_for_unreadable", "point_for_unreadable_once"),
    "WaitVisibleTarget": ("wait_for_visible_with_ocr",),
    "RunFlowGate": ("check_selector_visible", "evaluate_condition"),
}

# A slot whose reading left this crate, with the file it left for.
#
# `scrollUntilVisible` used to run an OCR-aware loop of its own in the
# adapter, beside two more in the drivers; one loop now serves all three
# and lives in `smix_driver::scroll_until`. So the arm names a driver
# call and the reading happens a crate away, and a scan that only read
# this crate saw a cell claiming a dispatch nothing here performs.
#
# Following the call rather than widening the reader list is the
# difference between checking the chain and checking a word: naming
# `scroll` a reader of OCR would go on agreeing after that loop stopped
# looking at any, which is the shape this whole file exists against.
#
# The production half of the file, not all of it: a reader named only in
# that file's own tests would satisfy this while the loop read nothing.
SLOT_READS_IN = {
    "ScrollTarget": (os.path.join("crates", "smix-driver", "src", "scroll_until.rs"),),
}
SLOT_ARMS = {
    "TapOnTarget": ("TapOn",),
    "RepeatTapTarget": ("RepeatTap",),
    "DoubleTapTarget": ("DoubleTapOn",),
    "LongPressTarget": ("LongPressOn",),
    "FillTarget": ("InputTextInto",),
    "CopyTextSource": ("CopyTextFrom",),
    "AssertVisibleTarget": ("AssertVisible",),
    "AssertNotVisibleTarget": ("AssertNotVisible",),
    "WaitVisibleTarget": ("ExtendedWaitUntil",),
    "WaitNotVisibleTarget": ("ExtendedWaitUntil",),
    "ScrollTarget": ("ScrollUntilVisible",),
    "RunFlowGate": ("RunFlowInline", "RunFlowConditional"),
    "AnnotationAnchor": ("TakeScreenshot",),
}
CELL_ARMS = {
    (slot, form): arms
    for slot, arms in SLOT_ARMS.items()
    for form in ("OcrText", "LocalizedText", "AnchorRelative")
}


def block(src: str, header: str, opener: str = "{") -> str:
    """The balanced span after `header`, opened by `opener`.

    The bracket is a parameter because the two things read here are a
    function body and an array literal: a reader hard-coded to braces
    walked past the array and compared against an empty set, which is
    how a check comes to agree with everything.
    """
    closer = {"{": "}", "[": "]"}[opener]
    # From `= ` on purpose: `pub const ALL: [Slot; 13] = [...]` opens a
    # bracket in its own type annotation, and starting at the first one
    # reads `[Slot; 13]` — a span with no member names in it, compared
    # against and found wanting every time.
    i = src.index(header)
    if opener == "[":
        i = src.index("= [", i)
    depth, j = 0, src.index(opener, i)
    start = j
    while True:
        if src[j] == opener:
            depth += 1
        elif src[j] == closer:
            depth -= 1
            if depth == 0:
                return src[start : j + 1]
        j += 1


def fn_body(src: str, name: str) -> str:
    """The body of a method by name, or empty when it is gone."""
    m = re.search(rf"(async )?fn {re.escape(name)}\s*[(<]", src)
    if not m:
        return ""
    depth, j = 0, src.index("{", m.start())
    start = j
    while j < len(src):
        if src[j] == "{":
            depth += 1
        elif src[j] == "}":
            depth -= 1
            if depth == 0:
                return src[start : j + 1]
        j += 1
    return ""


def production_half(rel: str, root: str = ROOT) -> str:
    """A file's production text (each `#[cfg(test)]` item blanked), or empty when it is gone."""
    try:
        return without_test_items(open(os.path.join(root, rel), encoding="utf-8").read())
    except OSError:
        return ""


def claims_dispatch(table: str, slot: str, form: str) -> bool:
    """Does the table's `support` say this cell is dispatched?

    Read by asking the compiled table rather than by parsing arms: the
    match arms group slots and forms with `|`, and a parser that read
    them one pair at a time would answer about pairs that are not
    written down anywhere.
    """
    import subprocess

    key = f"{slot}:{form}"
    return key in _dispatched_cells(table)


_CELLS_CACHE = {}


def _dispatched_cells(table: str) -> set:
    """Every dispatched cell, evaluated by the Rust that owns the table.

    No cells is not "no cell claims a dispatch": it is this scan having
    failed to ask. The crate not compiling, the test renamed, cargo not
    on PATH — each prints nothing, and every cell check below then has
    nothing to check and says so cheerfully.

    Found by mutation: removing the OCR call the `ScrollTarget` cell
    depends on left the crate uncompilable, and this gate reported clean
    about a table it had never read. So the reading either produces
    cells or is a failure with the compiler's own words.
    """
    if "cells" in _CELLS_CACHE:
        return _CELLS_CACHE["cells"]
    import subprocess

    r = subprocess.run(
        ["cargo", "test", "-p", "smix-adapter-maestro", "--test", "it", "--",
         "--nocapture", "--exact", "every_cell_is_a_decision::print_the_table"],
        cwd=ROOT, capture_output=True, text=True,
    )
    cells = {f"{a}:{b}" for a, b in re.findall(r"CELL (\S+):(\S+) DISPATCHED", r.stdout)}
    if not cells:
        said = (r.stderr or r.stdout).strip().splitlines()
        tail = "\n      ".join(said[-6:]) if said else "(it said nothing at all)"
        print("every-cell-is-declared: FAIL")
        print(
            "  - the table would not answer: `cargo test -p smix-adapter-maestro "
            "--test it every_cell_is_a_decision::print_the_table` printed no CELL "
            "lines, so there was nothing to check the runtime against.\n"
            f"      {tail}"
        )
        sys.exit(1)
    _CELLS_CACHE["cells"] = cells
    return cells


def read_runtime(root: str):
    """(arms, helper source, problems): runtime.rs and every file under runtime/, production half."""
    arms, _, problems = _step_arms.arms(root)
    helpers_src = "".join("\n" + production_half(rel, root) for rel in _step_arms.files(root))
    for slot, names in sorted(SLOT_ARMS.items()):
        for a in names:
            if a not in arms:
                problems.append(
                    f"the join says {slot} is served by Step::{a} and the runtime has no arm "
                    f"for it. A missing arm reads as an empty one and excuses the cell."
                )
    # The join names helpers and files, and a name that means nothing
    # reads exactly like a name that is satisfied: `fn_body` returns ""
    # for a helper that has been renamed away, and the cell then passes
    # on whatever its sibling helper happens to contain. Both of these
    # had gone stale within one version — `evaluate_run_flow_gate` was
    # renamed and `scroll_until_visible_with_ocr` deleted — and this
    # scan went on printing clean.
    for slot, helpers in sorted(SLOT_HELPERS.items()):
        for helper in helpers:
            if not fn_body(helpers_src, helper):
                problems.append(
                    f"the join says {slot} is served by `{helper}` and neither runtime.rs "
                    f"nor runtime/ has such a function. A helper that is gone excuses the cell "
                    f"instead of checking it."
                )
    return arms, helpers_src, problems


def main() -> int:
    table = read_table()
    arms, helpers_src, problems = read_runtime(ROOT)

    handed_out = set(re.findall(r"Slot::([A-Za-z]+)", block(table, "pub fn slots(")))
    listed = set(re.findall(r"Slot::([A-Za-z]+)", block(table, "pub const ALL: [Slot;", "[")))
    for name in sorted(handed_out - listed):
        problems.append(
            f"`slots()` hands out Slot::{name} and `Slot::ALL` does not list it — "
            f"every test that walks ALL has been walking past that slot."
        )
    for name in sorted(listed - handed_out):
        problems.append(
            f"`Slot::ALL` lists Slot::{name} and no step declares it. Either a step "
            f"should, or the slot is gone and the cells for it are answering about "
            f"nothing."
        )

    # Per cell, not per form. Asking "does runtime.rs read OCR
    # anywhere" passed a table that claimed five dispatches it did not
    # have — one reader in one verb made the answer yes for all of
    # them. That is the same shape as the defect the table exists for,
    # committed while building the table.
    #
    # A cell claims a dispatch; the arm that serves its slot has to
    # contain a reader for that form.
    for slot, rels in sorted(SLOT_READS_IN.items()):
        for rel in rels:
            if not production_half(rel).strip():
                problems.append(
                    f"the join sends {slot}'s reading to {rel}, which is missing or "
                    f"all test code. An empty file agrees with every cell."
                )

    for (slot, form), arm_names in CELL_ARMS.items():
        if not claims_dispatch(table, slot, form):
            continue
        readers = READS[form]
        bodies = "\n".join(arms.get(a, "") for a in arm_names)
        for helper in SLOT_HELPERS.get(slot, ()):
            bodies += "\n" + fn_body(helpers_src, helper)
        for rel in SLOT_READS_IN.get(slot, ()):
            bodies += "\n" + production_half(rel)
        if not any(re.search(rf"\b{re.escape(r)}\b", bodies) for r in readers):
            looked = list(arm_names) + list(SLOT_HELPERS.get(slot, ())) + list(
                SLOT_READS_IN.get(slot, ())
            )
            problems.append(
                f"the table says {slot} reads `{form}`, and none of {looked} "
                f"calls any of {list(readers)}. A cell that claims a dispatch "
                f"nothing performs is the table agreeing with itself."
            )

    if problems:
        print("every-cell-is-declared: FAIL")
        for p in problems:
            print(f"  - {p}")
        return 1

    print(
        f"every-cell-is-declared: clean — {len(listed)} slots, each declared by a step "
        f"and walked by the tests; every dispatched form has a reader in the arm, its "
        f"helpers, or the file the join follows it to"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
