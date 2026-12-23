#!/usr/bin/env python3
"""`measure_made` makes one simulator and one AVD, deletes both, and says so.

scripts/dev/lib/read-back-measure-made.sh driven against stand-in `smix`,
`xcrun` and `plutil` written into a temporary directory, with HOME and
ANDROID_AVD_HOME pointed inside it, so the records on disk the check reads
are the stand-ins' own. No simulator or emulator is made.

Checked: the Android create is given the image and profile read from the
driven AVD's config.ini; each platform's create comes after its own
`sim budget`, and no room leaves both creates out with the reason; both platforms give a reading
when the records come and go; when the delete answers but leaves the
record, the control reads the same before and after and the platform is
not judged.
"""

import json
import os
import re
import subprocess
import sys
import tempfile

SCRATCH = tempfile.TemporaryDirectory(prefix="smix-read-back-measure-made-test-")
HERE = os.path.dirname(os.path.abspath(__file__))
LIB = os.path.join(HERE, "lib", "read-back-measure-made.sh")

SMIX = r"""#!/usr/bin/env python3
import json, os, sys
a = sys.argv[1:]
open(os.environ["D"] + "/smix.asked", "a").write(" ".join(a) + "\n")
recs = os.environ["HOME"] + "/Library/Developer/CoreSimulator/Devices"
avds = os.environ["ANDROID_AVD_HOME"]
def arg(k): return a[a.index(k) + 1]
ok = {"ok": True, "verified": True, "why": None}
if a[:2] == ["sim", "resolve"]:
    print("UDID-ORIG")
elif a[:2] == ["sim", "budget"]:
    if os.environ.get("NO_ROOM"):
        print(json.dumps({"ok": False, "cause": "host"})); sys.exit(1)
    print(json.dumps({"ok": True}))
elif a[:3] == ["sim", "create", "--ios"]:
    os.makedirs(recs + "/UDID-MADE")
    json.dump({"name": arg("--name"), "deviceType": arg("--profile"), "runtime": arg("--runtime")},
              open(recs + "/UDID-MADE/device.plist", "w"))
    print(json.dumps(dict(ok, device={"id": "UDID-MADE"})))
elif a[:3] == ["sim", "create", "--android"]:
    open(avds + "/" + arg("--name") + ".ini", "w").write("path=" + avds + "/" + arg("--name") + ".avd\n")
    print(json.dumps(dict(ok, after={"avd": arg("--name")})))
elif a[:2] == ["sim", "delete"]:
    d = arg("--device")
    if not os.environ.get("DELETE_LEAVES"):
        if d == "UDID-MADE":
            os.remove(recs + "/UDID-MADE/device.plist"); os.rmdir(recs + "/UDID-MADE")
        else:
            os.remove(avds + "/" + d + ".ini")
    print(json.dumps(ok))
else:
    print(json.dumps({"ok": False})); sys.exit(1)
"""

XCRUN = r"""#!/usr/bin/env python3
import json, os
recs = os.environ["HOME"] + "/Library/Developer/CoreSimulator/Devices"
print(json.dumps({"devices": {"rt": [{"udid": u, "state": "Shutdown"} for u in os.listdir(recs)]}}))
"""

# `plutil -extract <key> raw -o - <file>` over the stand-ins' JSON records
PLUTIL = r"""#!/usr/bin/env python3
import json, sys
try:
    print(json.load(open(sys.argv[-1]))[sys.argv[2]])
except Exception:
    sys.exit(1)
"""


# the output directory of the last drive
LAST_OUT: list[str] = []


def drive(body: str = "measure_made", **env_extra: str) -> tuple[subprocess.CompletedProcess, list[str]]:
    d = tempfile.mkdtemp(dir=SCRATCH.name)
    for name, text in (("smix", SMIX), ("xcrun", XCRUN), ("plutil", PLUTIL)):
        with open(os.path.join(d, name), "w") as f:
            f.write(text)
        os.chmod(os.path.join(d, name), 0o755)
    recs = os.path.join(d, "home/Library/Developer/CoreSimulator/Devices/UDID-ORIG")
    os.makedirs(recs)
    json.dump({"name": "orig", "deviceType": "type.iPhone", "runtime": "runtime.iOS"},
              open(os.path.join(recs, "device.plist"), "w"))
    avds = os.path.join(d, "avd")
    os.makedirs(os.path.join(avds, "driven.avd"))
    open(os.path.join(avds, "driven.ini"), "w").write(f"avd.ini.encoding=UTF-8\npath={avds}/driven.avd\n")
    open(os.path.join(avds, "driven.avd", "config.ini"), "w").write(
        "hw.device.name=pixel_8\nimage.sysdir.1=system-images/android-37.0/default/arm64-v8a/\n")
    out_dir = os.path.join(d, "out")
    os.makedirs(out_dir)
    LAST_OUT[:] = [out_dir]
    env = dict(os.environ, PATH=f"{d}:{os.environ['PATH']}", D=d, HOME=os.path.join(d, "home"),
               ANDROID_AVD_HOME=avds, SMIX=os.path.join(d, "smix"), OUT=out_dir,
               SMIX_E2E_IOS="sim-ios", SMIX_E2E_ANDROID="driven", **env_extra)
    for k in ("SMIX_E2E_MAKES_NO_SIMULATOR", "SMIX_E2E_EVIDENCE"):
        env.pop(k, None)
    script = f'set -uo pipefail\nsource "$1"\n{body}\necho REACHED THE END\n'
    out = subprocess.run(["bash", "-c", script, "drive", LIB], capture_output=True, text=True, env=env,
                         timeout=120)
    return out, open(os.path.join(d, "smix.asked")).read().splitlines()


def lines(out: subprocess.CompletedProcess, head: str) -> list[str]:
    return [l for l in out.stdout.splitlines() if l.startswith(head)]


def main() -> int:
    out, asked = drive('measure_made\nmeasure_tally k; echo "tally-rc=$?"')
    assert "REACHED THE END" in out.stdout, (out.returncode, out.stderr[-800:])
    # the two platforms' readings are the two rounds, each tallied once
    n = len(lines(out, "MEASURE M5 platform="))
    assert n == 2 and lines(out, "MEASURE-TALLY ") == [f"MEASURE-TALLY kind=k started={n} counted={n} not_counted=0 unjudged=0"], out.stdout
    creates = [c for c in asked if c.startswith("sim create --android")]
    assert len(creates) == 1, asked
    assert creates[0].startswith("sim create --android --image system-images;android-37.0;default;arm64-v8a "
                                 "--profile pixel_8 --name smix-read-back-"), creates
    # each create follows a budget read of its own
    seq = [c.split()[1] for c in asked if c.split()[:2] in (["sim", "budget"], ["sim", "create"])]
    assert seq == ["budget", "create", "budget", "create"], asked
    assert len([c for c in asked if c.startswith("sim delete")]) == 2, asked
    assert len(lines(out, "MEASURE M5 platform=ios create=")) == 1, out.stdout
    assert len(lines(out, "MEASURE M5 platform=android create=")) == 1, out.stdout
    assert lines(out, "MEASURE M5 left made_ios='' made_avd=''"), out.stdout
    assert not lines(out, "MEASURE-UNJUDGED"), out.stdout

    # the delete answers and leaves the record: the control reads "there" both times
    out, asked = drive('measure_made\nmeasure_tally k; echo "tally-rc=$?"', DELETE_LEAVES="1")
    un = lines(out, "MEASURE-UNJUDGED M5 platform=")
    assert len(un) == 2 and all("not read there after the create and gone after the delete" in l for l in un), out.stdout
    # both rounds unjudged: none counted, said by the status
    assert lines(out, "MEASURE-TALLY ") + lines(out, "tally-rc=") == [
        "MEASURE-TALLY kind=k started=2 counted=0 not_counted=0 unjudged=2", "tally-rc=77"], out.stdout
    assert not lines(out, "MEASURE M5 platform="), out.stdout

    # no room: neither platform makes a device, and each says why
    out, asked = drive(NO_ROOM="1")
    assert "REACHED THE END" in out.stdout, (out.returncode, out.stderr[-800:])
    assert len([c for c in asked if c.startswith("sim budget")]) == 2, asked
    assert not [c for c in asked if c.startswith("sim create")], asked
    for p, tag in (("ios", "IOS"), ("android", "AND")):
        said = open(os.path.join(LAST_OUT[0], f"M5-{p}.lines")).read()
        assert re.search(rf"^C11 {tag}-CREATE SKIP sim budget exit 1, read before making an? \w+, so none was made", said, re.M), said
    print("read-back-measure-made.test: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
