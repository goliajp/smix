#!/usr/bin/env python3
"""Does the teardown scan check its own exemptions against the scripts?

Each case copies the gate and every e2e script into a throwaway tree and
changes the one entry in NOT_A_SHUTDOWN. An exemption naming a script that
is gone excuses nothing; one naming a script that does shut a device down
is hiding a teardown the scan would otherwise judge.
"""

import glob
import os
import shutil
import subprocess
import sys
import tempfile

# everything this script makes goes under one directory, removed when it ends
SCRATCH = tempfile.TemporaryDirectory(prefix="smix-teardown-restores-scan-test-")

HERE = os.path.dirname(os.path.abspath(__file__))
GATE = os.path.join(HERE, "teardown-restores-scan.py")
EXEMPT = '"v2.13-c6-guard-e2e.sh": '


def run(exempt_as=None):
    d = tempfile.mkdtemp(dir=SCRATCH.name)
    dev = os.path.join(d, "scripts", "dev")
    os.makedirs(dev)
    for path in glob.glob(os.path.join(HERE, "*-e2e.sh")):
        shutil.copy(path, dev)
    gate = os.path.join(dev, "teardown-restores-scan.py")
    src = open(GATE, encoding="utf-8").read()
    if exempt_as:
        if src.count(EXEMPT) != 1:
            raise SystemExit(f"the gate no longer exempts {EXEMPT.strip(': ')} — this test needs another entry")
        src = src.replace(EXEMPT, f'"{exempt_as}": ', 1)
    open(gate, "w", encoding="utf-8").write(src)
    p = subprocess.run([sys.executable, gate], capture_output=True, text=True)
    shutil.rmtree(d)
    return p.returncode, p.stdout + p.stderr


def case(name, exempt_as, want_rc, must_say=None):
    rc, out = run(exempt_as)
    if "Traceback" in out:
        print(f"  FAIL {name}: red by raising, not by judging\n{out}")
        return False
    if rc != want_rc or (must_say and must_say not in out):
        print(f"  FAIL {name}: exit {rc}, wanted {want_rc}" +
              (f" saying {must_say!r}" if must_say else "") + f"\n{out}")
        return False
    print(f"  ok   {name}")
    return True


def main():
    ok = True
    ok &= case("the exemptions as they stand", None, 0)
    ok &= case("an exemption for a script that is not there", "gone-long-ago-e2e.sh", 1,
               "gone-long-ago-e2e.sh names a script that is not there")
    ok &= case("an exemption for a script that does shut a device down",
               "v26.1-device-lifecycle-fence-e2e.sh", 1,
               "v26.1-device-lifecycle-fence-e2e.sh no longer needs the exemption")
    print("=== teardown-restores-scan.test:", "PASS" if ok else "FAIL", "===")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
