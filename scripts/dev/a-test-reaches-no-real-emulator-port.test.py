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
ASKS = ("#[cfg(test)]\nmod console_port_tests;\nfn host_query() {}\nfn rows() {\n    host_query();\n}\n"
        "pub fn live_devices() {\n    rows();\n}\npub fn install() {}\n")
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
asked = 0


def expect(name: str, got: tuple[int, str], code: int, words: list[str]) -> None:
    global asked
    asked += 1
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
       ["holds the number 5570, a port an emulator can hold"])
expect("an odd serial, an emulator's adb port", run({"crates/a/tests/t.rs": test('"emulator-5555"')}), 1,
       ["names the serial emulator-5555"])
expect("a number in the range on a line that dials nothing", run({"crates/a/tests/t.rs": test("5600u16")}), 1,
       ["crates/a/tests/t.rs:3: holds the number 5600, a port an emulator can hold"])
expect("a number in the range in a file about the range",
       run({"crates/smix-adb/Cargo.toml": "[package]\nname = \"smix-adb\"\n",
            "crates/smix-adb/src/lib.rs": ASKS,
            "crates/smix-adb/src/console_port_tests.rs": test("candidates(&[5554, 5682])")}), 0,
       ["clean", "1 of 1 tests read"])
expect("production code and near misses are not tests",
       run({"crates/a/tests/t.rs": test('("emulator-5684", "emulator-55540", "emulator-5553", "0F0F-5555-6666", 15600)')
            + "// emulator-5554 was where this was first seen\n"}), 0,
       ["clean", "1 of 1 tests read"])
expect("the smix binary started without the variable",
       run({"crates/a/tests/t.rs": test('Command::new(env!("CARGO_BIN_EXE_smix"))')}), 1,
       ["crates/a/tests/t.rs: does not name ANDROID_ADB_SERVER_PORT: starts smix without the helper"])
expect("the smix binary started with the variable",
       run({"crates/a/tests/t.rs": test('Command::new(env!("CARGO_BIN_EXE_smix")).env("ANDROID_ADB_SERVER_PORT", "1")')}), 0,
       ["clean"])
expect("another binary of the workspace started without the variable",
       run({"crates/a/tests/t.rs": test('Command::new(env!("CARGO_BIN_EXE_smix-mcp"))')}), 1,
       ["does not name ANDROID_ADB_SERVER_PORT: starts smix-mcp without the helper"])
expect("a binary outside the workspace's smix family",
       run({"crates/a/tests/t.rs": test('Command::new(env!("CARGO_BIN_EXE_other"))')}), 0, ["clean"])
expect("an environment cleared",
       run({"crates/a/tests/t.rs": test("helper().env_clear()")}), 1,
       ["does not name ANDROID_ADB_SERVER_PORT: clears the environment of a command"])
expect("a call that asks the adb server, two functions down",
       run({"crates/smix-adb/Cargo.toml": "[package]\nname = \"smix-adb\"\n",
            "crates/smix-adb/src/lib.rs": ASKS,
            "crates/smix-adb/tests/t.rs": test("AdbClient::new().live_devices()")}), 1,
       ["crates/smix-adb/tests/t.rs: does not name ANDROID_ADB_SERVER_PORT: calls live_devices, which asks the adb server"])
expect("a call that does not ask the server",
       run({"crates/smix-adb/Cargo.toml": "[package]\nname = \"smix-adb\"\n",
            "crates/smix-adb/src/lib.rs": ASKS,
            "crates/smix-adb/tests/t.rs": test("AdbClient::new().install()")}), 0, ["clean"])
expect("a smix-adb whose source names no server question",
       run({"crates/smix-adb/Cargo.toml": "[package]\nname = \"smix-adb\"\n",
            "crates/smix-adb/src/lib.rs": "pub fn live_devices() {}\n",
            "crates/a/tests/t.rs": test("1")}), 1,
       ["no function of smix-adb found to ask the adb server"])
expect("no test read", run({}), 1, ["no test attribute found"])
expect("a test the scan does not read",
       run({"crates/a/tests/t.rs": test("1"), "crates/a/examples/e.rs": test('"emulator-5554"')}), 1,
       ["2 test attributes under crates/, 1 of them inside the test code read here"])

if failures:
    for f in failures:
        print(f"  - {f}")
    print("a-test-reaches-no-real-emulator-port.test: FAIL")
    sys.exit(1)
print(f"a-test-reaches-no-real-emulator-port.test: every case answered as it must ({asked} cases)")
