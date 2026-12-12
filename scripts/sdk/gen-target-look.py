#!/usr/bin/env python3
"""Write the usual time to look for a target into the Swift, Kotlin and TypeScript SDKs.

The Rust table in smix-driver holds the one value. The three SDKs carry it as a
generated constant instead of asking the binding for it: the Kotlin unit tests run
on a host that cannot load the Android library, and the node addon may be absent.

    python3 scripts/sdk/gen-target-look.py           # write the three files
    python3 scripts/sdk/gen-target-look.py --check   # exit 1 naming each stale file
"""
import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TABLE = "crates/smix-driver/src"
DEFINITION = re.compile(r"pub const USUAL_MS: u64 = ([0-9_]+);")
HEADER = "// CODEGEN: scripts/sdk/gen-target-look.py — do not edit\n"

SWIFT = """
/// How long an action or an expectation looks for its target when the caller names no time.
public enum TargetLook {{
    public static let usualMs: Int64 = {ms}
    public static let usual: Duration = .milliseconds(usualMs)
}}
"""

KOTLIN = """
package dev.smix.sdk

import kotlin.time.Duration
import kotlin.time.Duration.Companion.milliseconds

/** How long an action or an expectation looks for its target when the caller names no time. */
object TargetLook {{
    const val USUAL_MS: Long = {ms}L
    val usual: Duration = USUAL_MS.milliseconds
}}
"""

TYPESCRIPT = """
/** How long an action or an expectation looks for its target when the caller names no time. */
export const TARGET_LOOK_USUAL_MS = {ms}
"""

OUTPUTS = {
    "swift-bridge/Sources/SmixSDK/TargetLook.swift": SWIFT,
    "android-runner/sdk/src/main/kotlin/dev/smix/sdk/TargetLook.kt": KOTLIN,
    "npm/smix-rn/src/targetLook.ts": TYPESCRIPT,
}


def usual_ms():
    found = [
        value
        for path in sorted((ROOT / TABLE).rglob("*.rs"))
        for value in DEFINITION.findall(path.read_text(encoding="utf-8"))
    ]
    if len(found) != 1:
        print(f"gen-target-look: expected one `pub const USUAL_MS: u64` under {TABLE}, "
              f"found {len(found)}", file=sys.stderr)
        sys.exit(2)
    return int(found[0])


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--check", action="store_true", help="report stale files, write nothing")
    check = parser.parse_args().check
    ms = usual_ms()
    stale = []
    for rel, body in OUTPUTS.items():
        path = ROOT / rel
        wanted = HEADER + body.format(ms=ms)
        if path.is_file() and path.read_text(encoding="utf-8") == wanted:
            continue
        stale.append(rel)
        if not check:
            path.write_text(wanted, encoding="utf-8")
    for rel in stale:
        print(f"gen-target-look: {rel} {'is not what the table says' if check else 'written'}")
    if check and stale:
        print("  Run scripts/sdk/gen-target-look.py and commit.")
        return 1
    print(f"gen-target-look: {len(OUTPUTS)} files hold {ms} ms")
    return 0


if __name__ == "__main__":
    sys.exit(main())
