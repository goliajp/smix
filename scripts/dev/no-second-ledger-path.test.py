#!/usr/bin/env python3
"""The ledger-path gate tells a test submodule from shipping code, and still goes red.

Each case builds a tree with every listed caller in place, so the only
thing that differs is where a `LeaseDir::at(` sits.
"""

import os
import subprocess
import sys
import tempfile

# everything this script makes goes under one directory, removed when it ends
SCRATCH = tempfile.TemporaryDirectory(prefix="smix-no-second-ledger-path-test-")

HERE = os.path.dirname(os.path.abspath(__file__))
GATE = os.path.join(HERE, "no-second-ledger-path.py")
CALLERS = {
    "crates/smix-capsule/src/runner.rs": "LeaseDir::machine()",
    "crates/smix-mcp/src/device_tools.rs": "LeaseDir::machine()",
    "crates/smix-adapter-maestro/src/runtime/environment.rs": "LeaseDir::machine()",
    "crates/smix-target/src/host.rs": "LeaseDir::machine()",
    "crates/smix-cli/src/lease_cmd/divergence.rs": "CheckoutLedgers::open()",
    "crates/smix-cli/src/lease_cmd/upkeep.rs": "CheckoutLedgers::open()",
    "crates/smix-cli/src/status_cmd/runners.rs": "CheckoutLedgers::open()",
}
HATCH = 'fn t() { let _ = LeaseDir::at("/tmp/x"); }\n'


def tree(extra):
    d = tempfile.mkdtemp(dir=SCRATCH.name)
    files = {rel: f"fn f() {{ let _ = {call}; }}\n" for rel, call in CALLERS.items()}
    files.update(extra)
    for rel, body in files.items():
        p = os.path.join(d, rel)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "w", encoding="utf-8") as f:
            f.write(body)
    return d


def case(name, extra, want, must_say=None):
    p = subprocess.run([sys.executable, GATE, "--root", tree(extra)], capture_output=True, text=True)
    out = p.stdout + p.stderr
    bad = ("Traceback" in out and "red by raising") or (p.returncode != want and f"exit {p.returncode}, wanted {want}") \
        or (must_say and must_say not in out and f"does not say {must_say!r}")
    print(f"  {'FAIL' if bad else 'ok  '} {name}" + (f": {bad}\n{out}" if bad else ""))
    return not bad


def main():
    if not os.path.isfile(GATE):
        print("RED: no-second-ledger-path.py does not exist")
        return 1
    ok = True
    ok &= case("a tempdir ledger in a test submodule file is a test", {"crates/x/src/leased/tests/grant.rs": HATCH}, 0)
    ok &= case("a tempdir ledger in a module's tests.rs is a test", {"crates/x/src/leased/tests.rs": HATCH}, 0)
    ok &= case("a tempdir ledger in shipping code is named with its line",
               {"crates/x/src/leased.rs": "fn a() {}\n" + HATCH}, 1, "crates/x/src/leased.rs:2")
    ok &= case("a file whose name only looks like a test ships",
               {"crates/x/src/testsupport.rs": HATCH}, 1, "crates/x/src/testsupport.rs:1")
    ok &= case("a tempdir ledger in a test module file its parent declares under #[cfg(test)] is a test",
               {"crates/x/src/store.rs": "fn a() {}\n#[cfg(test)]\nmod redaction_tests;\n",
                "crates/x/src/store/redaction_tests.rs": HATCH}, 0)
    ok &= case("the same file declared without #[cfg(test)] ships",
               {"crates/x/src/store.rs": "fn a() {}\nmod redaction_tests;\n",
                "crates/x/src/store/redaction_tests.rs": HATCH},
               1, "crates/x/src/store/redaction_tests.rs:1 builds a `LeaseDir`")
    ok &= case("a crate root's test module file, declared under #[cfg(test)] in lib.rs, is a test",
               {"crates/x/src/lib.rs": "#[cfg(test)]\nmod entitlement_tests;\n",
                "crates/x/src/entitlement_tests.rs": HATCH}, 0)
    ok &= case("a test block inside a shipping file is still stripped",
               {"crates/x/src/leased.rs": "fn a() {}\n#[cfg(test)]\nmod tests {\n    " + HATCH + "}\n"}, 0)
    # The list allows files, not directories: a reading in a module's own
    # submodule is a new reader until the list names that file.
    ok &= case("a reading in a submodule file the list does not name is red",
               {"crates/smix-cli/src/lease_cmd/reconcile.rs": "fn m() { let _ = CheckoutLedgers::at(p); }\n"},
               1, "crates/smix-cli/src/lease_cmd/reconcile.rs names a checkout's old ledger book")
    ok &= case("a listed reader that no longer reads is red",
               {"crates/smix-cli/src/lease_cmd/upkeep.rs": "fn f() {}\n"},
               1, "crates/smix-cli/src/lease_cmd/upkeep.rs is listed as reading")
    # The server's tools live in per-family files; the key names the file that reads.
    mcp_moved = {"crates/smix-mcp/src/main.rs": "fn f() {}\n",
                 "crates/smix-mcp/src/device_tools.rs": "fn u() { let _ = LeaseDir::machine(); }\n"}
    ok &= case("the server's ledger reading in device_tools.rs is the listed one", mcp_moved, 0)
    ok &= case("the same reading in another tools file is a new reader",
               {**mcp_moved, "crates/smix-mcp/src/read_tools.rs": "fn r() { let _ = LeaseDir::machine(); }\n"},
               1, "crates/smix-mcp/src/read_tools.rs asks where this machine keeps its ledgers")
    print("=== no-second-ledger-path.test:", "PASS" if ok else "FAIL", "===")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
