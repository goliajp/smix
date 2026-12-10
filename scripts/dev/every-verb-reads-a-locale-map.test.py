#!/usr/bin/env python3
"""The locale-map gate reads arms wherever run_step routes them, and still goes red.

Each case copies the gate and its arm reader into a throwaway tree whose
runtime is split the way the flow runtime is: run_step routes, the family
methods hold the arms, check_selector_visible lives in a step module.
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
EXEMPT_ARMS = {
    "Repeat": "            Step::Repeat { selector } => self.run_repeat(selector).await,\n",
    "RunFlowInline": "            Step::RunFlowInline { when } => self.gate(when).await,\n",
    "RunFlowConditional": "            Step::RunFlowConditional { when } => self.gate(when).await,\n",
    "Optional": "            Step::Optional(inner) => Box::pin(self.run_step(inner, warnings)).await,\n",
}
PROBE = ("impl<'a, A: AppLike + ?Sized> Adapter<'a, A> {\n"
         "    async fn check_selector_visible(&mut self, selector: &Selector) -> bool {\n"
         "        let s = self.desugar_localized_text(selector);\n        self.app.sees(&s).await\n    }\n}\n")


def method(name, arms, tail=""):
    return f"    pub(super) async fn {name}{SIG}        match step {{\n{arms}{tail}        }}\n    }}\n"


def impl(*ms):
    return "impl<'a, A: AppLike + ?Sized> Adapter<'a, A> {\n" + "".join(ms) + "}\n"


def tree(visible=VISIBLE_OK, exempt=EXEMPT_ARMS):
    check = [v for v in ("AssertVisible",) if visible]
    rest = ["TapOn"] + list(exempt)
    variants = check + rest
    route = ""
    if check:
        route += "            Step::AssertVisible { .. } => self.run_check_step(step, warnings).await,\n"
    route += ("            " + " | ".join(f"Step::{v}" + ("(..)" if v == "Optional" else " { .. }") for v in rest)
              + " => self.run_other_step(step, warnings).await,\n")
    files = {
        f"{SRC}/lib.rs": "pub enum Step {\n" + "".join(f"    {v} {{}},\n" for v in variants) + "}\n",
        f"{SRC}/runtime.rs": "mod steps;\n",
        f"{SRC}/runtime/steps/mod.rs": impl(method("run_step", route)),
        f"{SRC}/runtime/steps/assert.rs": impl(
            *([method("run_check_step", visible, UNREACH)] if visible else []),
            method("run_other_step", TAP + "".join(exempt.values()), UNREACH),
        ),
        f"{SRC}/runtime/steps/tap.rs": PROBE,
    }
    d = tempfile.mkdtemp(dir=SCRATCH.name)
    for rel, body in files.items():
        p = os.path.join(d, rel)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "w", encoding="utf-8") as f:
            f.write(body)
    os.makedirs(os.path.join(d, "scripts", "dev"))
    for n in ("every-verb-reads-a-locale-map.py", "_step_arms.py", "_rust_production.py"):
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
               tree(), 0, ["clean — 3 selector-taking arms"])
    ok &= case("an arm that hands the selector straight to the app is named",
               tree(visible=VISIBLE_BARE), 1, ["AssertVisible passes the selector to `App::assert_visible`"])
    ok &= case("check_selector_visible is found in a step module",
               tree(), 0, must_not_say=["check_selector_visible is"])
    no_repeat = {k: v for k, v in EXEMPT_ARMS.items() if k != "Repeat"}
    ok &= case("an exempt variant with no arm is named",
               tree(exempt=no_repeat), 1, ["Repeat is exempt and has no arm"])
    print("=== every-verb-reads-a-locale-map.test:", "PASS" if ok else "FAIL", "===")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
