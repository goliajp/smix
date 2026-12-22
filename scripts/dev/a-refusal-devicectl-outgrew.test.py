#!/usr/bin/env python3
"""a-refusal-devicectl-outgrew.py must go red on the shapes it exists for.

Trees built in a temp dir — a minimal ACTION_PLATFORMS table and a fake
`xcrun` whose `devicectl … --help` prints canned SUBCOMMANDS sections —
judged by the real gate through SMIX_DEVICECTL_XCRUN.
"""

import os
import stat
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
GATE = os.path.join(HERE, "a-refusal-devicectl-outgrew.py")

TABLE = """
pub const ACTION_PLATFORMS: &[(&str, [Availability; 4])] = {
    use Availability::{RefusedByName as No, Works as Yes};
    const NO_DEVICECTL_VERB: &str = "devicectl has no verb for it";
    &[
        ("platform", [Yes, Yes, Yes, Yes]),
        ("screenshot", [Yes, Yes, Yes, Yes]),
        ("pasteboard_set", [Yes, Yes, No { why: "devicectl has `device pasteboard copy`; undriven", instead: "x" }, Yes]),
        ("pasteboard_get", [Yes, Yes, No { why: "devicectl has `device pasteboard paste`; undriven", instead: "x" }, Yes]),
        ("location_set", [Yes, Yes, No { why: "devicectl has `device simulate location coordinate`; undriven", instead: "x" }, Yes]),
        ("location_start", [Yes, Yes, No { why: "devicectl has `device simulate location route`; undriven", instead: "x" }, Yes]),
        ("set_animations_quiet", [Yes, Yes, No { why: NO_DEVICECTL_VERB, instead: "x" }, Yes]),
        (
            "add_media",
            [
                Yes,
                Yes,
                No {
                    why: "%(media_why)s",
                    instead: "x",
                },
                Yes,
            ],
        ),
        ("set_permission", [Yes, Yes, No { why: "no equivalent of simctl privacy", instead: "x" }, Yes]),
        ("erase", [Yes, Yes, No { why: "a phone is not erased from a host", instead: "x" }, Yes]),
        ("boot", [Yes, Yes, No { why: "a phone is switched on by hand", instead: "x" }, Yes]),
    ]
};
"""

# The table of commands outside the device-control trait, in a file of its
# own beside the action table; every tree here has it.
COMMANDS = """
pub const COMMAND_PLATFORMS: &[(&str, [Availability; 4])] = {
    use Availability::{RefusedByName as No, Works as Yes};
    &[
        ("app_log", [No { why: "simctl spawn only", instead: "x" }, Yes, No { why: "devicectl has no verb that reads a device's log", instead: "x" }, Yes]),
    ]
};
"""

EMPTY_TABLE = """
pub const ACTION_PLATFORMS: &[(&str, [Availability; 4])] = {
    use Availability::{RefusedByName as No, Works as Yes};
    &[
        ("platform", [Yes, Yes, Yes, Yes]),
        ("screenshot", [Yes, Yes, Yes, Yes]),
    ]
};
"""

# Canned `devicectl <parent> --help` SUBCOMMANDS sections, one file per
# parent path; the fake `xcrun` cats the one its arguments name.
# `with_media` decides whether `device` lists a media subcommand. The row
# this varies has to be one the gate still checks: it was `screenshot` until
# 10.2 drove that verb and its refusal left the table.
def fake_xcrun(path: str, with_media: bool, with_log: bool = False) -> None:
    d = os.path.dirname(path)
    top = "OVERVIEW: x\n\nSUBCOMMANDS:\n  capture                 Capture the device's screen.\n  pasteboard  x\n  settings  x\n  simulate  x\n"
    if with_media:
        top += "  media                   Add media to the device.\n"
    if with_log:
        top += "  logstream               Stream the device's log.\n"
    top += "\n  See help.\n"
    canned = {
        "device_pasteboard": "SUBCOMMANDS:\n  copy  x\n  paste  x\n  info  x\n\n",
        "device_simulate_location": "SUBCOMMANDS:\n  clear  x\n  coordinate  x\n  route  x\n\n",
        "device_simulate": "SUBCOMMANDS:\n  biometrics  x\n  location  x\n  statusBar  x\n\n",
        "device_settings": "SUBCOMMANDS:\n  appearance  x\n  audio  x\n  reset  x\n\n",
        "device": top,
    }
    for name, text in canned.items():
        with open(os.path.join(d, f"help_{name}.txt"), "w") as fh:
            fh.write(text)
    script = f"""#!/bin/sh
# $1 = devicectl, then the parent path, then --help (or --version)
shift
case "$*" in
  --version) echo "fake devicectl 1.0"; exit 0 ;;
esac
key=""
for a in "$@"; do
  [ "$a" = "--help" ] && break
  key="${{key}}${{key:+_}}$a"
done
f="{d}/help_$key.txt"
[ -f "$f" ] && cat "$f" || printf 'no such\n'
"""
    with open(path, "w") as fh:
        fh.write(script)
    os.chmod(path, os.stat(path).st_mode | stat.S_IEXEC)


def build(root: str, table: str, with_media: bool, split: bool = False, with_log: bool = False, commands: str = COMMANDS) -> str:
    """`split` puts the table in `device_control/table.rs` and its consts in `device_control.rs`."""
    src = os.path.join(root, "crates", "smix-sdk", "src")
    os.makedirs(os.path.join(src, "device_control"))
    root_text, sub_text = table, None
    if split:
        const = '    const NO_DEVICECTL_VERB: &str = "devicectl has no verb for it";\n'
        root_text, sub_text = "mod table;\n" + const.strip() + "\n", table.replace(const, "")
    with open(os.path.join(src, "device_control.rs"), "w") as fh:
        fh.write(root_text)
    if sub_text is not None:
        with open(os.path.join(src, "device_control", "table.rs"), "w") as fh:
            fh.write(sub_text)
    with open(os.path.join(src, "device_control", "commands.rs"), "w") as fh:
        fh.write(commands)
    xcrun = os.path.join(root, "xcrun")
    fake_xcrun(xcrun, with_media, with_log)
    return xcrun


def run(root: str, xcrun: str) -> subprocess.CompletedProcess:
    env = dict(os.environ, SMIX_DEVICECTL_XCRUN=xcrun)
    return subprocess.run([sys.executable, GATE, root], capture_output=True, text=True, env=env)


def main() -> int:
    fail = 0

    with tempfile.TemporaryDirectory() as tmp:
        x = build(tmp, TABLE % {"media_why": "devicectl has no verb for it"}, with_media=False)
        r = run(tmp, x)
        if r.returncode != 0:
            print(f"① verb absent, refusal says absent: expected green, exit {r.returncode}\n{r.stdout}")
            fail = 1

    with tempfile.TemporaryDirectory() as tmp:
        x = build(tmp, TABLE % {"media_why": "devicectl has no verb for it"}, with_media=True)
        r = run(tmp, x)
        if r.returncode != 1 or "add_media" not in r.stdout or "device media" not in r.stdout:
            print(f"② verb exists, refusal denies it: expected red naming the verb, exit {r.returncode}\n{r.stdout}")
            fail = 1

    with tempfile.TemporaryDirectory() as tmp:
        x = build(tmp, TABLE % {"media_why": "devicectl has `device media`; smix does not drive it yet"}, with_media=True)
        r = run(tmp, x)
        if r.returncode != 0:
            print(f"③ verb exists and the refusal names it: expected green, exit {r.returncode}\n{r.stdout}")
            fail = 1

    with tempfile.TemporaryDirectory() as tmp:
        build(tmp, TABLE % {"media_why": "x"}, with_media=False)
        r = run(tmp, os.path.join(tmp, "no-such-xcrun"))
        if r.returncode != 2 or "cannot run" not in r.stdout:
            print(f"④ no xcrun: expected exit 2 'cannot run', exit {r.returncode}\n{r.stdout}")
            fail = 1

    with tempfile.TemporaryDirectory() as tmp:
        x = build(tmp, EMPTY_TABLE, with_media=False)
        r = run(tmp, x)
        if r.returncode != 1 or "read nothing" not in r.stdout:
            print(f"⑤ no refusals on PhysicalIos: expected red 'read nothing', exit {r.returncode}\n{r.stdout}")
            fail = 1

    with tempfile.TemporaryDirectory() as tmp:
        x = build(tmp, TABLE % {"media_why": "devicectl has no verb for it"}, with_media=True, split=True)
        r = run(tmp, x)
        if r.returncode != 1 or "add_media" not in r.stdout or "device media" not in r.stdout:
            print(f"⑥ table in device_control/table.rs, consts at the root: expected the same red as ②, exit {r.returncode}\n{r.stdout}")
            fail = 1

    with tempfile.TemporaryDirectory() as tmp:
        refused = 'No { why: NO_DEVICECTL_VERB, instead: "x" }'
        assert refused in TABLE
        x = build(tmp, (TABLE % {"media_why": "x"}).replace(refused, "Yes"), with_media=False, split=True)
        r = run(tmp, x)
        if r.returncode != 1 or "set_animations_quiet" not in r.stdout:
            print(f"⑦ a refusal in device_control/table.rs turned into Yes: expected red naming it, exit {r.returncode}\n{r.stdout}")
            fail = 1

    with tempfile.TemporaryDirectory() as tmp:
        x = build(tmp, TABLE % {"media_why": "devicectl has no verb for it"}, with_media=False, split=True, with_log=True)
        r = run(tmp, x)
        if r.returncode != 1 or "log on PhysicalIos" not in r.stdout or "device logstream" not in r.stdout:
            print(f"⑧ devicectl grew a log verb and the `log` command's refusal does not name it: expected red naming `log`, exit {r.returncode}\n{r.stdout}")
            fail = 1

    # a refusal several rows share is a const, and a row naming one used to read as three cells and be skipped
    shared = 'No { why: "devicectl has no verb that reads a device\'s log", instead: "x" }'
    assert shared in COMMANDS
    named = COMMANDS.replace(shared, "NO_LOG").replace("    &[", f"    const NO_LOG: Availability = {shared};\n    &[", 1)
    with tempfile.TemporaryDirectory() as tmp:
        x = build(tmp, TABLE % {"media_why": "devicectl has no verb for it"}, with_media=False, split=True, with_log=True, commands=named)
        r = run(tmp, x)
        if r.returncode != 1 or "log on PhysicalIos" not in r.stdout or "device logstream" not in r.stdout:
            print(f"⑨ the same as ⑧ with the refusal in a const the row names: expected the same red, exit {r.returncode}\n{r.stdout}{r.stderr}")
            fail = 1

    with tempfile.TemporaryDirectory() as tmp:
        x = build(tmp, TABLE % {"media_why": "devicectl has no verb for it"}, with_media=False, commands=COMMANDS.replace("Yes]),", "]),"))
        r = run(tmp, x)
        if r.returncode == 0 or "app_log reads as 3 cells" not in r.stderr:
            print(f"⑩ a row of three cells: expected red naming the row, exit {r.returncode}\n{r.stdout}{r.stderr}")
            fail = 1

    if fail:
        return 1
    print("a-refusal-devicectl-outgrew.test: absent verb, outgrown refusal, named verb, no devicectl, an empty column, a table split into device_control/, a log verb the command table denies, a refusal rows share by name and a row short of a cell are each judged as they should be")
    return 0


if __name__ == "__main__":
    sys.exit(main())
