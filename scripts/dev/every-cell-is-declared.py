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
import _shared_lookup  # noqa: E402
import _step_arms  # noqa: E402
from _rust_production import strip_comments, without_test_items  # noqa: E402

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
    "OcrText": ("find_by_text_ocr", "find_text_by_ocr"),
    "LocalizedText": ("desugar_localized_text",),
    # read by the shared lookup only (`_shared_lookup`)
    "AnchorRelative": (),
}

# Which run_step arm serves which slot. The runtime dispatches by Step,
# the table decides by slot, and this is the join — kept here because
# neither side can derive it: a slot is a position inside a verb.
# A slot's dispatch can live some calls down: `Step::TapOn`'s arm calls
# `run_tap`, which hands what the tree cannot read to the shared lookup.
# A helper counts only when the arm's calls arrive at it.
SLOT_HELPERS = {
    "TapOnTarget": ("run_tap", "point_for_unreadable"),
    "DoubleTapTarget": ("double_tap_on", "point_for_unreadable"),
    "LongPressTarget": ("long_press_on", "point_for_unreadable"),
    "FillTarget": ("run_plain_input", "input_text", "place_then_target", "point_for_unreadable"),
    "AssertVisibleTarget": ("text_is_seen",),
    "DragEnd": ("ends_at",),
    "ShownTarget": ("run_stays", "wait_until_shown"),
    "StaysNotVisibleTarget": ("run_stays",),
    "StaysVisibleTarget": ("run_stays",),
    "SwipeOverTarget": ("swipe_ends",),
    "WaitVisibleTarget": ("wait_for_visible_with_ocr",),
    "RunFlowGate": ("evaluate_optional_condition", "evaluate_condition", "absent_now", "look_once"),
}

# Helpers next to the action they serve, outside the runtime module.
PLACEMENT_SOURCES = ("drag.rs", "placed.rs")

# Scroll's reading lives in the driver's loop.
SLOT_READS_IN = {
    "ScrollTarget": (os.path.join("crates", "smix-driver", "src", "scroll_until.rs"),),
}
SLOT_ARMS = {
    "TapOnTarget": ("TapOn",),
    "RepeatTapTarget": ("RepeatTap",),
    "DoubleTapTarget": ("DoubleTapOn",),
    "LongPressTarget": ("LongPressOn",),
    "FillTarget": ("InputTextInto", "SetText", "InputSecret"),
    "CopyTextSource": ("CopyTextFrom",),
    "AssertVisibleTarget": ("AssertVisible",),
    "AssertNotVisibleTarget": ("AssertNotVisible",),
    "WaitVisibleTarget": ("ExtendedWaitUntil",),
    "WaitNotVisibleTarget": ("ExtendedWaitUntil",),
    "ScrollTarget": ("ScrollUntilVisible",),
    "RunFlowGate": ("RunFlowInline", "RunFlowConditional"),
    "AnnotationAnchor": ("TakeScreenshot",),
    "BoundsTarget": ("RememberBounds", "AssertBoundsUnchanged", "AssertVideo"),
    "DragEnd": ("Drag",),
    "HoverTarget": ("HoverOn",),
    "MouseTarget": ("RightClickOn", "MouseWheel", "MouseDrag"),
    "NeverVisibleTarget": ("NeverVisible",),
    "PinchTarget": ("Pinch",),
    "ShownTarget": ("ExtendedWaitUntilShown", "Stays"),
    "StaysNotVisibleTarget": ("Stays",),
    "StaysVisibleTarget": ("Stays",),
    "SwipeOverTarget": ("SwipeOver",),
}
CELL_ARMS = {
    (slot, form): arms for slot, arms in SLOT_ARMS.items()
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


def production_half(rel: str, root: str = ROOT) -> str:
    """A file's production text (each `#[cfg(test)]` item blanked), or empty when it is gone."""
    try:
        return without_test_items(open(os.path.join(root, rel), encoding="utf-8").read())
    except OSError:
        return ""


def _dispatched_cells() -> set[tuple[str, str]]:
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
    import subprocess

    r = subprocess.run(
        ["cargo", "test", "-p", "smix-adapter-maestro", "--test", "it", "--",
         "--nocapture", "--exact", "every_cell_is_a_decision::print_the_table"],
        cwd=ROOT, capture_output=True, text=True,
    )
    cells = set(re.findall(r"CELL (\S+):(\S+) DISPATCHED", r.stdout))
    if r.returncode != 0 or not cells:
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
    return cells


def read_runtime(root: str):
    """(arms, helper source, problems), from the production code."""
    arms, _, problems = _step_arms.arms(root)
    files = _step_arms.files(root) + [
        os.path.join(_step_arms.SRC, name) for name in PLACEMENT_SOURCES
    ]
    helpers_src = strip_comments(
        "".join("\n" + production_half(rel, root) for rel in files)
    )
    for slot, names in sorted(SLOT_ARMS.items()):
        for a in names:
            if a not in arms:
                problems.append(
                    f"the join says {slot} is served by Step::{a} and the runtime has no arm "
                    f"for it. A missing arm reads as an empty one and excuses the cell."
                )
    # A missing helper must be reported even if one of its siblings still reads the form.
    for slot, helpers in sorted(SLOT_HELPERS.items()):
        for helper in helpers:
            if not _shared_lookup.body_of(helpers_src, helper):
                problems.append(
                    f"the join says {slot} is served by `{helper}` and neither runtime.rs "
                    f"nor runtime/ has such a function. A helper that is gone excuses the cell "
                    f"instead of checking it."
                )
    return arms, helpers_src, problems


def why_cell_cannot_read(root, text, form):
    entry = next(
        (e for e in (_shared_lookup.ENTRY, _shared_lookup.PASS, _shared_lookup.SEEN) if _shared_lookup.calls(text, e)),
        None,
    )
    if form == "OcrText" and _shared_lookup.calls(text, "find_by_text_ocr"):
        return _shared_lookup.why_sdk_cannot_read_ocr(root)
    if any(_shared_lookup.calls(text, reader) for reader in READS[form]):
        return None
    if form in _shared_lookup.FORM_READS and entry:
        return _shared_lookup.why_not_read(root, form, entry)
    return "no direct read or call to the shared lookup"


def cell_problems(root: str, arms: dict, helpers_src: str, claimed) -> list:
    """Every joined cell `claimed(slot, form)` says is dispatched and nothing reads."""
    out = []
    for (slot, form), arm_names in CELL_ARMS.items():
        if not claimed(slot, form):
            continue
        helpers = SLOT_HELPERS.get(slot, ())
        rels = SLOT_READS_IN.get(slot, ())
        external = "".join("\n" + strip_comments(production_half(rel, root)) for rel in rels)
        # Each typing variant can fill a named target independently.
        entries = [(a,) for a in arm_names] if slot == "FillTarget" else [arm_names]
        for entry_arms in entries:
            arm = strip_comments("\n".join(arms.get(a, "") for a in entry_arms))
            text = _shared_lookup.reached(arm, helpers, helpers_src, form)
            if entry_arms == ("InputSecret",) and not _shared_lookup.passes_typed_target(arm):
                why = "InputSecret does not pass the prepared selector to input_text"
            elif slot == "FillTarget" and not _shared_lookup.places_typed_target(helpers_src):
                why = "input_text does not hand its selector to place_then_target"
            else:
                why = why_cell_cannot_read(root, text + external, form)
            if why is not None:
                out.append(
                    f"the table says {slot} reads `{form}`, and {[*entry_arms, *helpers, *rels]} "
                    f"cannot read it: {why}. A cell that claims a dispatch "
                    f"nothing performs is the table agreeing with itself."
                )
    return out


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

    for slot, rels in sorted(SLOT_READS_IN.items()):
        for rel in rels:
            if not production_half(rel).strip():
                problems.append(
                    f"the join sends {slot}'s reading to {rel}, which is missing or "
                    f"all test code. An empty file agrees with every cell."
                )

    dispatched = _dispatched_cells()
    for slot, form in sorted(dispatched - CELL_ARMS.keys()):
        problems.append(f"the table dispatches {slot}:{form}, and the runtime join omits it")
    problems += cell_problems(ROOT, arms, helpers_src, lambda s, f: (s, f) in dispatched)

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
