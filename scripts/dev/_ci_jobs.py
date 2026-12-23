"""The jobs of a workflow file, read by their indentation.

A YAML parser is not on every machine that runs these gates. A job is a
two-space key under `jobs:`, and its body is every line indented further.
"""

import re

JOB = re.compile(r"^  ([A-Za-z][A-Za-z0-9_-]*):\s*$")
MAC = re.compile(r"\bmacos-(?:\d|latest)")


def jobs_in(text: str) -> dict[str, list[str]]:
    """Each job's lines, comments left out."""
    found: dict[str, list[str]] = {}
    body = None
    inside = False
    for line in text.splitlines():
        if not inside:
            inside = line.rstrip() == "jobs:"
            continue
        if line.strip() and not line.startswith(" "):
            if line.startswith("#"):
                continue
            break
        m = JOB.match(line)
        if m:
            body = found.setdefault(m.group(1), [])
        elif body is not None and line.strip() and not line.lstrip().startswith("#"):
            body.append(line)
    return found


def mac_lines(lines) -> list[str]:
    """The lines that name a hosted macOS image."""
    return [ln for ln in lines if not ln.lstrip().startswith("#") and MAC.search(ln)]


def mac_jobs(text: str) -> list[str]:
    """The jobs that ask for a hosted Mac."""
    return [name for name, body in jobs_in(text).items() if mac_lines(body)]


def raw_job(text: str, job: str) -> list[str]:
    """One job's lines as they are, comments kept: a script may hold one."""
    out: list[str] = []
    inside = started = False
    for line in text.splitlines():
        started = started or line.rstrip() == "jobs:"
        if started and (m := JOB.match(line)):
            inside = m.group(1) == job
        elif inside:
            if line.strip() and not line.startswith("   ") and not line.lstrip().startswith("#"):
                break
            out.append(line)
    return out


def _value(raw: str) -> str:
    raw = re.sub(r"\s+#.*$", "", raw.strip())
    return raw[1:-1] if len(raw) > 1 and raw[0] == raw[-1] and raw[0] in "\"'" else raw


def _block(lines: list[str], at: int, indent: int) -> tuple[str, int]:
    """The `|` block whose text is indented by `indent`, and the line after it."""
    got = []
    while at < len(lines) and (not lines[at].strip() or lines[at].startswith(" " * indent)):
        got.append(lines[at][indent:])
        at += 1
    return "\n".join(got).strip("\n") + "\n", at


def steps_in(text: str, job: str) -> list[dict]:
    """A job's steps: name, uses, run, if, working-directory, env, with.

    What it does not know it refuses with ValueError: a step read wrong
    would be run wrong and look done.
    """
    lines = raw_job(text, job)
    for line in [*text.split("\njobs:")[0].splitlines(), *lines]:
        if m := re.match(r"^(?:    )?(env|defaults|container|services|strategy):", line):
            raise ValueError(f"job `{job}`: `{m.group(1)}:` around its steps changes how they run, "
                             "and this does not carry it over")
    at = next((i for i, ln in enumerate(lines) if ln.rstrip() == "    steps:"), None)
    if at is None:
        raise ValueError(f"job `{job}` has no steps this can read")
    steps: list[dict] = []
    at += 1
    while at < len(lines):
        line = lines[at]
        if not line.strip() or line.lstrip().startswith("#"):
            at += 1
            continue
        if line.startswith("      - "):
            steps.append({})
            line = "        " + line[8:]
        m = re.match(r"^        ([a-z-]+):(?: (.*))?$", line)
        if not m or not steps:
            raise ValueError(f"job `{job}`: cannot read the line {line.strip()!r}")
        key, raw = m.group(1), (m.group(2) or "").strip()
        at += 1
        if key in ("env", "with") and not raw:
            steps[-1][key] = {}
            while at < len(lines) and (m := re.match(r"^          ([\w-]+): (.*)$", lines[at])
                                       or re.match(r"^\s*(#)(.*)$", lines[at])):
                at += 1
                if m.group(1) == "#":
                    continue
                if m.group(2).strip() == "|":
                    steps[-1][key][m.group(1)], at = _block(lines, at, 12)
                else:
                    steps[-1][key][m.group(1)] = _value(m.group(2))
        elif key == "run":
            steps[-1][key], at = _block(lines, at, 10) if raw == "|" else (raw, at)
        elif key in ("name", "uses", "if", "working-directory") and raw:
            steps[-1][key] = raw if key == "if" else _value(raw)
        else:
            raise ValueError(f"job `{job}`: a step has `{key}: {raw}`, which this cannot read")
    if not steps:
        raise ValueError(f"job `{job}` has no steps this can read")
    return steps
