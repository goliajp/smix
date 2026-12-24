#!/usr/bin/env python3
"""A fact about a device is stored where the device is: on this machine.

A simulator is an operating-system object. Its UDID, its runtime
version, whether it is booted, who booted it, which port a runner holds
on it — none of that changes when you `cd` to another checkout. It used
to be stored per checkout, because the registry path walked up from the
working directory.

Measured 2026-08-11: four checkouts on this machine each kept their own
`.smix/`, and two of them held a lease. The leases were for the same
simulators. One of them read:

    {"deviceId": "FFC57DAE-…", "holder": {"pid": 50057, "cmd": "smix-mcp"},
     "resources": [{"kind":"booted","byUs":true},
                   {"kind":"runner","port":22087}]}

Every field of that is about this machine, and it lived inside a
checkout. The night this scan was written, a runner was found holding
port 22087 with no record of it — the rule says check the owner before
touching a runner, the check came back empty, so it could neither be
confirmed an orphan nor killed. It was on the books the whole time, in
another workspace's books. The rule was right; where the books lived is
what made it unenforceable.

So this scan does two things.

**Every path resolver declares its scope.** MACHINE means it resolves
under `~/.local/share/smix/`; CHECKOUT means the fact genuinely belongs
to one tree — a flow's attempts, a trace, a screenshot; DECIDES_NOTHING
is for the normalisers, which hand back a path a caller already chose
and so cannot claim a scope for it. A resolver in none of the three
fails. Silence is how a device fact ends up in a checkout, and this
cycle watched that shape cost something seven times.

**Every device-fact write goes to a MACHINE resolver.** Declaring the
scope is not the same as honouring it: three write sites here read
`registry_path()` and then fell back to `.smix/sims.json` in the working
directory if it failed, which put the record somewhere no other tree
would ever read.

The first version of this file listed two sets and then never
consulted them — it checked one function body for one substring. It
would have passed the moment that function was renamed, and it could not
see `registry.rs` at all. A gate whose criterion is not its own subject
is the thing the rest of this cycle kept finding.
"""

import os
import re
import subprocess
import sys

ROOT = (
    sys.argv[1]
    if len(sys.argv) > 1
    else os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
)
CLI_SRC = os.path.join("crates", "smix-cli", "src")
REGISTRY = os.path.join(ROOT, "crates", "smix-simctl", "src", "registry.rs")
REGISTRY_DIR = os.path.join(ROOT, "crates", "smix-simctl", "src", "registry")


def cli_sources() -> list[str]:
    """Every source file of the CLI crate: a resolver moved to another file is
    still judged, wherever the split put it."""
    if os.path.isdir(os.path.join(ROOT, ".git")):
        names = subprocess.run(
            ["git", "-C", ROOT, "ls-files", CLI_SRC], capture_output=True, text=True, check=True
        ).stdout.split()
    else:
        names = [
            os.path.relpath(os.path.join(d, f), ROOT)
            for d, _, fs in os.walk(os.path.join(ROOT, CLI_SRC))
            for f in fs
        ]
    return sorted(os.path.join(ROOT, n) for n in names if n.endswith(".rs"))


SUBJECTS = cli_sources() + [REGISTRY] + sorted(  # what decides where device facts go: the CLI, the registry tree
    os.path.join(d, f) for d, _, fs in os.walk(REGISTRY_DIR) for f in fs if f.endswith(".rs"))

# The test: does this fact still hold after `cd` to another checkout?
#
# Yes → MACHINE. The device is the same device; nothing about the tree
# you are standing in changes its UDID or who booted it.
MACHINE = {
    "registry_path": "UDID, alias, kind, runtime version, destructive opt-in",
    "machine_dir": "the machine-level root itself",
    "read_paths": "machine registry first, checkout only as a read-only fallback",
    "open_all": "the merged view every reader gets",
    "load_registry": "the CLI's handle on that merged view",
    "emulator_console_path": "what an emulator smix started printed before it died — a fact about a device on this machine, read back by `lease history` from any checkout",
    "path": "this machine's device defaults (`settings_cmd/defaults.rs`), under the machine root",
    "config_dir": "Claude Code's config directory for this user, from the environment; not a tree's",
}

# Facts a tree genuinely owns. Listed rather than assumed.
CHECKOUT = {
    "discover": "finds the checkout's own `.smix`; a fallback source, never a write target",
    "checkout_lease_dir": "the checkout's old ledger directory, which `lease migrate` reads to move ledgers onto the machine; never a write target",
    "state_path": "`.smix/capsule/<UDID>.state.json` under the workspace, the file an smix before the store kept a capsule in; `capsule down` reads it as an old record to name, and nothing writes or deletes it",
}

# Neither, and saying so beats filing them under one.
#
# These hand back the path they were given, in a tidier form. A
# normaliser put in the CHECKOUT list would read as a claim that the
# path it returns belongs to a tree, which is not something it knows.
DECIDES_NOTHING = {
    "package_paths": "parses where a device's package manager says each package is; a path on the device, read and compared, never a place smix writes",
    "android_package_paths": "asks an Android device for the same listing; nothing is put anywhere",
    "smix_dir": "normalises a path a caller already chose",
    "store_dir": "same, as the public name for it",
    "path_of": "hands back the path a `--host` file was named by",
    "flow_dir": "the directory of a flow file the caller named",
    "image_dir": "an sdkmanager package name spelled as a directory relative to the SDK",
    "divider_path": "a drag across the screen, not a place on disk",
    "command_path": "the words of the command a parsed line names (`sim boot`), not a place on disk",
}

# Calls that write a device fact. Each must be handed a path from a
# MACHINE resolver.
WRITERS = (
    "SimRegistry::register(",
    "SimRegistry::allow_destructive(",
    "SimRegistry::revoke_destructive(",
    "SimRegistry::unregister(",
    "SimRegistry::migrate(",
    "Self::register(",
)

# Inside the registry module (`registry.rs`, `registry/`) these take a `path` from the caller, which decides;
# checked at the call sites instead. By path: a `registry.rs` anywhere else is judged like any other file.
writer_exempt = lambda path: path == REGISTRY or path.startswith(REGISTRY_DIR + os.sep)

# A checkout's store holds capsule records an older smix wrote. Those are read
# and named; a write of one would put a device fact into a tree again.
# Whatever is done with the store's capsules, by one chain or through a
# variable, starts with this call, so the one function that reads them is the
# only place for it.
STORE_CAPSULES = re.compile(r"(?:\.|\bStore::)capsules\b")
STORE_CAPSULES_READER = "store_record"
STORE_WRITE = re.compile(r"\.\s*(put\w*|delete\w*|remove\w*|clear\w*)\s*(?:::<[^>]*>\s*)?\(")

problems: list[str] = []


def code_lines(path: str) -> list[tuple[int, str]]:
    """Numbered lines, comments and doc comments dropped.

    Not a nicety: this file's own docstring names `registry_path`, and
    four gates in this cycle were fooled by prose containing the thing
    they check for.
    """
    out = []
    for n, line in enumerate(open(path, encoding="utf-8"), 1):
        if line.lstrip().startswith("//"):
            continue
        out.append((n, line))
    return out


def body_of(lines: list[tuple[int, str]], start: int) -> str:
    """The braced body of the function whose signature starts at `start`."""
    text = "".join(l for n, l in lines if n >= start)
    i = text.find("{")
    if i < 0:
        return ""
    depth, j = 0, i
    while j < len(text):
        if text[j] == "{":
            depth += 1
        elif text[j] == "}":
            depth -= 1
            if depth == 0:
                return text[i : j + 1]
        j += 1
    return text[i:]


missing = [p for p in SUBJECTS if not os.path.isfile(p)]
if missing or len(SUBJECTS) < 2:
    print("device-facts-are-machine-scoped: FAIL")
    for p in missing:
        print(f"  - no {os.path.relpath(p, ROOT)}")
    if len(SUBJECTS) < 2:
        print(f"  - no source file under {CLI_SRC} — this scan has nothing to read")
    sys.exit(1)

# Every function whose name says it produces a place to put something: a
# `path`, `paths` or `dir` component of its name, or one of the named
# loaders. A component, not a substring — `parse_direction` is not a place.
# The three lists are matched against these, and anything they do not
# cover fails. Tests are not resolvers: they hand nothing to production.
RESOLVER = re.compile(
    r"\bfn\s+((?:\w+_)?(?:path|paths|dir|open_all|load_registry|discover)(?:_\w+)?)\s*[(<]",
    re.I,
)


def is_test(lines: list[tuple[int, str]], n: int) -> bool:
    """The function at line `n` carries `#[test]` (or `#[tokio::test]`)."""
    prev = [l.strip() for m, l in lines if m < n][-4:]
    return any(re.match(r"#\[(?:\w+::)?test\b", p) for p in prev)

declared = 0
found: dict[str, str] = {}
for subject in SUBJECTS:
    rel = os.path.relpath(subject, ROOT)
    lines = code_lines(subject)
    for n, line in lines:
        m = RESOLVER.search(line)
        if not m or is_test(lines, n):
            continue
        name = m.group(1)
        found.setdefault(name, f"{rel}:{n}")
        lists = [
            label
            for label, table in (
                ("MACHINE", MACHINE),
                ("CHECKOUT", CHECKOUT),
                ("DECIDES_NOTHING", DECIDES_NOTHING),
            )
            if name in table
        ]
        in_machine = "MACHINE" in lists
        if len(lists) > 1:
            problems.append(
                f"{rel}:{n} `{name}` is in {' and '.join(lists)} — pick one"
            )
            continue
        if not lists:
            problems.append(
                f"{rel}:{n} `{name}` resolves a place to put something and is "
                f"in none of the three lists. Add it to MACHINE (the fact "
                f"survives a `cd`), to CHECKOUT with the reason it does not, or "
                f"to DECIDES_NOTHING if it only reshapes a path it was handed. "
                f"Not being listed is how a device fact ends up in a tree."
            )
            continue
        declared += 1
        if not in_machine:
            continue
        body = body_of(lines, n)
        # Reading the working directory is fine when it is handed to a
        # machine-first resolver — that is how the checkout gets its turn
        # as a read-only fallback. What is not fine is deciding from it.
        delegates = any(
            re.search(rf"(?<![\w:]){re.escape(other)}\(", body) for other in MACHINE if other != name
        )
        if "current_dir" in body and not delegates:
            problems.append(
                f"{rel}:{n} `{name}` is declared machine-scoped and resolves from "
                f"the working directory. A simulator's UDID, its runtime version "
                f"and who booted it do not change when you `cd` — storing them per "
                f"checkout is why four workspaces on this machine each held their "
                f"own answer, and why a runner on port 22087 could be on the books "
                f"and invisible at the same time."
            )

# Every name in the three lists is defined somewhere in what this scan
# reads. A name the source no longer has is an entry that outlived its
# subject — and if the function moved somewhere this scan does not read,
# this is the only line that notices.
for label, table in (("MACHINE", MACHINE), ("CHECKOUT", CHECKOUT), ("DECIDES_NOTHING", DECIDES_NOTHING)):
    for name in sorted(table):
        if name not in found:
            problems.append(
                f"`{name}` is in {label} and no function of that name is defined in "
                f"{CLI_SRC}, registry.rs or registry/. Either it moved out of what this scan "
                f"reads, or the entry outlived its subject"
            )

# A write that reaches for the checkout when the machine path will not
# resolve has undone the whole thing, quietly.
writes = 0
for subject in SUBJECTS:
    rel = os.path.relpath(subject, ROOT)
    if writer_exempt(subject):
        continue
    lines = code_lines(subject)
    joined = "".join(l for _, l in lines)
    for n, line in lines:
        if not any(w in line for w in WRITERS):
            continue
        writes += 1
    for n, line in lines:
        if "registry_path()" not in line:
            continue
        if "unwrap_or_else" in line or ".unwrap_or(" in line:
            problems.append(
                f"{rel}:{n} falls back to a path of its own when the machine "
                f"registry will not resolve. There is no good place to put a "
                f"device record silently — a record in a tree is a record the "
                f"next tree cannot see."
            )
    if '".smix/sims.json"' in joined:
        for n, line in lines:
            if '".smix/sims.json"' in line:
                problems.append(
                    f"{rel}:{n} names a checkout-relative registry path in code. "
                    f"Device records live on the machine; the checkout is a "
                    f"read-only fallback reached through `discover`."
                )

for subject in SUBJECTS:
    rel = os.path.relpath(subject, ROOT)
    lines = code_lines(subject)
    text, starts = "", []
    for n, line in lines:
        starts.append((len(text), n))
        text += line
    for m in STORE_CAPSULES.finditer(text):
        n = max(at for pos, at in starts if pos <= m.start())
        names = [f.group(1) for f in re.finditer(r"\bfn\s+(\w+)", text[: m.start()])]
        name = names[-1] if names else "?"
        rest = text[m.start():]
        end = re.search(r"^\}", rest, re.M)
        write = STORE_WRITE.search(rest[: end.start()] if end else rest)
        if name == STORE_CAPSULES_READER and not write:
            continue
        doing = f"calls `.{write.group(1)}(` on" if write else "reaches"
        problems.append(
            f"{rel}:{n} `{name}` {doing} the checkout store's capsules: a capsule is up on a "
            f"device of this machine, and its record goes under the machine directory. The "
            f"checkout's store is only read, by `{STORE_CAPSULES_READER}`, for what an older "
            f"smix left there."
        )

if problems:
    print("device-facts-are-machine-scoped: FAIL")
    for p in problems:
        print(f"  - {p}")
    sys.exit(1)

if declared == 0 or writes == 0:
    print("device-facts-are-machine-scoped: FAIL")
    print(
        f"  - parsed {declared} resolver(s) and {writes} write(s) — the shape "
        f"changed and this scan is reading air"
    )
    sys.exit(1)

print(
    f"device-facts-are-machine-scoped: clean — {declared} resolver(s) declared "
    f"({len(MACHINE)} machine-scoped, {len(CHECKOUT)} a checkout owns, "
    f"{len(DECIDES_NOTHING)} deciding nothing), "
    f"{writes} device-fact write(s), none falling back to a tree"
)
