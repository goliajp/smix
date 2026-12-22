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
