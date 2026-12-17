"""Read the Android runner's active HTTP dispatch table in branch order."""
import re
from pathlib import Path

from _runner_sources import blank, closing_brace, source_texts


BRANCH = re.compile(
    r'uri\s*==\s*"(/[^"]*)"\s*&&\s*session\.method\s*==\s*Method\.(\w+)\s*'
    r'->\s*(serve\w+)\(([^()]*)\)'
)
FALLBACK = re.compile(r'else\s*->\s*serveNotImplemented\(uri,\s*session\.method\.name\)')
LIFECYCLE = {"/session/launch-app": "false", "/session/terminate-app": "true"}
BODY_CALL = re.compile(r"RunnerWire\.(\w*Body)\s*\(")
TYPED_OUTCOMES = {
    "/input-text": (
        "TypedWire", "inputTextBody",
        r"\bval ok = d !is TypedVerdict\.Decision\.Differs\b",
    ),
    "/clear-text": (
        "SessionWire", "clearTextBody",
        r"\bval held = last\?\.length \?: -1\s+val ok = held == 0\b",
    ),
}


def server_declaration(target):
    servers = []
    extensions = []
    paths = [target] if target.is_file() else sorted(target.rglob("*.kt"))
    for path in paths:
        source = path.read_text()
        if "SmixHttpServer" not in source:
            continue
        code = blank(source, ".kt")
        extensions.extend(re.findall(r"\bfun\s+SmixHttpServer\.(serve\w+)\s*\(", code))
        for owner in re.finditer(r"\bclass\s+SmixHttpServer\b", code):
            opening = code.index("{", owner.end())
            end = closing_brace(code, opening)
            servers.append((source[opening:end], code[opening:end]))
    if len(servers) != 1:
        raise ValueError(f"expected one SmixHttpServer in {target}, found {len(servers)}")
    source, code = servers[0]
    methods = re.findall(r"\bfun\s+(serve\w+)\s*\(", code)
    return source, code, methods + extensions


def android_dispatch(target):
    """Return (path, method, handler, arguments) as dispatched by serve()."""
    source, code, handlers = server_declaration(Path(target))
    methods = list(re.finditer(r"\boverride\s+fun\s+serve\s*\([^)]*\)\s*:\s*Response\s*\{", code))
    if len(methods) != 1:
        raise ValueError("expected one SmixHttpServer.serve override")
    opening = methods[0].end() - 1
    end = closing_brace(code, opening)
    dispatch = re.search(r"\bval\s+response\s*=\s*try\s*\{\s*when\s*\{", code[opening:end])
    if not dispatch:
        raise ValueError("SmixHttpServer.serve has no response dispatch")
    pos = opening + dispatch.end()
    limit = closing_brace(code, pos - 1)
    dispatch_source = source[pos:limit]
    entries = []
    seen = set()
    while pos < limit:
        token = re.search(r"\S", code[pos:limit])
        if not token:
            break
        pos += token.start()
        fallback = FALLBACK.match(code, pos, limit)
        if fallback:
            if code[fallback.end():limit].strip() or not entries:
                raise ValueError("unexpected branches around serveNotImplemented")
            if handlers.count("serveNotImplemented") != 1:
                raise ValueError("Android fallback must resolve to one serveNotImplemented")
            return entries, dispatch_source
        branch = BRANCH.match(source, pos, limit)
        if not branch:
            raise ValueError(f"unrecognized Android dispatch branch: {source[pos:pos+90].strip()}")
        path, method, handler, args = branch.groups()
        if (method, path) in seen:
            raise ValueError(f"duplicate Android route {method} {path}")
        if handlers.count(handler) != 1:
            raise ValueError(f"{method} {path}: expected one {handler}, found {handlers.count(handler)}")
        if path in LIFECYCLE and (handler != "serveSessionAppLifecycle" or
                                  re.sub(r"\s+", "", args) != f"session,terminate={LIFECYCLE[path]}"):
            raise ValueError(f"{method} {path}: unexpected lifecycle call {handler}({args})")
        seen.add((method, path))
        entries.append((path, method, handler, args))
        pos = branch.end()
    raise ValueError("Android dispatch lacks its serveNotImplemented fallback")


def android_routes(target):
    return android_dispatch(target)[0]


def wire_builders(path):
    """Index candidate methods by their Kotlin object and name."""
    methods = {}
    for text in source_texts(path, ".kt"):
        if "Body(" not in text:
            continue
        code = blank(text, ".kt")
        for obj in re.finditer(r"^([a-z ]*)object (\w+)\s*\{", code, re.M):
            end = closing_brace(code, obj.end() - 1)
            starts = list(re.compile(r"\bfun (\w+)\s*\(").finditer(code, obj.end(), end))
            for i, method in enumerate(starts):
                stop = starts[i + 1].start() if i + 1 < len(starts) else end
                methods.setdefault((obj[2], method[1]), []).append(text[method.start():stop])
    return methods


def wire_method(builders, owner, method):
    """Resolve a builder used by an outcome or injection route."""
    candidates = builders.get((owner, method), ())
    if len(candidates) > 1:
        raise ValueError(f"ambiguous Kotlin wire method {owner}.{method}")
    return candidates[0] if candidates else None


def puts_computed_ok(text, builders):
    """Follow a direct forwarding method and read the executable JSON write."""
    forward = re.search(r"\)\s*:\s*String\s*=\s*(\w+)\.(\w+Body)\(([^()]*)\)", blank(text, ".kt"))
    if forward:
        if "ok" not in [arg.strip() for arg in forward[3].split(",")]:
            return False
        text = wire_method(builders, forward[1], forward[2]) or ""
    return writes_ok_value(text)


def writes_ok_value(text):
    code = blank(text, ".kt")
    return any(code.startswith(".put(", call.start())
               for call in re.finditer(r'\.put\(\s*"ok"\s*,\s*ok\s*\)', text))


def response_block(code, name):
    declaration = re.search(rf"\bfun (?:SmixHttpServer\.)?{name}\([^)]*\)\s*:\s*Response\s*\{{", code)
    if declaration is None:
        raise ValueError(f"cannot read response function {name}")
    return code[declaration.end():closing_brace(code, declaration.end() - 1)].strip()


def fixed_response(status, body):
    # Skip the content type. The status and the final argument carry the verdict.
    return rf"newFixedLengthResponse\(\s*{re.escape(status)}\s*,[^,()]*,\s*{re.escape(body)}\s*\)"


def check_input_response(entry, handler, builders):
    if not re.search(r"\breturn\s+AfterFocus\.input\([\s\S]*\)\s*\{\s*typeInto\(req,\s*it,\s*started\)\s*\}$", entry):
        raise ValueError("the input route does not return the result of typeInto")
    type_into = response_block(handler, "typeInto")
    if not re.search(r"\breturn\s+okJson\(TypedWire\.inputTextBody\(read,\s*judged\.decision\b[^)]*\)\s*\)$", type_into):
        raise ValueError("the field reading does not reach TypedWire.inputTextBody in the returned response")
    if not re.search(r"\bfun okJson\(body: String\): Response\s*=\s*"
                     + fixed_response("Response.Status.OK", "body"), handler):
        raise ValueError("okJson does not send the computed input response body")

    set_answer = wire_method(builders, "TypedWire", "setAnswer") or ""
    built = re.search(r"\bval answer = TypedWire\.setAnswer\(read,\s*judged\.decision\)\s*\{", type_into)
    if built is None or not re.search(
        r"TypedVerdict\.Decision\.Matched,\s*is TypedVerdict\.Decision\.Unread\s*"
        r"->\s*Answer\(200,\s*inputTextBody\(r,\s*d,", blank(set_answer, ".kt")
    ):
        raise ValueError("the set text reading does not reach TypedWire.inputTextBody via TypedWire.setAnswer")
    after_answer = type_into[closing_brace(type_into, built.end() - 1) + 1:]
    if not re.match(r"\s*return\s+" + fixed_response("Response.Status.lookup(answer.status)", "answer.body")
                    + r"\s*\}", after_answer):
        raise ValueError("the set text response does not send the status and body from TypedWire.setAnswer")


def check_clear_response(entry, handler):
    if not re.search(r"\breturn\s+AfterFocus\.clear\(\s*next,\s*::focusNotInTarget,\s*"
                     r"\{\s*answered\([^{}]*\)\s*\},\s*\{\s*answered\([^{}]*\)\s*\},?\s*\)\s*"
                     r"\{\s*clearField\(req,\s*it,\s*focusPx,\s*clock\)\s*\}$", entry):
        raise ValueError("the clear route does not return the result of clearField")
    clear_field = response_block(handler, "clearField")
    built = re.search(r"\bval body = if \(clock\.spent\)\s*\{[^{}]*\}\s*else\s*\{\s*"
                      r"SessionWire\.clearTextBody\(method,\s*deletes,\s*before,\s*ended\.last\b[^)]*\)\s*\}",
                      clear_field)
    if built is None:
        raise ValueError("the field reading does not reach SessionWire.clearTextBody")
    if not re.fullmatch(r"\s*return\s+" + fixed_response("Response.Status.OK", "body"), clear_field[built.end():]):
        raise ValueError("the clear response does not send the body from SessionWire.clearTextBody")


def check_typed_outcome(uri, name, handler, builders):
    """Follow the dispatched handler through the response it actually returns."""
    entry = response_block(handler, name)
    if uri == "/input-text":
        check_input_response(entry, handler, builders)
    else:
        check_clear_response(entry, handler)
    owner, name, decision = TYPED_OUTCOMES[uri]
    text = wire_method(builders, owner, name)
    if text is None or not re.search(decision, blank(text, ".kt")) or not writes_ok_value(text):
        raise ValueError(f"{owner}.{name} does not put the computed field verdict in `ok`")


def judge_android_wire(uri, handler_name, kind, handler, builders):
    code = blank(handler, ".kt")
    called = set(BODY_CALL.findall(code))
    problems = []
    checked = 0
    if uri in TYPED_OUTCOMES:
        checked += 1
        if kind != "outcome":
            problems.append(f"declares `{kind}` but must declare `outcome` for the field verdict")
        try:
            check_typed_outcome(uri, handler_name, code, builders)
        except ValueError as error:
            problems.append(str(error))
    elif not called:
        problems.append(f"declares `{kind}` but builds no `*Body` response, "
                        "so there is nowhere for that answer to be")
    for name in sorted(called):
        try:
            text = wire_method(builders, "RunnerWire", name)
            writes_ok = text is not None and puts_computed_ok(text, builders)
        except ValueError as error:
            problems.append(str(error))
            continue
        if text is None:
            problems.append(f"`RunnerWire.{name}` is not defined")
            continue
        checked += 1
        if not re.search(r"\bok:\s*Boolean", blank(text, ".kt")):
            problems.append(f"declares `{kind}`, but `RunnerWire.{name}` takes no `ok: Boolean` "
                            "— whatever it puts on the wire is not something this route decided")
        elif not writes_ok:
            problems.append(f"declares `{kind}`, but `RunnerWire.{name}` never puts `ok` on the wire "
                            '— the host reads `ok` and nothing reads `status`, '
                            "so that answer is computed and thrown away")
    return problems, checked
