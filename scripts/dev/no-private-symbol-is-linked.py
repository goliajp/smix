#!/usr/bin/env python3
"""A Mac binary we publish links no private function.

A function no header of the SDK declares can go in the next macOS. Linked, it
is bound at its first call, and one that has gone ends the process there with
no sentence of ours. Looked up with `dlsym`, a missing one is an answer the
code can give. The linker does not object to either: Apple's stub libraries
list the private ones too, so the headers are what is asked.

    no-private-symbol-is-linked.py BINARY...

Read: every undefined symbol of each binary (`nm -u`), against the words of
the headers of what it links, their comments left out. Of a static library
(`.a`), what no member of it defines. Runs on a Mac with Xcode.
"""

import os
import re
import subprocess
import sys

# what the compiler itself calls; no header declares them
FROM_THE_COMPILER = ("__stack_chk_fail", "__stack_chk_guard", "__chkstk_darwin",
                     "__memcpy_chk", "__memmove_chk", "__memset_chk")
# for x86_64 it writes a fill with zeros as a call of this one; for arm64 as `bzero`, which is public
FROM_THE_COMPILER_X86_64 = ("__bzero",)
# Node's own, for the binding it loads: its headers are not in the SDK
FROM_NODE = ("napi_", "node_api_")
# a static library says nothing of what it needs; these are what the CLI links
FOR_AN_ARCHIVE = [f"System/Library/Frameworks/{name}.framework" for name in
                  ("ApplicationServices", "CoreFoundation", "CoreGraphics", "IOKit")]
WORD = re.compile(rb"[A-Za-z_][A-Za-z0-9_]*")
# a comment may name a private function to say it is one
COMMENT = re.compile(rb"/\*.*?\*/|//[^\n]*", re.S)
# fewer means a reader that lost its input, not a small binary
FEWEST_SYMBOLS = 20
FEWEST_WORDS = 20000


def out(*command):
    return subprocess.run(command, check=True, capture_output=True, text=True).stdout


def nm(flags, binary):
    """What `nm` printed. It exits 1 over a library's member without symbols.

    Rust's own members carry bitcode Apple's `nm` cannot parse; the symbol table
    beside it is what is read.
    """
    run = subprocess.run(["nm", "--no-llvm-bc", flags, binary], capture_output=True, text=True)
    said = [line for line in run.stderr.splitlines() if line.strip()]
    if run.returncode and not (said and all(line.endswith(": no symbols") for line in said)):
        sys.exit(f"no-private-symbol-is-linked: nm {flags} {binary}: {run.stderr.strip()}")
    return run.stdout


def undefined(listing):
    """The names `nm -u` printed, as C has them."""
    names = set()
    for line in listing.splitlines():
        name = line.strip()
        if not name.startswith("_") or " " in name:
            continue
        name = name[1:].removeprefix("OBJC_CLASS_$_").removeprefix("OBJC_METACLASS_$_")
        # `realpath$DARWIN_EXTSN` is a variant of `realpath`
        names.add(name.split("$")[0])
    return names


def private(names, declared, arch=""):
    compilers = FROM_THE_COMPILER + (FROM_THE_COMPILER_X86_64 if arch == "x86_64" else ())
    return sorted(n for n in names if n not in declared and n not in compilers
                  and not n.startswith(FROM_NODE))


def frameworks(otool):
    """The frameworks `otool -L` printed, below the SDK."""
    return sorted(set(re.findall(r"^\s+/(System/Library/Frameworks/[^/]+\.framework)/", otool, re.M)))


def words(header):
    return {w.decode() for w in WORD.findall(COMMENT.sub(b" ", header))}


def words_under(top):
    found = set()
    for folder, _, files in os.walk(top, followlinks=False):
        for name in files:
            if name.endswith(".h"):
                with open(os.path.join(folder, name), "rb") as f:
                    found |= words(f.read())
    return found


def needs(binary):
    """What a binary leaves undefined, and the frameworks it links."""
    names = undefined(nm("-u", binary))
    if not binary.endswith(".a"):
        return names, frameworks(out("otool", "-L", binary))
    defined = {line.split()[-1] for line in nm("-gU", binary).splitlines() if line.strip()}
    return names - undefined("\n".join(defined)), FOR_AN_ARCHIVE


def main(binaries):
    if not binaries:
        print("no-private-symbol-is-linked: name the binaries to read")
        return 2
    sdk = out("xcrun", "--sdk", "macosx", "--show-sdk-path").strip()
    declared = {"": words_under(os.path.join(sdk, "usr", "include"))}
    failed = False
    for binary in binaries:
        names, linked = needs(binary)
        for framework in linked:
            if framework not in declared:
                declared[framework] = words_under(os.path.join(sdk, framework))
        known = set().union(declared[""], *(declared[f] for f in linked))
        if len(names) < FEWEST_SYMBOLS or len(known) < FEWEST_WORDS:
            print(f"no-private-symbol-is-linked: read {len(names)} symbols of {binary} and "
                  f"{len(known)} words of the headers: too few to judge by")
            failed = True
            continue
        found = private(names, known, out("lipo", "-archs", binary).strip())
        for name in found:
            print(f"no-private-symbol-is-linked: {binary} links {name}, which no header of the "
                  "SDK declares; look it up with dlsym and refuse by name when it is not there")
        failed |= bool(found)
        if not found:
            print(f"no-private-symbol-is-linked: {binary}: {len(names)} symbols, each declared in "
                  f"a header ({len(linked)} frameworks)")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
