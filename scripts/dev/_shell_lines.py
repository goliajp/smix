"""Which lines of a shell script are code.

A gate that reads shell scripts has to tell a command from words that
name one: a string, a heredoc body, a comment. Shared by the gates that
read scripts/ so they agree on what a command is.
"""

from __future__ import annotations

import re
from pathlib import Path


def code_lines(text: str) -> list[tuple[int, str]]:
    """Lines that start outside any string, heredoc or comment.

    The quoting state is carried across lines. It was counted a line at a
    time, which let a multi-line `python3 -c '…'` program — whose body has
    double quotes of its own — flip the state and hide every command after
    it: v2.12-c5's two `sim list` calls were invisible to this gate.
    """
    out: list[tuple[int, str]] = []
    heredoc_end: str | None = None
    quote: str | None = None
    for n, line in enumerate(text.splitlines(), 1):
        if heredoc_end is not None:
            if line.strip() == heredoc_end:
                heredoc_end = None
            continue
        starts_in_code = quote is None
        stripped = line.strip()
        if starts_in_code and (not stripped or stripped.startswith("#")):
            continue
        prev = ""
        for ch in line:
            if quote is None:
                if ch == "#" and (prev == "" or prev.isspace()):
                    break
                if ch in ("'", '"') and prev != "\\":
                    quote = ch
            elif ch == quote and (quote == "'" or prev != "\\"):
                quote = None
            prev = ch
        if starts_in_code:
            m = re.search(r"<<-?\s*['\"]?(\w+)['\"]?", line)
            if m and quote is None:
                heredoc_end = m.group(1)
            out.append((n, line))
    return out

# Only release stages run inline in the entry point. Common shell libraries
# remain source commands: their definitions are not stages of the release.
_RELEASE_STAGE = {
    '. "$ROOT/scripts/release/ship/verify.sh"': "ship/verify.sh",
    '. "$ROOT/scripts/release/ship/publish.sh"': "ship/publish.sh",
    '. "$SCRIPT_DIR/android-behaviour/cases.sh"': "android-behaviour/cases.sh",
    '. "$SCRIPT_DIR/android-behaviour/a1-key-events.sh"': "android-behaviour/a1-key-events.sh",
}


def release_lines(entry: Path):
    """Yield (file, line number, original line) in release execution order."""
    seen = set()

    def expand(path):
        if path in seen:
            raise ValueError(f"{path}: release stage sourced more than once")
        seen.add(path)
        src = path.read_text(encoding="utf-8")
        stages = {
            n: _RELEASE_STAGE[line.strip()]
            for n, line in code_lines(src)
            if line.strip() in _RELEASE_STAGE
        }
        for n, line in enumerate(src.splitlines(keepends=True), 1):
            if n in stages:
                yield from expand(entry.parent / stages[n])
            else:
                yield path, n, line

    yield from expand(entry)


def release_text(entry):
    """Read a release entry point with the stages it sources in place."""
    return "".join(line for _, _, line in release_lines(Path(entry)))


def release_inputs(root):
    """The release entries, their physical source locations, and the files they load."""
    root = Path(root)
    entries = {}
    stages = set()
    for name in ("ship.sh", "android-behaviour-gate.sh"):
        entry = root / "scripts" / "release" / name
        if entry.is_file():
            lines = list(release_lines(entry))
            rel = str(entry.relative_to(root))
            locations = [(str(path.relative_to(root)), n) for path, n, _ in lines]
            entries[rel] = ("".join(text for _, _, text in lines), locations)
            stages.update(path for path, _ in locations if path != rel)
    return entries, stages


SH_FUNCTION = re.compile(r"^\s*(?:function\s+)?([A-Za-z_]\w*)\s*\(\)\s*\{?")


def functions(lines: list[tuple[int, str]]) -> dict[str, str]:
    """Each shell function's body as text, by name."""
    out: dict[str, str] = {}
    name, body = None, []
    for _, line in lines:
        m = SH_FUNCTION.match(line)
        if name is None and m:
            name, body = m.group(1), [line]
            if re.search(r"\}\s*$", line) and "{" in line:
                out[name], name = line, None
            continue
        if name is not None:
            body.append(line)
            if re.match(r"\s*\}\s*$", line):
                out[name], name = "\n".join(body), None
    return out


def exit_cleanup(lines: list[tuple[int, str]]) -> str:
    """The text an EXIT trap runs: the trap lines and the functions they call."""
    known = functions(lines)
    text = "\n".join(line for _, line in lines if re.search(r"\btrap\b.*\b(EXIT|0)\b", line))
    taken: set[str] = set()
    grew = True
    while grew:
        grew = False
        for fn, body in known.items():
            if fn not in taken and re.search(rf"(?<![\w-]){re.escape(fn)}(?![\w-])", text):
                taken.add(fn)
                text += "\n" + body
                grew = True
    return text
