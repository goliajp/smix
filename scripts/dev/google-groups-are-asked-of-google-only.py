#!/usr/bin/env python3
"""Google's groups are asked of google() and of no other repository.

Gradle asks the next repository only when one answers 404. Maven Central
answered 429 for the `com.android.library` plugin marker (reached through
the plugin portal's redirect, because the portal was listed before
google()), and the whole build stopped before google() was asked. The
settings files now give google() an exclusiveContent over those groups,
in both pluginManagement and dependencyResolutionManagement. The runner's
settings also ship inside the packaged runner sources, and that copy was
stale for a while without anything noticing.

This gate reads every settings.gradle(.kts) in the tree and every one at
the root of a *.tar.gz, and fails, naming the file and block, when:

  a) the exclusiveContent filters differ between the files, or between the
     two blocks of one file;
  b) a com.android or androidx group can be asked of a repository other
     than google(): no google()-only exclusiveContent covers it, or another
     repository is declared before that exclusiveContent;
  c) a build.gradle(.kts) declares `repositories {`, or a settings file does
     not set FAIL_ON_PROJECT_REPOS, the rule that keeps the settings files
     the only place repositories are named.

The filter is read from the files; the gate keeps no list of its own. The
group names below are the subject of rule b, sample members of the two
families the filter must cover, not a copy of it.

    python3 scripts/dev/google-groups-are-asked-of-google-only.py [--root DIR]
"""

from __future__ import annotations

import argparse
import os
import re
import sys
import tarfile

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
NAME = "google-groups-are-asked-of-google-only"
BLOCKS = ("pluginManagement", "dependencyResolutionManagement")
PROBES = ("com.android", "com.android.library", "com.android.tools.build", "androidx.core", "androidx.test.ext")
SKIP_DIRS = {"build", "target", "node_modules"}
SETTINGS = ("settings.gradle.kts", "settings.gradle")
BUILD = ("build.gradle.kts", "build.gradle")
ITEM = re.compile(r"\s*([A-Za-z_][\w.]*)\s*")


def strip_comments(text: str) -> str:
    out, i, n, in_str = [], 0, len(text), False
    while i < n:
        c = text[i]
        if in_str:
            out.append(text[i:i + 2] if c == "\\" else c)
            i += 2 if c == "\\" else 1
            in_str = c != '"'
        elif c == '"':
            in_str = True
            out.append(c)
            i += 1
        elif text.startswith("//", i):
            j = text.find("\n", i)
            i = n if j < 0 else j
        elif text.startswith("/*", i):
            j = text.find("*/", i + 2)
            i = n if j < 0 else j + 2
        else:
            out.append(c)
            i += 1
    return "".join(out)


def close(text: str, i: int) -> int:
    """index of the bracket closing the one at i"""
    pair = {"(": ")", "{": "}"}[text[i]]
    depth, in_str, escaped = 0, False, False
    for j in range(i, len(text)):
        c = text[j]
        if in_str:
            in_str = escaped or c != '"'
            escaped = not escaped and c == "\\"
        elif c == '"':
            in_str = True
        elif c == text[i]:
            depth += 1
        elif c == pair:
            depth -= 1
            if depth == 0:
                return j
    raise SystemExit(f"{NAME}: an unclosed {text[i]!r} — the file cannot be read")


def items(body: str) -> list[tuple[str, str | None, str | None]]:
    """the top-level calls of a block body, in order: (name, args, inner block)"""
    found, i = [], 0
    while True:
        m = ITEM.match(body, i)
        if not m:
            rest = body[i:].strip()
            if rest:
                found.append(("?", rest.splitlines()[0], None))
            return found
        name, i, args, inner = m.group(1), m.end(), None, None
        if body[i:i + 1] == "(":
            j = close(body, i)
            args, i = body[i + 1:j], j + 1
            i += len(body[i:]) - len(body[i:].lstrip())
        if body[i:i + 1] == "{":
            j = close(body, i)
            inner, i = body[i + 1:j], j + 1
        found.append((name, args, inner))


def block(body: str, name: str) -> str | None:
    hits = [inner for n, _, inner in items(body) if n == name and inner is not None]
    return hits[0] if len(hits) == 1 else None


def top_block(text: str, name: str) -> str | None:
    m = re.search(rf"(?<![\w.]){name}\s*\{{", text)
    if not m:
        return None
    start = m.end() - 1
    return text[start + 1:close(text, start)]


def covers(filt: list[tuple[str, str]], group: str) -> bool:
    for name, arg in filt:
        value = arg.strip().strip('"').replace("\\\\", "\\")
        if name == "includeGroupByRegex" and re.fullmatch(value, group):
            return True
        if name == "includeGroup" and value == group:
            return True
        if name == "includeGroupAndSubgroups" and (group == value or group.startswith(value + ".")):
            return True
    return False


def read_repos(where: str, repos: str, problems: list[str]) -> tuple[str, ...] | None:
    """rule b for one repositories block; the google()-only filter it holds, or None"""
    entries = items(repos)
    for name, args, _ in entries:
        if name == "?":
            problems.append(f"{where}: cannot read the entry `{args}`")
    index = None
    for k, (name, _, inner) in enumerate(entries):
        if name == "exclusiveContent" and inner is not None:
            parts = items(inner)
            source = [p for p in parts if p[0] == "forRepository"]
            if len(source) == 1 and [(n, (a or "").strip(), b) for n, a, b in items(source[0][2] or "")] == [("google", "", None)]:
                index = k
                break
    others = [name for name, _, _ in entries if name != "exclusiveContent"]
    if index is None:
        problems.append(f"{where}: no google()-only exclusiveContent, so com.android and androidx may be asked of {', '.join(others) or 'nothing'}")
        return None
    for name, _, _ in entries[:index]:
        problems.append(f"{where}: {name} is declared before the google()-only exclusiveContent")
    filters = [p for p in items(entries[index][2] or "") if p[0] == "filter"]
    filt = [(n, a or "") for n, a, _ in items(filters[0][2] or "")] if len(filters) == 1 else []
    for group in PROBES:
        if not covers(filt, group):
            problems.append(f"{where}: {group} is outside the google()-only exclusiveContent filter, so {', '.join(others) or 'another repository'} may be asked for it")
    return tuple(n + "(" + re.sub(r"\s+", "", a) + ")" for n, a in filt)


def read_settings(label: str, text: str, problems: list[str]) -> dict[str, tuple[str, ...] | None]:
    text = strip_comments(text)
    filters: dict[str, tuple[str, ...] | None] = {}
    for kind in BLOCKS:
        body = top_block(text, kind)
        repos = None if body is None else block(body, "repositories")
        if repos is None:
            problems.append(f"{label} {kind}: no single repositories block")
            filters[kind] = None
            continue
        filters[kind] = read_repos(f"{label} {kind}", repos, problems)
        if kind == "dependencyResolutionManagement":
            mode = [(a or "").strip() for n, a, _ in items(body) if n == "repositoriesMode.set"]
            if mode != ["RepositoriesMode.FAIL_ON_PROJECT_REPOS"]:
                problems.append(f"{label} {kind}: does not set repositoriesMode to FAIL_ON_PROJECT_REPOS")
    a, b = filters[BLOCKS[0]], filters[BLOCKS[1]]
    if a is not None and b is not None and a != b:
        problems.append(f"{label}: the pluginManagement filter {list(a)} differs from the dependencyResolutionManagement filter {list(b)}")
    return filters


def walk(root: str) -> list[str]:
    found = []
    for d, dirs, files in os.walk(root):
        dirs[:] = sorted(x for x in dirs if not x.startswith(".") and x not in SKIP_DIRS)
        found += [os.path.relpath(os.path.join(d, f), root) for f in sorted(files)]
    return found


def sources(root: str) -> tuple[list[tuple[str, str]], list[tuple[str, str]], int]:
    """(settings, build files) as (label, text), and how many packages carried a settings file"""
    settings, builds, packaged = [], [], 0
    for rel in walk(root):
        base = os.path.basename(rel)
        if base in SETTINGS + BUILD:
            with open(os.path.join(root, rel), encoding="utf-8") as fh:
                (settings if base in SETTINGS else builds).append((rel, fh.read()))
        elif rel.endswith(".tar.gz"):
            with tarfile.open(os.path.join(root, rel)) as tar:
                for m in tar.getmembers():
                    inner = m.name[2:] if m.name.startswith("./") else m.name
                    if m.isfile() and (inner in SETTINGS or os.path.basename(inner) in BUILD):
                        text = tar.extractfile(m).read().decode("utf-8")
                        (settings if inner in SETTINGS else builds).append((f"{rel}!{inner}", text))
                        packaged += inner in SETTINGS
    return settings, builds, packaged


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", default=ROOT)
    root = ap.parse_args().root
    settings, builds, packaged = sources(root)
    problems: list[str] = []
    if not settings or not packaged:
        problems.append(f"found {len(settings)} settings file(s), {packaged} inside a *.tar.gz; the walk must find the packaged runner's settings too")
    if not builds:
        problems.append("found no build.gradle(.kts); the walk read nothing")
    filters = {label: read_settings(label, text, problems) for label, text in settings}
    for kind in BLOCKS:
        read = [(label, f[kind]) for label, f in filters.items() if f[kind] is not None]
        for label, filt in read[1:]:
            if filt != read[0][1]:
                problems.append(f"{label} {kind}: the filter {list(filt)} differs from {read[0][0]}'s {list(read[0][1])}")
    for label, text in builds:
        for m in re.finditer(r"(?<![\w.])repositories\s*\{", strip_comments(text)):
            problems.append(f"{label}: declares `repositories {{`; repositories are named only in the settings files")
    if problems:
        for p in problems:
            print(f"  {p}")
        print(f"{NAME}: FAIL — {len(settings)} settings file(s) ({packaged} packaged), {len(builds)} build file(s), {len(problems)} problem(s)")
        return 1
    print(f"{NAME}: clean — {len(settings)} settings file(s) ({packaged} packaged), {len(builds)} build file(s), one google()-only filter in every block")
    return 0


if __name__ == "__main__":
    sys.exit(main())
