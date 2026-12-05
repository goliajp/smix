#!/usr/bin/env python3
"""Generate the Swift and Kotlin port declarations from the Rust wire contract."""
import argparse
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[2]
WIRE = "crates/smix-runner-wire/src/lib.rs"
DECLARATIONS = (
    ("IOS", "swift-bridge/Sources/SmixRunnerCore/RunnerPortResolver.swift",
     r"public static let defaultPort: UInt16 = ", ""),
    ("ANDROID", "android-runner/app/src/androidTest/kotlin/dev/smix/runner/RunnerTest.kt",
     r"const val PORT = ", ""),
    ("ANDROID", "android-runner/sdk/src/main/kotlin/dev/smix/sdk/Smix.kt",
     r"val defaultRunnerPort: UShort = ", "u"),
)


def generate(root, check):
    wire = (root / WIRE).read_text()
    updates = {}
    for platform, path, declaration, suffix in DECLARATIONS:
        name = f"DEFAULT_{platform}_RUNNER_PORT"
        values = re.findall(rf"^pub const {name}: u16 = (\d+);$", wire, re.M)
        if len(values) != 1 or not 0 < int(values[0]) <= 65535:
            raise ValueError(f"{WIRE}: expected one valid {name} declaration")
        target = root / path
        original = target.read_text()
        pattern = rf"^([ \t]*{re.escape(declaration)})\d+{suffix}$"
        result, count = re.subn(pattern, lambda m: m[1] + values[0] + suffix, original, flags=re.M)
        if count != 1:
            raise ValueError(f"{path}: expected one {declaration.strip()} declaration, found {count}")
        if original != result:
            updates[target] = result
    for target, result in updates.items():
        print(f"{target.relative_to(root)}: {'stale' if check else 'updated'}")
        if not check:
            target.write_text(result)
    return 1 if updates and check else 0


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="report stale declarations")
    args = parser.parse_args()
    try:
        sys.exit(generate(ROOT, args.check))
    except (ValueError, OSError) as error:
        sys.exit(str(error))
