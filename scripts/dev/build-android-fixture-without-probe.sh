#!/usr/bin/env bash
# Build the Android fixture app without the probe and print the APK path.
#
# The probe is a debug dependency, so this is the release build, signed with
# the key the debug build is signed with: either installs over the other. The
# APK is made of the sources that are here, every time; gradle skips what has
# not changed.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
TREE="$ROOT/test-fixtures/android-app"
OUT="$TREE/app/build/outputs/apk"
SDK="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
KEY="$HOME/.android/debug.keystore"
PROBE='dev/smix/probe/'

fail() { printf 'build-android-fixture-without-probe: %s\n' "$*" >&2; exit 1; }

[ -f "$TREE/settings.gradle.kts" ] || fail "no fixture project at $TREE"
[ -f "$KEY" ] || fail "no debug key at $KEY: build the fixture once first (bash scripts/dev/build-android-fixture.sh)"
SIGNER="$(find "$SDK/build-tools" -maxdepth 2 -name apksigner | sort -V | tail -1)"
[ -n "$SIGNER" ] || fail "no apksigner under $SDK/build-tools"

( cd "$TREE" && ./gradlew :app:assembleDebug :app:assembleRelease --console=plain ) >/dev/null \
  || fail "gradle failed, run it there to see why: (cd $TREE && ./gradlew :app:assembleDebug :app:assembleRelease)"
[ -f "$OUT/release/app-release-unsigned.apk" ] || fail "gradle reported success and produced no APK in $OUT/release"

"$SIGNER" sign --ks "$KEY" --ks-pass pass:android \
  --out "$OUT/release/app-without-probe.apk" "$OUT/release/app-release-unsigned.apk" \
  || fail "apksigner could not sign $OUT/release/app-release-unsigned.apk"

# the debug build is read the same way: the probe unseen there would make its
# absence here say nothing
probe_lines() { unzip -p "$1" 'classes*.dex' | LC_ALL=C grep -a -c "$PROBE" || true; }
[ "$(probe_lines "$OUT/debug/app-debug.apk")" != 0 ] || fail "$PROBE is not seen in the debug build, which carries it"
[ "$(probe_lines "$OUT/release/app-without-probe.apk")" = 0 ] || fail "the release build carries $PROBE"

printf '%s\n' "$OUT/release/app-without-probe.apk"
