#!/usr/bin/env python3
"""The machine-scope gate can still go red, wherever the resolvers live.

A fixture tree puts the CLI's resolvers in `device_resolve.rs` (as the split
of `main.rs` does) and every other listed name in the files the gate reads.
The names come from the gate's own three tables, so a name added there is
in the fixture too. Cases:

  - every resolver where the split puts it → clean, and the count of judged
    resolvers is the number of names the fixture defines;
  - a machine-scoped resolver in `device_resolve.rs` reads the working
    directory without handing it to another machine resolver → red, naming
    the file and line;
  - the machine-scoped names of the CLI are defined nowhere → red, naming
    them (a gate reading only `main.rs` would pass this);
  - a function that resolves a path and is on no list → red;
  - a capsule record written to or deleted from the checkout's store → red,
    naming the function; one that is only read → clean.
"""

import ast
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
GATE = os.path.join(HERE, "device-facts-are-machine-scoped.py")


def tables():
    tree = ast.parse(open(GATE, encoding="utf-8").read())
    out = {}
    for node in tree.body:
        if isinstance(node, ast.Assign) and len(node.targets) == 1:
            name = getattr(node.targets[0], "id", None)
            if name in ("MACHINE", "CHECKOUT", "DECIDES_NOTHING"):
                out[name] = list(ast.literal_eval(node.value))
    assert set(out) == {"MACHINE", "CHECKOUT", "DECIDES_NOTHING"}, f"gate tables moved: {sorted(out)}"
    return out


T = tables()
CLI_RESOLVERS = ["registry_path", "load_registry", "emulator_console_path"]
for n in CLI_RESOLVERS:
    assert n in T["MACHINE"], f"{n} is no longer machine-scoped in the gate"
NAMES = sorted({n for names in T.values() for n in names})


def fn(name, body="    std::path::PathBuf::new()\n"):
    return f"pub(crate) fn {name}() -> std::path::PathBuf {{\n{body}}}\n\n"


REGISTRY_PATH_BODY = "    let p = smix_lease::store::machine_root();\n    p.unwrap()\n"


def fixture(device_resolve, extra=""):
    others = [n for n in NAMES if n not in CLI_RESOLVERS]
    return {
        "crates/smix-cli/src/main.rs": "mod device_resolve;\nmod other;\n\nfn main() {}\n",
        "crates/smix-cli/src/device_resolve.rs": device_resolve,
        "crates/smix-cli/src/other.rs": "".join(fn(n) for n in others) + extra
        + "fn write() {\n    SimRegistry::register(&registry_path(), x);\n}\n",
        "crates/smix-simctl/src/registry.rs": "pub fn unrelated() {}\n",
    }


COMPLETE = (
    fn("registry_path", REGISTRY_PATH_BODY)
    + fn("load_registry", "    open_all(&registry_path())\n")
    + fn("emulator_console_path")
)

# the registry split into a module tree: a resolver and a writer under `registry/`
REGISTRY_SPLIT = {
    "crates/smix-simctl/src/registry.rs": "mod write;\npub fn unrelated() {}\n",
    "crates/smix-simctl/src/registry/write.rs": fn("open_all") + "fn add(path: &Path) {\n    Self::register(path, a, b)?;\n}\n",
}
FALLBACK = "fn fallback() {\n    let p = registry_path().unwrap_or_else(|_| here());\n}\n"


def store_call(name, call):
    return f"fn {name}(root: &Path) {{\n    open_store(root)?\n        .capsules()\n        .{call}(udid)\n}}\n"


def split_fixture(more):
    files = fixture(COMPLETE)
    files["crates/smix-cli/src/other.rs"] = files["crates/smix-cli/src/other.rs"].replace(fn("open_all"), "")
    files.update(REGISTRY_SPLIT)
    files.update(more)
    return files


CASES = [
    ("every resolver where the split puts it", fixture(COMPLETE), 0,
     [f"clean — {len(NAMES)} resolver(s) declared"]),
    ("a machine resolver reads the working directory", fixture(COMPLETE.replace(
        REGISTRY_PATH_BODY, "    std::env::current_dir().unwrap()\n")), 1,
     ["crates/smix-cli/src/device_resolve.rs:1 `registry_path` is declared machine-scoped"]),
    ("the CLI's machine resolvers are defined nowhere", fixture(""), 1,
     [f"`{n}` is in MACHINE and no function of that name is defined" for n in CLI_RESOLVERS]),
    ("a resolver on no list", fixture(COMPLETE, fn("cache_dir")), 1,
     ["`cache_dir` resolves a place to put something and is in none of the three lists"]),
    ("a resolver and a writer in registry/write.rs", split_fixture({}), 0,
     [f"clean — {len(NAMES)} resolver(s) declared"]),
    ("a fallback write inside the registry tree is exempt", split_fixture({
        "crates/smix-simctl/src/registry/write.rs": REGISTRY_SPLIT["crates/smix-simctl/src/registry/write.rs"] + FALLBACK}),
     0, ["clean"]),
    ("a fallback write in a CLI file that is also named registry.rs", split_fixture({
        "crates/smix-cli/src/registry.rs": FALLBACK}), 1,
     ["crates/smix-cli/src/registry.rs:2 falls back to a path of its own"]),
    ("a capsule record written to the checkout's store", fixture(COMPLETE, store_call("write_state", "put_json")), 1,
     ["`write_state` calls `.put_json(` on"]),
    ("a capsule record deleted from the checkout's store", fixture(COMPLETE, store_call("clear_state", "delete")), 1,
     ["`clear_state` calls `.delete(` on"]),
    ("a capsule record written through a variable", fixture(COMPLETE,
        "fn keep(root: &Path) {\n    let c = store.capsules();\n    c.put_json::<T>(udid, &s)\n}\n"), 1,
     ["`keep` calls `.put_json(` on"]),
    ("a capsule record written by the function that reads them", fixture(COMPLETE, store_call("store_record", "put_json")), 1,
     ["`store_record` calls `.put_json(` on"]),
    ("a capsule record read by another function", fixture(COMPLETE, store_call("look", "get_json")), 1,
     ["`look` reaches the checkout store's capsules"]),
    ("a capsule record read from the checkout's store", fixture(COMPLETE, store_call("store_record", "get_json")), 0,
     ["clean"]),
]


def run(files):
    with tempfile.TemporaryDirectory() as root:
        for rel, text in files.items():
            path = os.path.join(root, rel)
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, "w", encoding="utf-8") as fh:
                fh.write(text)
        return subprocess.run([sys.executable, GATE, root], capture_output=True, text=True)


failures = []
for name, files, want, markers in CASES:
    r = run(files)
    out = r.stdout + r.stderr
    if r.returncode != want or "Traceback" in out:
        failures.append(f"{name}: expected rc={want}, got rc={r.returncode}\n{out}")
    for m in markers:
        if m not in out:
            failures.append(f"{name}: verdict says nothing about {m!r}\n{out}")

if failures:
    print("device-facts-are-machine-scoped.test: FAILED")
    for f in failures:
        print(f"  - {f}")
    sys.exit(1)
print(f"device-facts-are-machine-scoped.test: {len(CASES)} cases pass")
