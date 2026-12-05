#!/usr/bin/env python3
"""Self-test for `an-act-route-says-what-ok-means`.

Each case mutates a copy of the two real files and requires the gate to
go red on that mutation, naming it. An assertion that has never been
red is an assertion nobody has verified, and a gate is the worst place
to keep one.

The baseline case is the other half: the gate must be green on the
files as they are, or every red below proves nothing.
"""

import importlib.util
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
GATE = ROOT / "scripts/dev/an-act-route-says-what-ok-means.py"
ROUTES = ROOT / "android-runner/app/src/androidTest/kotlin/dev/smix/runner/RunnerTest.kt"
WIRE = ROOT / "android-runner/app/src/main/kotlin/dev/smix/runner/RunnerWire.kt"


def run(routes_text, wire_text, beside=None, wire_files=None):
    """The routes go in a directory of their own, with `beside` as more files in it."""
    with tempfile.TemporaryDirectory() as d:
        (Path(d) / "routes").mkdir()
        (Path(d) / "routes" / "RunnerTest.kt").write_text(routes_text)
        for name, text in (beside or {}).items():
            (Path(d) / "routes" / name).write_text(text)
        w = Path(d) / "RunnerWire.kt"
        w.write_text(wire_text)
        if wire_files is not None:
            for name, content in wire_files.items():
                file = Path(d) / "wire" / name
                file.parent.mkdir(parents=True, exist_ok=True)
                file.write_text(content)
            dest = Path(d) / "wire"
            dest.mkdir(exist_ok=True)
            w.rename(dest / w.name)
            w = dest
        p = subprocess.run(
            [sys.executable, str(GATE), str(Path(d) / "routes"), str(w)],
            capture_output=True,
            text=True,
        )
        return p.returncode, p.stdout + p.stderr


def handler_text(routes, name):
    spec = importlib.util.spec_from_file_location("act_route_gate", GATE)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod.function_bodies(routes)[name]


def main():
    routes = ROUTES.read_text()
    wire = WIRE.read_text()
    failures = []

    def case(name, routes_text, wire_text, expect_clean, expect_phrase=None, beside=None, wire_files=None):
        code, out = run(routes_text, wire_text, beside, wire_files)
        clean = code == 0
        if clean != expect_clean:
            failures.append(f"{name}: expected {'clean' if expect_clean else 'red'}, got:\n{out}")
            return
        if expect_phrase and expect_phrase not in out:
            failures.append(f"{name}: red for the wrong reason — no '{expect_phrase}' in:\n{out}")

    # The files as they are. Without this the mutations below are
    # measuring nothing.
    case("the tree as it stands", routes, wire, expect_clean=True)

    # A route with no declaration at all.
    stripped = routes.replace(
        "        // OK MEANS: injected — the finger went down and came up, each as one", "", 1
    )
    stripped = re.sub(
        r"^        // is `touchDown`/`touchUp`.*\n(        // .*\n)*", "", stripped, count=1, flags=re.M
    )
    case(
        "a POST route with no OK MEANS line",
        stripped,
        wire,
        expect_clean=False,
        expect_phrase="/tap-at-norm-coord",
    )

    # A kind nobody defined.
    case(
        "a kind that is not one of the five",
        routes.replace("// OK MEANS: injected — the finger went down", "// OK MEANS: injekted — the finger went down", 1),
        wire,
        expect_clean=False,
        expect_phrase="is not one of",
    )

    # The defect this gate was built for: the value is computed and
    # then written where nothing reads it.
    case(
        "a body builder that stops putting ok on the wire",
        routes,
        wire.replace(
            '''            .put("ok", ok)
            .put("status", if (ok) "ok" else "click_returned_false")''',
            '''            .put("status", if (ok) "ok" else "click_returned_false")''',
            1,
        ),
        expect_clean=False,
        expect_phrase="thrown away",
    )

    # A builder that writes a constant instead of an answer.
    case(
        "a body builder that hardcodes ok instead of being handed it",
        routes,
        wire.replace(
            "fun swipeOnceBody(ok: Boolean, direction: String, q: SwipeQuad): String = JSONObject()\n"
            '        .put("ok", ok)',
            "fun swipeOnceBody(direction: String, q: SwipeQuad): String = JSONObject()\n"
            '        .put("ok", true)',
            1,
        ),
        expect_clean=False,
        expect_phrase="takes no `ok: Boolean`",
    )

    case("a builder that ignores the supplied ok",
         routes, wire.replace('.put("ok", ok)', '.put("ok", true)'),
         expect_clean=False, expect_phrase="computed and thrown away")

    original = 'fun dragBody(ok: Boolean): String = JSONObject().put("ok", ok).toString()'
    assert wire.count(original) == 1
    forwarded = wire.replace(original, "fun dragBody(ok: Boolean): String = GestureWire.dragBody(ok)")
    helper = {"builders/GestureWire.kt": "object GestureWire {\n    " + original + "\n}\n"}
    case("a forwarded builder in a source subdirectory", routes, forwarded, True, wire_files=helper)
    case("a disconnected builder that still contains the correct JSON write", routes,
         forwarded.replace("GestureWire.dragBody(ok)", "WrongObject.dragBody(ok)"),
         False, "thrown away", wire_files=helper)
    case("a forwarding method that drops its argument", routes,
         forwarded.replace("GestureWire.dragBody(ok)", "GestureWire.dragBody(true)"),
         False, "thrown away", wire_files=helper)

    # The instrument's own blindness: a file it cannot parse must be
    # red, not quietly clean.
    case("a routes file with nothing in it", "", wire, expect_clean=False, expect_phrase="expected one SmixHttpServer")

    # Two readings of one file that no longer agree.
    case(
        "a handler the route table no longer reaches",
        routes.replace('uri == "/back" && session.method == Method.POST -> serveBack()', "", 1),
        wire,
        expect_clean=False,
        expect_phrase="serveBack",
    )

    # A declaration where nothing checks it.
    case(
        "an OK MEANS line on a route that serves no POST",
        routes.replace(
            "    private fun serveTree(session: IHTTPSession): Response {",
            "    private fun serveTree(session: IHTTPSession): Response {\n        // OK MEANS: outcome — nothing checks this line.",
            1,
        ),
        wire,
        expect_clean=False,
        expect_phrase="a declaration nothing checks",
    )

    # A whole class of route disappearing.
    case(
        "every injected route reclassified",
        routes.replace("// OK MEANS: injected —", "// OK MEANS: bookkeeping —"),
        wire,
        expect_clean=False,
        expect_phrase="has a whole class of route left",
    )

    # A handler moved, with its declaration, to another file of the
    # directory: moving is not a defect, and the gate must still judge it.
    back = handler_text(routes, "serveBack")
    case(
        "a handler and its OK MEANS moved to another file",
        routes.replace(back, "", 1),
        wire,
        expect_clean=True,
        beside={"Moved.kt": back.replace("private fun serveBack", "internal fun SmixHttpServer.serveBack")},
    )
    case(
        "one handler defined in two files",
        routes,
        wire,
        expect_clean=False,
        expect_phrase="expected one serveBack, found 2",
        beside={"Moved.kt": back.replace("private fun serveBack", "internal fun SmixHttpServer.serveBack")},
    )

    if failures:
        print("an-act-route-says-what-ok-means.test: NOT CLEAN", file=sys.stderr)
        for f in failures:
            print(f"  - {f}", file=sys.stderr)
        return 1
    print(
        "an-act-route-says-what-ok-means.test: a missing declaration, an unknown kind, "
        "an answer left off the wire, a hardcoded ok, an unreadable file, a handler nothing "
        "routes to, a declaration nothing checks, and a vanished class are each judged as "
        "they should be"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
