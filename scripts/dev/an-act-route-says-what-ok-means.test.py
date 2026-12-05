#!/usr/bin/env python3
"""Self-test for `an-act-route-says-what-ok-means`.

Each case mutates a copy of the two real files and requires the gate to
go red on that mutation, naming it. An assertion that has never been
red is an assertion nobody has verified, and a gate is the worst place
to keep one.

The baseline case is the other half: the gate must be green on the
files as they are, or every red below proves nothing.
"""

import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
GATE = ROOT / "scripts/dev/an-act-route-says-what-ok-means.py"
ANDROID = ROOT / "android-runner/app/src"
ROUTES = ANDROID / "androidTest/kotlin/dev/smix/runner"
WIRE = ANDROID / "main/kotlin/dev/smix/runner"


def main():
    failures = []

    def case(name, edit=None, phrase=None):
        with tempfile.TemporaryDirectory() as tmp:
            r = Path(tmp) / "routes"
            w = Path(tmp) / "wire"
            shutil.copytree(ROUTES, r)
            shutil.copytree(WIRE, w)
            if edit:
                edit(r, w)
            proc = subprocess.run([sys.executable, str(GATE), str(r), str(w)],
                                  capture_output=True, text=True)
            output = proc.stdout + proc.stderr
            if proc.returncode != int(phrase is not None) or (phrase and phrase not in output):
                failures.append(f"{name}: exit {proc.returncode}, expected {phrase!r}: {output}")

    def replace(directory, old, new, all_files=False):
        paths = [p for p in directory.rglob("*.kt") if old in p.read_text()]
        if not paths or (not all_files and len(paths) != 1):
            raise AssertionError(f"{old!r}: found {paths}")
        for path in paths:
            path.write_text(path.read_text().replace(old, new))

    def route(old, new, everywhere=False):
        return lambda r, w: replace(r, old, new, everywhere)

    def wire(old, new):
        return lambda r, w: replace(w, old, new)

    case("the checked-in files")
    case("no injection declaration", route("// OK MEANS: injected — the finger went down and came up",
         "// the finger went down and came up"), "/tap-at-norm-coord")
    case("invalid kind", route("// OK MEANS: injected — the finger went down and came up",
         "// OK MEANS: injekted — the finger went down and came up"), "is not one of")
    value = '.put("ok", ok)\n            .put("status", if (ok) "ok" else "click_returned_false")'
    case("wire value omitted", wire(value, '.put("status", "ok")'), "thrown away")
    case("constant instead of the computed value", wire(value, value.replace('"ok", ok', '"ok", true')),
         "thrown away")
    def drop_parameter(r, w):
        p = w / "RunnerWire.kt"
        old = "fun swipeOnceBody(ok: Boolean,"
        assert p.read_text().count(old) == 1
        p.write_text(p.read_text().replace(old, "fun swipeOnceBody("))
    case("missing parameter", drop_parameter, "takes no `ok: Boolean`")
    case("no route table", lambda r, w: (r / "SmixHttpServer.kt").unlink(), "expected one SmixHttpServer")
    case("unreachable handler", route('uri == "/back" && session.method == Method.POST -> serveBack()',
         ""), "serveBack")
    tree = "fun SmixHttpServer.serveTree(session: IHTTPSession): Response {"
    case("unchecked declaration", route(tree, tree + "\n    // OK MEANS: outcome — unchecked."),
         "a declaration nothing checks")
    case("missing injected class", route("// OK MEANS: injected —", "// OK MEANS: bookkeeping —", True),
         "has a whole class of route left")
    def move(directory, filename):
        nested = directory / "nested"
        nested.mkdir()
        (directory / filename).rename(nested / filename)
    case("handler in a nested file", lambda r, w: move(r, "BackRoutes.kt"))
    case("two back handlers", lambda r, w: shutil.copy(r / "BackRoutes.kt", r / "Extra.kt"),
         "expected one serveBack, found 2")
    case("builder in a nested file", lambda r, w: move(w, "GestureWire.kt"))
    case("disconnected response builder", wire("GestureWire.dragBody(ok)", "Other.dragBody(ok)"),
         "thrown away")
    case("argument dropped in forwarding", wire("GestureWire.dragBody(ok)", "GestureWire.dragBody(true)"),
         "thrown away")
    if failures:
        print("\n".join(failures), file=sys.stderr)
        return 1
    print("an-act-route-says-what-ok-means.test: all route and wire cases passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
