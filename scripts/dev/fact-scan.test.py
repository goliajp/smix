#!/usr/bin/env python3
"""Does fact-scan's documented-constants check judge, rather than raise?

Each case copies fact-scan.py into a throwaway tree with a guide page and
the pinned source, imports the copy so its ROOT is that tree, and asks the
constants check alone: the rest of fact-scan reads files a minimal tree
does not have.
"""

import importlib.util
import os
import shutil
import sys
import tempfile
import traceback
from unittest.mock import patch

# everything this script makes goes under one directory, removed when it ends
SCRATCH = tempfile.TemporaryDirectory(prefix="smix-fact-scan-test-")

HERE = os.path.dirname(os.path.abspath(__file__))
GATE = os.path.join(HERE, "fact-scan.py")


def pinned_file():
    """The file fact-scan pins `runner up`'s wait to, read from fact-scan itself."""
    spec = importlib.util.spec_from_file_location("fact_scan_here", GATE)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    files = [p[2] for p in mod.PINS if "UP_TIMEOUT_SECS" in p[3]]
    if len(files) != 1:
        raise SystemExit(f"fact-scan has {len(files)} pins on UP_TIMEOUT_SECS, this test expects one")
    return files[0]


RUNTIME = pinned_file()
DOC = "docs/ai-guide/07-errors.md"
CLAIM = "- `runner up` waits for the runner (default 300 s); a cold rebuild may need longer\n"


def load(files):
    d = tempfile.mkdtemp(dir=SCRATCH.name)
    for rel, body in files.items():
        p = os.path.join(d, rel)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "w", encoding="utf-8") as f:
            f.write(body)
    copy = os.path.join(d, "scripts", "dev", "fact-scan.py")
    os.makedirs(os.path.dirname(copy))
    shutil.copy(GATE, copy)
    dependencies = {}
    for name in ("_rust_production", "_fact_sources"):
        local = shutil.copy(os.path.join(HERE, name + ".py"), os.path.dirname(copy))
        spec = importlib.util.spec_from_file_location(name, local)
        helper = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(helper)
        dependencies[name] = helper
    with patch.dict(sys.modules, dependencies):
        spec = importlib.util.spec_from_file_location("fact_scan_copy", copy)
        mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(mod)
    return mod, sorted(files)


def runtime_pin(mod):
    pins = [p for p in mod.PINS if p[2] == RUNTIME]
    if len(pins) != 1:
        raise SystemExit(f"fact-scan has {len(pins)} pins on {RUNTIME}, this test expects one")
    return pins[0]


def case(name, files, pins_of, must_say):
    mod, tracked = load(files)
    failures = []
    if not hasattr(mod, "check_constants"):
        print(f"  FAIL {name}: fact-scan has no check_constants(tracked, failures, pins)")
        return False
    try:
        mod.check_constants(tracked, failures, pins_of(mod))
    except Exception:
        print(f"  FAIL {name}: red by raising, not by judging\n{traceback.format_exc()}")
        return False
    said = "\n".join(failures)
    if must_say is None:
        if failures:
            print(f"  FAIL {name}: red on a tree that is correct\n{said}")
            return False
    elif not all(s in said for s in must_say):
        print(f"  FAIL {name}: does not say {must_say!r}\n{said}")
        return False
    print(f"  ok   {name}")
    return True


def tool_case(name, claimed, want_agree):
    """smix-mcp's tools are counted in every file of its src, not in main.rs alone."""
    mod, _ = load({"crates/smix-mcp/src/main.rs": "#[tool(description = \"a\")]\n",
                   "crates/smix-mcp/src/device_tools.rs": "#[tool(description = \"b\")]\n#[tool(description = \"c\")]\n",
                   "crates/smix-mcp/README.md": f"The server offers {claimed} tools.\n"})
    claims = [int(m.group(1)) for m in mod.TOOL_COUNT_CLAIM.finditer(mod.read("crates/smix-mcp/README.md"))]
    agree = claims == [mod.mcp_tool_count()]
    if agree != want_agree:
        print(f"  FAIL {name}: README claims {claims}, fact-scan counts {mod.mcp_tool_count()}")
        return False
    print(f"  ok   {name}")
    return True


def apart_cases():
    wire = "docs/ai-guide/wire-format.md"
    cli = "docs/ai-guide/05-cli.md"
    actions = "docs/ai-guide/04-actions.md"
    parity = "docs/ai-guide/verb-parity.md"
    read = "crates/smix-runner-client/src/route_limits.rs"
    android = "android-runner/app/src/androidTest/kotlin/dev/smix/runner/TapRoutes.kt"
    swift = "swift-bridge/Sources/SmixRunnerCore/TouchTimeline.swift"
    page = "docs/ai-guide/cli-reference.md"
    settle = "crates/smix-driver/src/settle.rs"
    files = {
        wire: "The field read what was asked at two reads in a row, 100 ms apart.\n",
        cli: "The runner verifies the result when two consecutive\nreads 100 ms apart agree.\n",
        actions: ("- Two touches, 80ms apart on iOS, ~150ms on Android.\n"
                  "- Startup can take ~270ms on Android.\n"
                  "- Two reads 100 ms apart on iOS, ~100ms on Android.\n"),
        parity: "| iOS sends both touches 80 ms apart; Android two clicks 150 ms apart |\n",
        read: "pub const TYPED_READ_REST_MS: u64 = 100;\n",
        android: "Thread.sleep(150)\nval second = input.press(px, py)\n",
        swift: "let defaultIntervalMs: Int = 80\n",
        page: "| `--settle-frames` | Readings in a row (100 ms apart) |\n",
        settle: "pub const POLL: Duration = Duration::from_millis(100);\n",
    }

    def pins(mod):
        return [pin for pin in mod.PINS if pin[:2] == ("apart", "ms")]

    ok = case("the two tap intervals and the field reads use their own source",
              files, pins, None)
    ok &= case("wire and CLI read claims cannot borrow the tap interval",
               files | {wire: files[wire].replace("100", "150"),
                        cli: files[cli].replace("100", "150")}, pins,
               [f"{wire}:1: states `apart 150 ms`, {read} says ['100']",
                f"{cli}:2: states `apart 150 ms`, {read} says ['100']"])
    ok &= case("settle readings follow the settle interval",
               files | {page: files[page].replace("100", "150")}, pins,
               [f"{page}:1: states `apart 150 ms`, {settle} says ['100']"])
    ok &= case("tap intervals cannot borrow another platform's delay",
               files | {parity: "| iOS two touches 150 ms apart; Android two clicks 80 ms apart |\n",
                        actions: files[actions].replace("80ms", "150ms")}, pins,
               [f"{parity}:1: states `apart 150 ms`, {swift} says ['80']",
                f"{parity}:1: states `apart 80 ms`, {android} says ['150']",
                f"{actions}:1: states `apart 150 ms`, {swift} says ['80']"])
    ok &= case("an abbreviated second tap interval is still checked",
               files | {actions: files[actions].replace("~150ms", "~80ms")}, pins,
               [f"{actions}:1: states `apart 80 ms`, {android} says ['150']"])
    return ok


def main():
    ok = True
    good_src = 'pub const IOS_UP_TIMEOUT_SECS: u64 = 300;\n'
    ok &= case("the claim and the literal agree",
               {DOC: CLAIM, RUNTIME: good_src},
               lambda m: [runtime_pin(m)], None)
    ok &= case("the pinned source file is gone",
               {DOC: CLAIM},
               lambda m: [runtime_pin(m)],
               [f"{DOC}:1", "default 300 s", f"pinned to {RUNTIME}, no such file"])
    other = ("first", "nodes", "swift-bridge/Sources/SmixSDK/App.swift", r"prefix\((\d+)\)")
    ok &= case("a pin no claim uses",
               {DOC: CLAIM, RUNTIME: good_src},
               lambda m: [runtime_pin(m), other],
               ["pin first nodes", "swift-bridge/Sources/SmixSDK/App.swift", "pins nothing"])
    moved = ('pub const IOS_UP_TIMEOUT_SECS: u64 = 400;\n'
             "fn elsewhere() -> u64 { 300 }\n")
    ok &= case("the pinned literal changed and another 300 is left in the file",
               {DOC: CLAIM, RUNTIME: moved},
               lambda m: [runtime_pin(m)],
               [f"{DOC}:1", "default 300 s", "400"])
    ok &= apart_cases()
    ok &= tool_case("tools split across the server's files, counted whole", 3, True)
    ok &= tool_case("a claim that counts only main.rs", 1, False)
    print("=== fact-scan.test:", "PASS" if ok else "FAIL", "===")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
