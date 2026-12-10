#!/usr/bin/env python3
"""Does the hygiene scan name a crate that does not inherit from the workspace?

A member with its own version string falls out of the next version bump,
and one without `[lints] workspace = true` builds under rules the rest of
the workspace does not.
"""

import os
import shutil
import subprocess
import sys
import tempfile

# everything this script makes goes under one directory, removed when it ends
SCRATCH = tempfile.TemporaryDirectory(prefix="smix-hygiene-scan-test-")

HERE = os.path.dirname(os.path.abspath(__file__))
GATE = os.path.join(HERE, "hygiene-scan.py")

FULL = '[package]\nname = "{n}"\nversion.workspace = true\n\n[lints]\nworkspace = true\n'
NO_LINTS = '[package]\nname = "{n}"\nversion.workspace = true\n'
OWN_VERSION = '[package]\nname = "{n}"\nversion = "1.0.0"\n\n[lints]\nworkspace = true\n'


def tree(manifests):
    d = tempfile.mkdtemp(dir=SCRATCH.name)
    subprocess.run(["git", "init", "-q", d], check=True)
    os.makedirs(os.path.join(d, "scripts", "dev"))
    shutil.copy(GATE, os.path.join(d, "scripts", "dev", "hygiene-scan.py"))
    open(os.path.join(d, ".gitignore"), "w").write("target/\n")
    for name, body in manifests.items():
        os.makedirs(os.path.join(d, "crates", name))
        with open(os.path.join(d, "crates", name, "Cargo.toml"), "w") as f:
            f.write(body.format(n=name))
    return os.path.join(d, "scripts", "dev", "hygiene-scan.py")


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
    ok = True
    ok &= case("a member without [lints]",
               tree({"a": FULL, "b": NO_LINTS}), 1, "crates/b/Cargo.toml")
    ok &= case("a member with its own version",
               tree({"a": FULL, "c": OWN_VERSION}), 1, "crates/c/Cargo.toml")
    ok &= case("every member inherits", tree({"a": FULL, "b": FULL}), 0)
    print("=== hygiene-scan.test:", "PASS" if ok else "FAIL", "===")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
