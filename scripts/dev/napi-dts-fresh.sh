#!/usr/bin/env bash
# Check that the napi loader on disk is what NAPI-RS generates today.
#
# `crates/smix-node/index.d.ts` and `index.js` are generated from the
# crate's `#[napi]` annotations and are NOT in git (see the crate's
# .gitignore) — they are build output, produced at ship time and left
# lying around between ships, where they drift from the crate. Before
# 6.0.0, `swipeAtCoord` reached the Rust bindings but not `index.d.ts`,
# and only the dry-run caught it.
#
# This said "checked-in" for two releases and nothing is checked in.
# That wrong word cost a diagnosis: at 6.4.0 the gate reported 104
# differing lines, a hand-run of `napi build` made it clean, and the
# episode was written off as unexplained. The 104 lines were the version
# string, which the loader embeds in 52 places — so this goes red after
# every version bump until the loader is rebuilt, and the release
# procedure did not list rebuilding it.
#
# This regenerates the loader and diffs. A difference means the loader and
# the crate have parted ways — the exact shape of that swipeAtCoord drift.
#
# Failing beats not knowing: if any step cannot run, this exits non-zero
# and says which. A check that generates nothing has no diff to report,
# and reporting "no diff" for that reason is how a gate certifies air.
#
# Usage:
#   scripts/dev/napi-dts-fresh.sh [--verbose] [--test-operations]

set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
VERBOSE=0
TEST_OPERATIONS=0
for flag in "$@"; do
  case "$flag" in
    --verbose) VERBOSE=1 ;;
    --test-operations) TEST_OPERATIONS=1 ;;
    *) echo "napi-dts-fresh: unknown argument $flag" >&2; exit 2 ;;
  esac
done

NODE_DIR="$ROOT/crates/smix-node"
DTS_CHECKED="$NODE_DIR/index.d.ts"
JS_CHECKED="$NODE_DIR/index.js"

fail() {
  echo "napi-dts-fresh: $1" >&2
  exit 1
}

command -v bunx >/dev/null 2>&1 || fail "no bunx — @napi-rs/cli is a smix-node devDependency"
[[ -f "$DTS_CHECKED" ]] || fail "no committed index.d.ts at $DTS_CHECKED"
[[ -f "$JS_CHECKED" ]]  || fail "no committed index.js at $JS_CHECKED"

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

# Regenerate the loader into a scratch dir. Debug build: the .d.ts is a
# pure type projection and the .js loader is mode-independent, so this is
# byte-identical to the committed (release-built) pair while compiling far
# faster. --platform matches the committed .js binding format.
if (( VERBOSE )); then
  ( cd "$NODE_DIR" && bunx napi build --platform -o "$TMP" ) || fail "napi build failed"
else
  ( cd "$NODE_DIR" && bunx napi build --platform -o "$TMP" ) >/dev/null 2>&1 || fail "napi build failed (run with --verbose)"
fi

[[ -s "$TMP/index.d.ts" ]] || fail "napi build wrote no index.d.ts — nothing to diff"
[[ -s "$TMP/index.js" ]]   || fail "napi build wrote no index.js — nothing to diff"

status=0
for f in index.d.ts index.js; do
  if ! diff -q "$NODE_DIR/$f" "$TMP/$f" >/dev/null 2>&1; then
    n="$(diff "$NODE_DIR/$f" "$TMP/$f" 2>/dev/null | grep -c '^[<>]')"
    echo "napi-dts-fresh: $f differs from what napi generates ($n lines) — regenerate: (cd crates/smix-node && napi build --platform --release)" >&2
    (( VERBOSE )) && diff "$NODE_DIR/$f" "$TMP/$f" >&2
    status=1
  fi
done

if (( status == 0 )); then
  echo "napi-dts-fresh: clean — index.d.ts and index.js are what napi generates"
fi
if (( status == 0 && TEST_OPERATIONS )); then
  mkdir "$TMP/__test__" || exit 1
  cp "$NODE_DIR"/__test__/{resolve,act,load,port,sense,session,failure}.test.mjs "$TMP/__test__/" || exit 1
  node --test "$TMP"/__test__/*.test.mjs || exit 1
fi
exit "$status"
