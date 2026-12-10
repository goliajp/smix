#!/usr/bin/env python3
"""The cell-dispatch gate reads the runtime's whole module tree, and names what is missing.

Only the half that reads source: the gate is copied into a throwaway tree
and imported, so its ROOT is that tree, and `read_runtime` is asked
directly. The half that asks cargo for the table runs in the gate itself.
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
    for n in ("every-cell-is-declared.py", "_step_arms.py", "_rust_production.py"):
        if os.path.isfile(os.path.join(HERE, n)):
            shutil.copy(os.path.join(HERE, n), os.path.join(d, "scripts", "dev", n))
    spec = importlib.util.spec_from_file_location("cells_copy", os.path.join(d, "scripts", "dev", "every-cell-is-declared.py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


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
    print("=== every-cell-is-declared.test:", "PASS" if ok else "FAIL", "===")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
