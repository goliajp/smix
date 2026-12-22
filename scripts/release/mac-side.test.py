#!/usr/bin/env python3
"""Does the macOS proof refuse what does not prove it, and say why?"""

import copy
import os
import sys
import tempfile

from _mac_side_fixture import WORKFLOW, mm, prove, write

HEAD = "a" * 40
OLDER = "b" * 40
ARM = "smix-cli-aarch64-apple-darwin/smix"


def tree(top, text=WORKFLOW):
    root = tempfile.mkdtemp(dir=top)
    os.makedirs(os.path.join(root, ".github", "workflows"))
    with open(os.path.join(root, ".github", "workflows", "ci.yml"), "w", encoding="utf-8") as fh:
        fh.write(text)
    return root


def main() -> int:
    ok = True
    with tempfile.TemporaryDirectory(prefix="smix-mac-side-test-") as top:

        def case(name, must_say, change=None, disk=None, text=WORKFLOW):
            nonlocal ok
            root = tree(top)
            m = copy.deepcopy(prove(root, HEAD))
            if change:
                m = change(m) or m
                write(root, HEAD, m)
            if disk:
                disk(root)
            if text != WORKFLOW:
                with open(os.path.join(root, ".github", "workflows", "ci.yml"), "w", encoding="utf-8") as fh:
                    fh.write(text)
            said = mm.check(root, HEAD)
            good = not said if must_say is None else len(said) == 1 and must_say in said[0]
            ok = ok and good
            print(f"  {'ok  ' if good else 'FAIL'} {name}" + ("" if good else f": {said}"))

        def artifact(root):
            return os.path.join(mm.directory(root, HEAD), "artifacts", ARM)

        def scribble(root):
            with open(artifact(root), "a", encoding="utf-8") as fh:
                fh.write("!")

        def extra(root):
            with open(artifact(root) + "-old", "w", encoding="utf-8") as fh:
                fh.write("x")

        def move(root):
            os.rename(mm.directory(root, HEAD), mm.directory(root, OLDER))

        case("the whole proof", None)
        case("no manifest", "no macOS manifest", disk=lambda r: os.remove(os.path.join(mm.directory(r, HEAD), mm.MANIFEST)))
        case("only an older commit was proved", "no macOS manifest", disk=move)
        case("an older commit's manifest under this one's name", "is about bbbb", lambda m: m.update(commit=OLDER))
        case("a step missing", "`swift test` of rust-and-swift is in ci.yml and not in the manifest",
             lambda m: m["steps"].pop(1) and None)
        case("a step added to ci.yml since", "`lint` of mac-prebuilds is in ci.yml and not in the manifest",
             text=WORKFLOW.replace("      - name: build\n", "      - name: lint\n        run: make lint\n      - name: build\n"))
        case("a step whose script changed since", "ran another script than ci.yml has",
             text=WORKFLOW.replace("make intel", "make intel --fast"))
        case("a step whose directory changed since", "ran another script than ci.yml has",
             text=WORKFLOW.replace("directory: swift-bridge", "directory: swift"))
        case("a red step", "`swift test` of rust-and-swift exited 65", lambda m: m["steps"][1].update(rc=65))
        case("a step that never ran", "did not run", lambda m: m["steps"][2].update(rc=None))
        case("a test step that ran no test", "exited 0 and its log counts",
             lambda m: m["steps"][0]["tests"].update(passed=0))
        case("a test step with no count", "exited 0 and its log counts", lambda m: m["steps"][0].pop("tests") and None)
        case("a changed file", f"{ARM} is not the file", disk=scribble)
        case("a missing file", f"{ARM} is in the manifest and not on disk", disk=lambda r: os.remove(artifact(r)))
        case("a file nobody listed", "is not something ci.yml uploads", disk=extra)
        case("a file the manifest leaves out", f"{ARM} is not in the manifest", lambda m: m["artifacts"].pop(0) and None)
        case("a wrong architecture", "is built for x86_64", lambda m: m["artifacts"][0].update(arch="x86_64"))
        case("a raised oldest macOS", "needs macOS 27.2", lambda m: m["artifacts"][0].update(macos="27.2"))
        case("a home directory inside", "holds the home directory", lambda m: m["artifacts"][0].update(home_paths=3))
        case("a tree that changed", "the tree changed", lambda m: m.update(clean=False))
        case("a simulator left behind", "left behind: X-1", lambda m: m.update(simulators_left=["X-1"]))
        case("a manifest that is no manifest", "cannot be read", lambda m: {"commit": HEAD})
        case("a step this cannot read", "cannot be read",
             text=WORKFLOW.replace("        run: swift test", "        shell: zsh\n        run: swift test"))
    print("=== mac-side.test:", "PASS" if ok else "FAIL", "===")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
