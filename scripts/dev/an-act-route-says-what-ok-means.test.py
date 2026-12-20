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


def disconnected_response_cases(case, route):
    fixed = '"""{"ok":true}"""'
    case("input entry replaces the result of its focus callback",
         route(") { typeInto(req, it, started) }", f") {{ okJson({fixed}) }}"),
         "POST /input-text → serveInputText: the input route does not return the result of typeInto")
    case("clear entry replaces the result of its focus callback",
         route("{ clearField(req, it, focusPx, clock) }",
               f'{{ newFixedLengthResponse(Response.Status.OK, "application/json", {fixed}) }}'),
         "POST /clear-text → serveClearText: the clear route does not return the result of clearField")
    keyboard = 'TypedWire.inputTextBody(read, judged.decision, done.chunks, done.retyped, "type")'
    case("keyboard input computes the answer and sends a fixed body",
         route(f"return okJson({keyboard})", f"val computed = {keyboard}\n    return okJson({fixed})"),
         "POST /input-text → serveInputText: the field reading does not reach TypedWire.inputTextBody in the returned response")
    send_ok = 'private fun okJson(body: String): Response = newFixedLengthResponse(Response.Status.OK, "application/json", body)'
    case("okJson replaces the computed response with a fixed body",
         route(send_ok, send_ok.removesuffix("body)") + f"{fixed})"),
         "POST /input-text → serveInputText: okJson does not send the computed input response body")
    set_response = 'return newFixedLengthResponse(Response.Status.lookup(answer.status), "application/json", answer.body)'
    case("set text computes the answer and sends a fixed body",
         route(set_response, set_response.replace("answer.body", fixed)),
         "POST /input-text → serveInputText: the set text response does not send the status and body from TypedWire.setAnswer")
    clear_response = ('SessionWire.clearTextBody(method, deletes, before, ended.last, ended.clears, masked, req.secret, field.judged, ended.focusLeft, rect)\n'
                      '    }\n    return newFixedLengthResponse(Response.Status.OK, "application/json", body)')
    case("clear computes the answer and sends a fixed body",
         route(clear_response, clear_response.removesuffix("body)") + f"{fixed})"),
         "POST /clear-text → serveClearText: the clear response does not send the body from SessionWire.clearTextBody")


def typed_cases(case, route, wire):
    case("typed input no longer sends the field reading to its builder",
         route('TypedWire.inputTextBody(read, judged.decision, done.chunks, done.retyped, "type")',
               "TypedWire.leftWithEverythingBody(read, before, done.chunks)"),
         "POST /input-text → serveInputText: the field reading does not reach TypedWire.inputTextBody")
    case("typed input always answers success",
         wire("val ok = d !is TypedVerdict.Decision.Differs", "val ok = true"),
         "POST /input-text → serveInputText: TypedWire.inputTextBody does not put the computed field verdict in `ok`")
    case("setting text stops forwarding the verdict",
         wire('Answer(200, inputTextBody(r, d, 1, 0, "setText"))',
              'Answer(200, leftWithEverythingBody(r, r.before, 1, "setText"))'),
         "POST /input-text → serveInputText: the set text reading does not reach TypedWire.inputTextBody")
    case("clear sends a fixed last reading",
         route("SessionWire.clearTextBody(method, deletes, before, ended.last,",
               "SessionWire.clearTextBody(method, deletes, before, null,"),
         "POST /clear-text → serveClearText: the field reading does not reach SessionWire.clearTextBody")
    case("clear accepts an absent field as empty",
         wire("val ok = held == 0", "val ok = held <= 0"),
         "POST /clear-text → serveClearText: SessionWire.clearTextBody does not put the computed field verdict in `ok`")
    for uri, name, starts in (
        ("/input-text", "serveInputText", "the characters are in the field"),
        ("/clear-text", "serveClearText", "the field is empty afterwards"),
    ):
        case(f"{uri} declares bookkeeping instead of outcome",
             route(f"OK MEANS: outcome — {starts}", f"OK MEANS: bookkeeping — {starts}"),
             f"POST {uri} → {name}: declares `bookkeeping` but must declare `outcome`")
    disconnected_response_cases(case, route)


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

    def overload(owner, method):
        def edit(_routes, wire_dir):
            path = wire_dir / f"{owner}.kt"
            text = path.read_text()
            old = f"    fun {method}("
            assert text.count(old) == 1
            added = f'    fun {method}(detail: String): String = detail\n\n'
            path.write_text(text.replace(old, added + old))
        return edit

    case("overload on a bookkeeping route", overload("SessionWire", "sessionCloseBody"))
    case("overload of a called builder", overload("RunnerWire", "dragBody"),
         "POST /drag-at-norm-coord → serveDrag: ambiguous Kotlin wire method RunnerWire.dragBody")
    case("overload of a forwarded builder", overload("GestureWire", "dragBody"),
         "POST /drag-at-norm-coord → serveDrag: ambiguous Kotlin wire method GestureWire.dragBody")
    typed_cases(case, route, wire)
    if failures:
        print("\n".join(failures), file=sys.stderr)
        return 1
    print("an-act-route-says-what-ok-means.test: all route and wire cases passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
