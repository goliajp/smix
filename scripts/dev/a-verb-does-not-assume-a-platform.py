#!/usr/bin/env python3
"""Every runner verb either handles both platforms or says it cannot.

`runner cycle` reads iOS state.json unconditionally. Typed against an
Android device it goes looking in another platform's records, finds
nothing, and answers "no runner recorded — cycle only cycles a known
runner". A consumer reported that sentence as a state problem, because
it reads as one. The verb has never worked there: `fn cycle` does not
exist in the Android runner at all, and the subcommand does not even
take a --device.

That is the shape §9 #1 forbids — a capability that is not available
must be a loud error, never a quiet wrong answer — and the shape v6.2
was about: the platform is a property of the device you named, not an
argument that defaults to iOS.

Three verbs dispatch straight into the iOS path. Two of them are
deliberate and say so here. The third was not, and nothing was watching.

This does not demand that every verb work everywhere. It demands that
each one be on a list with a reason, so the next verb that quietly
assumes a platform is a red rather than a consumer's puzzle.

Usage:
  scripts/dev/a-verb-does-not-assume-a-platform.py [repo-root]
"""

from __future__ import annotations

import os
import re
import subprocess
import sys

ROOT = (
    sys.argv[1]
    if len(sys.argv) > 1
    else os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
)
SRC = os.path.join("crates", "smix-cli", "src")

# What counts as not assuming a platform. Three ways a verb can be
# innocent, and each was found by the first run flagging something that
# turned out to be fine:
#
#   - it names the Android path, branches on a platform, or resolves a
#     device (from which the platform is read);
#   - it reads the machine-level lease ledger, which is shared by both
#     platforms by construction (§9 #9);
#   - it talks to the runner over HTTP, which both platforms answer on
#     the same port.
#
# Widened from evidence rather than to make the gate pass: `runner
# forward` does resolve a device. Only `cycle` was the real thing.
KNOWS_PLATFORM = re.compile(
    r"runner_android|Platform::|platform|resolve_device|serial"
    r"|machine_leases|HttpRunnerClient"
)

# Verbs that reach only one platform on purpose, each with why. An
# entry here is a statement that somebody looked, not permission to
# stop looking.
IOS_ONLY_ON_PURPOSE = {
    "Supervise": (
        "the supervisor tails an xcodebuild process and restarts it; the Android "
        "runner is an instrumentation the platform restarts on its own"
    ),
}


def without_comments(text: str) -> str:
    """Drop `//` comments before matching.

    Load-bearing, not tidiness. The first version read the arm's whole
    text, and the comment explaining why `cycle` takes a platform
    contains the word "platform" — so removing the parameter left the
    gate green. `workflow-scan` carries the same warning for the same
    reason: a checker that matches prose is checking what the code says
    about itself rather than what it does.
    """
    text = "\n".join(re.sub(r"//.*$", "", line) for line in text.splitlines())
    # String literals go too. The refusal message this verb prints
    # contains "--platform android --device <serial>", and a checker
    # that reads it is reading the prose the code emits about itself —
    # the same fault one line up, wearing quotes.
    return re.sub(r'"(?:[^"\\]|\\.)*"', '""', text)


def sources() -> dict[str, str]:
    """Every source file of the CLI crate, by path: the dispatch moves when
    the crate is split, and the scan follows it."""
    if os.path.isdir(os.path.join(ROOT, ".git")):
        names = subprocess.run(
            ["git", "-C", ROOT, "ls-files", SRC], capture_output=True, text=True, check=True
        ).stdout.split()
    else:
        names = [
            os.path.relpath(os.path.join(d, f), ROOT)
            for d, _, fs in os.walk(os.path.join(ROOT, SRC))
            for f in fs
        ]
    return {
        n: open(os.path.join(ROOT, n), encoding="utf-8").read()
        for n in sorted(names)
        if n.endswith(".rs")
    }


def braced(text: str, i: int) -> int:
    """The index just past the brace block opening at or after `i`."""
    j = text.find("{", i)
    if j < 0:
        return len(text)
    depth = 0
    for k in range(j, len(text)):
        if text[k] == "{":
            depth += 1
        elif text[k] == "}":
            depth -= 1
            if depth == 0:
                return k + 1
    return len(text)


# A function that owns the command it dispatches takes it by value: the old
# `run(cli: Cli)`, or a family's `fn …(action: RunnerAction, …)`. Other
# matches on `&RunnerAction` (which devices a command touches, which files
# `--host` sends) are not dispatch and are not judged here.
OWNER = re.compile(
    r"\bfn\s+(\w+)\s*(?:<[^>]*>)?\(([^)]*)\)", re.S
)
OWNED = re.compile(r"\b\w+\s*:\s*(?:crate::)?(?:Cli|Cmd|RunnerAction)\b(?!\s*[&<])")
FN_DEF = re.compile(r"\bfn\s+([a-z_]\w*)\s*(?:<[^>]*>)?\(")
CALL = re.compile(r"(?<![\w.])([a-z_]\w*)\s*\(")
# A dispatch arm: one variant, its bindings, then `=>`. A variant inside an
# alternation or behind `@` is a route to a family, not the arm that runs it.
ARM = re.compile(
    r"(?<![|@(]\s)(?<![|@(])RunnerAction::([A-Z][A-Za-z]*)\s*(\{[^{}]*\}|\([^()]*\))?\s*=>"
)


def fn_bodies(text: str) -> dict[str, str]:
    out: dict[str, str] = {}
    for m in FN_DEF.finditer(text):
        out.setdefault(m.group(1), text[m.start() : braced(text, m.end())])
    return out


def dispatch_blocks(files: dict[str, str]) -> tuple[dict[str, str], dict[str, list[str]]]:
    """Each `RunnerAction::<Verb>` dispatch arm, by verb: the arm's text up to
    the next arm in the same function, plus the body of every function in the
    same file or its child modules it calls (one hop — a family runs an arm by calling a function
    next to it; helpers elsewhere are not the arm's own code).
    Also where each verb's arms are, so a verb dispatched twice is seen."""
    out: dict[str, str] = {}
    where: dict[str, list[str]] = {}
    for path, text in files.items():
        bodies = fn_bodies(text)
        # a file's child modules are the same family: `cmd/runner.rs` calls
        # into `cmd/runner/install.rs` as it would a function beside it
        children = path.removesuffix(".rs") + "/"
        for other, child in files.items():
            if other.startswith(children):
                bodies = {**fn_bodies(child), **bodies}
        for f in OWNER.finditer(text):
            if not OWNED.search(f.group(2)):
                continue
            start, end = f.end(), braced(text, f.end())
            body = text[start:end]
            arms = [(m.group(1), m.start()) for m in ARM.finditer(body)]
            for n, (verb, i) in enumerate(arms):
                stop = arms[n + 1][1] if n + 1 < len(arms) else len(body)
                arm = without_comments(body[i:stop])
                called = [
                    bodies[c] for c in dict.fromkeys(CALL.findall(arm)) if c in bodies
                ]
                line = text.count("\n", 0, start + i) + 1
                where.setdefault(verb, []).append(f"{path}:{line}")
                out.setdefault(verb, "\n".join([arm, *map(without_comments, called)]))
    return out, where


def variants(files: dict[str, str]) -> list[str] | None:
    for text in files.values():
        m = re.search(r"\benum RunnerAction\s*\{", text)
        if m:
            body = text[m.end() : braced(text, m.start()) - 1]
            return re.findall(r"^    ([A-Z][A-Za-z]*)\b", body, re.M)
    return None


def main() -> int:
    files = sources()
    if not files:
        print("a-verb-does-not-assume-a-platform: CANNOT RUN")
        print(f"  - no source under {SRC} in this tree")
        return 2

    arms, where = dispatch_blocks(files)
    declared = variants(files)
    problems: list[str] = []

    if declared is None:
        problems.append(
            "no `enum RunnerAction` in the crate, so there is nothing to count the "
            "dispatch arms against. The reader has stopped matching."
        )
        declared = []
    if len(arms) < len(declared) or not arms:
        missing = [v for v in declared if v not in arms]
        problems.append(
            f"found {len(arms)} runner verb dispatch arm(s), fewer than the "
            f"{len(declared)} variants of RunnerAction (no arm for: "
            f"{', '.join(missing) or '-'}). The reader has stopped matching, and a "
            f"scan that reads nothing finds nothing to complain about."
        )
    for verb, sites in sorted(where.items()):
        if len(sites) > 1:
            problems.append(
                f"`runner {verb.lower()}` is dispatched in {len(sites)} places "
                f"({', '.join(sites)}). One verb runs one arm; a second one is either "
                f"dead or a split that copied instead of moved."
            )
    for verb, body in sorted(arms.items()):
        if KNOWS_PLATFORM.search(without_comments(body)):
            if verb in IOS_ONLY_ON_PURPOSE:
                problems.append(
                    f"`runner {verb.lower()}` is declared iOS-only "
                    f'("{IOS_ONLY_ON_PURPOSE[verb]}") and now reaches more than one '
                    f"platform. The declaration should go with the limitation."
                )
            continue
        if verb not in IOS_ONLY_ON_PURPOSE:
            problems.append(
                f"`runner {verb.lower()}` dispatches into one platform's path "
                f"without naming a platform or a device, and is not declared as "
                f"single-platform. Typed against the other platform it will read "
                f"the wrong records and answer as though the user's state were "
                f"wrong — which is how `runner cycle` reached a consumer."
            )

    for verb in IOS_ONLY_ON_PURPOSE:
        if verb not in arms:
            problems.append(
                f"`{verb}` is declared iOS-only and is not a runner verb any more. "
                f"An entry that outlived its subject reads as a considered decision."
            )

    if problems:
        print("a-verb-does-not-assume-a-platform: FAIL")
        for p in problems:
            print(f"  - {p}")
        return 1

    print(
        f"a-verb-does-not-assume-a-platform: clean — {len(arms)} runner verbs, "
        f"{len(IOS_ONLY_ON_PURPOSE)} single-platform and each declared with why"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
