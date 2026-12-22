#!/usr/bin/env bash
# Regenerate the FFI bindings and rebuild the artifacts that carry them.
#
# Three steps have to happen together, and doing them one at a time by hand is
# how the bindings came to name symbols the binary did not have. This is the
# whole cycle: regenerate the Swift and Kotlin bindings, rebuild the
# xcframework, rebuild the Android .so. After it, scripts/dev/ffi-bindings-fresh.sh
# and scripts/dev/no-shipped-library-names-a-home.py are green.
#
# Run this whenever smix-ffi's exported surface changes.
#
# Usage: scripts/sdk/regenerate-bindings.sh

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

SWIFT_OUT="$ROOT/swift-bridge/Sources/SmixCoreFFIBindings/Generated"
KOTLIN_OUT="$ROOT/android-runner/sdk/src/main/kotlin/uniffi/smix"

echo "regenerate-bindings: building smix-ffi (host)"
cargo build -p smix-ffi --release

LIB="$ROOT/target/release/libsmix_ffi.dylib"
[[ -f "$LIB" ]] || { echo "regenerate-bindings: no $LIB after build" >&2; exit 1; }

STAGING="$(mktemp -d)"
trap 'rm -rf "$STAGING"' EXIT

echo "regenerate-bindings: generating Swift and Kotlin sources"
"$ROOT/scripts/sdk/generate-binding-sources.sh" "$LIB" "$STAGING"
cp "$STAGING/swift/smix.swift" "$SWIFT_OUT/smix.swift"
cp "$STAGING/kotlin/uniffi/smix/smix.kt" "$KOTLIN_OUT/smix.kt"

echo "regenerate-bindings: rebuilding the xcframework"
"$ROOT/scripts/sdk/build-xcframework.sh"

echo "regenerate-bindings: rebuilding the Android libraries"
"$ROOT/scripts/sdk/build-android-aar.sh"

echo "regenerate-bindings: done — checking"
"$ROOT/scripts/dev/ffi-bindings-fresh.sh"
python3 "$ROOT/scripts/dev/no-shipped-library-names-a-home.py"
