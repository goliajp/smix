#!/usr/bin/env python3
"""Does the library gate go red on the libraries that made it necessary?

The four libraries of commit BEFORE were built on somebody's machine
before the build scripts mapped its paths away, and are read from git's
history rather than stored a second time. The small cases use stub
libraries: the first bytes of a real one, then the text under test. The two
runner source packages of the same commit name their packer.
"""

from __future__ import annotations

import io
import os
import struct
import subprocess
import sys
import tarfile
import tempfile
import zipfile

# everything this script makes goes under one directory, removed when it ends
SCRATCH = tempfile.TemporaryDirectory(prefix="smix-library-homes-test-")

HERE = os.path.dirname(os.path.abspath(__file__))
GATE = os.path.join(HERE, "no-shipped-library-names-a-home.py")
ROOT = os.path.dirname(os.path.dirname(HERE))

BEFORE = "f5f0d64b7810c380fa5a5b30cb3cae7467b65ef2"
JNI = "android-runner/sdk/src/main/jniLibs"
XCF = "swift-bridge/SmixCoreFFI.xcframework"
# file -> how many home paths it held
SHIPPED = {
    f"{JNI}/arm64-v8a/libuniffi_smix.so": 298,
    f"{JNI}/x86_64/libuniffi_smix.so": 299,
    f"{XCF}/ios-arm64-simulator/libsmix_ffi.a": 963,
    f"{XCF}/macos-arm64/libsmix_ffi.a": 964,
}

DATA = "crates/smix-runner-sources/data"
# package -> how many tar headers named its packer
PACKED = {
    f"{DATA}/android-runner-sources.tar.gz": 229,
    f"{DATA}/swift-runner-sources.tar.gz": 333,
}


def elf(machine: int, text: bytes = b"") -> bytes:
    return b"\x7fELF\x02\x01\x01" + b"\0" * 11 + struct.pack("<H", machine) + text


STUBS = {
    "a/one.so": elf(0xB7),
    "a/two.so": elf(0x3E),
    "a/one.a": b"!<arch>\n/cargo/registry/src/x/a.rs",
    "a/two.a": b"!<arch>\n/rustc/abc/library/core/src/x.rs",
}


def tree(files: dict) -> str:
    d = tempfile.mkdtemp(dir=SCRATCH.name)
    for rel, data in files.items():
        os.makedirs(os.path.dirname(os.path.join(d, rel)) or d, exist_ok=True)
        with open(os.path.join(d, rel), "wb") as fh:
            fh.write(data)
    subprocess.run(["git", "init", "-q"], cwd=d, check=True)
    subprocess.run(["git", "add", "-A", "-f"], cwd=d, check=True)
    return d


def zipped(name: str, data: bytes) -> bytes:
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr(name, data)
    return out.getvalue()


def tarred(name: str, data: bytes, user: str = "", group: str = "", pax: dict | None = None) -> bytes:
    out = io.BytesIO()
    with tarfile.open(fileobj=out, mode="w:gz") as t:
        info = tarfile.TarInfo(name)
        info.pax_headers = pax or {}
        info.size = len(data)
        info.uname, info.gname = user, group
        t.addfile(info, io.BytesIO(data))
    return out.getvalue()


def case(name: str, root: str, code: int, *must_say: str, says_not: str = "") -> bool:
    p = subprocess.run(
        [sys.executable, GATE, "--root", root], capture_output=True, text=True
    )
    out = p.stdout + p.stderr
    missing = [s for s in must_say if s not in out]
    if says_not and says_not in out:
        print(f"  FAIL {name}: prints {says_not!r}")
        return False
    if p.returncode != code or missing or "Traceback" in out:
        print(f"  FAIL {name}: exit {p.returncode}, wanted {code}; does not say {missing}\n{out}")
        return False
    print(f"  ok   {name}")
    return True


def git_show(rel: str) -> bytes:
    p = subprocess.run(["git", "show", f"{BEFORE}:{rel}"], cwd=ROOT, capture_output=True)
    if p.returncode != 0:
        print(
            f"library-homes.test: CANNOT RUN — git has no {BEFORE}:{rel}; "
            f"this needs the full history: {p.stderr.decode().strip()}"
        )
        sys.exit(2)
    return p.stdout


def main() -> int:
    ok = True

    before = {rel: git_show(rel) for rel in SHIPPED}
    ok &= case(
        "the four libraries as they were shipped", tree(before), 1,
        "read 4 native libraries",
        *(f"{rel} holds {n} of /Users/<name>/" for rel, n in SHIPPED.items()),
    )
    now = {}
    for rel in SHIPPED:
        with open(os.path.join(ROOT, rel), "rb") as fh:
            now[rel] = fh.read()
    ok &= case("the same four rebuilt", tree(now), 0, "GREEN — read 4 native libraries")
    ok &= case(
        "the two packages as they were shipped",
        tree({**STUBS, **{rel: git_show(rel) for rel in PACKED}}), 1,
        "and 562 tar headers",
        *(f"{rel}: {n} tar headers name a person" for rel, n in PACKED.items()),
    )
    ok &= case("this repository", ROOT, 0, "GREEN — read ")

    ok &= case("the stubs alone", tree(STUBS), 0, "read 4 native libraries")
    ok &= case(
        "no library at all", tree({"a.txt": b"/Users/someone/x"}), 1,
        "read 0 native libraries (none)", "found 0 ELF arm64", "found 0 ar archive",
    )
    for gone, says in (("a/two.so", "found 0 ELF x86_64"), ("a/two.a", "found 1 ar archive")):
        some = {k: v for k, v in STUBS.items() if k != gone}
        ok &= case(f"without {gone}", tree(some), 1, says)

    for text, label in (
        (b"/Users/someone/.cargo/x.rs", "1 of /Users/<name>/"),
        (b"/home/someone/.cargo/x.rs", "1 of /home/<name>/"),
        (b"/root/.cargo/x.rs", "1 of /root/"),
        (b"C:\\Users\\someone\\x.rs", "1 of C:\\Users\\<name>\\"),
        (b"/Users/some one/.cargo/x.rs", "1 of /Users/<name>/"),
        (b"C:\\Users\\some one\\x.rs", "1 of C:\\Users\\<name>\\"),
        (b"/home/someone\0", "1 of /home/<name>/"),
        (b"HOME=/Users/someone", "1 of /Users/<name>/"),
        # rustc's strings stand end to end, nothing between them
        (b"lib.rs/Users/someone/a.rs/Users/someone/b.rs", "2 of /Users/<name>/"),
    ):
        ok &= case(
            f"a library holding {text.decode()}", tree({**STUBS, "b.so": elf(0xB7, text)}), 1,
            f"b.so holds {label}",
        )
    bad = elf(0xB7, b"/Users/someone/x.rs")
    ok &= case("under a name that says nothing", tree({**STUBS, "b.bin": bad}), 1, "b.bin holds 1 of")
    ok &= case(
        "a Mach-O", tree({**STUBS, "b": b"\xcf\xfa\xed\xfe/Users/someone/x.rs"}), 1, "b holds 1 of",
    )
    ok &= case(
        "in a jar in an aar",
        tree({**STUBS, "b.aar": zipped("libs/c.jar", zipped("lib/d.so", bad))}), 1,
        "b.aar!libs/c.jar!lib/d.so holds 1 of",
    )
    ok &= case(
        "in a tar.gz", tree({**STUBS, "b.tgz": tarred("lib/d.so", bad)}), 1, "b.tgz!lib/d.so holds 1 of",
    )
    ok &= case(
        "a tar with extended attributes",
        tree({**STUBS, "b.tgz": tarred("x.rs", b"x", pax={"SCHILY.xattr.com.apple.provenance": "x"})}), 1,
        "b.tgz: 1 tar headers carry extended attributes",
    )
    ok &= case(
        "an archive that cannot be read", tree({**STUBS, "b.zip": b"PK\x03\x04cut short"}), 1,
        "b.zip looks like an archive and cannot be read",
    )
    ok &= case(
        "the CI account, a Java class and a source file",
        tree({
            **STUBS,
            "ci.so": elf(0xB7, b"/Users/runner/.cargo/x.rs\0/Users/runner"),
            "A.class": b"\xca\xfe\xba\xbe\0\0\0\x3d/Users/someone/x",
            "t.rs": b'"/Users/someone/x"',
        }), 0,
        "read 5 native libraries",
    )
    for user, group in (("someone", "wheel"), ("root", "someone")):
        ok &= case(
            f"a tar owned by {user}:{group}",
            tree({**STUBS, "b.zip": zipped("c.tgz", tarred("x.rs", b"x", user, group))}), 1,
            "and 1 tar headers", "b.zip!c.tgz: 1 tar headers name a person",
            says_not="someone",
        )
    for user, group in (("", ""), ("root", "wheel"), ("runner", "root")):
        ok &= case(
            f"a tar owned by {user!r}:{group!r}",
            tree({**STUBS, "b.tgz": tarred("x.rs", b"x", user, group)}), 0,
            "and 1 tar headers",
        )
    moved = tree(STUBS)
    os.remove(os.path.join(moved, "a/one.so"))
    ok &= case("a tracked library that is not there", moved, 1, "a/one.so is tracked and not in the tree")

    print("=== no-shipped-library-names-a-home.test:", "PASS" if ok else "FAIL", "===")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
