#!/usr/bin/env bash
# Generate both SDK language bindings from the same host library.
set -euo pipefail
if [[ $# -ne 2 || ! -s "$1" ]]; then
  echo "usage: generate-binding-sources.sh HOST_LIBRARY OUTPUT_DIRECTORY" >&2
  exit 2
fi
lib="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
mkdir -p "$2"
out="$(cd "$2" && pwd)"
cd "$(dirname "$0")/../.."
stage="$(mktemp -d "$out/.bindgen.XXXXXX")"
trap 'rm -rf "${stage:?}"' EXIT
cargo run -q -p smix-ffi --features bindgen-cli --bin smix-bindgen-swift -- \
  --swift-sources "$lib" "$stage/swift"

# Library mode needs the basename the Android runtime loads.
mkdir -p "$stage/lib"
android_lib="$stage/lib/libuniffi_smix.${lib##*.}"
cp "$lib" "$android_lib"
cargo run -q -p smix-ffi --features bindgen-cli --bin smix-bindgen -- \
  generate --library "$android_lib" --language kotlin --no-format --out-dir "$stage/kotlin"

for rel in swift/smix.swift kotlin/uniffi/smix/smix.kt; do
  if [[ ! -s "$stage/$rel" ]]; then
    echo "generate-binding-sources: generator did not produce $rel" >&2
    exit 1
  fi
done
for rel in swift/smix.swift kotlin/uniffi/smix/smix.kt; do
  mkdir -p "$out/$(dirname "$rel")"
  { echo '// CODEGEN: uniffi'; cat "$stage/$rel"; } > "$stage/marked"
  mv "$stage/marked" "$out/$rel"
done
