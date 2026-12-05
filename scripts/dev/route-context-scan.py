#!/usr/bin/env python3
"""Every route that drives the target app reads which app that is.

`App-Bundle-Id` is how a request says which app it means, and
`contextGuardedResponse` is the only thing that reads it. A route that
drives the app and forgets the wrapper does not fail — it silently uses
whichever app the runner booted with. `/tree` had the wrapper and
`/find` did not, so a cross-app flow could see an element in the tree
and fail to find it, and `/fill` typed into the wrong app entirely.

The wrapper's own doc comment listed the routes that should use it.
Nothing checked, so three were missing and had been for as long as
anyone had looked.

Which routes drive the app is decided here rather than read out of the
source, because the source is the thing under test: a route that lost
its wrapper would also lose its membership if membership were inferred
from the wrapper. So this list is the claim, and the scan is what keeps
the code equal to it.

Adding a route means adding it to one of the two lists below. That is
the point: the decision is made once, in writing, instead of being
whatever each registration happened to do.
"""

from importlib import import_module
import os
import re
import sys
from pathlib import Path

blank = import_module("sizes-only-shrink").blank

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SERVER = os.path.join(
    ROOT, "swift-bridge", "Sources", "SmixRunnerCore", "SmixRunnerServer.swift"
)

# Routes that act on the app under test. Each must read the header.
DRIVES_THE_APP = {
    "POST /tap",
    "GET /tree",
    "POST /fill",
    "POST /clear",
    "POST /find",
    "POST /select/resolve",
    "POST /select/resolve-count",
    "POST /select/resolve-labels",
    "POST /foreground",
    "POST /back",
    "POST /swipe-once",
    "POST /tap-at-norm-coord",
    "POST /tap-by-id",
    "POST /hittable",
    "POST /find-text-by-ocr",
    "POST /swipe-at-norm-coord",
    "POST /pinch-at-norm-coord",
    "POST /drag-at-norm-coord",
    "POST /hide-keyboard",
    "POST /input-text",
    "GET /system-popups",
    "POST /system-popup-action",
    "POST /set-orientation",
    # turns the crown of the device, and what it scrolls is the app in front
    "POST /rotate-crown",
    "POST /record/start",
    "POST /record/stop",
    # Reports rather than acts, and still belongs here: half of what it
    # returns is `XCUIApplication.frame`, so answering about whichever
    # app the runner booted with would describe a different screen than
    # the caller asked about — the exact confusion it was added to
    # measure.
    "GET /coordinate-space",
}

# Routes that do not. Listed rather than assumed: "not in the first
# list" would let a new app-driving route be silently exempt.
INFRASTRUCTURE = {
    "GET /health",
    # the device's accessibility settings, read in the runner's own process
    "GET /accessibility",
    "POST /shutdown",
    "POST /soft-cycle",
    "POST /press-key",
    "GET /screenshot",
    "GET /record/poll",
    "POST /session/open",
    # names its app in the body, as /session/open does
    "POST /app/launched",
    "POST /session/close",
    "POST /session/close-all",
    "POST /session/list",
    # Relaunch targets the cached application bound to the session ID in the body.
    "POST /session/relaunch-app",
    "POST /session/launch-app",
    "POST /session/terminate-app",
    "POST /session/renew-activation",
    "POST /diagnostic/dump",
}

problems: list[str] = []

TABLE_ACTIONS = {
    "POST /select/resolve": ".resolve",
    "POST /select/resolve-count": ".count",
    "POST /select/resolve-labels": ".labels",
    "POST /session/terminate-app": "true",
    "POST /session/launch-app": "false",
}


def closing_brace(code, opening):
    depth = 0
    for brace in re.compile(r"[{}]").finditer(code, opening):
        depth += 1 if brace[0] == "{" else -1
        if not depth:
            return brace.start()
    raise ValueError("unclosed Swift declaration or closure")


def active_registrations():
    """Walk the registration helpers actually invoked by the runner entry point."""
    functions = {}
    for path in sorted(Path(SERVER).parent.rglob("*.swift")):
        source = path.read_text()
        if "SmixRunnerServer" not in source:
            continue
        code = blank(source, ".swift")
        for owner in re.finditer(r"\b(?:actor|extension)\s+SmixRunnerServer\s*\{", code):
            end = closing_brace(code, owner.end() - 1)
            for method in re.compile(r"\bfunc\s+(runForever|register\w*)\s*\(").finditer(code, owner.end(), end):
                name = method[1]
                if name in functions:
                    raise ValueError(f"ambiguous Swift registration method {name} in {path}")
                opening = code.index("{", method.end(), end)
                closing = closing_brace(code, opening)
                functions[name] = source[opening:closing], code[opening:closing]

    def walk(name, callers):
        if name in callers or name not in functions:
            raise ValueError(f"cannot resolve registration call {' -> '.join((*callers, name))}")
        source, code = functions[name]
        yield source, code
        for call in re.finditer(r"\b(?:Self\.|self\.)?(register\w*)\s*\(", code):
            yield from walk(call[1], (*callers, name))

    yield from walk("runForever", ())


def loop_routes(source, code, call):
    """Resolve the tuple array iterated by the enclosing registration loop."""
    loops = re.finditer(r"\bfor\s+\(\s*path\s*,\s*\w+\s*\)\s+in\s*", code[:call])
    for loop in reversed(list(loops)):
        opening = code.index("{", loop.end())
        if not opening < call < closing_brace(code, opening):
            continue
        start = loop.end()
        if code[start] != "[":
            variable = code[start:opening].strip()
            if not variable.isidentifier():
                break
            table = re.search(rf"\blet\s+{variable}\s*(?::[^=]+)?=\s*(?=\[)", code[:start])
            if not table:
                break
            start = table.end()
        end = code.index("]", start)
        names = []
        for row in re.finditer(r'\(\s*"([A-Z]+ /[^"]+)"\s*,', source[start:end]):
            if code[start + row.start()] == "(":
                name = row[1]
                action = re.match(r"\s*(\.?\w+)\s*\)", code[start + row.end():end])
                actual = action[1] if action else "<unrecognized expression>"
                expected = TABLE_ACTIONS.get(name)
                if actual != expected:
                    problems.append(f"{name} maps to {actual}, expected {expected}")
                names.append(name)
        if names:
            return names
    raise ValueError("cannot resolve HTTPRoute(path) from its enclosing tuple array")


def collect_routes(source, code, out):
    for call in re.finditer(r'\bappendRoute\s*\(', code):
        route = re.match(r'\s*"([A-Z]+ /[^"]*)"\s*\)\s*\{', source[call.end():])
        if route:
            names = [route[1]]
        else:
            route = re.match(r"\s*HTTPRoute\(\s*(?:stringLiteral:\s*)?path\s*\)\s*\)\s*\{", code[call.end():])
            if not route:
                raise ValueError("unrecognized Swift appendRoute registration")
            names = loop_routes(source, code, call.start())
        start = call.end() + route.end()
        end = closing_brace(code, start - 1)
        wrapped = bool(re.search(r"\bcontextGuardedResponse\s*\(", code[start:end]))
        for name in names:
            if name in out:
                problems.append(f"{name} is registered more than once")
            out[name] = wrapped


found: dict[str, bool] = {}
try:
    for source, code in active_registrations():
        collect_routes(source, code, found)
except (OSError, ValueError) as error:
    problems.append(str(error))

# A parser that finds nothing agrees with any server at all.
if len(found) < 20:
    problems.append(
        f"only {len(found)} routes parsed out of the server — the registration "
        "shape changed and this scan is now reading air"
    )

for route, wrapped in sorted(found.items()):
    if route in DRIVES_THE_APP and not wrapped:
        problems.append(
            f"{route} drives the app and does not read `App-Bundle-Id` — it will "
            "use whichever app the runner booted with, silently"
        )
    elif route in INFRASTRUCTURE and wrapped:
        problems.append(
            f"{route} is listed as infrastructure and reads the header; either it "
            "drives the app after all, or the wrapper is noise here"
        )
    elif route not in DRIVES_THE_APP and route not in INFRASTRUCTURE:
        problems.append(
            f"{route} is in neither list. Say which it is: does it act on the app "
            "under test, or on the runner / device / springboard?"
        )

for route in sorted(DRIVES_THE_APP | INFRASTRUCTURE):
    if found and route not in found:
        problems.append(f"{route} is listed here and no longer registered — drop it")

if problems:
    print("route-context-scan: FAIL")
    for p in problems:
        print(f"  - {p}")
    sys.exit(1)

drives = sum(1 for r in found if r in DRIVES_THE_APP)
print(
    f"route-context-scan: clean — {drives} app-driving routes read `App-Bundle-Id`, "
    f"{len(found) - drives} infrastructure routes deliberately do not"
)
