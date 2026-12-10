#!/usr/bin/env python3
"""What `a-result-path-does-not-panic.py` must answer.

Each case builds a tree of the six scanned crates, puts one subject in
`smix-cli`, writes a reasons list, and reads the gate's exit code and words.
"""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
GATE = os.path.join(ROOT, "scripts", "dev", "a-result-path-does-not-panic.py")
CRATES = ("smix-cli", "smix-mcp", "smix-capsule", "smix-simctl", "smix-lease", "smix-sdk")
LIST = os.path.join("scripts", "dev", "a-result-path-does-not-panic.reasons.tsv")
CLEAN = "pub fn quiet() -> u8 {\n    1\n}\n"

TEST_IN_THE_MIDDLE = (
    "pub fn first() -> u8 {\n    1\n}\n\n"
    "#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() {\n        assert_eq!(super::first(), 1);\n"
    "        let v = vec![1];\n        let _ = v[0];\n    }\n}\n\n"
    "pub fn second(v: &[u8]) -> u8 {\n    v[3]\n}\n"
)
HELPER = (
    "fn share(total: u64, parts: u64) -> u64 {\n    total / parts\n}\n\n"
    "pub fn each(total: u64) -> u64 {\n    share(total, 0)\n}\n"
)
NEAR_MISSES = (
    "pub fn fine(v: &[u8], d: u64, f: f64) -> f64 {\n"
    "    debug_assert!(d > 0);\n"
    "    let _all = &v[..];\n"
    "    let _half = d / 2;\n"
    "    let _ms = d % 1_000;\n"
    "    let _s = \"a/b[0] panic! .unwrap()\";\n"
    "    // v[9] / d .expect(\"x\")\n"
    "    let _c = '/';\n"
    "    let _ratio = d as f64 / f;\n"
    "    let _arr: [u8; 2] = [0, 1];\n"
    "    let _x = vec![1u8];\n"
    "    f / 2.0\n"
    "}\n"
)
EVERY_KIND = (
    "pub fn all(v: Vec<u8>, d: u64, o: Option<u8>) -> u64 {\n"
    "    assert!(d > 1);\n"
    "    let _a = o.unwrap();\n"
    "    let _b = o.expect(\"some\");\n"
    "    let _c = v[1];\n"
    "    let _e = d.div_euclid(d);\n"
    "    if d == 7 {\n        unreachable!(\"seven\");\n    }\n"
    "    d % d\n"
    "}\n"
)


def run(subject: str, reasons: list[str], extra: dict[str, str] | None = None) -> tuple[int, str]:
    with tempfile.TemporaryDirectory() as t:
        for crate in CRATES:
            os.makedirs(os.path.join(t, "crates", crate, "src"))
            body = "mod subject;\n" if crate == "smix-cli" else ""
            with open(os.path.join(t, "crates", crate, "src", "lib.rs"), "w") as fh:
                fh.write(body + CLEAN)
        with open(os.path.join(t, "crates", "smix-cli", "src", "subject.rs"), "w") as fh:
            fh.write(subject)
        for rel, text in (extra or {}).items():
            os.makedirs(os.path.dirname(os.path.join(t, rel)), exist_ok=True)
            with open(os.path.join(t, rel), "w") as fh:
                fh.write(text)
        os.makedirs(os.path.join(t, "scripts", "dev"))
        with open(os.path.join(t, LIST), "w") as fh:
            fh.write("# path\titem\tkind\tcode\treason\n" + "".join(r + "\n" for r in reasons))
        r = subprocess.run([sys.executable, GATE, "--root", t], capture_output=True, text=True, check=False)
        return r.returncode, r.stdout + r.stderr


def line(item: str, kind: str, code: str) -> str:
    return "\t".join(["crates/smix-cli/src/subject.rs", item, kind, code, "the reason"])


problems: list[str] = []


def expect(name: str, got: tuple[int, str], code: int, words: list[str]) -> None:
    rc, out = got
    if "Traceback" in out:
        problems.append(f"{name}: crashed instead of judging\n{out}")
    elif rc != code or any(w not in out for w in words):
        problems.append(f"{name}: want exit {code} with {words}, got {rc}\n{out}")


SECOND = line("second", "index", "v[3]")
expect("a place with no reason", run(TEST_IN_THE_MIDDLE, []), 1,
       ["no reason for this place: crates/smix-cli/src/subject.rs:16: second | index | v[3]", "1 places, 0 reasons"])
expect("the code after a test module in the middle is read, the test module is not",
       run(TEST_IN_THE_MIDDLE, [SECOND]), 0, ["1 places, 1 reasons"])
expect("a line moved keeps its reason", run("\n\n\n" + TEST_IN_THE_MIDDLE, [SECOND]), 0, ["1 places, 1 reasons"])
expect("a stale reason", run(CLEAN, [SECOND]), 1,
       ["a reason for a place that is not there (stale): crates/smix-cli/src/subject.rs | second | index | v[3]"])
expect("a reason listed twice for one place", run(TEST_IN_THE_MIDDLE, [SECOND, SECOND]), 1, ["(stale)", "1 places, 2 reasons"])
expect("an empty reason", run(TEST_IN_THE_MIDDLE, [SECOND[: -len("the reason")]]), 1, ["want path, item, kind, code and a reason"])
expect("a division through a helper is found in the helper", run(HELPER, []), 1,
       ["no reason for this place: crates/smix-cli/src/subject.rs:2: share | division | total / parts"])
# the documented limit: a division inside a crate this gate does not scan is
# not seen where the scanned crate calls it
expect("a division in an unscanned crate is not seen (the stated limit)",
       run("pub fn each(t: u64) -> u64 {\n    other::share(t, 0)\n}\n", [],
           {"crates/other/src/lib.rs": "pub fn share(t: u64, p: u64) -> u64 {\n    t / p\n}\n"}),
       0, ["0 places, 0 reasons"])
expect("near misses are not places", run(NEAR_MISSES, []), 0, ["0 places, 0 reasons"])
expect("every kind is a place", run(EVERY_KIND, []), 1,
       ["all | assert! | assert!(d > 1);", "all | unwrap | let _a = o.unwrap();", "all | expect | let _b",
        "all | index | let _c = v[1];", "all | division | let _e = d.div_euclid(d);",
        "all | unreachable! |", "all | division | d % d", "7 places, 0 reasons"])
expect("a fn whose signature holds `[u8; 4]` is still the item named",
       run("pub fn head(b: &[u8; 4]) -> [u8; 1] {\n    [b[0]]\n}\n", []), 1,
       ["subject.rs:2: head | index | [b[0]]"])
expect("an index straight after `?` is a place",
       run("pub fn first(b: &[u8]) -> Option<u8> {\n    Some(b.get(..1)?[0])\n}\n", []), 1,
       ["subject.rs:2: first | index | Some(b.get(..1)?[0])", "1 places, 0 reasons"])
expect("a clean tree", run(CLEAN, []), 0, ["a-result-path-does-not-panic: clean", "0 places, 0 reasons"])

with tempfile.TemporaryDirectory() as t:
    os.makedirs(os.path.join(t, "crates"))
    r = subprocess.run([sys.executable, GATE, "--root", t], capture_output=True, text=True, check=False)
    if r.returncode == 0 or "a scan that read nothing" not in r.stdout:
        problems.append(f"a tree with none of the six crates passed:\n{r.stdout}{r.stderr}")

if problems:
    print("a-result-path-does-not-panic.test: FAIL")
    for p in problems:
        print(f"  - {p}")
    sys.exit(1)
print("a-result-path-does-not-panic.test: every case answered as it must (13 cases)")
