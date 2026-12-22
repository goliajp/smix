#!/usr/bin/env python3
"""No native library this repository ships holds the path of a person's home.

rustc writes the absolute path of a dependency's source file into the
library, for panic locations, so a library built on somebody's machine
carries their user name to everyone who installs the package. The build
scripts under scripts/sdk map those paths away; this reads what they made.

A library is found by its first bytes (ELF, Mach-O, ar archive) among the
files git tracks, also inside tracked zip, jar, aar and tar archives, so
one added under any name is read. Finding none, or fewer of a kind than
the SDKs need, is red: a scan that reads nothing finds nothing.

A tar names the owner of every file it holds, so the user and group names
in the headers of every tracked tar are read too.

Not read: source files, also inside a tar, where made-up home paths are
test data; zstd archives; compressed sections of a library; UTF-16 text.

/Users/runner is the CI machine's account and is allowed. The name found
is not printed: this output is public.

    no-shipped-library-names-a-home.py [--root DIR]

Exit: 0 clean, 1 not (naming each file and its count), 2 cannot run.
"""

from __future__ import annotations

import argparse
import collections
import io
import os
import re
import struct
import subprocess
import sys
import tarfile
import zipfile

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

# What the Android and Swift SDKs load: one library per ABI, one archive
# per slice of the xcframework.
EXPECTED = {"ELF arm64": 1, "ELF x86_64": 1, "ar archive": 2}

# a name can hold a space, and the home itself can end the string
NAME = rb"[^/\\\x00-\x1f\x7f\"'<>:|*?$()\[\]{},;]{1,64}"
END = rb"(?:/|\x00|\Z)"
HOMES = {
    "/Users/<name>/": re.compile(rb"/Users/(?!runner" + END + rb")" + NAME + END),
    "/home/<name>/": re.compile(rb"/home/" + NAME + END),
    "/root/": re.compile(rb"/root/"),
    "C:\\Users\\<name>\\": re.compile(
        rb"[A-Za-z]:(?:\\\\?|/)Users(?:\\\\?|/)" + NAME + rb"(?:\\|/|\x00|\Z)"
    ),
}

REST = re.compile(rb"(?:(?!/Users/|/home/|[A-Za-z]:[\\/])[\x21-\x7e]){0,60}")

NOBODY = {"", "root", "wheel", "runner"}

ELF_MACHINES = {0xB7: "arm64", 0x3E: "x86_64", 0x28: "arm", 0x03: "x86"}
MACH_O = (
    b"\xfe\xed\xfa\xce", b"\xce\xfa\xed\xfe",
    b"\xfe\xed\xfa\xcf", b"\xcf\xfa\xed\xfe",
)


def library_kind(data: bytes) -> str | None:
    if data.startswith(b"\x7fELF") and len(data) >= 20:
        order = ">" if data[5] == 2 else "<"
        machine = struct.unpack_from(order + "H", data, 18)[0]
        return "ELF " + ELF_MACHINES.get(machine, f"machine {machine:#x}")
    if data.startswith(MACH_O):
        return "Mach-O"
    if data[:4] in (b"\xca\xfe\xba\xbe", b"\xca\xfe\xba\xbf") and len(data) >= 8:
        # a Java class starts with the same four bytes; its version, 45 or
        # more, stands where a fat Mach-O counts its slices
        if struct.unpack_from(">I", data, 4)[0] < 45:
            return "Mach-O"
    if data.startswith((b"!<arch>\n", b"!<thin>\n")):
        return "ar archive"
    return None


def is_archive(data: bytes) -> bool:
    return (
        data.startswith((b"PK\x03\x04", b"\x1f\x8b", b"BZh", b"\xfd7zXZ\x00"))
        or data[257:262] == b"ustar"
    )


def members(data: bytes):
    """(name, bytes) of every file inside a zip or a tar, compressed or not."""
    if data.startswith(b"PK\x03\x04"):
        with zipfile.ZipFile(io.BytesIO(data)) as z:
            for info in z.infolist():
                if not info.is_dir():
                    yield info.filename, z.read(info)
        return
    with tarfile.open(fileobj=io.BytesIO(data)) as t:
        for info in t:
            if info.isfile():
                yield info.name, t.extractfile(info).read()


def libraries(name: str, data: bytes):
    """(name, kind, bytes) of each native library in one file."""
    kind = library_kind(data)
    if kind:
        yield name, kind, data
    elif is_archive(data):
        for inner, content in members(data):
            yield from libraries(f"{name}!{inner}", content)


def homes_in(data: bytes) -> list[str]:
    """How often each kind of home path occurs, and the rest of the first."""
    said = []
    for label, pattern in HOMES.items():
        found = list(pattern.finditer(data))
        if found:
            # the next path can stand right after this one, with the name in it
            rest = REST.match(data, found[0].end()).group()
            said.append(f"{len(found)} of {label}, the first going on {rest.decode()!r}")
    return said


def owners(name: str, data: bytes):
    """(name, uname, gname, has extended attributes) of every entry of every tar in one file."""
    if library_kind(data) or not is_archive(data):
        return
    if not data.startswith(b"PK\x03\x04"):
        with tarfile.open(fileobj=io.BytesIO(data)) as t:
            for info in t:
                yield name, info.uname, info.gname, any(".xattr." in k for k in info.pax_headers)
    for inner, content in members(data):
        yield from owners(f"{name}!{inner}", content)


def tracked(root: str) -> list[str]:
    out = subprocess.run(
        ["git", "ls-files", "-s", "-z"], cwd=root, capture_output=True, check=True
    ).stdout.decode("utf-8", "surrogateescape")
    # "<mode> <object> <stage>\t<path>"; symlinks and submodules have no bytes
    return [
        entry.partition("\t")[2]
        for entry in out.split("\0")
        if entry.startswith("100")
    ]


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", default=REPO)
    root = ap.parse_args().root
    try:
        paths = tracked(root)
    except (OSError, subprocess.CalledProcessError) as e:
        print(f"library-homes: CANNOT RUN — git lists no files in {root}: {e}")
        return 2

    problems: list[str] = []
    kinds: collections.Counter[str] = collections.Counter()
    headers = 0
    for rel in paths:
        try:
            with open(os.path.join(root, rel), "rb") as fh:
                data = fh.read(512)
                if not library_kind(data) and not is_archive(data):
                    continue
                data += fh.read()
        except FileNotFoundError:
            problems.append(f"{rel} is tracked and not in the tree, so it was not read")
            continue
        try:
            for name, kind, content in libraries(rel, data):
                kinds[kind] += 1
                problems += [f"{name} holds {said}" for said in homes_in(content)]
            named: collections.Counter[str] = collections.Counter()
            attributes: collections.Counter[str] = collections.Counter()
            for name, user, group, has_attributes in owners(rel, data):
                headers += 1
                named[name] += not {user, group} <= NOBODY
                attributes[name] += has_attributes
            problems += [
                f"{name}: {n} tar headers name a person as the owner"
                for name, n in named.items() if n
            ]
            # an attribute can say where a file was downloaded from
            problems += [
                f"{name}: {n} tar headers carry extended attributes of the machine it was packed on"
                for name, n in attributes.items() if n
            ]
        except (zipfile.BadZipFile, tarfile.TarError, EOFError, OSError) as e:
            problems.append(f"{rel} looks like an archive and cannot be read: {e}")

    read = sum(kinds.values())
    listed = ", ".join(f"{n} {k}" for k, n in sorted(kinds.items())) or "none"
    for kind, want in EXPECTED.items():
        if kinds[kind] < want:
            problems.append(
                f"found {kinds[kind]} {kind}, and the SDKs ship {want}: "
                "a library is missing, or this no longer recognises it"
            )
    if problems:
        print(f"library-homes: RED — read {read} native libraries ({listed}) and {headers} tar headers")
        for p in problems:
            print(f"  - {p}")
        print(
            "  scripts/sdk/regenerate-bindings.sh rebuilds the SDK libraries and "
            "scripts/dev/build-fixture-app.sh the iOS fixture, both without build paths; "
            "scripts/release/build-runner-tarball.sh and build-android-runner-tarball.sh "
            "pack without the packer's name"
        )
        return 1
    print(
        f"library-homes: GREEN — read {read} native libraries ({listed}), no home path in any, "
        f"and {headers} tar headers, no person's name in any"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
