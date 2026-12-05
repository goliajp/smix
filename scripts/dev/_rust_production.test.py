#!/usr/bin/env python3
"""The shared reader keeps production code that follows a `#[cfg(test)]` item.

Three gates used to cut each file at its first `#[cfg(test)]`. A file that
declares `#[cfg(test)] mod tests;` near its top was then read as empty past
that line, and every gate reported clean about code it had not read.
"""

import os
import sys
import types
from pathlib import Path
from tempfile import TemporaryDirectory

HERE = os.path.dirname(os.path.abspath(__file__))
READER = os.path.join(HERE, "_rust_production.py")


def load():
    # read the source rather than import it: an import may be served from
    # __pycache__ without opening the file this test is about
    with open(READER, encoding="utf-8") as fh:
        src = fh.read()
    mod = types.ModuleType("rust_production")
    exec(compile(src, READER, "exec"), mod.__dict__)
    return mod


CASES = [
    (
        "production code after a test module declaration is kept",
        "use x;\n#[cfg(test)]\nmod tests;\nfn kept() {}\n",
        ["fn kept() {}"],
        ["mod tests;"],
    ),
    (
        "production code after a test function is kept, the function blanked",
        "#[cfg(test)]\nfn helper() {\n    let a = 1;\n}\nfn kept() {}\n",
        ["fn kept() {}"],
        ["fn helper", "let a = 1;"],
    ),
    (
        "a test item with a second attribute between two production items is blanked",
        "fn first() {}\n#[cfg(test)]\n#[allow(dead_code)]\nfn x() {\n    gone();\n}\nfn second() {}\n",
        ["fn first() {}", "fn second() {}"],
        ["fn x()", "gone();"],
    ),
    (
        "a brace inside a string in a test module does not end it early",
        "#[cfg(test)]\nmod tests {\n    const S: &str = \"}\";\n    fn t() { still_test(); }\n}\nfn kept() {}\n",
        ["fn kept() {}"],
        ["still_test", "const S"],
    ),
]


def check_declaration_source(reader):
    with TemporaryDirectory() as tmp:
        root = Path(tmp)
        entry = root / "lib.rs"
        declaration = "pub enum Selector {\n    /// Original spelling.\n    Text,\n}\n"
        pattern = r"pub enum Selector\b"
        entry.write_text(declaration)
        assert reader(entry, pattern) == declaration
        entry.write_text("mod model;\n#[cfg(test)]\nmod test_copy;\n")
        (root / "test_copy.rs").write_text(declaration)
        (root / "detached.rs").write_text(declaration)
        (root / "model.rs").write_text("mod nested;\n")
        (root / "model").mkdir()
        nested = root / "model/nested.rs"
        nested.write_text("// file header\n" + declaration)
        assert reader(entry, pattern) == declaration
        for expected, body in [(0, ""), (2, declaration + declaration)]:
            nested.write_text(body)
            try:
                reader(entry, pattern)
            except ValueError as error:
                assert f"found {expected}" in str(error)
            else:
                raise AssertionError(f"accepted {expected} production declarations")
    print("  ok   declarations follow production modules and retain original text")


def main() -> int:
    if not os.path.isfile(READER):
        print("RED: _rust_production.py does not exist")
        return 1
    m = load()
    check_declaration_source(m.declaration_source)
    ok = True
    for name, src, keep, gone in CASES:
        out = m.without_test_items(src)
        problems = []
        if out.count("\n") != src.count("\n"):
            problems.append(f"line count {src.count(chr(10))} -> {out.count(chr(10))}")
        problems += [f"lost {k!r}" for k in keep if k not in out]
        problems += [f"kept test text {g!r}" for g in gone if g in out]
        print(f"  {'ok  ' if not problems else 'FAIL'} {name}" + ("" if not problems else ": " + "; ".join(problems)))
        ok &= not problems
    print("=== _rust_production.test:", "PASS" if ok else "FAIL", "===")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
