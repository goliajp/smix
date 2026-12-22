"""A small workflow and a manifest that proves its macOS side, for tests."""

import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import mac_side_manifest as mm  # noqa: E402

WORKFLOW = """jobs:
  rust-and-swift:
    runs-on: macos-15
    steps:
      - uses: actions/checkout@v4
      - name: cargo test
        run: cargo test --workspace
      - name: swift test
        working-directory: swift-bridge
        run: swift test
  mac-prebuilds:
    runs-on: macos-15
    steps:
      - name: build
        run: |
          make arm
          make intel
      - uses: actions/upload-artifact@v4
        with:
          name: smix-cli-aarch64-apple-darwin
          path: |
            out/arm/smix
            out/arm/smix-mcp
      - uses: actions/upload-artifact@v4
        with:
          name: smix-node-x86_64-apple-darwin
          path: out/smix-node.darwin-x64.node
  build:
    runs-on: ubuntu-latest
    steps:
      - run: make
"""


def prove(root: str, commit: str, text: str = WORKFLOW) -> dict:
    """Write a whole manifest for `commit` under `root` and return it."""
    here = mm.directory(root, commit)
    files = []
    for f in mm.expected_files(text):
        path = os.path.join(here, "artifacts", f)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8") as fh:
            fh.write(f"built {f}")
        intel = "x86_64" in f
        files.append({"file": f, "sha256": mm.sha256(path), "arch": "x86_64" if intel else "arm64",
                      "macos": "10.12" if intel else "11.0", "home_paths": 0})
    steps = [{"job": p["job"], "name": p["name"], "sum": p["sum"], "rc": 0, "seconds": 1}
             for p in mm.plan(text)]
    for s in steps:
        if s["name"] == mm.TESTS:
            s["tests"] = {"passed": 9, "failed": 0, "ignored": 1, "binaries": 2}
    manifest = {"commit": commit, "clean": True, "simulators_left": [], "steps": steps, "artifacts": files}
    write(root, commit, manifest)
    return manifest


def write(root: str, commit: str, manifest: dict) -> None:
    os.makedirs(mm.directory(root, commit), exist_ok=True)
    with open(os.path.join(mm.directory(root, commit), mm.MANIFEST), "w", encoding="utf-8") as fh:
        json.dump(manifest, fh)
