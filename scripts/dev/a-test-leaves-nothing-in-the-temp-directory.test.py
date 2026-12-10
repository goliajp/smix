#!/usr/bin/env python3
"""The temp-directory gate still goes red, on each form it refuses.

Every case starts from one small tree the gate calls clean, so the only
thing that differs is the line the case adds. That tree is built from what
the gate itself says it expects: run on an empty directory it names each
listed shipping file and each exemption, and the test writes those.
"""

import os
import re
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
GATE = os.path.join(HERE, "a-test-leaves-nothing-in-the-temp-directory.py")

# spelled in two halves so this file is not itself a script that makes one
MKD = "tempfile.mk" + "dtemp"
MKS = "tempfile.mk" + "stemp"
NAMED = "tempfile.Named" + "TemporaryFile"

CALL = "fn f() { let _ = std::env::temp_dir(); }\n"
GUARDED = "#[test]\nfn t() { let _d = tempfile::tempdir().unwrap(); }\n"
INSTALLS = ('fn i(d: &tempfile::TempDir) { extract_to(&d.path().join("runner"), true); }\n'
            'fn j(d: &tempfile::TempDir) { install_tree(&d.path().join("r"), b, s, t, &[]); }\n')
CLEAN = {
    "crates/x/tests/it/t.rs": GUARDED + INSTALLS,
    "scripts/ok.sh": 'd="$(mktemp -d)"\ntrap \'rm -rf "$d"\' EXIT\n',
    "scripts/ok.py": "import tempfile\nwith tempfile.TemporaryDirectory() as d:\n    pass\n",
}


def gate(root):
    p = subprocess.run([sys.executable, GATE, "--root", root], capture_output=True, text=True)
    return p.returncode, p.stdout + p.stderr


def write(root, files):
    for rel, body in files.items():
        path = os.path.join(root, rel)
        if body is None:
            os.remove(path)
            continue
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8") as f:
            f.write(body)


def expected():
    """What the gate lists, read from what it says about a tree with none of it."""
    with tempfile.TemporaryDirectory() as empty:
        os.makedirs(os.path.join(empty, "crates"))
        _, said = gate(empty)
    shipping = re.findall(r"- (\S+\.rs) is listed as naming a path", said)
    exempt = re.findall(r"- (\S+\.sh):(\w+) is exempt and excludes nothing", said)
    files = {rel: CALL for rel in shipping}
    for rel, var in exempt:
        files[rel] = files.get(rel, "") + f'{var}="$(mktemp -d)"\n'
    return shipping, exempt, files


def main():
    if not os.path.isfile(GATE):
        print("RED: a-test-leaves-nothing-in-the-temp-directory.py does not exist")
        return 1
    shipping, exempt, listed = expected()
    if not shipping or not exempt:
        print(f"RED: the gate named {len(shipping)} shipping file(s) and {len(exempt)} exemption(s) "
              f"on an empty tree; the cases below would start from nothing")
        return 1
    base = {**listed, **CLEAN}
    ok = True

    def case(name, extra, want, must_say=None):
        nonlocal ok
        with tempfile.TemporaryDirectory() as root:
            write(root, base)
            write(root, extra)
            rc, out = gate(root)
        bad = ("Traceback" in out and "red by raising") or (rc != want and f"exit {rc}, wanted {want}") \
            or (must_say and must_say not in out and f"does not say {must_say!r}")
        print(f"  {'FAIL' if bad else 'ok  '} {name}" + (f": {bad}\n{out}" if bad else ""))
        ok &= not bad

    case("the tree the cases start from is clean", {}, 0, "clean")

    by_hand = 'fn t() {\n    let d = std::env::temp_dir().join("smix-x");\n}\n'
    case("a path joined onto the temporary directory in an integration test",
         {"crates/x/tests/it/u.rs": by_hand}, 1, "crates/x/tests/it/u.rs:2 names a path")
    case("the same in a test block of a shipping file, at its own line",
         {"crates/x/src/a.rs": "fn a() {}\n#[cfg(test)]\nmod tests {\n" + by_hand + "}\n"},
         1, "crates/x/src/a.rs:5 names a path")
    case("the same in a module's test file", {"crates/x/src/store/redaction_tests.rs": by_hand},
         1, "crates/x/src/store/redaction_tests.rs:2 names a path")
    case("the same in a bench", {"crates/x/benches/b.rs": by_hand}, 1, "crates/x/benches/b.rs:2")
    case("the words in a comment are not a call",
         {"crates/x/tests/it/u.rs": "// not std::env::temp_dir() any more\n" + GUARDED}, 0)
    case("a self-removing directory turned back into one that stays",
         {"crates/x/tests/it/u.rs": "fn t() { let p = tempfile::tempdir().unwrap().keep(); }\n"},
         1, "crates/x/tests/it/u.rs:1 calls `keep()`")
    in_static = "static D: OnceLock<tempfile::TempDir> = OnceLock::new();\n"
    case("a self-removing directory kept in a static, which nothing drops",
         {"crates/x/tests/it/u.rs": "fn d() {\n    " + in_static + "}\n"},
         1, "crates/x/tests/it/u.rs:2 keeps a `tempfile` value in a `static`")
    case("the same in shipping code, in a mutex, the type over two lines",
         {"crates/x/src/s.rs": "static F: Mutex<Option<\n    NamedTempFile>> = Mutex::new(None);\n"},
         1, "crates/x/src/s.rs:1 keeps a `tempfile` value in a `static`")
    case("a static that only points at one the tests hold, beside a `'static` borrow of a path",
         {"crates/x/tests/it/u.rs": "static D: Mutex<Weak<TempDir>> = Mutex::new(Weak::new());\n"
                                    "fn p() -> &'static Path { todo!() }\n" + GUARDED}, 0)
    case("an install whose destination is the test's directory itself",
         {"crates/x/tests/it/u.rs": "fn t() {\n    extract_to(dir.path(), false).unwrap();\n}\n"},
         1, "crates/x/tests/it/u.rs:2 hands `extract_to` a `tempfile` directory itself")
    case("the same through the inner function, in a test block of a shipping file",
         {"crates/x/src/a.rs": "fn a() {}\n#[cfg(test)]\nmod tests {\n"
                               "fn t() { install_tree(&root.path(), b, s, t, &[]); }\n}\n"},
         1, "crates/x/src/a.rs:4 hands `install_tree` a `tempfile` directory itself")
    case("shipping code that installs where it is told is not a test",
         {"crates/x/src/a.rs": "pub fn extract_to(dst: &Path, force: bool) {}\n"
                               "fn a(t: &T) { extract_to(t.path(), true); }\n"}, 0)
    case("a tree where no test installs a tree is not this tree",
         {"crates/x/tests/it/t.rs": GUARDED}, 1, "reading air")
    case("a tree where the tests call only one of the two install functions is not it either",
         {"crates/x/tests/it/t.rs": GUARDED + INSTALLS.splitlines(True)[0]},
         1, "0 test call(s) to `install_tree`")
    for n, dst in enumerate(("self.dir.path()", "&fixture.dir.path()", "tmp().path()",
                             "tempfile::tempdir().unwrap().as_ref()")):
        case(f"an install whose destination is the test's directory itself, written `{dst}`",
             {"crates/x/tests/it/u.rs": f"fn t() {{\n    extract_to({dst}, false).unwrap();\n}}\n"},
             1, "crates/x/tests/it/u.rs:2 hands `extract_to` a `tempfile` directory itself")
    case("an install into a directory inside one a fixture holds",
         {"crates/x/tests/it/u.rs": 'fn t() { extract_to(&self.dir.path().join("runner"), false); }\n'}, 0)
    case("a guard leaked where it is made",
         {"crates/x/tests/it/u.rs": "fn d() -> &'static TempDir {\n"
                                    "    Box::leak(Box::new(tempfile::tempdir().unwrap()))\n}\n"},
         1, "crates/x/tests/it/u.rs:2 gives a `tempfile` value to `Box::leak`")
    case("something else leaked", {"crates/x/src/h.rs": "fn h() { Box::leak(Box::new(Host::open())); }\n"}, 0)
    case("a guard that is never dropped, in a static",
         {"crates/x/tests/it/u.rs": "static D: OnceLock<ManuallyDrop<Dir>> = OnceLock::new();\n"
                                    "struct S { d: ManuallyDrop<tempfile::TempDir> }\n"},
         1, "crates/x/tests/it/u.rs:2 holds a `tempfile` value in a `ManuallyDrop`")
    case("a file handle that is never dropped",
         {"crates/x/src/h.rs": "struct S { f: ManuallyDrop<File> }\n"}, 0)
    case("a guard's type imported under another name",
         {"crates/x/tests/it/u.rs": "use tempfile::{Builder, TempDir as Scratch};\n"
                                    "static D: OnceLock<Scratch> = OnceLock::new();\n"},
         1, "crates/x/tests/it/u.rs:1 imports `TempDir` as `Scratch`")
    case("another type imported under another name",
         {"crates/x/src/h.rs": "use std::path::Path as P;\nuse tempfile::TempDir;\n"}, 0)
    case("shipping code that starts naming one", {"crates/x/src/new.rs": CALL},
         1, "crates/x/src/new.rs names 1 path(s)")
    case("a listed file that makes a second call", {shipping[0]: CALL + CALL},
         1, f"{shipping[0]} is listed with 1 call(s) to `temp_dir()` and has 2")
    case("a listed file that stopped", {shipping[0]: "fn f() {}\n"},
         1, f"{shipping[0]} is listed as naming a path in the temporary directory and no longer does")

    case("a Python script that makes a directory nothing removes",
         {"scripts/u.py": f"import tempfile\nd = {MKD}()\n"}, 1, "scripts/u.py:2 makes a temporary path")
    case("the same under a directory that one owns",
         {"scripts/u.py": f"import tempfile\nS = tempfile.TemporaryDirectory()\nd = {MKD}(dir=S.name)\n"}, 0)
    case("a file made by hand", {"scripts/u.py": f'import tempfile\nfd, p = {MKS}(suffix=".x")\n'},
         1, "scripts/u.py:2")
    case("a named file kept after it is closed, the call over three lines",
         {"scripts/u.py": f'import tempfile\nf = {NAMED}(\n    "w", delete=False\n)\n'}, 1, "scripts/u.py:2")
    case("a named file that deletes itself", {"scripts/u.py": f'import tempfile\nf = {NAMED}("w")\n'}, 0)

    case("a shell script with no trap",
         {"scripts/u.sh": 'w="$(mktemp -d)"\nls "$w"\nrm -rf "$w"\n'}, 1, "scripts/u.sh:1 makes `w`")
    case("a trap that names another variable",
         {"scripts/u.sh": 'a="$(mktemp -d)"\ntrap \'rm -rf "$a"\' EXIT\nb="$(mktemp)"\n'},
         1, "scripts/u.sh:3 makes `b`")
    case("a trap that calls the function that names it",
         {"scripts/u.sh": 'w="$(mktemp -d)"\ncleanup() {\n  rm -rf "$w"\n}\ntrap cleanup EXIT\n'}, 0)
    case("a function nothing calls from the trap does not count",
         {"scripts/u.sh": 'w="$(mktemp -d)"\ncleanup() {\n  rm -rf "$w"\n}\ntrap true EXIT\n'},
         1, "scripts/u.sh:1 makes `w`")
    case("a path made under a directory the trap removes",
         {"scripts/u.sh": 'w="$(mktemp -d)"\ntrap \'rm -rf "$w"\' EXIT\nm="$(mktemp -d "$w/m.XXXXXX")"\n'}, 0)
    case("a path no variable holds",
         {"scripts/u.sh": 'trap true EXIT\nX="$(mktemp -d)" some-command\nls "$(mktemp)"\n'},
         1, "scripts/u.sh:3 makes a path no variable holds")
    case("the word in a comment is not a call", {"scripts/u.sh": "# mktemp would leave a file here\ntrue\n"}, 0)

    rel, var = exempt[0]
    held = f'{var}="$(mktemp -d)"\ntrap \'rm -rf "${var}"\' EXIT\n'
    others = "".join(f'{v}="$(mktemp -d)"\n' for r, v in exempt if r == rel and v != var)
    case("an exemption whose line is now removed by a trap", {rel: held + others},
         1, f"{rel}:{var} is exempt and excludes nothing")
    case("a tree where no test takes a directory is not this tree",
         {"crates/x/tests/it/t.rs": "fn t() {}\n"}, 1, "reading air")

    print("=== a-test-leaves-nothing-in-the-temp-directory.test:", "PASS" if ok else "FAIL", "===")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
