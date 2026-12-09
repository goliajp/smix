#!/usr/bin/env python3
"""What a test or a script puts in the temporary directory leaves with it.

A test that joins a name onto the temporary directory and creates it has
to remove it on every way out, and the usual way out of a failing test is
a panic that runs nothing after it. On a runner whose `/tmp` is a 20 GB
memory disk, 4833 directories named `smix-*` had been left that way, 7.3 GB
of them, and another project's run failed with ENOSPC. So the three
languages each have one form that removes what it made, and this scan
refuses the forms that do not:

* Rust: test code never calls `temp_dir()`. It takes a `tempfile`
  directory, removed when the value is dropped, which unwinding does too.
  Shipping code that calls it is listed below with the number of calls and
  what happens to the path. Nothing calls `keep()` or `into_path()`, which
  turn such a directory back into one nobody removes. No `static` holds a
  `TempDir`, `NamedTempFile` or `TempPath`, in a `OnceLock` or otherwise:
  nothing drops a static when the process ends. The form that lets tests
  share one is a `Weak` of it, which owns nothing. And no test hands
  `extract_to` or `install_tree` such a directory itself (`dir.path()`)
  as the destination: the install lock is made beside the destination and
  stays, so it has to be beside a directory inside the test's own.
* Python: a path made by `mkdtemp`, `mkstemp` or a named file that is not
  deleted on close says which directory it goes in (`dir=`). The form
  without one is `tempfile.TemporaryDirectory`, which removes itself.
* shell: what `mktemp` makes is held in a variable the script's `EXIT`
  trap names, directly or through the function the trap calls.

The scan reads text. It does not see a fixed name under `/tmp` written as
a literal: that is one file per name however many times it runs, and it
is not what filled the disk. It does not follow a value either: a guard
given to `mem::forget` through a variable, or a destination bound to a
name before the call, reads like any other line.
"""

from __future__ import annotations

import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from _rust_production import balanced, strip_comments, without_test_items  # noqa: E402
from _shell_lines import code_lines  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(HERE))
if sys.argv[1:2] == ["--root"]:
    ROOT = os.path.abspath(sys.argv[2])

# Shipping code that names a path in the temporary directory: the file, how
# many calls it makes, and what becomes of the path. A call that appears or
# goes without this list changing is red either way.
SHIPPING_CALLS = {
    "crates/smix-adapter-maestro/src/runtime/steps/app.rs": (
        1, "a push payload handed to the device tool by path, removed after the send"),
    "crates/smix-adb/src/device_state.rs": (
        1, "the shell dex on its way to the device, removed after the push"),
    "crates/smix-ai-tier/src/lib.rs": (
        1, "a screenshot attached to a prompt, removed after the answer"),
    "crates/smix-mcp/src/frames.rs": (
        1, "a screenshot the caller gave no path for; the path is the answer, so it stays"),
    "crates/smix-sdk/src/devicectl_device.rs": (
        1, "what devicectl writes its answer into, removed after it is read"),
    "crates/smix-simctl/src/client_media.rs": (
        1, "a screenshot simctl writes before it is read into memory, removed after"),
    "crates/smix-simctl/src/notifications.rs": (
        1, "a push payload handed to simctl by path, removed after the send"),
}

# `mktemp` lines this scan does not hold to the script's own trap, by file
# and the variable that holds the path, each with the reason. An entry that
# no longer excludes a line the scan would refuse is red. The ones that say
# NOT REMOVED are directories that still stay; the list holds them in view.
SHELL_EXEMPT = {
    "scripts/lib/remote-heavy-lock.sh:REMOTE_LOCK_DIR":
        "removed by remote_heavy_unlock, which the script that sources this puts in its EXIT trap",
    "scripts/lib/e2e-devices.sh:SMIX_MACHINE_DIR":
        "exported for the caller's whole run when it names no parent directory; a sourced "
        "library sets no trap of its own, and every caller passes a parent its trap removes",
    "scripts/lib/e2e-devices.sh:err":
        "removed on both ways out of the function, one command after it is made; a sourced "
        "library sets no trap of its own",
    "scripts/dev/device-hub-shows-a-boot.sh:out":
        "NOT REMOVED: the compiled window reader, whose path is the function's answer and is "
        "read in a subshell, so no variable of the script holds it; one directory per run",
    "scripts/release/ship/publish.sh:ART_DIR":
        "NOT REMOVED: the prebuilt node addons a publish downloads; the stage runs only in a "
        "real publish, and the removal has not been written without one to try it on",
    "scripts/release/ship/publish.sh:CLI_ART":
        "NOT REMOVED: the prebuilt CLI binaries a publish downloads; as ART_DIR",
}

TEMP_DIR = re.compile(r"\btemp_dir\s*\(\s*\)")
KEPT = re.compile(r"\.\s*(?:keep|into_path)\s*\(\s*\)")
# the type of a `static`, a `static mut`, or a `static ref` in `lazy_static!`
STATIC = re.compile(r"(?<!')\bstatic\s+(?:mut\s+|ref\s+)?\w+\s*:([^=;]*)[=;]")
OWNED = r"(?:tempfile\s*::\s*)?(?:TempDir|NamedTempFile|TempPath)\b"
WEAK = re.compile(rf"\bWeak\s*<\s*{OWNED}\s*>")
INSTALL = re.compile(r"(?<!\bfn )\b(extract_to|install_tree)\s*\(")
OWN_ROOT = re.compile(r"\s*&?\s*\w+\s*\.\s*path\s*\(\s*\)\s*")
GUARD = re.compile(r"\btempfile::|\bTempDir\b|\btempdir\s*\(")
PY_MAKER = re.compile(r"\b(mkdtemp|mkstemp|NamedTemporaryFile)\s*\(")
SH_MAKER = re.compile(r"\bmktemp\b")
# the variable nearest before the call: `X="$(mktemp …` and `X="$(ssh host 'mktemp …`
SH_ASSIGN = re.compile(r"\b([A-Za-z_]\w*)=\\?\"?\\?\$\((?:(?!\$\().)*?\bmktemp\b")
# a template under a directory another variable holds: `mktemp -d "$WORK/x.XXXXXX"`
SH_UNDER = re.compile(r"\bmktemp\b[^|;&)]*?\"?\$\{?([A-Za-z_]\w*)\}?/")
SH_FUNCTION = re.compile(r"^\s*(?:function\s+)?([A-Za-z_]\w*)\s*\(\)\s*\{?")

problems: list[str] = []


def files(top: str, suffix: str) -> list[str]:
    out = []
    for base, dirs, names in os.walk(os.path.join(ROOT, top)):
        dirs[:] = [d for d in dirs if d not in ("target", "node_modules")]
        out += [os.path.join(base, n) for n in names if n.endswith(suffix)]
    return sorted(out)


def rel(path: str) -> str:
    return os.path.relpath(path, ROOT).replace(os.sep, "/")


def line_of(src: str, at: int) -> int:
    return src.count("\n", 0, at) + 1


def read(path: str) -> str:
    with open(path, encoding="utf-8") as f:
        return f.read()


def first_argument(src: str, open_at: int) -> str:
    end, depth = balanced(src, open_at) - 1, 0
    for i in range(open_at + 1, end):
        depth += (src[i] in "([{") - (src[i] in ")]}")
        if src[i] == "," and depth == 0:
            return src[open_at + 1 : i]
    return src[open_at + 1 : end]


def scan_rust() -> tuple[int, int, int, int]:
    """(files read, shipping calls found, test files that take a guard,
    installs a test makes into a directory inside its own)"""
    seen: dict[str, int] = {}
    guarded = installs = 0
    rust = files("crates", ".rs")
    for path in rust:
        name = rel(path)
        src = strip_comments(read(path))
        shipping = without_test_items(src)
        wholly_tests = bool(re.search(r"/(tests|benches)/|(^|[/_])tests?\.rs$", name))
        ships = 0 if wholly_tests else len(TEMP_DIR.findall(shipping))
        for m in TEMP_DIR.finditer(src):
            in_shipping = not wholly_tests and TEMP_DIR.match(shipping, m.start())
            if not in_shipping:
                problems.append(
                    f"{name}:{line_of(src, m.start())} names a path in the temporary directory from "
                    f"test code. Nothing removes it when the test fails. Take a directory from "
                    f"`tempfile` (`tempfile::tempdir()` or `tempfile::Builder`) and keep the value "
                    f"for the length of the test: it removes the directory when it is dropped."
                )
        for m in KEPT.finditer(src):
            problems.append(
                f"{name}:{line_of(src, m.start())} calls `keep()` or `into_path()`: on a `tempfile` "
                f"directory that gives up the removal, and the directory stays."
            )
        for m in STATIC.finditer(src):
            if re.search(OWNED, WEAK.sub("", m.group(1))):
                problems.append(
                    f"{name}:{line_of(src, m.start())} keeps a `tempfile` value in a `static`. "
                    f"Nothing drops a static when the process ends, so what it made stays. Let the "
                    f"tests own it between them: a `static` `Mutex<Weak<TempDir>>` each test "
                    f"upgrades to an `Arc`, made again when no test holds one. The last test to "
                    f"let go removes it, a panicking one included."
                )
        for m in INSTALL.finditer(src):
            if not wholly_tests and shipping[m.start() : m.end()] == m.group(0):
                continue
            if not OWN_ROOT.fullmatch(first_argument(src, m.end() - 1)):
                installs += 1
                continue
            problems.append(
                f"{name}:{line_of(src, m.start())} hands `{m.group(1)}` a `tempfile` directory "
                f"itself as the destination. The install lock is made beside the destination, "
                f"which is then the shared temporary directory, and nothing removes it. Install "
                f"into a directory inside it: `dir.path().join(\"runner\")`."
            )
        if ships:
            seen[name] = ships
        if GUARD.search(src) and (wholly_tests or src != shipping):
            guarded += 1
    for name, n in sorted(seen.items()):
        if name not in SHIPPING_CALLS:
            problems.append(
                f"{name} names {n} path(s) in the temporary directory from shipping code and is not "
                f"listed. Add it to SHIPPING_CALLS with what removes the path, or say why it stays."
            )
        elif SHIPPING_CALLS[name][0] != n:
            problems.append(
                f"{name} is listed with {SHIPPING_CALLS[name][0]} call(s) to `temp_dir()` and has {n}. "
                f"The reason on the list was written for the calls that were there."
            )
    for name in sorted(set(SHIPPING_CALLS) - set(seen)):
        problems.append(
            f"{name} is listed as naming a path in the temporary directory and no longer does. "
            f"Take it off SHIPPING_CALLS: an entry that excludes nothing hides the next one."
        )
    return len(rust), sum(seen.values()), guarded, installs


def scan_python() -> tuple[int, int]:
    """(files read, calls that name their directory)"""
    scripts = [p for p in files("scripts", ".py")]
    placed = 0
    for path in scripts:
        name = rel(path)
        src = re.sub(r"(?m)^\s*#.*$", "", read(path))
        for m in PY_MAKER.finditer(src):
            call = src[m.start() : balanced(src, m.end() - 1)]
            if m.group(1) == "NamedTemporaryFile" and not re.search(r"\bdelete\s*=\s*False\b", call):
                continue
            if re.search(r"\bdir\s*=", call):
                placed += 1
                continue
            problems.append(
                f"{name}:{line_of(src, m.start())} makes a temporary path with `{m.group(1)}` and "
                f"nothing removes it when the script stops early. Use "
                f"`tempfile.TemporaryDirectory()`, or pass `dir=` naming a directory that one owns."
            )
    return len(scripts), placed


def functions(lines: list[tuple[int, str]]) -> dict[str, str]:
    """Each shell function's body as text, by name."""
    out: dict[str, str] = {}
    name, body = None, []
    for _, line in lines:
        m = SH_FUNCTION.match(line)
        if name is None and m:
            name, body = m.group(1), [line]
            if re.search(r"\}\s*$", line) and "{" in line:
                out[name], name = line, None
            continue
        if name is not None:
            body.append(line)
            if re.match(r"\s*\}\s*$", line):
                out[name], name = "\n".join(body), None
    return out


def exit_cleanup(lines: list[tuple[int, str]]) -> str:
    """The text an EXIT trap runs: the trap lines and the functions they call."""
    known = functions(lines)
    text = "\n".join(line for _, line in lines if re.search(r"\btrap\b.*\b(EXIT|0)\b", line))
    taken: set[str] = set()
    grew = True
    while grew:
        grew = False
        for fn, body in known.items():
            if fn not in taken and re.search(rf"(?<![\w-]){re.escape(fn)}(?![\w-])", text):
                taken.add(fn)
                text += "\n" + body
                grew = True
    return text


def scan_shell() -> tuple[int, int]:
    """(files read, mktemp lines the trap answers for)"""
    scripts = files("scripts", ".sh")
    answered = 0
    excluded: set[str] = set()
    for path in scripts:
        name = rel(path)
        lines = code_lines(read(path))
        made = [(n, line) for n, line in lines if SH_MAKER.search(line)]
        if not made:
            continue
        cleanup = exit_cleanup(lines)

        def named(v: str, cleanup: str = cleanup) -> bool:
            return re.search(rf"\$\{{?{re.escape(v)}\b", cleanup) is not None

        for n, line in made:
            holders = SH_ASSIGN.findall(line)
            parents = SH_UNDER.findall(line)
            if holders and (all(map(named, holders)) or (parents and all(map(named, parents)))):
                answered += 1
                continue
            loose = [v for v in holders if not named(v)]
            keys = {f"{name}:{v}" for v in loose} & set(SHELL_EXEMPT)
            if loose and len(keys) == len(set(loose)):
                excluded |= keys
                continue
            what = f"`{holders[0]}`" if holders else "a path no variable holds"
            problems.append(
                f"{name}:{n} makes {what} with `mktemp` and the script's `EXIT` trap does not name "
                f"it, so it stays when the script stops early. Name it in the trap: "
                f"`trap 'rm -rf \"${holders[0] if holders else 'path'}\"' EXIT`, or add it to the "
                f"cleanup function the trap already calls."
            )
    for key in sorted(set(SHELL_EXEMPT) - excluded):
        problems.append(
            f"{key} is exempt and excludes nothing: no `mktemp` line of that file leaves a path "
            f"in that variable outside its trap any more. Take it off SHELL_EXEMPT."
        )
    return len(scripts), answered


rust_files, shipping_calls, guarded, installs = scan_rust()
py_files, py_placed = scan_python()
sh_files, sh_answered = scan_shell()

if problems:
    print("a-test-leaves-nothing-in-the-temp-directory: FAIL")
    for p in problems:
        print(f"  - {p}")
    print(f"  {len(problems)} finding(s)")
    sys.exit(1)

# a tree with no tests that take a directory, no test that installs a tree
# (the two functions were renamed), or no trap that answers for a `mktemp`,
# is not this tree: the scan would be reading the wrong place
if not (rust_files and guarded and installs and sh_answered and py_files):
    print("a-test-leaves-nothing-in-the-temp-directory: FAIL")
    print(
        f"  - read {rust_files} Rust file(s) of which {guarded} take a `tempfile` directory in test "
        f"code and {installs} test call(s) to `extract_to` or `install_tree`, {py_files} Python "
        f"script(s), and {sh_answered} `mktemp` line(s) a trap answers for: one of these is zero, "
        f"so the scan is reading air"
    )
    sys.exit(1)

print(
    f"a-test-leaves-nothing-in-the-temp-directory: clean — {rust_files} Rust files, {guarded} with "
    f"test code that takes a self-removing directory, {installs} test install(s) into a directory "
    f"inside one, {shipping_calls} listed shipping call(s) in {len(SHIPPING_CALLS)} file(s); {py_files} Python scripts, {py_placed} temporary path(s) that "
    f"name their directory; {sh_files} shell scripts, {sh_answered} `mktemp` line(s) the EXIT trap "
    f"answers for, {len(SHELL_EXEMPT)} exempt"
)
