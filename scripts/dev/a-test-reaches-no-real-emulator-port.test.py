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
        "pub struct AdbClient;\nimpl AdbClient {\n    pub fn live_devices(&self) {\n        rows();\n    }\n}\n"
        "pub fn install() {}\n")
BOTH = '.env("ANDROID_ADB_SERVER_PORT", "1").env("ANDROID_HOME", sdk)'


def adb_crate(lib: str, test_body: str) -> dict[str, str]:
    return {"crates/smix-adb/Cargo.toml": "[package]\nname = \"smix-adb\"\n",
            "crates/smix-adb/src/lib.rs": lib, "crates/smix-adb/tests/t.rs": test(test_body)}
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
expect("the adb port of the last console", run({"crates/a/tests/t.rs": test('("emulator-5683", "127.0.0.1:5683")')}), 1,
       ["names the serial emulator-5683", "dials the address 127.0.0.1:5683", "2 problem(s)"])
expect("the adb port of the last console as a number", run({"crates/a/tests/t.rs": test("5683u16")}), 1,
       ["holds the number 5683"])
expect("a range bound", run({"crates/a/tests/t.rs": test("5554..5600")}), 1,
       ["holds the number 5554", "holds the number 5600"])
expect("a range bound after a smaller one", run({"crates/a/tests/t.rs": test("0..5600")}), 1,
       ["holds the number 5600"])
expect("an open range from a console port", run({"crates/a/tests/t.rs": test("(5554..)")}), 1,
       ["crates/a/tests/t.rs:3: holds the number 5554"])
expect("an open range up to the last adb port", run({"crates/a/tests/t.rs": test("(..=5683)")}), 1,
       ["crates/a/tests/t.rs:3: holds the number 5683"])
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
ALLOWED_AT = "crates/smix-adb/src/console_port_tests.rs"
for line, words in [('"emulator-5554"', ["names the serial emulator-5554"]),
                    ('"127.0.0.1:5590"', ["dials the address 127.0.0.1:5590"]),
                    ('std::net::TcpStream::connect(("127.0.0.1", 5570))', ["holds the number 5570"]),
                    ('SocketAddr::from(([127, 0, 0, 1], 5600))', ["holds the number 5600"]),
                    ("connect(5554..5560)", ["holds the number 5554", "holds the number 5560"])]:
    expect(f"a file about the range still may not hold {line}",
           run({"crates/smix-adb/Cargo.toml": "[package]\nname = \"smix-adb\"\n",
                "crates/smix-adb/src/lib.rs": ASKS, ALLOWED_AT: test(line)}), 1,
           [f"{ALLOWED_AT}:3: " + words[0], *words[1:]])
expect("production code and near misses are not tests",
       run({"crates/a/tests/t.rs": test('("emulator-5684", "emulator-55540", "emulator-5553", "0F0F-5555-6666", 15600, "1.5600", 5600.5)')
            + "// emulator-5554 was where this was first seen\n"}), 0,
       ["clean", "1 of 1 tests read"])
expect("the smix binary started without the variables",
       run({"crates/a/tests/t.rs": test('Command::new(env!("CARGO_BIN_EXE_smix"))')}), 1,
       ["crates/a/tests/t.rs: names ANDROID_ADB_SERVER_PORT 0 time(s) for 1 start(s) without the helper (starts smix)",
        "crates/a/tests/t.rs: names ANDROID_HOME 0 time(s) for 1 start(s)"])
expect("the smix binary started with both variables",
       run({"crates/a/tests/t.rs": test('Command::new(env!("CARGO_BIN_EXE_smix"))' + BOTH)}), 0, ["clean"])
expect("the smix binary started with the server's port and no stand-in SDK",
       run({"crates/a/tests/t.rs": test('Command::new(env!("CARGO_BIN_EXE_smix")).env("ANDROID_ADB_SERVER_PORT", "1")')}), 1,
       ["names ANDROID_HOME 0 time(s) for 1 start(s) without the helper (starts smix)"])
expect("two starts and the variables named once",
       run({"crates/a/tests/t.rs": test('(Command::new(env!("CARGO_BIN_EXE_smix"))' + BOTH
                                        + ', Command::new(env!("CARGO_BIN_EXE_smix-mcp")))')}), 1,
       ["names ANDROID_ADB_SERVER_PORT 1 time(s) for 2 start(s)", "names ANDROID_HOME 1 time(s) for 2 start(s)"])
expect("another binary of the workspace started without the variables",
       run({"crates/a/tests/t.rs": test('Command::new(env!("CARGO_BIN_EXE_smix-mcp"))')}), 1,
       ["names ANDROID_ADB_SERVER_PORT 0 time(s) for 1 start(s) without the helper (starts smix-mcp)"])
expect("a binary outside the workspace's smix family",
       run({"crates/a/tests/t.rs": test('Command::new(env!("CARGO_BIN_EXE_other"))')}), 0, ["clean"])
expect("an environment cleared",
       run({"crates/a/tests/t.rs": test("helper().env_clear()")}), 1,
       ["names ANDROID_ADB_SERVER_PORT 0 time(s) for 1 start(s) without the helper (clears the environment of a command)"])
expect("a call that asks the adb server, two functions down",
       run(adb_crate(ASKS, "AdbClient::new().live_devices()")), 1,
       ["crates/smix-adb/tests/t.rs: does not name ANDROID_ADB_SERVER_PORT: calls live_devices, which reaches adb",
        "crates/smix-adb/tests/t.rs: does not name ANDROID_HOME: calls live_devices, which reaches adb"])
expect("source matcher patterns printed as data do not call adb",
       run(adb_crate(ASKS, '("AdbClient::new(", ".live_devices(", "env_clear()", r#"adb_path()"#)')), 0,
       ["clean"])
expect("a call that asks the adb server, with the server's port alone",
       run(adb_crate(ASKS, 'AdbClient::new().live_devices(); set("ANDROID_ADB_SERVER_PORT")')), 1,
       ["does not name ANDROID_HOME: calls live_devices, which reaches adb"])
expect("a call that asks the adb server, with both variables",
       run(adb_crate(ASKS, 'AdbClient::new().live_devices(); set("ANDROID_ADB_SERVER_PORT", "ANDROID_HOME")')), 0,
       ["clean"])
for seed in ["crate::std_command()", "crate::device_command(serial)", "Command::new(&adb_path().0)",
             "Command::new(&crate::adb_path().0)", "let bin = adb_path().0.clone()"]:
    expect(f"a call that runs the adb client through {seed}",
           run(adb_crate("pub fn ready_serials() {\n    " + seed + ";\n}\n",
                         "smix_adb::ready_serials()")), 1,
           ["does not name ANDROID_HOME: calls ready_serials, which reaches adb"])
expect("a free function called through its module, as forwarding::remove is",
       run({**adb_crate("pub mod forwarding;\n", "smix_adb::forwarding::remove(serial, 22093)"),
            "crates/smix-adb/src/forwarding.rs": "pub fn remove() {\n    crate::std_command();\n}\n"}), 1,
       ["does not name ANDROID_HOME: calls remove, which reaches adb"])
expect("a method of the same name on another type is not one",
       run({**adb_crate("pub mod forwarding;\n", "let mut v = vec![1]; v.remove(0); std::fs::remove_file(p)"),
            "crates/smix-adb/src/forwarding.rs": "pub fn remove() {\n    crate::std_command();\n}\n"}), 0,
       ["clean"])
expect("a function the test defines itself, of the same name",
       run({**adb_crate("pub mod forwarding;\n", "1"),
            "crates/smix-adb/src/forwarding.rs": "pub fn remove() {\n    crate::std_command();\n}\n"
                                                 "#[cfg(test)]\nmod tests {\n    fn remove() {}\n" + test("remove()") + "}\n"}),
       0, ["clean", "2 of 2 tests read"])
expect("the same call in smix-adb's own test module, to its own function",
       run({**adb_crate("pub mod forwarding;\n", "1"),
            "crates/smix-adb/src/forwarding.rs": "pub fn remove() {\n    crate::std_command();\n}\n"
                                                 "#[cfg(test)]\nmod tests {\n" + test("super::remove()") + "}\n"}),
       1, ["crates/smix-adb/src/forwarding.rs: does not name ANDROID_HOME: calls remove, which reaches adb"])
WITH_BINARY = ("pub struct AdbClient { binary: Option<String> }\nimpl AdbClient {\n"
               "    fn cmd(&self) { match self.binary { Some(b) => Command::new(b), None => Command::new(&adb_path().0) }; }\n"
               "    pub fn shell(&self) {\n        self.cmd();\n    }\n}\n")
expect("a client built with its own adb runs only that one",
       run(adb_crate(WITH_BINARY, 'AdbClient::with_binary("adb").shell()')), 0, ["clean"])
expect("a client built with the adb smix resolves",
       run(adb_crate(WITH_BINARY, 'AdbClient::with_binary("adb").shell(); AdbClient::new().shell()')), 1,
       ["does not name ANDROID_HOME: calls shell, which reaches adb"])
expect("a test that runs the adb smix resolves",
       run({"crates/a/tests/t.rs": test('Command::new(&smix_adb::adb_path().0).arg("devices").output()')}), 1,
       ["crates/a/tests/t.rs: does not name ANDROID_HOME: calls adb_path, which reaches adb"])
expect("a function whose message names a server-asking function in words does not call it",
       run(adb_crate(ASKS + 'pub fn judge() -> String {\n    "the rows (two) were not read".into()\n}\n',
                     "smix_adb::judge()")), 0, ["clean"])
expect("a call that does not ask the server",
       run(adb_crate(ASKS, "smix_adb::install()")), 0, ["clean"])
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
