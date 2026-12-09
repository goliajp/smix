#!/usr/bin/env python3
"""Does the wiremock gate go red when a count moves either way?

A count above its ceiling is new mocking; a count below it means the
ceiling no longer says what the tree holds, and has to come down with it.
"""

import os
import re
import shutil
import subprocess
import sys
import tempfile

# everything this script makes goes under one directory, removed when it ends
SCRATCH = tempfile.TemporaryDirectory(prefix="smix-wiremock-only-shrinks-test-")

HERE = os.path.dirname(os.path.abspath(__file__))
GATE = os.path.join(HERE, "wiremock-only-shrinks.py")

# two lines naming wiremock, one manifest, one server
TREE = {
    "crates/a/Cargo.toml": '[package]\nname = "a"\n\n[dev-dependencies]\nwiremock.workspace = true\n',
    "crates/a/tests/it/one.rs": (
        "use wiremock::MockServer;\n"
        "async fn t() {\n    let s = MockServer::start().await;\n}\n"
        "// wiremock again\n"
    ),
}


def tree(files, lines, manifests, servers):
    d = tempfile.mkdtemp(dir=SCRATCH.name)
    subprocess.run(["git", "init", "-q", d], check=True)
    for rel, body in files.items():
        p = os.path.join(d, rel)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "w", encoding="utf-8") as f:
            f.write(body)
    gate = os.path.join(d, "scripts", "dev", "wiremock-only-shrinks.py")
    os.makedirs(os.path.dirname(gate))
    shutil.copy(GATE, gate)
    src = open(gate, encoding="utf-8").read()
    for name, n in (("LINES", lines), ("MANIFESTS", manifests), ("SERVERS", servers)):
        src, k = re.subn(rf"^{name} = \d+$", f"{name} = {n}", src, flags=re.M)
        if k != 1:
            raise SystemExit(f"the gate has no single `{name} = <n>` line to set")
    open(gate, "w", encoding="utf-8").write(src)
    subprocess.run(["git", "-C", d, "add", "-A"], check=True)
    return gate


def case(name, gate, want_rc, must_say=None):
    p = subprocess.run([sys.executable, gate], capture_output=True, text=True)
    out = p.stdout + p.stderr
    if "Traceback" in out:
        print(f"  FAIL {name}: red by raising, not by judging\n{out}")
        return False
    if p.returncode != want_rc:
        print(f"  FAIL {name}: exit {p.returncode}, wanted {want_rc}\n{out}")
        return False
    if must_say and must_say not in out:
        print(f"  FAIL {name}: does not say {must_say!r}\n{out}")
        return False
    print(f"  ok   {name}")
    return True


def main():
    if not os.path.isfile(GATE):
        print("RED: wiremock-only-shrinks.py does not exist")
        return 1
    ok = True
    ok &= case("the counts equal the ceilings", tree(TREE, 2, 1, 1), 0)
    ok &= case("one more line names wiremock", tree(TREE, 1, 1, 1), 1, "grew")
    ok &= case("one more manifest than the ceiling", tree(TREE, 2, 0, 1), 1, "grew")
    ok &= case("one more server than the ceiling", tree(TREE, 2, 1, 0), 1, "grew")
    ok &= case("one line fewer than the ceiling", tree(TREE, 3, 1, 1), 1, "lower")
    ok &= case("no rust file under crates/",
               tree({"crates/a/Cargo.toml": TREE["crates/a/Cargo.toml"]}, 0, 1, 0),
               1, "reading air")
    print("=== wiremock-only-shrinks.test:", "PASS" if ok else "FAIL", "===")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
