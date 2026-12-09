#!/usr/bin/env python3
"""Does the orphan-self-test gate go red when a self-test is orphaned?

This one has to pass its own rule: a gate about self-tests nobody runs,
with no self-test, would be the joke it exists to prevent.
"""

import importlib.util
import os
import shutil
import subprocess
import sys
import tempfile

# everything this script makes goes under one directory, removed when it ends
SCRATCH = tempfile.TemporaryDirectory(prefix="smix-a-selftest-nobody-runs-test-")

HERE = os.path.dirname(os.path.abspath(__file__))
GATE = os.path.join(HERE, "a-selftest-nobody-runs.py")
ROOT = os.path.dirname(os.path.dirname(HERE))


def gate_selftest_dirs():
    spec = importlib.util.spec_from_file_location("selftest_gate", GATE)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod.SELFTEST_DIRS


def tree(drop_reference=None, extra_selftest=None):
    # No `str | None` in the signature: /usr/bin/python3 on this machine
    # is old enough that the annotation is evaluated and raises at
    # import. preflight runs under a newer interpreter and the ship runs
    # under a login shell — a script that only loads in one of them
    # passes every rehearsal and fails the performance.
    d = tempfile.mkdtemp(dir=SCRATCH.name)
    os.makedirs(os.path.join(d, ".github", "workflows"))
    shutil.copytree(os.path.join(ROOT, "scripts"), os.path.join(d, "scripts"))
    for name in os.listdir(os.path.join(ROOT, ".github", "workflows")):
        shutil.copy(
            os.path.join(ROOT, ".github", "workflows", name),
            os.path.join(d, ".github", "workflows", name),
        )
    if drop_reference:
        for rel in (
            os.path.join("scripts", "dev", "preflight.sh"),
            os.path.join(".github", "workflows", "ci.yml"),
            os.path.join("scripts", "release", "ship.sh"),
        ):
            p = os.path.join(d, rel)
            if os.path.isfile(p):
                s = open(p, encoding="utf-8").read()
                open(p, "w", encoding="utf-8").write(s.replace(drop_reference, "REMOVED"))
    if extra_selftest:
        open(os.path.join(d, "scripts", "dev", extra_selftest), "w").write("# nothing\n")
    return d


def case(name: str, root: str, must_say: str) -> bool:
    p = subprocess.run([sys.executable, GATE, root], capture_output=True, text=True)
    out = p.stdout + p.stderr
    if p.returncode == 0:
        print(f"  FAIL {name}: passed on input it should refuse")
        return False
    if "Traceback" in out:
        print(f"  FAIL {name}: red by raising, not by judging\n{out}")
        return False
    if must_say not in out:
        print(f"  FAIL {name}: red, but does not say {must_say!r}\n{out}")
        return False
    print(f"  ok   {name}")
    return True


def main() -> int:
    ok = True

    # A self-test that exists and nothing names.
    ok &= case(
        "a brand new self-test nobody wired",
        tree(extra_selftest="never-wired-anywhere.test.py"),
        "is invoked by nothing",
    )

    # An existing one whose references are removed — the shape that
    # actually happened, an hour after the gate it tests was written.
    ok &= case(
        "an existing self-test loses its references",
        tree(drop_reference="publish-dag-is-complete.test"),
        "is invoked by nothing",
    )

    # An exemption that outlived its subject. The list is empty today,
    # and empty is when this matters most: whoever adds the first entry
    # has a reason that day, and nobody reads it again. A name that no
    # longer exists then goes on excusing nothing while reading as a
    # considered decision.
    d = tree()
    gate_copy = os.path.join(d, "scripts", "dev", "a-selftest-nobody-runs.py")
    src = open(gate_copy, encoding="utf-8").read()
    open(gate_copy, "w", encoding="utf-8").write(
        src.replace(
            "DRIVEN_ELSEWHERE: dict[str, str] = {}",
            'DRIVEN_ELSEWHERE: dict[str, str] = {"gone-long-ago.test.py": "an e2e"}',
            1,
        )
    )
    q = subprocess.run([sys.executable, gate_copy, d], capture_output=True, text=True)
    if q.returncode == 0 or "outlived its subject" not in q.stdout:
        print(f"  FAIL a stale exemption\n{q.stdout}{q.stderr}")
        ok = False
    else:
        print("  ok   a stale exemption")

    # The other spelling: a shell script whose self-test is a flag. This
    # is the one that got past the gate — six cases proving a tier could
    # still go red, and nothing calling them, while every `*.test.py`
    # beside them was accounted for.
    ok &= case(
        "a shell self-test loses its callers",
        tree(drop_reference="device-e2e-tier.sh --selftest"),
        "answers `--selftest` and nothing calls it",
    )

    # And that half must be able to lose its subject, too.
    # Every directory the gate scans, read from the gate: this loop had its
    # own copy without `scripts/lib`, and the first `--selftest` added
    # there kept the count up, so this case could no longer make the gate
    # lose its subject.
    d2 = tree()
    for rel in gate_selftest_dirs():
        for name in os.listdir(os.path.join(d2, rel)):
            if not name.endswith(".sh"):
                continue
            path = os.path.join(d2, rel, name)
            body = open(path, encoding="utf-8").read()
            if "--selftest" in body:
                open(path, "w", encoding="utf-8").write(
                    body.replace("--selftest", "--no-such-flag")
                )
    r2 = subprocess.run([sys.executable, GATE, d2], capture_output=True, text=True)
    if r2.returncode == 0 or "stopped finding its subject" not in r2.stdout:
        print(f"  FAIL shell self-tests all vanish\n{r2.stdout}{r2.stderr}")
        ok = False
    else:
        print("  ok   shell self-tests all vanish")

    # A gate CI must run, still called by preflight and gone from ci.yml:
    # preflight is a habit, and a habit is not the branch.
    d3 = tree()
    ci = os.path.join(d3, ".github", "workflows", "ci.yml")
    s = open(ci, encoding="utf-8").read()
    open(ci, "w", encoding="utf-8").write(s.replace("plugin-structure.test.py", "REMOVED"))
    ok &= case(
        "a CI-required self-test left only in preflight",
        d3,
        "plugin-structure.test.py must run in CI",
    )
    d4 = tree()
    ci = os.path.join(d4, ".github", "workflows", "ci.yml")
    s = open(ci, encoding="utf-8").read()
    open(ci, "w", encoding="utf-8").write(s.replace("cargo-deny-action", "REMOVED"))
    ok &= case("the dependency audit gone from ci.yml", d4, "cargo-deny-action must run in CI")
    p4 = subprocess.run([sys.executable, GATE, tree()], capture_output=True, text=True)
    if p4.returncode != 0 or "must run in CI" in p4.stdout:
        print(f"  FAIL every CI-required item in a run: step\n{p4.stdout}")
        ok = False
    else:
        print("  ok   every CI-required item in a run: step")

    p = subprocess.run([sys.executable, GATE, ROOT], capture_output=True, text=True)
    if p.returncode != 0:
        print(f"  FAIL the real tree: red on a tree that is correct\n{p.stdout}")
        ok = False
    else:
        print("  ok   the real tree passes")

    print("=== a-selftest-nobody-runs.test:", "PASS" if ok else "FAIL", "===")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
