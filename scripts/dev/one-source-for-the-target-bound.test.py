#!/usr/bin/env python3
"""Does the one-source gate go red on a second copy of the target bound, on a
listed place that is gone, and on a wait for a target that reads the
transport retry span instead of TargetLook?

Each case builds a small git tree, copies the gate into it with its own
PLACES and COUNT, and reads the verdict. The copies in the cases are the
shapes the tree held before every wait read `TargetLook`.
"""

import os
import re
import shutil
import subprocess
import sys
import tempfile

# everything this script makes goes under one directory, removed when it ends
SCRATCH = tempfile.TemporaryDirectory(prefix="smix-one-source-for-the-target-bound-test-")

HERE = os.path.dirname(os.path.abspath(__file__))
GATE = os.path.join(HERE, "one-source-for-the-target-bound.py")

AUTHORITY = "/// how long an element is looked for\npub const USUAL_MS: u64 = 5000;\n"
RETRY = "/// asked again\nconst TRANSPORT_RETRY_FOR: Duration = Duration::from_millis(5000);\n"
LISTED = [
    ("crates/d/src/target_look.rs", "pub const USUAL_MS: u64 = 5000;", "the authority"),
    ("crates/d/src/lib.rs", "const TRANSPORT_RETRY_FOR", "a transport retry"),
]
TAP_LOOKS = ("crates/e/src/tap.rs", "let timeout = TargetLook::usual();", "TargetLook",
             "a tap's look for its target")
BASE = {"crates/d/src/target_look.rs": AUTHORITY, "crates/d/src/lib.rs": RETRY}


def tree(files, places, count, reads=()):
    d = tempfile.mkdtemp(dir=SCRATCH.name)
    subprocess.run(["git", "init", "-q", d], check=True)
    for rel, body in files.items():
        p = os.path.join(d, rel)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "w", encoding="utf-8") as f:
            f.write(body)
    gate = os.path.join(d, "scripts", "dev", "one-source-for-the-target-bound.py")
    os.makedirs(os.path.dirname(gate))
    shutil.copy(GATE, gate)
    src = open(gate, encoding="utf-8").read()
    listed = "PLACES = [\n" + "".join(f"    ({r!r}, {t!r}, {w!r}),\n" for r, t, w in places) + "]"
    src, k = re.subn(r"^PLACES = \[\n.*?^\]$", lambda _: listed, src, flags=re.M | re.S)
    if k != 1:
        raise SystemExit("the gate has no single `PLACES = [ ... ]` block to set")
    listed = "READS = [\n" + "".join(f"    {r!r},\n" for r in reads) + "]"
    src, k = re.subn(r"^READS = \[\n.*?^\]$", lambda _: listed, src, flags=re.M | re.S)
    if k != 1:
        raise SystemExit("the gate has no single `READS = [ ... ]` block to set")
    src, k = re.subn(r"^COUNT = \d+$", f"COUNT = {count}", src, flags=re.M)
    if k != 1:
        raise SystemExit("the gate has no single `COUNT = <n>` line to set")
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


def with_file(rel, body):
    files = dict(BASE)
    files[rel] = body
    return files


def main():
    if not os.path.isfile(GATE):
        print("RED: one-source-for-the-target-bound.py does not exist")
        return 1
    copy = "reads smix_driver::TargetLook"
    cases = [
        ("the listed places and nothing else", tree(BASE, LISTED, 2), 0, "clean — 2 lines"),
        ("a 5 s far from any wait is not a target bound",
         tree(with_file("crates/e/src/a.rs", "let s = \"a\".repeat(5000);\n"), LISTED, 2), 0, None),
        ("one more copy in a target wait",
         tree(with_file("crates/e/src/a.rs",
                        "app.wait_for(sel, Duration::from_secs(5)).await?;\n"), LISTED, 2),
         1, copy),
        ("a flag's default written as the number",
         tree(with_file("crates/e/src/a.rs",
                        '#[arg(long = "timeout-ms", default_value_t = 5000)]\n'), LISTED, 2),
         1, copy),
        ("a test constant under a doc that names the bound",
         tree(with_file("crates/e/src/a.rs", "/// A tap's usual bound.\n"
                        "const AIM_FOR: Duration = Duration::from_millis(5000);\n"), LISTED, 2),
         1, copy),
        ("a copy spelled 5_000 inside a timeout",
         tree(with_file("crates/e/src/a.rs", "let timeout = ms(5_000);\n"), LISTED, 2), 1, copy),
        ("a rustfmt-split wait whose wait word is five lines up",
         tree(with_file("crates/e/src/a.rs", "app.wait_for(\n    &sel,\n    Some(scope),\n"
                        "    retries,\n    &mut seen,\n    Duration::from_secs(5),\n)\n"),
              LISTED, 2), 1, copy),
        ("a bare constant of 5000 ms with no wait word near",
         tree(with_file("crates/e/src/a.rs",
                        "const AIM: Duration = Duration::from_millis(5000);\n"), LISTED, 2),
         1, copy),
        ("a tool description that says 5s in words",
         tree(with_file("crates/e/src/a.rs", '#[tool(\n    description = "Assert it is there, '
                        'waiting up to 5s. Fails with the elements."\n)]\n'), LISTED, 2),
         1, copy),
        ("a clap help that says 5 s in words",
         tree(with_file("crates/e/src/a.rs", '#[arg(long, help = "looked for for 5 s")]\n'),
              LISTED, 2), 1, copy),
        ("a description with 25s and 0.5 s is not the bound",
         tree(with_file("crates/e/src/a.rs", '#[tool(description = "up to 25s, then 0.5 s")]\n'),
              LISTED, 2), 0, None),
        ("a listed wait for a target that reads TargetLook",
         tree(with_file("crates/e/src/tap.rs", "let timeout = TargetLook::usual();\n"),
              LISTED, 2, [TAP_LOOKS]), 0, None),
        ("a listed wait for a target that went back to the retry span",
         tree(with_file("crates/e/src/tap.rs", "let timeout = TRANSPORT_RETRY_FOR;\n"),
              LISTED, 2, [TAP_LOOKS]), 1, "1 listed read(s) of TargetLook"),
        ("a read of the retry span that is not listed",
         tree(with_file("crates/e/src/read.rs", "let timeout = TRANSPORT_RETRY_FOR;\n"),
              LISTED, 2), 1, "goes into READS"),
        ("a listed read of the retry span",
         tree(with_file("crates/e/src/read.rs", "let timeout = TRANSPORT_RETRY_FOR;\n"),
              LISTED, 2, [("crates/e/src/read.rs", "let timeout = TRANSPORT_RETRY_FOR;",
                           "TRANSPORT_RETRY_FOR", "a read")]), 0, None),
        ("a listed place whose line is gone",
         tree({"crates/d/src/target_look.rs": AUTHORITY,
               "crates/d/src/lib.rs": "const TRANSPORT_RETRY_FOR: Duration = RETRY;\n"},
              LISTED, 2), 1, "fix the entry in PLACES"),
        ("COUNT one above what is listed", tree(BASE, LISTED, 3), 1, "COUNT says 3"),
        ("COUNT one below what is listed", tree(BASE, LISTED, 1), 1, "COUNT says 1"),
        ("no rust file under crates/*/src", tree({"README": "x\n"}, LISTED, 2), 1, "reading air"),
    ]
    ok = True
    for name, gate, rc, say in cases:
        ok &= case(name, gate, rc, say)
    ok &= len(cases) == 19
    print("=== one-source-for-the-target-bound.test:", "PASS" if ok else "FAIL", "===")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
