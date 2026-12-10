#!/usr/bin/env python3
"""The step-arm reader reads both shapes alike, and says so when routes and arms disagree."""

import importlib.util
import os
import sys
import tempfile

# everything this script makes goes under one directory, removed when it ends
SCRATCH = tempfile.TemporaryDirectory(prefix="smix-step_arms-test-")

HERE = os.path.dirname(os.path.abspath(__file__))
READER = os.path.join(HERE, "_step_arms.py")
SRC = "crates/smix-adapter-maestro/src"

SIG = "(\n        &mut self,\n        step: &Step,\n        warnings: &mut Vec<String>,\n    ) -> Result<RunStepReport, RunError> {\n"
TAP = "            Step::TapOn { selector } => {\n                let s = self.desugar_localized_text(selector);\n                self.app.tap(&s).await\n            }\n"
HOVER = "            Step::HoverAway => self.app.hover_away().await,\n"
SWIPE = "            Step::Swipe(dir) => self.app.swipe(*dir).await,\n"


def method(name, arms, tail="", pub=""):
    return f"    {pub}async fn {name}{SIG}        match step {{\n{arms}{tail}        }}\n    }}\n"


def impl(*methods):
    return "impl<'a, A: AppLike + ?Sized> Adapter<'a, A> {\n" + "".join(methods) + "}\n"


BASE_SHAPE = {f"{SRC}/runtime.rs": impl(method("run_step", TAP + HOVER + SWIPE))}
UNREACH = "            _ => unreachable!(\"run_step routes only touch steps here\"),\n"
ROUTE = ("            Step::TapOn { .. } => self.run_tap_step(step, warnings).await,\n"
         "            Step::HoverAway | Step::Swipe(..) => self.run_gesture_step(step, warnings).await,\n")


def split_shape(tap_arms=TAP, gesture_arms=HOVER + SWIPE):
    return {
        f"{SRC}/runtime.rs": "mod steps;\n",
        f"{SRC}/runtime/steps/mod.rs": impl(method("run_step", ROUTE, pub="pub(super) ")),
        f"{SRC}/runtime/steps/touch.rs": impl(
            method("run_tap_step", tap_arms, UNREACH, "pub(super) "),
            method("run_gesture_step", gesture_arms, UNREACH, "pub(super) "),
        ),
    }


def load():
    spec = importlib.util.spec_from_file_location("step_arms", READER)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def tree(files):
    d = tempfile.mkdtemp(dir=SCRATCH.name)
    for rel, body in files.items():
        p = os.path.join(d, rel)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "w", encoding="utf-8") as f:
            f.write(body)
    return d


def main():
    if not os.path.isfile(READER):
        print("RED: _step_arms.py does not exist")
        return 1
    m = load()
    ok = True

    def check(name, cond, detail):
        nonlocal ok
        print(f"  {'ok  ' if cond else 'FAIL'} {name}" + ("" if cond else f": {detail}"))
        ok &= bool(cond)

    files = {
        f"{SRC}/lib.rs": "mod steps;\npub use steps::Step;\n",
        f"{SRC}/steps.rs": "pub enum Step {\n    TapOn(TapOnArgs),\n    Scroll,\n}\n",
        f"{SRC}/orphan.rs": "pub enum Step {\n    Stale,\n}\n",
    }
    names = m.enum_variants(tree(files))
    check("only the declared Step module supplies the variants", names == ["TapOn", "Scroll"], names)
    files[f"{SRC}/lib.rs"] = "// mod steps;\n"
    names = m.enum_variants(tree(files))
    check("a disconnected enum is not read", not names, names)
    base_arms, base_held, base_p = m.arms(tree(BASE_SHAPE))
    check("the base shape reads every arm", not base_p and sorted(base_arms) == ["HoverAway", "Swipe", "TapOn"],
          (sorted(base_arms), base_p))
    split_arms, held, p = m.arms(tree(split_shape()))
    check("the split shape reads the same arms, word for word", not p and split_arms == base_arms,
          (split_arms, p))
    check("the split shape knows which method holds each arm",
          held == {"TapOn": "run_tap_step", "HoverAway": "run_gesture_step", "Swipe": "run_gesture_step"}, held)
    wrapped = split_shape()
    one_line = "            Step::HoverAway | Step::Swipe(..) => self.run_gesture_step(step, warnings).await,\n"
    wrapped[f"{SRC}/runtime/steps/mod.rs"] = wrapped[f"{SRC}/runtime/steps/mod.rs"].replace(
        one_line, "            Step::HoverAway\n            | Step::Swipe(..) => self.run_gesture_step(step, warnings).await,\n")
    assert one_line not in wrapped[f"{SRC}/runtime/steps/mod.rs"], "the fixture edit did not take"
    wrapped_arms, _, p = m.arms(tree(wrapped))
    check("a route written one alternative per line reads alike", not p and wrapped_arms == base_arms,
          (wrapped_arms, p))
    no_sink = split_shape()
    no_sink[f"{SRC}/runtime/steps/mod.rs"] = no_sink[f"{SRC}/runtime/steps/mod.rs"].replace(
        "self.run_gesture_step(step, warnings)", "self.run_gesture_step(step)")
    no_sink[f"{SRC}/runtime/steps/touch.rs"] = no_sink[f"{SRC}/runtime/steps/touch.rs"].replace(
        "async fn run_gesture_step(\n        &mut self,\n        step: &Step,\n        warnings: &mut Vec<String>,\n",
        "async fn run_gesture_step(\n        &mut self,\n        step: &Step,\n")
    assert "run_gesture_step(step)" in no_sink[f"{SRC}/runtime/steps/mod.rs"], "the fixture edit did not take"
    sink_arms, _, p = m.arms(tree(no_sink))
    check("a family without the warnings sink reads alike", not p and sink_arms == base_arms, (sink_arms, p))
    _, _, p = m.arms(tree(split_shape(tap_arms=TAP + SWIPE, gesture_arms=HOVER)))
    check("an arm in another method than its route is named",
          any("Step::Swipe is routed to run_gesture_step and its arm is in run_tap_step" in x for x in p), p)
    _, _, p = m.arms(tree(split_shape(gesture_arms=HOVER)))
    check("a routed variant with no arm is named",
          any("Step::Swipe is routed to run_gesture_step, which has no arm" in x for x in p), p)
    with_wild = split_shape()
    with_wild[f"{SRC}/runtime/steps/mod.rs"] = impl(method("run_step", ROUTE, UNREACH))
    _, _, p = m.arms(tree(with_wild))
    check("a `_ =>` arm in run_step is named", any("has a `_ =>` arm" in x for x in p), p)
    _, _, p = m.arms(tree({f"{SRC}/runtime.rs": "fn nothing() {}\n"}))
    check("no run_step is named, not read as zero arms", any("found 0 `async fn run_step(`" in x for x in p), p)
    print("=== _step_arms.test:", "PASS" if ok else "FAIL", "===")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
