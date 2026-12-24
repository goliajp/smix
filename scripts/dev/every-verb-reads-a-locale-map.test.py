#!/usr/bin/env python3
"""The locale-map gate reads arms wherever run_step routes them, and still goes red.

Each case copies the gate and its arm reader into a throwaway tree whose
runtime is split the way the flow runtime is: run_step routes, the family
methods hold the arms, and what a condition goes through lives in modules
of its own.
"""

import os
import shutil
import subprocess
import sys
import tempfile

# everything this script makes goes under one directory, removed when it ends
SCRATCH = tempfile.TemporaryDirectory(prefix="smix-every-verb-reads-a-locale-map-test-")

HERE = os.path.dirname(os.path.abspath(__file__))
GATE = os.path.join(HERE, "every-verb-reads-a-locale-map.py")
SRC = "crates/smix-adapter-maestro/src"
SIG = "(\n        &mut self,\n        step: &Step,\n        warnings: &mut Vec<String>,\n    ) -> Result<RunStepReport, RunError> {\n"
UNREACH = "            _ => unreachable!(\"run_step routes only these steps here\"),\n"
VISIBLE_OK = ("            Step::AssertVisible { selector } => {\n"
              "                let s = self.desugar_localized_text(selector);\n"
              "                self.app.assert_visible(&s).await\n            }\n")
VISIBLE_BARE = "            Step::AssertVisible { selector } => self.app.assert_visible(selector).await,\n"
TAP = ("            Step::TapOn { selector } => {\n"
       "                let s = self.desugar_localized_text(selector);\n"
       "                self.app.tap(&s).await\n            }\n")
INPUTS = {
    "InputTextInto": ("            Step::InputTextInto(args) => {\n"
                      "                self.run_plain_input(&args.text, args.reads.as_deref(), Some(&args.selector), false, warnings).await\n"
                      "            }\n"),
    "SetText": ("            Step::SetText(args) => {\n"
                "                self.run_plain_input(&args.text, args.reads.as_deref(), args.selector.as_ref(), true, warnings).await\n"
                "            }\n"),
    "InputSecret": ("            Step::InputSecret(args) => {\n"
                    "                let into = args.selector.as_ref().map(|sel| self.desugar_localized_text(sel).into_owned());\n"
                    "                self.input_text(&text, into.as_ref(), \"inputSecret\", args.set, ask, warnings).await\n"
                    "            }\n"),
}
PLAIN_INPUT = ("    async fn run_plain_input(&mut self, text: &str, reads: Option<&str>, selector: Option<&Selector>,\n"
               "        set: bool, warnings: &mut Vec<String>) -> Result<RunStepReport, RunError> {\n"
               "        let into = selector.map(|sel| self.desugar_localized_text(sel).into_owned());\n"
               "        self.input_text(&text, into.as_ref(), verb, set, ask, warnings).await\n"
               "    }\n")
TYPED_INPUT = ("    async fn input_text(&mut self, text: &str, into: Option<&Selector>, verb: &str,\n"
               "        set: bool, ask: TypedAsk, warnings: &mut Vec<String>) -> Result<RunStepReport, RunError> {\n"
               "        let target = self.place_then_target(into, verb).await?;\n"
               "        self.app.fill(&target, text, &ask).await\n"
               "    }\n")
EXEMPT_ARMS = {
    "Repeat": "            Step::Repeat { selector } => self.run_repeat(selector).await,\n",
    "RunFlowInline": "            Step::RunFlowInline { when } => self.evaluate_optional_condition(when).await,\n",
    "RunFlowConditional": "            Step::RunFlowConditional { when } => self.evaluate_optional_condition(when).await,\n",
    "RunScript": "            Step::RunScript { when } => self.evaluate_condition(when).await,\n",
    "Optional": "            Step::Optional(inner) => Box::pin(self.do_step(inner, warnings)).await,\n",
}
CONDITION = ("    async fn run_repeat(&mut self, c: &FlowCondition) -> bool {\n        self.evaluate_condition(c).await\n    }\n"
             "    async fn evaluate_optional_condition(&mut self, c: &FlowCondition) -> bool {\n"
             "        self.evaluate_condition(c).await\n    }\n"
             "    async fn evaluate_condition(&mut self, c: &FlowCondition) -> bool {\n"
             "        !self.absent_now(c.visible).await && self.absent_now(c.not_visible).await\n    }\n")
ABSENT_NOW = ("    pub(crate) async fn absent_now(&self, sel: &Selector) -> Result<bool, RunError> {\n"
              "        let sel = self.with_session_locale(&self.desugar_localized_text(sel));\n"
              "        absence::now(self.app, &sel).await\n    }\n")
DO_STEP = ("    pub(crate) async fn do_step(&mut self, step: &Step, warnings: &mut Vec<String>)"
           " -> Result<RunStepReport, RunError> {\n        self.run_step(step, warnings).await\n    }\n")


def method(name, arms, tail=""):
    return f"    pub(super) async fn {name}{SIG}        match step {{\n{arms}{tail}        }}\n    }}\n"


def impl(*ms):
    return "impl<'a, A: AppLike + ?Sized> Adapter<'a, A> {\n" + "".join(ms) + "}\n"


def tree(visible=VISIBLE_OK, exempt=EXEMPT_ARMS, inputs=INPUTS, plain_input=PLAIN_INPUT, typed_input=TYPED_INPUT,
         condition=CONDITION, absent_now=ABSENT_NOW):
    check = [v for v in ("AssertVisible",) if visible]
    rest = ["TapOn"] + list(inputs) + list(exempt)
    variants = check + rest
    route = ""
    if check:
        route += "            Step::AssertVisible { .. } => self.run_check_step(step, warnings).await,\n"
    tuple_variants = set(inputs) | {"Optional"}
    route += ("            " + " | ".join(f"Step::{v}" + ("(..)" if v in tuple_variants else " { .. }") for v in rest)
              + " => self.run_other_step(step, warnings).await,\n")
    files = {
        f"{SRC}/lib.rs": "pub enum Step {\n" + "".join(f"    {v} {{}},\n" for v in variants) + "}\n",
        f"{SRC}/runtime.rs": "mod steps;\n",
        f"{SRC}/runtime/steps/mod.rs": impl(method("run_step", route)),
        f"{SRC}/runtime/steps/assert.rs": impl(
            *([method("run_check_step", visible, UNREACH)] if visible else []),
            method("run_other_step", TAP + "".join(inputs.values()) + "".join(exempt.values()), UNREACH),
        ),
        f"{SRC}/runtime/steps/input.rs": impl(plain_input),
        f"{SRC}/runtime/typed_into_mask.rs": impl(typed_input),
        f"{SRC}/runtime/steps/control.rs": impl(condition),
        f"{SRC}/runtime/absent.rs": impl(absent_now),
        f"{SRC}/runtime/untouched.rs": impl(DO_STEP),
    }
    d = tempfile.mkdtemp(dir=SCRATCH.name)
    for rel, body in files.items():
        p = os.path.join(d, rel)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "w", encoding="utf-8") as f:
            f.write(body)
    os.makedirs(os.path.join(d, "scripts", "dev"))
    for n in ("every-verb-reads-a-locale-map.py", "_step_arms.py", "_rust_production.py", "_shared_lookup.py"):
        if os.path.isfile(os.path.join(HERE, n)):
            shutil.copy(os.path.join(HERE, n), os.path.join(d, "scripts", "dev", n))
    return d


def run(root):
    p = subprocess.run([sys.executable, os.path.join(root, "scripts", "dev", "every-verb-reads-a-locale-map.py")],
                       capture_output=True, text=True)
    return p.returncode, p.stdout + p.stderr


def case(name, root, want, must_say=(), must_not_say=()):
    rc, out = run(root)
    bad = ("Traceback" in out and "red by raising") or (rc != want and f"exit {rc}, wanted {want}") \
        or next((f"does not say {s!r}" for s in must_say if s not in out), None) \
        or next((f"says {s!r}" for s in must_not_say if s in out), None)
    print(f"  {'FAIL' if bad else 'ok  '} {name}" + (f": {bad}\n{out}" if bad else ""))
    return not bad


def main():
    if not os.path.isfile(GATE):
        print("RED: every-verb-reads-a-locale-map.py does not exist")
        return 1
    ok = True
    ok &= case("the split shape with every arm desugaring is clean, and counts what it was given",
               tree(), 0, ["clean — 6 selector-taking arms"])
    ok &= case("an arm that hands the selector straight to the app is named",
               tree(visible=VISIBLE_BARE), 1, ["AssertVisible passes the selector to `App::assert_visible`"])
    conditions = ("Repeat", "RunFlowInline", "RunFlowConditional", "RunScript")
    ok &= case("a condition that no longer desugars takes the cover from every arm that rests on it",
               tree(absent_now=ABSENT_NOW.replace("&self.desugar_localized_text(sel)", "sel")), 1,
               [f"{name} is exempt on the grounds that its" for name in conditions] + ["absent_now no longer desugars"])
    ok &= case("a condition's reader that is gone is named",
               tree(absent_now=ABSENT_NOW.replace("absent_now", "absent_then")), 1, ["runtime has no absent_now"])
    ok &= case("a condition that does not go to its reader is named",
               tree(condition=CONDITION.replace("self.absent_now(", "nothing(")), 1,
               ["evaluate_condition does not call absent_now"])
    ok &= case("a condition that hands one selector on raw is named",
               tree(condition=CONDITION.replace("!self.absent_now(c.visible)", "self.app.find(sel)")), 1,
               ["evaluate_condition passes a selector to `App::find`"])
    for name, way in (("Repeat", "self.run_repeat("), ("RunFlowInline", "self.evaluate_optional_condition("),
                      ("RunFlowConditional", "self.evaluate_optional_condition("),
                      ("RunScript", "self.evaluate_condition("), ("Optional", "self.do_step(")):
        arms = EXEMPT_ARMS | {name: EXEMPT_ARMS[name].replace(way, "nothing(")}
        ok &= case(f"{name} leaving the way its exemption names is named",
                   tree(exempt=arms), 1, [f"{name} is exempt on the grounds that", "and the arm does not call"])
    unlisted = {k: v for k, v in EXEMPT_ARMS.items() if k != "RunScript"} | {
        "Fixture": "            Step::Fixture { when } => self.evaluate_condition(when).await,\n"}
    ok &= case("an arm that reads a condition and is not listed is named",
               tree(exempt=unlisted), 1,
               ["Fixture reads a condition through evaluate_condition and is not in EXEMPT",
                "RunScript is exempt and has no arm"])
    no_repeat = {k: v for k, v in EXEMPT_ARMS.items() if k != "Repeat"}
    ok &= case("an exempt variant with no arm is named",
               tree(exempt=no_repeat), 1, ["Repeat is exempt and has no arm"])
    for name, original in (("InputTextInto", "Some(&args.selector)"), ("SetText", "args.selector.as_ref()")):
        inputs = INPUTS | {name: INPUTS[name].replace(original, "None")}
        ok &= case(f"{name} cannot hand no selector to the helper",
                   tree(inputs=inputs), 1, [f"{name} does not pass its selector to run_plain_input"])
    ok &= case("both inputs must desugar their named selector",
               tree(plain_input=PLAIN_INPUT.replace("self.desugar_localized_text(sel).into_owned()", "sel.clone()")),
               1, [f"{name}: run_plain_input does not desugar its selector" for name in ("InputTextInto", "SetText")])
    ok &= case("both inputs must send the desugared selector",
               tree(plain_input=PLAIN_INPUT.replace("into.as_ref()", "selector")),
               1, [f"{name}: run_plain_input does not pass the desugared selector" for name in ("InputTextInto", "SetText")])
    secret = INPUTS | {"InputSecret": INPUTS["InputSecret"].replace("into.as_ref()", "None")}
    ok &= case("a secret input must use the selector it desugared", tree(inputs=secret), 1,
               ["InputSecret: the arm does not pass the desugared selector to input_text"],
               ["InputTextInto:", "SetText:"])
    ok &= case("input_text must pass the requested field to placement",
               tree(typed_input=TYPED_INPUT.replace("place_then_target(into,", "place_then_target(None,")),
               1, [f"{name}: input_text does not hand its selector to place_then_target" for name in INPUTS])
    print("=== every-verb-reads-a-locale-map.test:", "PASS" if ok else "FAIL", "===")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
