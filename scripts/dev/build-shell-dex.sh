#!/usr/bin/env bash
# Build crates/smix-adb/shell/smix-shell.dex from SmixShell.java and record
# the source's digest beside it, which the shell-dex gate compares.
set -euo pipefail
ROOT="$(git rev-parse --show-toplevel)"
DIR="$ROOT/crates/smix-adb/shell"
SDK="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Library/Android/sdk}}"
D8="$(ls -d "$SDK"/build-tools/*/d8 | sort -V | tail -1)"
[ -x "$D8" ] || { echo "build-shell-dex: no d8 under $SDK/build-tools" >&2; exit 1; }
WORK="$(mktemp -d)"
trap 'rm -rf "${WORK:?}"' EXIT
javac --release 11 -d "$WORK/classes" "$DIR/SmixShell.java"
"$D8" --min-api 26 --release --output "$WORK" "$WORK/classes/SmixShell.class"
cp "$WORK/classes.dex" "$DIR/smix-shell.dex"
python3 "$ROOT/scripts/dev/the-shell-dex-is-built-from-its-source.py" --write
