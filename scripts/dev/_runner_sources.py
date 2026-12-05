"""Find Swift target sources and follow runner route registrations in call order."""

from importlib import import_module
from pathlib import Path
import re

blank = import_module("sizes-only-shrink").blank


def swift_sources(target):
    return sorted(Path(target).rglob("*.swift"))


def source_texts(path, ext):
    path = Path(path)
    if path.is_file():
        return [path.read_text(encoding="utf-8")]
    if not path.is_dir():
        raise FileNotFoundError(path)
    files = swift_sources(path) if ext == ".swift" else sorted(path.rglob(f"*{ext}"))
    return [file.read_text(encoding="utf-8") for file in files]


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


def active_registrations(target):
    """Walk the registration helpers actually invoked by the runner entry point."""
    functions = {}
    for path in swift_sources(target):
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
        start = 0
        for call in re.finditer(r"\b(?:Self\.|self\.)?(register\w*)\s*\(", code):
            yield source[start:call.start()], code[start:call.start()]
            yield from walk(call[1], (*callers, name))
            start = call.end()
        yield source[start:], code[start:]

    yield from walk("runForever", ())


def loop_routes(source, code, call, problems):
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


def collect_routes(source, code, out, problems):
    for call in re.finditer(r'\bappendRoute\s*\(', code):
        route = re.match(r'\s*"([A-Z]+ /[^"]*)"\s*\)\s*\{', source[call.end():])
        if route:
            names = [route[1]]
        else:
            route = re.match(r"\s*HTTPRoute\(\s*(?:stringLiteral:\s*)?path\s*\)\s*\)\s*\{", code[call.end():])
            if not route:
                raise ValueError("unrecognized Swift appendRoute registration")
            names = loop_routes(source, code, call.start(), problems)
        start = call.end() + route.end()
        end = closing_brace(code, start - 1)
        wrapped = bool(re.search(r"\bcontextGuardedResponse\s*\(", code[start:end]))
        for name in names:
            if name in out:
                problems.append(f"{name} is registered more than once")
            out[name] = wrapped


def registered_routes(target):
    routes = {}
    problems = []
    for source, code in active_registrations(target):
        collect_routes(source, code, routes, problems)
    return routes, problems
