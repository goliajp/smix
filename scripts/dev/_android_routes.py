"""Read the Android runner's active HTTP dispatch table in branch order."""
import re
from pathlib import Path

from _runner_sources import blank, closing_brace


BRANCH = re.compile(
    r'uri\s*==\s*"(/[^"]*)"\s*&&\s*session\.method\s*==\s*Method\.(\w+)\s*'
    r'->\s*(serve\w+)\(([^()]*)\)'
)
FALLBACK = re.compile(r'else\s*->\s*serveNotImplemented\(uri,\s*session\.method\.name\)')
LIFECYCLE = {"/session/launch-app": "false", "/session/terminate-app": "true"}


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
