#!/usr/bin/env python3
"""A locale map is a selector spelling, so every verb has to read it.

`localizedText:` is rewritten to a plain `Text` selector by
`desugar_localized_text` — a pure function of the current locale, with
no device work and no new capability behind it. Three of the twelve
verbs that take a selector called it. The other nine handed the locale
map straight to the resolver, which matches nothing against it, so the
same element was found by `assertVisible` and not found by
`longPressOn` — measured on emulator-5554 with both flows naming the
same string.

That is the shape this whole release is about: a rewrite that only some
call sites perform. A comment cannot hold the line and neither can a
list; the arms are re-derived here on every run.

A verb that genuinely must not desugar says so in EXEMPT with a reason,
and the reason is checked from the other side: an exempt arm that calls
the desugar anyway is a stale exemption, not a safe one.
"""

import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import _step_arms  # noqa: E402
from _rust_production import strip_comments, without_test_items  # noqa: E402
from _shared_lookup import body_of, calls, passes_typed_target, places_typed_target  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

# Arms that take a selector and must not desugar, with why.
EXEMPT = {
    "Repeat": "its `while` selectors go through absent_now, which desugars for itself",
    "RunFlowInline": "its `when` selectors go through absent_now, which desugars for itself",
    "RunFlowConditional": "its `when` selectors go through absent_now, which desugars for itself",
    "RunScript": "its `when` selectors go through absent_now, which desugars for itself",
    # `optional: true` on a check: the arm runs the wrapped step through
    # run_step, whose own arm desugars
    "Optional": "it runs the wrapped step through run_step, whose arm desugars",
}

# The helpers between an exempt arm and what desugars for it, in call order.
EXEMPT_WAYS = {
    "Repeat": ("run_repeat", "evaluate_condition", "absent_now"),
    "RunFlowInline": ("evaluate_optional_condition", "evaluate_condition", "absent_now"),
    "RunFlowConditional": ("evaluate_optional_condition", "evaluate_condition", "absent_now"),
    "RunScript": ("evaluate_condition", "absent_now"),
    "Optional": ("do_step", "run_step"),
}

# What reads a condition's selectors: an arm that calls one of these has
# selectors that its own body never names, so only the walk above sees them.
CONDITION_READERS = ("run_repeat", "evaluate_optional_condition", "evaluate_condition")


def exemption_problems(name, arm, source):
    """What breaks between an exempt arm and the desugar its exemption rests on."""
    caller, body = "the arm", strip_comments(arm)
    for callee in EXEMPT_WAYS[name]:
        if not calls(body, callee):
            return [f"{name} is exempt on the grounds that {EXEMPT[name]} — and {caller} does not call {callee}"]
        caller, body = callee, body_of(source, callee)
        if not body:
            return [f"{name} is exempt on the grounds that {EXEMPT[name]} — and runtime has no {callee}"]
        # a condition has two selectors, and either could be handed on raw
        bare = re.findall(r"self\s*\.\s*app\s*\.\s*([a-z_]+)\s*\(\s*&?sel\b", body)
        if callee != "run_step" and bare:
            return [f"{name}: {callee} passes a selector to `App::{bare[0]}` without desugaring it"]
    if caller == "absent_now" and "desugar_localized_text" not in body:
        return [
            f"{name} is exempt on the grounds that {EXEMPT[name]} — and absent_now no longer "
            "desugars: a condition with `localizedText:` matches nothing, so `notVisible` "
            "holds because the question went unasked"
        ]
    return []


PLAIN_INPUT_TARGETS = {
    "InputTextInto": r"Some\(\s*&args\.selector\s*\)",
    "SetText": r"args\.selector\.as_ref\(\s*\)",
}
TYPED_INPUTS = set(PLAIN_INPUT_TARGETS) | {"InputSecret"}


def typed_input_problems(name, arm, source):
    if name == "InputSecret":
        selected = r"args\s*\.\s*selector\s*\.\s*as_ref\(\)"
        sender, body = "the arm", arm
    else:
        target = PLAIN_INPUT_TARGETS[name]
        if not re.search(r"\bself\s*\.\s*run_plain_input\(\s*&args\.text\s*,\s*args\.reads\.as_deref\(\)\s*,\s*"
                         + target + r"\s*,", arm):
            return [f"{name} does not pass its selector to run_plain_input"]
        selected = "selector"
        sender, body = "run_plain_input", body_of(source, "run_plain_input")
    if not re.search(r"\blet into\s*=\s*" + selected + r"\s*\.\s*map\(\s*\|sel\|\s*"
                     r"self\.desugar_localized_text\(\s*sel\s*\)\.into_owned\(\)\s*\)\s*;", body):
        return [f"{name}: {sender} does not desugar its selector"]
    if not passes_typed_target(body):
        return [f"{name}: {sender} does not pass the desugared selector to input_text"]
    if not places_typed_target(source):
        return [f"{name}: input_text does not hand its selector to place_then_target"]
    return []


def selector_problems(name, body, source):
    # A verb can desugar one call and pass the raw selector to another.
    # Whitespace around dots also covers a rustfmt-wrapped call.
    bare = re.findall(r"self\s*\.\s*app\s*\.\s*([a-z_]+)\s*\(\s*&?selector\b", body)
    desugars = "desugar_localized_text" in body
    if name in EXEMPT:
        return [f"{name} is exempt on the grounds that {EXEMPT[name]} — but it "
                "calls the desugar. The exemption has expired; drop it."] if desugars else []
    problems = [
        f"{name} passes the selector to `App::{call}` without desugaring it, "
        "so `localizedText:` reaches the resolver as a locale map and matches "
        "nothing. The same element is found by a verb that does desugar."
        for call in bare
    ]
    if name in TYPED_INPUTS:
        problems += typed_input_problems(name, body, source)
    elif not bare and not desugars:
        problems.append(f"{name} takes a selector and neither desugars it nor passes it to an "
                        "App call this can see. Either it desugars, or it belongs in EXEMPT with a reason.")
    return problems


def main() -> int:
    all_arms, _, unread = _step_arms.arms(ROOT)
    variants = _step_arms.enum_variants(ROOT)
    missing = sorted(set(variants) - all_arms.keys())
    extra = sorted(all_arms.keys() - set(variants))
    if unread or not variants or missing or extra:
        print(
            f"every-verb-reads-a-locale-map: CANNOT RUN — found {len(all_arms)} arms for "
            f"{len(variants)} `Step` variants. Missing arms: {missing}. Undeclared arms: {extra}.",
            file=sys.stderr,
        )
        for p in unread:
            print(f"  - {p}", file=sys.stderr)
        return 1

    problems: list[str] = []
    checked = 0

    runtime = []
    for rel in _step_arms.files(ROOT):
        text = open(os.path.join(ROOT, rel), encoding="utf-8").read()
        runtime.append(without_test_items(strip_comments(text)))
    source = "\n".join(runtime)
    # The exemption of an arm is the whole of its protection, so the way to
    # what desugars for it is walked rather than trusted.
    for name in sorted(set(EXEMPT) & set(all_arms)):
        problems += exemption_problems(name, all_arms[name], source)
    for name in sorted(set(EXEMPT) - set(all_arms)):
        problems.append(f"{name} is exempt and has no arm: the exemption excuses nothing")
    for name, body in sorted(all_arms.items()):
        body = strip_comments(body)
        reads = [c for c in CONDITION_READERS if calls(body, c)]
        if reads and name not in EXEMPT:
            problems.append(f"{name} reads a condition through {reads[0]} and is not in EXEMPT: the "
                            "way from a condition to what desugars it is walked for listed arms only")
        if "selector" not in body and name not in TYPED_INPUTS:
            continue
        checked += 1
        problems += selector_problems(name, body, source)

    if problems:
        print("every-verb-reads-a-locale-map: FAIL")
        for p in problems:
            print(f"  - {p}")
        return 1
    print(
        f"every-verb-reads-a-locale-map: clean — {checked} selector-taking arms, "
        f"{len(EXEMPT)} exempt and each still unable to desugar"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
