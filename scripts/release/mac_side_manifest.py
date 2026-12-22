"""What the macOS half of a release has to prove, and whether it did.

The hosted Macs are too few to wait for, so the macOS jobs of ci.yml run on
a Mac of our own (mac-side.py) and leave a manifest beside what they built:

    target/mac-side/<commit>/manifest.json
    target/mac-side/<commit>/artifacts/<artifact name>/<file>

`check` holds a manifest to the commit's own ci.yml and to the files as they
are now. It is imported by ci-is-green-on-this-commit and run by publish.
"""

from __future__ import annotations

import hashlib
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, os.path.join(os.path.dirname(HERE), "dev"))
from _ci_jobs import mac_jobs, steps_in  # noqa: E402

MANIFEST = "manifest.json"
TESTS = "cargo test"
# the oldest macOS each architecture's binaries run on, as the hosted runs
# built them (51023487378); a newer Mac to build on must not raise it
OLDEST = {"arm64": (11, 0), "x86_64": (10, 12)}


def ci_text(root: str) -> str:
    with open(os.path.join(root, ".github", "workflows", "ci.yml"), encoding="utf-8") as fh:
        return fh.read()


def plan(text: str) -> list[dict]:
    """Every command of the macOS jobs, in order, with a sum of what it says."""
    out = []
    for job in mac_jobs(text):
        for step in steps_in(text, job):
            if "run" not in step:
                continue
            if "if" in step:
                raise ValueError(f"a command of `{job}` runs only if {step['if']}, which this cannot ask")
            said = json.dumps([step["run"], step.get("env", {}), step.get("working-directory", "")])
            out.append({"job": job, "name": step.get("name", step["run"].split("\n")[0]), "step": step,
                        "sum": hashlib.sha256(said.encode()).hexdigest()})
    return out


def uploads(text: str) -> dict[str, list[str]]:
    """The published artifacts the macOS jobs upload: name -> paths."""
    out = {}
    for job in mac_jobs(text):
        for step in steps_in(text, job):
            if step.get("uses", "").startswith("actions/upload-artifact@"):
                name = step["with"]["name"]
                if name.startswith("smix-"):
                    out[name] = [p.strip() for p in step["with"]["path"].splitlines() if p.strip()]
    return out


def directory(root: str, commit: str) -> str:
    return os.path.join(root, "target", "mac-side", commit)


def sha256(path: str) -> str:
    with open(path, "rb") as fh:
        return hashlib.sha256(fh.read()).hexdigest()


def files_under(top: str) -> list[str]:
    return sorted(os.path.relpath(os.path.join(d, f), top) for d, _, names in os.walk(top) for f in names)


def expected_files(text: str) -> list[str]:
    return sorted(f"{name}/{os.path.basename(p)}" for name, paths in uploads(text).items() for p in paths)


def _steps(text: str, said: list[dict]) -> list[str]:
    problems = []
    got = {(s["job"], s["name"], s["sum"]): s for s in said}
    named = {(s["job"], s["name"]) for s in said}
    wanted = plan(text)
    if not wanted:
        return ["ci.yml gives a Mac no step — this is reading air"]
    for w in wanted:
        s = got.pop((w["job"], w["name"], w["sum"]), None)
        where = f"`{w['name']}` of {w['job']}"
        if s is None:
            problems.append(f"{where} ran another script than ci.yml has" if (w["job"], w["name"]) in named
                            else f"{where} is in ci.yml and not in the manifest")
        elif s["rc"] != 0:
            problems.append(f"{where} " + ("did not run" if s["rc"] is None else f"exited {s['rc']}"))
        elif w["name"] == TESTS and not (s.get("tests", {}).get("passed", 0) > 0 and s["tests"]["failed"] == 0):
            problems.append(f"{where} exited 0 and its log counts {s.get('tests')}")
    if not any(w["name"] == TESTS for w in wanted):
        problems.append(f"ci.yml has no macOS step `{TESTS}`, so no test count is held to anything")
    return problems


def _artifacts(text: str, said: list[dict], top: str) -> list[str]:
    problems = []
    wanted = expected_files(text)
    if not wanted:
        return ["ci.yml uploads no macOS artifact — this is reading air"]
    listed = {a["file"]: a for a in said}
    there = files_under(top)
    for f in sorted(set(wanted) | set(listed) | set(there)):
        if f not in wanted:
            problems.append(f"{f} is not something ci.yml uploads")
        elif f not in listed:
            problems.append(f"{f} is not in the manifest")
        elif f not in there:
            problems.append(f"{f} is in the manifest and not on disk")
        elif sha256(os.path.join(top, f)) != listed[f]["sha256"]:
            problems.append(f"{f} is not the file the manifest was written for")
        else:
            a = listed[f]
            arch = "x86_64" if "x86_64" in f.split("/")[0] else "arm64"
            if a["arch"] != arch:
                problems.append(f"{f} is built for {a['arch']}")
            elif tuple(int(n) for n in a["macos"].split(".")) > OLDEST[arch]:
                problems.append(f"{f} needs macOS {a['macos']}, and {'.'.join(map(str, OLDEST[arch]))} is what we support")
            if a["home_paths"]:
                problems.append(f"{f} holds the home directory of whoever built it, {a['home_paths']} time(s)")
    return problems


def check(root: str, commit: str, artifacts: str | None = None) -> list[str]:
    """What keeps this manifest from standing for `commit`; empty when nothing does."""
    here = directory(root, commit)
    path = os.path.join(here, MANIFEST)
    if not os.path.isfile(path):
        return [f"no macOS manifest for {commit}: run scripts/release/mac-side.py run on a Mac, in a "
                f"checkout of it outside any home directory, and bring its target/mac-side/{commit} here"]
    try:
        with open(path, encoding="utf-8") as fh:
            m = json.load(fh)
        if m["commit"] != commit:
            return [f"the manifest is about {m['commit']}, not {commit}"]
        text = ci_text(root)
        problems = [] if m["clean"] is True else [
            f"the tree changed while the steps ran: {', '.join(m.get('changed', [])[:5])}"]
        if m["simulators_left"]:
            problems.append(f"a simulator was left behind: {', '.join(m['simulators_left'])}")
        problems += _steps(text, m["steps"])
        return problems + _artifacts(text, m["artifacts"], artifacts or os.path.join(here, "artifacts"))
    except (KeyError, TypeError, ValueError, AttributeError) as e:
        return [f"{path} or ci.yml cannot be read: {type(e).__name__} {e}"]
