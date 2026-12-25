#!/usr/bin/env python3
"""The cell-dispatch gate reads the runtime's whole module tree, and names what is missing.

Only the half that reads source: the gate is copied into a throwaway tree
and imported, so its ROOT is that tree, and `read_runtime` and
`cell_problems` are asked directly. The half that asks cargo for the table
runs in the gate itself. The cells are judged on a copy of this
repository's own source, whole and with one link of the chain taken out.
"""

import importlib.util
import os
import shutil
import sys
import tempfile

# everything this script makes goes under one directory, removed when it ends
SCRATCH = tempfile.TemporaryDirectory(prefix="smix-every-cell-is-declared-test-")

HERE = os.path.dirname(os.path.abspath(__file__))
GATE = os.path.join(HERE, "every-cell-is-declared.py")
SRC = "crates/smix-adapter-maestro/src"
SIG = "(\n        &mut self,\n        step: &Step,\n        warnings: &mut Vec<String>,\n    ) -> Result<RunStepReport, RunError> {\n"
UNREACH = "            _ => unreachable!(\"run_step routes only these steps here\"),\n"


def arm(v):
    return f"            Step::{v} {{ selector }} => {{\n                self.read(selector).await\n            }}\n"


def helper(name):
    return f"    async fn {name}(&mut self) -> bool {{\n        self.desugar_localized_text(x); true\n    }}\n"


def method(name, arms, tail=""):
    return f"    pub(super) async fn {name}{SIG}        match step {{\n{arms}{tail}        }}\n    }}\n"


def impl(*ms):
    return "impl<'a, A: AppLike + ?Sized> Adapter<'a, A> {\n" + "".join(ms) + "}\n"


def load(m, without_arm=None, tap_helper="run_tap"):
    variants = sorted({a for arms in m.SLOT_ARMS.values() for a in arms} - {without_arm})
    helpers = sorted({h for hs in m.SLOT_HELPERS.values() for h in hs} - {"run_tap"})
    route = "".join(f"            Step::{v} {{ .. }} => self.run_family_step(step, warnings).await,\n" for v in variants)
    files = {
        f"{SRC}/runtime.rs": "mod steps;\n",
        f"{SRC}/runtime/steps/mod.rs": impl(method("run_step", route)),
        f"{SRC}/runtime/steps/family.rs": impl(method("run_family_step", "".join(arm(v) for v in variants), UNREACH),
                                               *[helper(h) for h in helpers]),
        f"{SRC}/runtime/steps/tap.rs": impl(helper(tap_helper)),
    }
    d = tempfile.mkdtemp(dir=SCRATCH.name)
    for rel, body in files.items():
        p = os.path.join(d, rel)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "w", encoding="utf-8") as f:
            f.write(body)
    return d


def gate_in(d):
    os.makedirs(os.path.join(d, "scripts", "dev"), exist_ok=True)
    for n in ("every-cell-is-declared.py", "_shared_lookup.py", "_step_arms.py", "_rust_production.py"):
        if os.path.isfile(os.path.join(HERE, n)):
            shutil.copy(os.path.join(HERE, n), os.path.join(d, "scripts", "dev", n))
    spec = importlib.util.spec_from_file_location("cells_copy", os.path.join(d, "scripts", "dev", "every-cell-is-declared.py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


LOCATE = "crates/smix-driver/src/locate.rs"
OCR = "crates/smix-driver/src/ocr.rs"
TOUCHED = {"DragEnd", "TapOnTarget", "DoubleTapTarget", "LongPressTarget", "FillTarget"}
OCR_USERS = TOUCHED | {"AssertVisibleTarget"}
ANCHOR_USERS = TOUCHED
OCR_OF_ITS_OWN = {"SwipeOverTarget", "WaitVisibleTarget", "RunFlowGate", "ScrollTarget"}
LOOKUP_CELLS = {(s, "OcrText") for s in OCR_USERS} | {(s, "AnchorRelative") for s in ANCHOR_USERS}
GESTURE_CELLS = {(s, f) for s, f in LOOKUP_CELLS if s in TOUCHED}
FILL_LOOKUP = {(s, f) for s, f in LOOKUP_CELLS if s == "FillTarget"}
FILL_LOCALE = {("FillTarget", "LocalizedText")}
GATE_LOCALE = {("RunFlowGate", "LocalizedText")}
GATE_CELLS = GATE_LOCALE | {("RunFlowGate", "OcrText")}
READ = LOOKUP_CELLS | {(s, "OcrText") for s in OCR_OF_ITS_OWN} | FILL_LOCALE | GATE_LOCALE
INPUT = f"{SRC}/runtime/steps/input.rs"
TYPED_INTO = f"{SRC}/runtime/typed_into_mask.rs"
ABSENT = f"{SRC}/runtime/absent.rs"
CONTROL = f"{SRC}/runtime/steps/control.rs"

# (what is taken out, file, the text, what stands there instead, the cells that must be named)
BROKEN = [
    ("the shared lookup's ocr read", LOCATE, "one_place(p.text_by_ocr(ocr_text, locales).await?, ocr_text)", "nothing()",
     {(s, "OcrText") for s in TOUCHED}),
    ("the assertion's ocr read", OCR, "p.text_by_ocr(text, locales).await?.is_seen()", "nothing()",
     {("AssertVisibleTarget", "OcrText")}),
    ("the assertion's way to its look", f"{SRC}/runtime/steps/touch.rs", "smix_driver::ocr::text_seen_for(", "nothing(",
     {("AssertVisibleTarget", "OcrText")}),
    ("the shared lookup's anchor read", LOCATE, "match centre(p, anchor, tree).await? {", "match nothing() {",
     {(s, "AnchorRelative") for s in ANCHOR_USERS}),
    ("the lookup's ocr arm", LOCATE, "        Selector::OcrText {\n", "        Selector::Gone {\n",
     {(s, "OcrText") for s in TOUCHED}),
    ("the one-target entry calling the pass", LOCATE, "    locate_all_for(p, [target], bound)\n", "    nothing()\n",
     {(s, f) for s, f in GESTURE_CELLS if s != "DragEnd"}),
    ("the gesture entry calling the shared loop", LOCATE, "locate_all(p, targets, bound, LocateAs::Gesture)",
     "nothing()", GESTURE_CELLS),
    ("the shared loop looking up each gesture target", LOCATE, "one(p, target, &mut tree, last).await",
     "nothing()", GESTURE_CELLS),
    ("the flow's app answering the ocr read", f"{SRC}/drag.rs", "self.0.find_by_text_ocr(text, locales).await", "Ok(None)",
     {(s, "OcrText") for s in OCR_USERS}),
    ("the production AppLike's ocr reply", f"{SRC}/runtime/sdk_app.rs",
     "App::find_by_text_ocr(self, text, locales).await", "Ok(None)",
     {(s, "OcrText") for s in OCR_USERS | (OCR_OF_ITS_OWN - {"ScrollTarget"})}),
    ("anchors passing the guard", f"{SRC}/runtime/classes.rs",
     "Selector::OcrText { .. } | Selector::AnchorRelative { .. } |", "Selector::OcrText { .. } |",
     {(s, "AnchorRelative") for s in ANCHOR_USERS - {"DragEnd", "TapOnTarget"}}),
    ("the tap's ocr branch", f"{SRC}/runtime/steps/tap.rs", "let place = match self.point_for_unreadable(selector, look_for).await {",
     "let place = match nothing() {", {("TapOnTarget", "OcrText")}),
    ("the tap's anchor branch", f"{SRC}/runtime/steps/tap.rs", "let done = match smix_driver::locate_for(&target, selector, look_for).await {",
     "return match nothing() {", {("TapOnTarget", "AnchorRelative")}),
    ("the named input arm's way to its helper", INPUT, "Step::InputTextInto(args) => {\n                self.run_plain_input(",
     "Step::InputTextInto(args) => {\n                nothing(", FILL_LOOKUP | FILL_LOCALE),
    ("the set-text arm's way to its helper", INPUT, "Step::SetText(args) => {\n                self.run_plain_input(",
     "Step::SetText(args) => {\n                nothing(", FILL_LOOKUP | FILL_LOCALE),
    ("the secret input arm's way to its helper", INPUT, "self.input_text(&text, into.as_ref(), \"inputSecret\", args.set, ask, warnings)",
     "nothing()", FILL_LOOKUP | FILL_LOCALE),
    ("the secret input arm's prepared selector", INPUT, 'self.input_text(&text, into.as_ref(), "inputSecret"',
     'self.input_text(&text, None, "inputSecret"', FILL_LOOKUP | FILL_LOCALE),
    ("the input helper's named placement", TYPED_INTO, "self.place_then_target(into, verb).await?",
     "smix_sdk::focused()", FILL_LOOKUP | FILL_LOCALE),
    ("the input helper's selector passed to placement", TYPED_INTO, "self.place_then_target(into, verb).await?",
     "self.place_then_target(None, verb).await?", FILL_LOOKUP | FILL_LOCALE),
    ("the input helper's locale conversion", INPUT, "let into = selector.map(|sel| self.desugar_localized_text(sel).into_owned());",
     "let into = selector.cloned();", FILL_LOCALE),
    ("the swipe's ocr read", f"{SRC}/placed.rs", ".find_by_text_ocr(ocr_text, locales)", ".nothing()",
     {("SwipeOverTarget", "OcrText")}),
    ("the wait's ocr reads", f"{SRC}/runtime/not_visible.rs", "self.app.find_by_text_ocr(", "nothing(",
     {("WaitVisibleTarget", "OcrText")}),
    ("the condition's ocr reads", ABSENT, ".find_by_text_ocr(", ".nothing(", {("RunFlowGate", "OcrText")}),
    ("the condition's locale conversion", ABSENT, "&self.desugar_localized_text(sel)", "sel", GATE_LOCALE),
    ("the condition's way to its look", ABSENT, "this.look_once(sel)", "nothing()", {("RunFlowGate", "OcrText")}),
    ("the condition asking its selector", CONTROL, "self.absent_now(sel)", "nothing()", GATE_CELLS),
    ("the flow's arms asking their condition", CONTROL, "self.evaluate_optional_condition(", "nothing(", GATE_CELLS),
]


def real_tree():
    """This repository's runtime and the driver files the gate follows it to."""
    d = tempfile.mkdtemp(dir=SCRATCH.name)
    root = os.path.dirname(os.path.dirname(HERE))
    shutil.copytree(os.path.join(root, SRC), os.path.join(d, SRC))
    shutil.copytree(os.path.join(root, "crates/smix-driver/src"), os.path.join(d, "crates/smix-driver/src"))
    return d


def named(d):
    """The cells the gate names on `d`, each of READ being claimed."""
    m = gate_in(d)
    arms, src, problems = m.read_runtime(d)
    said = m.cell_problems(d, arms, src, lambda s, f: (s, f) in READ)
    return problems, {(s, f) for s, f in READ if any(x.startswith(f"the table says {s} reads `{f}`") for x in said)}


def main():
    if not os.path.isfile(GATE):
        print("RED: every-cell-is-declared.py does not exist")
        return 1
    real = gate_in(tempfile.mkdtemp(dir=SCRATCH.name))
    ok = True

    def check(name, d, test):
        nonlocal ok
        m = gate_in(d)
        if not hasattr(m, "read_runtime"):
            print(f"  FAIL {name}: the gate has no read_runtime(root)")
            ok = False
            return
        try:
            arms, src, problems = m.read_runtime(d)
        except Exception as e:  # a crash is not a verdict
            print(f"  FAIL {name}: red by raising, not by judging: {e!r}")
            ok = False
            return
        bad = test(arms, src, problems)
        print(f"  {'FAIL' if bad else 'ok  '} {name}" + (f": {bad}" if bad else ""))
        ok &= not bad

    check("run_tap two levels down is found", load(real),
          lambda a, s, p: p and f"problems on a complete tree: {p}")
    check("a renamed run_tap is named", load(real, tap_helper="run_tap_renamed"),
          lambda a, s, p: not any("served by `run_tap`" in x for x in p) and f"not named: {p}")
    check("a slot's arm that is gone is named", load(real, without_arm="CopyTextFrom"),
          lambda a, s, p: not any("Step::CopyTextFrom" in x and "no arm" in x for x in p) and f"not named: {p}")
    base = ("impl<'a, A: AppLike + ?Sized> Adapter<'a, A> {\n"
            + method("run_step", "".join(arm(v) for v in sorted({x for xs in real.SLOT_ARMS.values() for x in xs})))
            + "".join(helper(h) for h in sorted({h for hs in real.SLOT_HELPERS.values() for h in hs})) + "}\n")
    flat = tempfile.mkdtemp(dir=SCRATCH.name)
    os.makedirs(os.path.join(flat, SRC))
    with open(os.path.join(flat, SRC, "runtime.rs"), "w", encoding="utf-8") as f:
        f.write(base)
    split = load(real)
    check("the split tree reads the same arm text as run_step holding them all", split,
          lambda a, s, p: a != gate_in(flat).read_runtime(flat)[0] and "the two shapes read differently")
    lead = tempfile.mkdtemp(dir=SCRATCH.name)
    rel = os.path.join("crates", "smix-driver", "src", "scroll_until.rs")
    os.makedirs(os.path.join(lead, os.path.dirname(rel)))
    with open(os.path.join(lead, rel), "w", encoding="utf-8") as f:
        f.write("#[cfg(test)]\nmod t;\npub fn scroll_until() {\n    find_by_text_ocr();\n}\n")
    half = real.production_half(rel, lead)
    bad = "find_by_text_ocr" not in half and f"the production function after `mod t;` was not read: {half!r}"
    print(f"  {'FAIL' if bad else 'ok  '} production code after a leading test module is read" + (f": {bad}" if bad else ""))
    ok &= not bad

    moved = tempfile.mkdtemp(dir=SCRATCH.name)
    os.makedirs(os.path.join(moved, SRC, "selector_support"))
    with open(os.path.join(moved, SRC, "selector_support.rs"), "w", encoding="utf-8") as f:
        f.write("mod x;\npub use x::*;\n")
    with open(os.path.join(moved, SRC, "selector_support", "x.rs"), "w", encoding="utf-8") as f:
        f.write("pub fn slots(step: &Step) -> Vec<Slot> {\n    vec![Slot::TapOnTarget]\n}\n")
    m = gate_in(moved)
    text = m.read_table(moved) if hasattr(m, "read_table") else open(m.TABLE, encoding="utf-8").read()
    bad = "Slot::TapOnTarget" not in text and "`pub fn slots(` in selector_support/x.rs was not read"
    print(f"  {'FAIL' if bad else 'ok  '} the table read from selector_support/ as well" + (f": {bad}" if bad else ""))
    ok &= not bad
    problems, cells = named(real_tree())
    bad = (problems or cells) and f"{problems} {sorted(cells)}"
    print(f"  {'FAIL' if bad else 'ok  '} every claimed cell of this repository is read" + (f": {bad}" if bad else ""))
    ok &= not bad
    for what, rel, old, new, want in BROKEN:
        d = real_tree()
        with open(os.path.join(d, rel), encoding="utf-8") as f:
            text = f.read()
        bad = old not in text and f"{rel} has no {old!r} to take out"
        if not bad:
            with open(os.path.join(d, rel), "w", encoding="utf-8") as f:
                f.write(text.replace(old, new))
            _, cells = named(d)
            bad = cells != want and f"named {sorted(cells)}, wanted {sorted(want)}"
        print(f"  {'FAIL' if bad else 'ok  '} without {what}, its cells are named" + (f": {bad}" if bad else ""))
        ok &= not bad
    print("=== every-cell-is-declared.test:", "PASS" if ok else "FAIL", "===")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
