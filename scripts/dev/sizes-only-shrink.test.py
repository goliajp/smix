#!/usr/bin/env python3
"""Does the size gate go red on each thing it exists to refuse?

Every case builds a throwaway git tree, because the gate reads what git
tracks, and demands a sentence back rather than a bare exit code.
"""

import os
import subprocess
import sys
import tempfile

# everything this script makes goes under one directory, removed when it ends
SCRATCH = tempfile.TemporaryDirectory(prefix="smix-sizes-only-shrink-test-")

HERE = os.path.dirname(os.path.abspath(__file__))
GATE = os.path.join(HERE, "sizes-only-shrink.py")

TRICKY_RUST_BODY = (
    '    let a = "{ not a brace";\n'
    '    let b = r#"}"#;\n'
    "    let c = '{';\n"
    "    let d: &'a str = \"x\";\n"
    "    let e = b'}';\n"
    "    /* } nested /* } */ } */\n"
    "    // }\n"
)
TRICKY_SWIFT_BODY = '    let a = """\n    }\n    }\n    """\n    let b = #"}"#\n'
TRICKY_KOTLIN_BODY = '    val a = """\n    }\n    """\n    val b = \'}\'\n    val c = "${x} }"\n'


def tree(files, ceilings=None):
    d = tempfile.mkdtemp(dir=SCRATCH.name)
    subprocess.run(["git", "init", "-q", d], check=True)
    for rel, body in files.items():
        p = os.path.join(d, rel)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "w", encoding="utf-8") as f:
            f.write(body)
    if ceilings is not None:
        p = os.path.join(d, "scripts", "dev", "size-ceilings.tsv")
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "w", encoding="utf-8") as f:
            f.write("".join(f"{k}\t{key}\t{n}\n" for k, key, n in ceilings))
    subprocess.run(["git", "-C", d, "add", "-A"], check=True)
    return d


def lines(n, text="x\n"):
    return text * n


def function(keyword, name, tricky, total):
    # a function of exactly `total` lines: signature, body, closing brace
    filler = total - 2 - tricky.count("\n")
    body = lines(filler, "    x\n")
    return f"{keyword} {name}() {{\n{tricky}{body}}}\n"


def run(root):
    p = subprocess.run([sys.executable, GATE, "--root", root], capture_output=True, text=True)
    return p.returncode, p.stdout + p.stderr


def case(name, root, want_rc, must_say=None, must_not_say=None):
    rc, out = run(root)
    if "Traceback" in out:
        print(f"  FAIL {name}: red by raising, not by judging\n{out}")
        return False
    if rc != want_rc:
        print(f"  FAIL {name}: exit {rc}, wanted {want_rc}\n{out}")
        return False
    for s in [must_say] if isinstance(must_say, str) else must_say or []:
        if s not in out:
            print(f"  FAIL {name}: does not say {s!r}\n{out}")
            return False
    if must_not_say and must_not_say in out:
        print(f"  FAIL {name}: says {must_not_say!r}\n{out}")
        return False
    print(f"  ok   {name}")
    return True


def main():
    if not os.path.isfile(GATE):
        print("RED: sizes-only-shrink.py does not exist")
        return 1
    ok = True
    small = {"src/keep.rs": "fn keep() {}\n"}

    ok &= case("a 501-line file nobody listed",
               tree({**small, "src/a.rs": lines(501)}, []),
               1, ["src/a.rs", "not in the ceiling list"])
    ok &= case("a listed file grew",
               tree({**small, "src/a.rs": lines(601)}, [("file", "src/a.rs", 600)]),
               1, ["src/a.rs", "grew"])
    ok &= case("a listed file shrank and its ceiling did not",
               tree({**small, "src/a.rs": lines(590)}, [("file", "src/a.rs", 600)]),
               1, ["src/a.rs", "lower its ceiling to 590"])
    ok &= case("a listed file is gone",
               tree(small, [("file", "src/a.rs", 600)]),
               1, ["src/a.rs", "remove"])
    ok &= case("a listed file is back under the limit",
               tree({**small, "src/a.rs": lines(400)}, [("file", "src/a.rs", 600)]),
               1, ["src/a.rs", "remove"])

    rust = function("fn", "name", TRICKY_RUST_BODY, 201)
    ok &= case("a 201-line rust function with braces in strings, chars and comments",
               tree({**small, "src/a.rs": "fn before() {}\n" + rust + "fn after() {}\n"}, []),
               1, ["src/a.rs::name", "201 lines"], must_not_say="src/a.rs::before")
    ok &= case("a 200-line rust function is within the limit",
               tree({**small, "src/a.rs": function("fn", "name", TRICKY_RUST_BODY, 200)}, []),
               0)
    swift = function("func", "name", TRICKY_SWIFT_BODY, 201)
    ok &= case("a 201-line swift function with a multi-line string",
               tree({**small, "Sources/A.swift": swift + "func after() {}\n"}, []),
               1, ["Sources/A.swift::name", "201 lines"])
    kotlin = function("fun", "name", TRICKY_KOTLIN_BODY, 201)
    ok &= case("a 201-line kotlin function with a raw string",
               tree({**small, "app/A.kt": kotlin + "fun after() {}\n"}, []),
               1, ["app/A.kt::name", "201 lines"])
    twice = function("fn", "dup", "", 10) + function("fn", "dup", "", 201)
    ok &= case("the second function of one name gets its own key",
               tree({**small, "src/a.rs": twice}, []),
               1, "src/a.rs::dup#2")

    generated = "android-runner/sdk/src/main/kotlin/uniffi/smix/smix.kt"
    marker = "// CODEGEN: uniffi\n"
    ok &= case("a tracked UniFFI output",
               tree({**small, generated: marker + lines(3000)}, []),
               0, "1 CODEGEN")
    for label, header in [("missing", ""), ("second line", "\n" + marker),
                          ("wrong generator", "// CODEGEN: hand-written\n")]:
        ok &= case(f"a generated output with {label} marker",
                   tree({**small, generated: header + lines(501)}, []),
                   1, generated)
    ok &= case("a hand-written file cannot exempt itself",
               tree({**small, "src/Manual.kt": marker + lines(501)}, []),
               1, "src/Manual.kt")
    ok &= case("a short hand-written file with a false marker",
               tree({**small, "src/Manual.kt": marker}, []),
               1, "not a managed UniFFI output")
    ok &= case("a short generated output missing its marker",
               tree({**small, generated: lines(4)}, []),
               1, "missing first-line")
    tests_block = "#[cfg(test)]\nmod tests {\n" + lines(398, "    x\n") + "}\n"
    ok &= case("a trailing test block is not production code",
               tree({**small, "src/a.rs": lines(300) + tests_block}, []),
               0)
    ok &= case("a test module declared with `#[cfg(test)] mod tests;` is not production code",
               tree({**small, "src/a.rs": lines(500) + "#[cfg(test)]\nmod tests;\n"}, []),
               0)
    ok &= case("a bare `mod tests;` with no `#[cfg(test)]` counts",
               tree({**small, "src/a.rs": lines(500) + "\nmod tests;\n"}, []),
               1, ["src/a.rs", "not in the ceiling list"])
    ok &= case("an empty tree", tree({}, []), 1, "reading air")
    gone = tree({**small, "src/b.rs": "fn b() {}\n"}, [])
    os.remove(os.path.join(gone, "src", "b.rs"))
    ok &= case("a tracked file taken away from the working tree", gone,
               1, "src/b.rs is tracked and could not be read")
    ok &= case("no ceiling list", tree(small), 1, "scripts/dev/size-ceilings.tsv is not there")

    print("=== sizes-only-shrink.test:", "PASS" if ok else "FAIL", "===")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
