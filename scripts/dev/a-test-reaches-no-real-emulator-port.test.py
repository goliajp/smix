#!/usr/bin/env python3
"""What `a-test-reaches-no-real-emulator-port.py` must answer.

Each case builds a one-crate tree, puts a subject in it, and reads the
gate's exit code and words.
"""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
GATE = os.path.join(ROOT, "scripts", "dev", "a-test-reaches-no-real-emulator-port.py")
LIB = "pub fn serial() -> &'static str {\n    \"emulator-5554\"\n}\n"
TEST = "#[test]\nfn t() {\n    let _ = {body};\n}\n"


def test(body: str) -> str:
    return TEST.replace("{body}", body)


def run(files: dict[str, str]) -> tuple[int, str]:
    with tempfile.TemporaryDirectory() as t:
        for rel, text in {"crates/a/Cargo.toml": "[package]\nname = \"a\"\n", "crates/a/src/lib.rs": LIB, **files}.items():
            path = os.path.join(t, rel)
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, "w", encoding="utf-8") as fh:
                fh.write(text)
        p = subprocess.run([sys.executable, GATE, "--root", t], capture_output=True, text=True)
        return p.returncode, p.stdout + p.stderr


failures: list[str] = []


def expect(name: str, got: tuple[int, str], code: int, words: list[str]) -> None:
    rc, out = got
    missing = [w for w in words if w not in out]
    if rc != code or missing:
        failures.append(f"{name}: want exit {code} with {words}, got exit {rc}:\n{out}")


expect("a clean tree", run({"crates/a/tests/t.rs": test('"emulator-5998"')}), 0,
       ["a-test-reaches-no-real-emulator-port: clean", "1 of 1 tests read"])
expect("a serial in an integration test", run({"crates/a/tests/t.rs": test('"emulator-5554"')}), 1,
       ["crates/a/tests/t.rs:3: names the serial emulator-5554"])
expect("the top of the range", run({"crates/a/tests/t.rs": test('"emulator-5682"')}), 1,
       ["names the serial emulator-5682"])
expect("a serial in capitals", run({"crates/a/tests/t.rs": test('"EMULATOR-5554"')}), 1,
       ["names the serial EMULATOR-5554"])
expect("a serial in a test module inside production code",
       run({"crates/a/src/lib.rs": LIB + "\n#[cfg(test)]\nmod tests {\n" + test('"emulator-5560"') + "}\n"}), 1,
       ["crates/a/src/lib.rs:", "names the serial emulator-5560"])
expect("a serial in a file only a test module declares",
       run({"crates/a/src/lib.rs": "#[cfg(test)]\nmod tests;\n", "crates/a/src/tests.rs": test('"emulator-5600"')}), 1,
       ["crates/a/src/tests.rs:3: names the serial emulator-5600"])
expect("a serial in a bench", run({"crates/a/benches/b.rs": test('"emulator-5556"')}), 1,
       ["crates/a/benches/b.rs:3: names the serial emulator-5556"])
expect("an address a console can hold", run({"crates/a/tests/t.rs": test('"127.0.0.1:5580"')}), 1,
       ["dials the address 127.0.0.1:5580"])
expect("a connection to a console port",
       run({"crates/a/tests/t.rs": test('std::net::TcpStream::connect(("127.0.0.1", 5570))')}), 1,
       ["connects with the port 5570"])
expect("production code and near misses are not tests",
       run({"crates/a/tests/t.rs": test('("emulator-5555", "emulator-55540", "emulator-5684", candidates(&[5554, 5682]))')
            + "// emulator-5554 was where this was first seen\n"}), 0,
       ["clean", "1 of 1 tests read"])
expect("no test read", run({}), 1, ["no test attribute found"])
expect("a test the scan does not read",
       run({"crates/a/tests/t.rs": test("1"), "crates/a/examples/e.rs": test('"emulator-5554"')}), 1,
       ["2 test attributes under crates/, 1 of them inside the test code read here"])

if failures:
    for f in failures:
        print(f"  - {f}")
    print("a-test-reaches-no-real-emulator-port.test: FAIL")
    sys.exit(1)
print("a-test-reaches-no-real-emulator-port.test: every case answered as it must (12 cases)")
