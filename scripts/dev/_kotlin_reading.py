"""Reading Kotlin and table sources as the runner-wait gate does: comments
out, constants resolved in file order, function bodies and the looks a
handler can make past its budgets."""

from __future__ import annotations

import re


def code_only(text: str) -> str:
    return "\n".join(re.sub(r"//.*", "", l) for l in text.split("\n") if not l.strip().startswith("//"))


def resolve(defs: list[tuple[str, str]], strip_long: bool) -> dict[str, int]:
    """Each `NAME = expr` in file order → its value. An expression holds
    digits, `_`, `*`, `+` and names defined above it; anything else, or a
    name not defined above, is left out, so a row that uses it cannot be read."""
    out: dict[str, int] = {}
    for name, expr in defs:
        expr = re.sub(r"\s+", " ", expr).strip()
        if strip_long:
            expr = re.sub(r"(\d)L\b", r"\1", expr)
        resolved = re.sub(r"\b[A-Z][A-Z0-9_]*\b", lambda m: str(out.get(m.group(0), "?")), expr).replace("_", "")
        if re.fullmatch(r"[\d\s*+]+", resolved):
            out[name] = eval(resolved)  # digits, * and + only, checked above
    return out


def kotlin_consts(text: str) -> dict[str, int]:
    """Every numeric `const val NAME = expr`, resolved in file order."""
    return resolve(re.findall(r"\bconst val ([A-Z][A-Z0-9_]*) = ([^\n]+)", code_only(text)), True)


def kotlin_functions(text: str) -> dict[str, str]:
    """Each `fun name(` → its body (a block, or an expression up to a blank line)."""
    out: dict[str, str] = {}
    for m in re.finditer(r"\bfun\s+(?:<[^>]*>\s*)?(?:[A-Za-z_.]+\.)?([A-Za-z_]\w*)\s*\(", text):
        i, depth = m.end(), 1
        while depth and i < len(text):
            depth += {"(": 1, ")": -1}.get(text[i], 0)
            i += 1
        k = i
        while k < len(text) and text[k] not in "{=":
            k += 1
        if k >= len(text):
            continue
        if text[k] == "=":
            end = text.find("\n\n", k)
            body = text[k : end if end > 0 else len(text)]
        else:
            depth, e = 0, k
            while e < len(text):
                depth += {"{": 1, "}": -1}.get(text[e], 0)
                if depth == 0:
                    break
                e += 1
            body = text[k : e + 1]
        out.setdefault(m.group(1), body)
    return out


def polls_in(body: str, at_once: frozenset[str]) -> int:
    """Looks a handler can make past its budgets: one for each `Poll.until` and
    hand-written loop that sleeps between looks, two for each `Poll.untilItStays`
    except where its `StaysRule` span is zero."""
    # a look begun past the budget may be the first to read the state asked
    # for, and untilItStays makes one more unless its first such look is enough
    n = len(re.findall(r"\bPoll\.until\b", body))
    for m in re.finditer(r"\bPoll\.untilItStays\b", body):
        span = re.match(r"\s*\([^,]+,[^,]+,\s*StaysRule\.(\w+)", body[m.end():])
        n += 1 if span and span.group(1) in at_once else 2
    for m in re.finditer(r"\bwhile\s*\(", body):
        i = body.find("{", m.end())
        depth, e = 0, i
        while 0 <= e < len(body):
            depth += {"{": 1, "}": -1}.get(body[e], 0)
            if depth == 0:
                break
            e += 1
        if i >= 0 and re.search(r"\b(?:Thread|SystemClock)\.sleep\b", body[i:e]):
            n += 1
    return n


def route_limits(text: str) -> dict[str, str]:
    """Each path of `RouteLimits.MS` → its limit; an entry written as a name
    is that name's value, and a name not defined there reads as `?`."""
    consts = kotlin_consts(text)
    out: dict[str, str] = {}
    for p, v in re.findall(r'"(/[^"]+)" to ([\d_]+L|[A-Z][A-Z0-9_]*)', code_only(text)):
        out[p] = v[:-1].replace("_", "") if v.endswith("L") else str(consts.get(v, "?"))
    return out
