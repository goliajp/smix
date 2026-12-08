#!/usr/bin/env python3
"""What `a-classification-names-every-variant.py` must answer.

Its subject: `matches!(x, E::A | E::B)` on one of this repository's own
enums, used to sort values into a class. A variant added later falls on
the `false` side without anyone deciding it — the same silence `_ =>`
gives, and the shape that broke `sim boot` → `runner up` → `run` on
Android when a ledger row kind was added (C4's `is_service`).
"""

from __future__ import annotations

import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
GATE = os.path.join(ROOT, "scripts", "dev", "a-classification-names-every-variant.py")

ENUM = "pub enum Kind { A, B { x: u8 }, C }\npub enum Other { P, Q }\n"

MUST_FLAG = {
    "two variants of an own enum": "fn is_ab(k: &Kind) -> bool { matches!(k, Kind::A | Kind::B { .. }) }\n",
    "three variants, split over lines": (
        "fn f(k: &Kind) -> bool {\n    matches!(\n        k,\n        Kind::A\n            | Kind::C\n    )\n}\n"
    ),
    "Some() around own variants": "fn g(k: Option<&Kind>) -> bool { matches!(k, Some(Kind::A) | Some(Kind::C)) }\n",
    "production code after a test module declaration": (
        "#[cfg(test)]\nmod tests;\nfn l(k: &Kind) -> bool { matches!(k, Kind::A | Kind::C) }\n"
    ),
    "production code after a test function": (
        "#[cfg(test)]\nfn helper() -> u8 { 1 }\nfn m(k: &Kind) -> bool { matches!(k, Kind::A | Kind::C) }\n"
    ),
}

MUST_PASS = {
    "a single variant": "fn is_a(k: &Kind) -> bool { matches!(k, Kind::A) }\n",
    "an enum defined elsewhere": "fn h(o: std::cmp::Ordering) -> bool { matches!(o, std::cmp::Ordering::Less | std::cmp::Ordering::Equal) }\n",
    "| inside one variant's field pattern": "fn i(k: &Kind) -> bool { matches!(k, Kind::B { x: 1 | 2 }) }\n",
    "an exhaustive match": "fn j(k: &Kind) -> bool { match k { Kind::A | Kind::B { .. } => true, Kind::C => false } }\n",
    "test code": "#[cfg(test)]\nmod t { use super::*; fn k(k: &Kind) -> bool { matches!(k, Kind::A | Kind::C) } }\n",
    "test code between production items": (
        "fn n() {}\n#[cfg(test)]\n#[allow(dead_code)]\nfn o(k: &Kind) -> bool { matches!(k, Kind::A | Kind::C) }\nfn p() {}\n"
    ),
    "a comment": "// matches!(k, Kind::A | Kind::C)\n",
}

problems: list[str] = []


def verdict(body: str) -> tuple[int, str]:
    with tempfile.TemporaryDirectory() as t:
        src = os.path.join(t, "crates", "demo", "src")
        os.makedirs(src)
        with open(os.path.join(src, "lib.rs"), "w") as fh:
            fh.write(ENUM + body)
        r = subprocess.run([sys.executable, GATE, "--root", t], capture_output=True, text=True)
        return r.returncode, r.stdout + r.stderr


for name, body in MUST_FLAG.items():
    code, out = verdict(body)
    if code == 0:
        problems.append(f"{name}: not flagged\n{out}")
    elif "Traceback" in out:
        problems.append(f"{name}: red by crashing\n{out}")
    elif "lib.rs:" not in out:
        problems.append(f"{name}: red without naming the line\n{out}")

for name, body in MUST_PASS.items():
    code, out = verdict(body)
    if code != 0:
        problems.append(f"{name}: flagged, and it is not the shape\n{out}")

# A file that is itself a test module, declared `#[cfg(test)] mod x;` from
# its parent, carries no `#[cfg(test)]` of its own. It is test code.
with tempfile.TemporaryDirectory() as t:
    src = os.path.join(t, "crates", "demo", "src")
    os.makedirs(src)
    with open(os.path.join(src, "lib.rs"), "w") as fh:
        fh.write(ENUM + "#[cfg(test)]\nmod harness;\n")
    with open(os.path.join(src, "harness.rs"), "w") as fh:
        fh.write("use super::*;\nfn k(k: &Kind) -> bool { matches!(k, Kind::A | Kind::C) }\n")
    r = subprocess.run([sys.executable, GATE, "--root", t], capture_output=True, text=True)
    if r.returncode != 0:
        problems.append(f"a file declared as a test module was flagged:\n{r.stdout}")


def tree_verdict(files: dict[str, str]) -> tuple[int, str]:
    with tempfile.TemporaryDirectory() as t:
        src = os.path.join(t, "crates", "demo", "src")
        for rel, body in files.items():
            os.makedirs(os.path.dirname(os.path.join(src, rel)), exist_ok=True)
            with open(os.path.join(src, rel), "w") as fh:
                fh.write(body)
        r = subprocess.run([sys.executable, GATE, "--root", t], capture_output=True, text=True)
        return r.returncode, r.stdout + r.stderr


CLASS = "use super::*;\nfn k(k: &Kind) -> bool { matches!(k, Kind::A | Kind::C) }\n"
# Checkout paths on build machines often end in src. Only crate sources count.
with tempfile.TemporaryDirectory() as t:
    checkout = Path(t) / "src"
    crate = checkout / "crates" / "demo"
    nested = crate / "src" / "nested"
    nested.mkdir(parents=True)
    (crate / "src" / "lib.rs").write_text(ENUM + "mod nested;\n")
    (crate / "tests").mkdir()
    (crate / "tests" / "outside.rs").write_text(CLASS)
    (nested / "mod.rs").write_text(CLASS)
    r = subprocess.run([sys.executable, GATE, "--root", checkout], capture_output=True, text=True)
    if r.returncode != 1 or "nested/mod.rs:" not in r.stdout or "outside.rs:" in r.stdout:
        problems.append(f"checkout path changed the production source inventory:\n{r.stdout}")

# A test module's own submodules sit behind the same `#[cfg(test)]`, and a
# `mod tests;` in `act.rs` is `act/tests.rs`, not a sibling `tests.rs`.
for name, files in {
    "a submodule file of a whole-file test module": {
        "lib.rs": ENUM + "#[cfg(test)]\nmod harness;\n", "harness.rs": "mod mock;\n", "harness/mock.rs": CLASS},
    "the tests.rs of a module that is not a mod.rs": {
        "lib.rs": ENUM + "mod act;\n", "act.rs": "#[cfg(test)]\nmod tests;\n", "act/tests.rs": CLASS},
}.items():
    code, out = tree_verdict(files)
    if code != 0:
        problems.append(f"{name} was flagged:\n{out}")
code, out = tree_verdict({"lib.rs": ENUM + "#[cfg(test)]\nmod harness;\nmod harnessed;\n", "harness.rs": "",
                          "harnessed.rs": CLASS})
if code == 0 or "harnessed.rs:" not in out:
    problems.append(f"a shipping file whose name only starts like a test module's passed:\n{out}")

with tempfile.TemporaryDirectory() as t:
    os.makedirs(os.path.join(t, "crates"))
    r = subprocess.run([sys.executable, GATE, "--root", t], capture_output=True, text=True)
    if r.returncode == 0:
        problems.append(f"a tree with no enums passed:\n{r.stdout}")

if problems:
    print("a-classification-names-every-variant.test: FAIL")
    for p in problems:
        print(f"  - {p}")
    sys.exit(1)
print(
    f"a-classification-names-every-variant.test: {len(MUST_FLAG)} shapes flagged, "
    f"{len(MUST_PASS) + 1} near-misses passed, an empty tree refused"
)
