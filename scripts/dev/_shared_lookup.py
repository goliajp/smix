"""Whether a step's arm reaches the lookup every gesture shares, for one form.

A tap, a double tap, a long press and a fill on `ocrText` hand their selector to `smix_driver::locate_for`, whose one pass over the
targets holds an arm per form. So "this arm reads OCR" is three facts in a
row, and each is read from the source: the step's arm calls its way to
`locate_for` for that form, the lookup's own arm for the form does the
reading, and the flow's app answers that reading with the real call.

An assertion asks only whether the words are there, so it goes to
`text_seen_for` instead: the look that does the reading, answered the same.
"""

from __future__ import annotations

import os
import re

from _rust_production import balanced, strip_comments, without_test_items

LOCATE = os.path.join("crates", "smix-driver", "src", "locate.rs")
OCR = os.path.join("crates", "smix-driver", "src", "ocr.rs")
FLOW_SRC = os.path.join("crates", "smix-adapter-maestro", "src")
ANSWERS = os.path.join(FLOW_SRC, "drag.rs")
SDK_APP = os.path.join(FLOW_SRC, "runtime", "sdk_app.rs")
ENTRY = "locate_for"
PASS = "locate_all_for"
SEEN = "text_seen_for"
GUARD = "names_a_point_off_the_tree"
# the calls the arm of each form makes to read it
FORM_READS = {
    "OcrText": ("text_by_ocr",),
    "AnchorRelative": ("centre", "point"),
}


def calls(text: str, name: str) -> bool:
    return bool(re.search(rf"\b{re.escape(name)}\s*\(", text))


def body_of(src: str, name: str) -> str:
    """The body of `fn name`, or empty when it is gone; comments are out of `src` already."""
    m = re.search(rf"\bfn {re.escape(name)}\s*[(<]", src)
    if not m:
        return ""
    at = balanced(src, src.index("(", m.start()))
    while (delimiter := re.search(r"[\[({;]", src[at:])) is not None:
        at += delimiter.start()
        if src[at] == "{":
            return src[at:balanced(src, at)]
        if src[at] == ";":
            break
        # An array return type can contain a semicolon before the body.
        at = balanced(src, at)
    return ""


def passes_typed_target(body: str) -> bool:
    """The typed input call receives the selector prepared in `into`."""
    return bool(re.search(r"\bself\s*\.\s*input_text\(\s*&text\s*,\s*into\.as_ref\(\)\s*,", body))


def places_typed_target(src: str) -> bool:
    """The input helper uses its target argument to select where to type."""
    return bool(re.search(r"\blet target\s*=\s*self\s*\.\s*place_then_target\(\s*into\s*,\s*verb\s*\)"
                          r"\s*\.await\?\s*;", body_of(src, "input_text")))


def without_other_forms(body: str, form: str) -> str:
    """`body` with every `if let Selector::X` block blanked whose X is not `form`."""
    out, at = [], 0
    for m in re.finditer(r"\bif let Selector::(\w+)\s*\{", body):
        if m.start() < at or m.group(1) == form:
            continue
        opened = body.index("{", balanced(body, m.end() - 1))
        end = balanced(body, opened)
        out.append(body[at : m.start()])
        at = end
    return "".join(out + [body[at:]])


def lets_through(src: str, form: str) -> bool:
    """Does the guard in front of the lookup answer true for `form`?"""
    return any(
        "true" == rhs.strip() and f"Selector::{form} " in pat
        for pat, rhs in re.findall(r"((?:\|?\s*Selector::\w+ \{ \.\. \}\s*)+)=>\s*(\w+)", body_of(src, GUARD))
    )


def reached(arm: str, helpers, src: str, form: str) -> str:
    """`arm` and every helper its calls arrive at for `form`, joined."""
    text, left = without_other_forms(arm, form), list(helpers)
    while True:
        nxt = next((h for h in left if calls(text, h)), None)
        if nxt is None:
            return text
        left.remove(nxt)
        body = body_of(src, nxt)
        if calls(body, GUARD) and not lets_through(src, form):
            body = ""
        text += "\n" + without_other_forms(body, form)


def form_arm(body: str, form: str) -> str:
    """The lookup's match arm for `form`, or empty."""
    segs = re.split(r"^(?=        Selector::)", body, flags=re.M)
    return next((s for s in segs if f"Selector::{form} " in s.split("=>", 1)[0] and "=>" in s), "")


def production(root: str, rel: str) -> str:
    try:
        return strip_comments(without_test_items(open(os.path.join(root, rel), encoding="utf-8").read()))
    except OSError:
        return ""


def impl_body(src: str, header: str) -> str:
    at = re.search(header + r"\s*\{", src)
    return src[at.end() - 1 : balanced(src, at.end() - 1)] if at else ""


def why_sdk_cannot_read_ocr(root: str):
    """Whether the production AppLike answers OCR with the SDK call."""
    sdk = impl_body(production(root, SDK_APP), r"\bimpl AppLike for App")
    if not calls(body_of(sdk, "find_by_text_ocr"), "App::find_by_text_ocr"):
        return f"`AppLike::find_by_text_ocr` for `App` in {SDK_APP} does not call `App::find_by_text_ocr`"
    return None


def why_not_read(root: str, form: str, entry: str):
    """What breaks between the entry to the lookup and the reading of `form`, or None."""
    if entry == SEEN:
        if form != "OcrText":
            return f"`{SEEN}` reads text on the screen, not `{form}`"
        if not calls(body_of(production(root, OCR), SEEN), "text_by_ocr"):
            return f"`{SEEN}` in {OCR} does not call `text_by_ocr`"
        return why_flow_cannot_read_ocr(root)
    lookup = production(root, LOCATE)
    links = [(PASS, "locate_all"), ("locate_all", "one")]
    if entry == ENTRY:
        links.insert(0, (ENTRY, PASS))
    for caller, callee in links:
        if not calls(body_of(lookup, caller), callee):
            return f"`{caller}` in {LOCATE} does not call `{callee}`"
    arm = form_arm(body_of(lookup, "one"), form)
    missing = [r for r in FORM_READS[form] if not calls(arm, r)]
    if missing:
        return f"the pass in {LOCATE} has no `{form}` arm calling {missing}"
    return why_flow_cannot_read_ocr(root) if form == "OcrText" else None


def why_flow_cannot_read_ocr(root: str):
    """Whether the flow's app answers the driver's OCR read with the real call."""
    flow = impl_body(production(root, ANSWERS), r"\bPlaces for Through<[^{]*>")
    if not calls(body_of(flow, "text_by_ocr"), "find_by_text_ocr"):
        return f"`Through::text_by_ocr` in {ANSWERS} does not call `find_by_text_ocr`"
    return why_sdk_cannot_read_ocr(root)
