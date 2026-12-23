#!/usr/bin/env python3
"""Does the hosted-Mac gate go red, once for each thing it holds?

Every case is the real workflow with one thing changed, and a change that
finds nothing to change is a failure of the case, not a pass.
"""

import os
import subprocess
import sys
import tempfile

SCRATCH = tempfile.TemporaryDirectory(prefix="smix-hosted-macs-are-few-test-")
HERE = os.path.dirname(os.path.abspath(__file__))
GATE = os.path.join(HERE, "hosted-macs-are-few.py")
ROOT = os.path.dirname(os.path.dirname(HERE))
with open(os.path.join(ROOT, ".github", "workflows", "ci.yml"), encoding="utf-8") as fh:
    REAL = fh.read()


def run(files):
    root = tempfile.mkdtemp(dir=SCRATCH.name)
    wf = os.path.join(root, ".github", "workflows")
    os.makedirs(wf)
    for name, text in files.items():
        with open(os.path.join(wf, name), "w", encoding="utf-8") as out:
            out.write(text)
    p = subprocess.run([sys.executable, GATE, root], capture_output=True, text=True)
    return p.returncode, p.stdout + p.stderr


def case(name, files, must_say, want=1):
    if want and files.get("ci.yml") == REAL and len(files) == 1:
        print(f"  FAIL {name}: the change did not land")
        return False
    code, out = run(files)
    if code != want or "Traceback" in out or must_say not in out:
        print(f"  FAIL {name}: exit {code}, wanted {want} and {must_say!r}\n{out}")
        return False
    print(f"  ok   {name}")
    return True


def in_job(job, old, new):
    i = REAL.index(f"\n  {job}:\n")
    return REAL[:i] + REAL[i:].replace(old, new, 1)


def main():
    ok = case("the workflow as it is", {"ci.yml": REAL}, "clean — 3 jobs", want=0)
    ok &= case("a fourth job on a Mac",
               {"ci.yml": in_job("deny", "runs-on: ubuntu-latest", "runs-on: macos-15")}, "4 jobs ask")
    ok &= case("a Mac job that runs on every push",
               {"ci.yml": in_job("rust-and-swift", "    if: inputs.hosted_macs", "    # if: inputs.hosted_macs")},
               "`rust-and-swift` asks for a hosted Mac when nobody")
    ok &= case("a Mac job on every run started by hand",
               {"ci.yml": in_job("rust-and-swift", "    if: inputs.hosted_macs",
                                 "    if: github.event_name == 'workflow_dispatch'")},
               "`rust-and-swift` asks for a hosted Mac when nobody")
    ok &= case("a Mac job that runs on develop too",
               {"ci.yml": in_job("portable-corpus", "    if: inputs.hosted_macs",
                                 "    if: inputs.hosted_macs || github.ref == 'refs/heads/develop'")},
               "`portable-corpus` asks for a hosted Mac when nobody")
    ok &= case("a start by hand that asks for Macs unless told not to",
               {"ci.yml": REAL.replace("        default: false\n", "        default: true\n", 1)}, "`hosted_macs` is not")
    ok &= case("a start by hand that cannot ask for Macs",
               {"ci.yml": REAL.replace("      hosted_macs:\n", "      macs:\n", 1)}, "`hosted_macs` is not")
    ok &= case("a choice of Macs that is a text, so `false` is true",
               {"ci.yml": REAL.replace("        type: boolean\n", "        type: string\n", 1)}, "`hosted_macs` is not")
    ok &= case("a matrix on a Mac job",
               {"ci.yml": in_job("mac-prebuilds", "    runs-on: macos-15",
                                 "    strategy:\n      matrix:\n        t: [a, b]\n    runs-on: macos-15")},
               "`mac-prebuilds` has a matrix")
    ok &= case("a Mac job nobody names",
               {"ci.yml": REAL.replace("needs: [rust-and-swift, portable-corpus, ", "needs: [rust-and-swift, ")},
               "`macos-side` names")
    ok &= case("a Mac named outside every job",
               {"ci.yml": REAL.replace("\njobs:\n", "\nenv:\n  IMAGE: macos-15\njobs:\n", 1)}, "inside a job")
    ok &= case("no Mac at all", {"ci.yml": REAL.replace("macos-15", "ubuntu-latest")}, "reading air")
    ok &= case("another workflow on a Mac",
               {"ci.yml": REAL, "extra.yml": "jobs:\n  a:\n    runs-on: macos-latest\n"}, "extra.yml asks")
    ok &= case("no ci.yml", {}, "no .github/workflows/ci.yml")
    print(f"=== hosted-macs-are-few.test: {'PASS' if ok else 'FAIL'} ===")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
