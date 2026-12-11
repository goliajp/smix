#!/usr/bin/env python3
"""What `google-groups-are-asked-of-google-only.py` must answer.

Each case builds a tree from this checkout's own settings and build files
(the runner's, the fixture's, and a packaged runner tree as the release
script cuts it), changes one thing, and reads the gate's exit code and
words. A change that does not land fails the case, so a case cannot pass
on an unchanged tree.
"""

from __future__ import annotations

import io
import os
import subprocess
import sys
import tarfile
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
GATE = os.path.join(ROOT, "scripts", "dev", "google-groups-are-asked-of-google-only.py")
RUNNER = "android-runner/settings.gradle.kts"
FIXTURE = "test-fixtures/android-app/settings.gradle.kts"
BUILD = "android-runner/build.gradle.kts"
TARBALL = "crates/smix-runner-sources/data/android-runner-sources.tar.gz"
PACKED = f"{TARBALL}!settings.gradle.kts"


def real(rel: str) -> str:
    with open(os.path.join(ROOT, rel), encoding="utf-8") as fh:
        return fh.read()


BASE = {RUNNER: real(RUNNER), FIXTURE: real(FIXTURE), BUILD: real(BUILD)}
PORTAL_ENTRY = "        gradlePluginPortal()\n"
EXCLUSIVE_START = "        exclusiveContent {\n"
ANDROIDX = 'includeGroupByRegex("androidx\\\\..*")'
MLKIT = "(android|firebase|mlkit)"


def packed(settings: str) -> str:
    return "".join(line for line in settings.splitlines(True) if not line.startswith('include(":sdk")'))


def tarball(files: dict[str, str]) -> bytes:
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w:gz") as tar:
        for name, text in files.items():
            data = text.encode("utf-8")
            info = tarfile.TarInfo(name)
            info.size = len(data)
            tar.addfile(info, io.BytesIO(data))
    return buf.getvalue()


def change(text: str, old: str, new: str, count: int = -1) -> str:
    if old not in text:
        raise SystemExit(f"google-groups-are-asked-of-google-only.test: the change {old!r} did not land")
    return text.replace(old, new, count)


def run(files: dict[str, str], pack: dict[str, str] | None = None) -> tuple[int, str]:
    pack = {"./settings.gradle.kts": packed(BASE[RUNNER]), "./build.gradle.kts": BASE[BUILD]} if pack is None else pack
    with tempfile.TemporaryDirectory() as t:
        for rel, text in {**BASE, **files}.items():
            path = os.path.join(t, rel)
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, "w", encoding="utf-8") as fh:
                fh.write(text)
        if pack:
            os.makedirs(os.path.join(t, os.path.dirname(TARBALL)), exist_ok=True)
            with open(os.path.join(t, TARBALL), "wb") as fh:
                fh.write(tarball(pack))
        p = subprocess.run([sys.executable, GATE, "--root", t], capture_output=True, text=True)
        return p.returncode, p.stdout + p.stderr


failures: list[str] = []
asked = 0


def expect(name: str, got: tuple[int, str], code: int, words: list[str]) -> None:
    global asked
    asked += 1
    rc, out = got
    missing = [w for w in words if w not in out]
    if rc != code or missing:
        failures.append(f"{name}: want exit {code} with {words}, got exit {rc}:\n{out}")


expect("this checkout's files", run({}), 0,
       ["google-groups-are-asked-of-google-only: clean", "3 settings file(s) (1 packaged), 2 build file(s)"])

# a: the filters agree within each file and across the three files
one_block = BASE[FIXTURE].rsplit(MLKIT, 1)
expect("the fixture's two blocks differ", run({FIXTURE: one_block[0] + "(android|firebase)" + one_block[1]}), 1,
       [f"{FIXTURE}: the pluginManagement filter", "differs from the dependencyResolutionManagement filter"])
expect("the fixture differs from the runner in both blocks", run({FIXTURE: change(BASE[FIXTURE], MLKIT, "(android|firebase)")}), 1,
       [f"{FIXTURE} pluginManagement: the filter", f"{FIXTURE} dependencyResolutionManagement: the filter",
        f"differs from {RUNNER}'s", "2 problem(s)"])

# b: com.android and androidx are asked of google() only
expect("the portal is listed before google()",
       run({RUNNER: change(change(BASE[RUNNER], PORTAL_ENTRY, ""), EXCLUSIVE_START, PORTAL_ENTRY + EXCLUSIVE_START, 1)}), 1,
       [f"{RUNNER} pluginManagement: gradlePluginPortal is declared before the google()-only exclusiveContent", "1 problem(s)"])
narrow = {rel: change(BASE[rel], ANDROIDX, 'includeGroupByRegex("androidx\\\\.core")') for rel in (RUNNER, FIXTURE)}
expect("androidx narrowed to one group everywhere",
       run(narrow, {"./settings.gradle.kts": packed(narrow[RUNNER]), "./build.gradle.kts": BASE[BUILD]}), 1,
       [f"{RUNNER} pluginManagement: androidx.test.ext is outside the google()-only exclusiveContent filter",
        f"{PACKED} dependencyResolutionManagement: androidx.test.ext is outside", "6 problem(s)"])
shared = change(BASE[RUNNER], "forRepository { google() }", "forRepository { google(); mavenCentral() }")
expect("the exclusive repository is not google() alone", run({RUNNER: shared}), 1,
       [f"{RUNNER} pluginManagement: no google()-only exclusiveContent, so com.android and androidx may be asked of gradlePluginPortal, mavenCentral"])

# c: repositories are named only in the settings files
expect("a build file names repositories", run({"android-runner/app/build.gradle.kts": "repositories {\n    mavenCentral()\n}\n"}), 1,
       ["android-runner/app/build.gradle.kts: declares `repositories {`", "1 problem(s)"])
expect("a commented-out repositories block is not one", run({"android-runner/app/build.gradle.kts": "// repositories {\n"}), 0,
       ["clean", "3 build file(s)"])
expect("a settings file without FAIL_ON_PROJECT_REPOS",
       run({FIXTURE: change(BASE[FIXTURE], "    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)\n", "")}), 1,
       [f"{FIXTURE} dependencyResolutionManagement: does not set repositoriesMode to FAIL_ON_PROJECT_REPOS", "1 problem(s)"])

# the packaged runner tree
stale = ("pluginManagement {\n    repositories {\n        gradlePluginPortal()\n        google()\n        mavenCentral()\n    }\n}\n"
         "dependencyResolutionManagement {\n    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)\n"
         "    repositories {\n        google()\n        mavenCentral()\n    }\n}\n")
expect("a stale packaged settings file", run({}, {"./settings.gradle.kts": stale, "./build.gradle.kts": BASE[BUILD]}), 1,
       [f"{PACKED} pluginManagement: no google()-only exclusiveContent", f"{PACKED} dependencyResolutionManagement: no google()-only"])
expect("a packaged build file names repositories",
       run({}, {"./settings.gradle.kts": packed(BASE[RUNNER]), "./app/build.gradle.kts": "repositories { google() }\n"}), 1,
       [f"{TARBALL}!app/build.gradle.kts: declares `repositories {{`"])
expect("no packaged settings file", run({}, {}), 1,
       ["found 2 settings file(s), 0 inside a *.tar.gz"])

if failures:
    for f in failures:
        print(f"  {f}")
    print("google-groups-are-asked-of-google-only.test: FAIL")
    sys.exit(1)
print(f"google-groups-are-asked-of-google-only.test: every case answered as it must ({asked} cases)")
