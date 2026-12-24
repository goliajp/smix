#!/usr/bin/env python3
"""The check for ports let go can go red, and is not red for one that is held."""

import importlib.util
import os
import subprocess
import sys
import tempfile

CHECK = os.path.join(os.path.dirname(os.path.abspath(__file__)), "a-port-a-test-lets-go.py")
spec = importlib.util.spec_from_file_location("check", CHECK)
check = importlib.util.module_from_spec(spec)
spec.loader.exec_module(check)
ok = True


def case(name, got, want):
    global ok
    ok &= got == want
    print(f"  {'ok  ' if got == want else 'FAIL'} {name}" + ("" if got == want else f": {got!r}, not {want!r}"))


LET_GO = {
    "read where it is bound": 'let port = std::net::TcpListener::bind("127.0.0.1:0")\n    .expect("b")\n    .local_addr()\n    .expect("a")\n    .port();',
    "read through a closure": 'let port = TcpListener::bind("127.0.0.1:0")\n    .and_then(|l| l.local_addr())\n    .expect("a port")\n    .port();',
    "a function that returns it": 'fn free() -> u16 {\n    let l = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();\n    l.local_addr().unwrap().port()\n}',
    "a block that is it": 'let port = {\n    let l = TcpListener::bind("127.0.0.1:0").expect("b");\n    l.local_addr().expect("a").port()\n};',
    "a function that names it first": 'fn free() -> u16 {\n    let l = TcpListener::bind("127.0.0.1:0").unwrap();\n    let port = l.local_addr().unwrap().port();\n    port\n}',
    "dropped at once": 'let l = TcpListener::bind("127.0.0.1:0").unwrap();\nlet port = l.local_addr().unwrap().port();\ndrop(l);\nask(port);',
    "dropped after its address was named": 'let l = TcpListener::bind("127.0.0.1:0").unwrap();\nlet at = l.local_addr().unwrap();\nlet port = at.port();\ndrop(l);',
    "dropped by the long name, the port typed": 'let l: TcpListener = TcpListener::bind("127.0.0.1:0").unwrap();\nlet port: u16 = l.local_addr().unwrap().port();\nstd::mem::drop(l);',
}
HELD = {
    "a client socket's port": 'let peer = TcpListener::bind("127.0.0.1:0").expect("b");\nlet held = TcpStream::connect(peer.local_addr().expect("a")).expect("c");\nlet port = held.local_addr().expect("a").port();',
    "kept before it is dropped": 'let l = TcpListener::bind("127.0.0.1:0").unwrap();\nlet _held = keep_its_port(&l);\nlet port = l.local_addr().unwrap().port();\ndrop(l);',
    "served from a thread": 'fn serve() -> u16 {\n    let l = TcpListener::bind("127.0.0.1:0").unwrap();\n    let port = l.local_addr().unwrap().port();\n    std::thread::spawn(move || hold(l));\n    port\n}',
    "dropped after it was asked": 'let l = TcpListener::bind("127.0.0.1:0").unwrap();\nlet port = l.local_addr().unwrap().port();\nlet said = ask(port);\ndrop(l);\nassert!(said.contains(&port.to_string()));',
    "handed to a function": 'fn serving() -> u16 {\n    serving_on(TcpListener::bind("127.0.0.1:0").expect("b"), serve)\n}\nfn other(l: TcpListener) -> u16 {\n    l.local_addr().unwrap().port()\n}',
    "a port of its own choice": 'let l = TcpListener::bind("127.0.0.1:22087").unwrap();\ndrop(l);',
}
for name, text in LET_GO.items():
    case(f"let go: {name}", len(check.let_go(text)), 1)
for name, text in HELD.items():
    case(f"not let go: {name}", check.let_go(text), [])


def judged(texts):
    with tempfile.TemporaryDirectory(prefix="smix-a-port-a-test-lets-go-") as folder:
        os.mkdir(os.path.join(folder, "crates"))
        for i, text in enumerate(texts):
            with open(os.path.join(folder, "crates", f"{i}.rs"), "w", encoding="utf-8") as f:
                f.write(text)
        subprocess.run(["git", "init", "-q", folder], check=True)
        subprocess.run(["git", "-C", folder, "add", "."], check=True)
        run = subprocess.run([sys.executable, CHECK], cwd=folder, capture_output=True, text=True)
        return run.returncode, "crates/20.rs:1: " in run.stdout, "too few" in run.stdout


served = [HELD["served from a thread"]] * 20
case("a tree where every port is held is clean", judged(served), (0, False, False))
case("one let go is named by its file and line", judged(served + [LET_GO["dropped at once"]]), (1, True, False))
case("a tree with hardly a listener is not judged", judged(served[:3]), (1, False, True))
print("=== a-port-a-test-lets-go.test:", "PASS" if ok else "FAIL", "===")
sys.exit(0 if ok else 1)
