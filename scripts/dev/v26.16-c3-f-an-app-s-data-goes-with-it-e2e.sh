#!/usr/bin/env bash
# An app's data goes when smix is asked to take it: with the app on
# `sim uninstall`, without it on `sim clear-data`.
#
#   1. simulator, uninstall: a defaults key the fixture's domain held is
#      gone afterwards. simctl alone leaves it in the simulator's cfprefsd,
#      and the next install of the bundle starts from it
#   2. simulator, clear-data of an app that has no defaults domain passes
#      (iOS 26 and 27 word that answer differently); then, with the app
#      running, the defaults key and a file in Documents are gone, the app
#      is still installed and no longer running
#   3. emulator, clear-data: a shared_prefs file is gone and the app is
#      still installed
#
# The emulator half runs first and its device is shut down (if this
# booted it) before the simulator starts, so the two never need room at
# the same time. Each boot waits up to 30 minutes for the machine's
# device budget, which other people's devices share.
#
# Exit: 0 judged and passed, 1 judged and failed, 2 could not judge.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
source "$ROOT/scripts/lib/e2e-binary.sh"
source "$ROOT/scripts/lib/deadline.sh"
source "$ROOT/scripts/lib/e2e-devices.sh"
APP="$ROOT/test-fixtures/demo-app/build/SmixFixture.app"
BUNDLE=jp.golia.smix.fixture
APK="$ROOT/test-fixtures/android-app/app/build/outputs/apk/debug/app-debug.apk"
PKG=dev.smix.fixture
ADB="${ANDROID_HOME:-$HOME/Library/Android/sdk}/platform-tools/adb"
KEY=smix.e2e.round
# `ios` or `android` runs one half; unset runs both
ONLY="${SMIX_C3F_ONLY:-}"
WORK="$(mktemp -d)"
WORK_OUT="$WORK/out"

log()  { printf '[c3-f] %s\n' "$*" >&2; }
fail() { printf '[c3-f] FAIL: %s\n' "$*" >&2; exit 1; }
cannot_judge() { printf '[c3-f] CANNOT JUDGE: %s\n' "$*" >&2; exit 2; }
case "$ONLY" in ""|ios|android) : ;; *) cannot_judge "SMIX_C3F_ONLY is ios or android, not $ONLY" ;; esac

UDID="" WE_BOOTED_SIM=0 SERIAL="" WE_BOOTED_EMU=0
cleanup() {
  if [ -n "$UDID" ]; then xcrun simctl uninstall "$UDID" "$BUNDLE" >/dev/null 2>&1 || true; fi
  if [ "$WE_BOOTED_SIM" = 1 ]; then "$SMIX" sim shutdown --device "$E2E_IOS" >/dev/null 2>&1 || true; fi
  if [ -n "$SERIAL" ]; then "$ADB" -s "$SERIAL" uninstall "$PKG" >/dev/null 2>&1 || true; fi
  if [ "$WE_BOOTED_EMU" = 1 ]; then "$SMIX" sim shutdown --device "$E2E_ANDROID" >/dev/null 2>&1 || true; fi
  rm -rf "${WORK:?}"
}
trap cleanup EXIT

[ -d "$APP" ] || cannot_judge "no fixture app — run: bash scripts/dev/build-fixture-app.sh"
[ -f "$APK" ] || cannot_judge "no fixture apk — run: bash scripts/dev/build-android-fixture.sh"

# prints the key's value, or `absent` when defaults says the key or the
# domain is not there; anything else is an error of the read itself
read_key() {
  local out
  if out="$(xcrun simctl spawn "$UDID" defaults read "$BUNDLE" "$KEY" 2>&1)"; then
    printf '%s\n' "$out"
  elif printf '%s' "$out" | grep -qE "does not exist|Could not find key|Domain .* not found"; then
    echo absent
  else
    printf 'unreadable: %s\n' "$out"
  fi
}
running() { xcrun simctl spawn "$UDID" launchctl list | grep -q "^[0-9][0-9]*[[:space:]].*UIKitApplication:$BUNDLE\["; }

if [ "$ONLY" != ios ]; then
# 3. on an emulator, clear-data is pm clear and keeps the app
if ! SERIAL="$("$SMIX" sim resolve --device "$E2E_ANDROID" 2>/dev/null | tail -1)" || [ -z "$SERIAL" ]; then
  WE_BOOTED_EMU=1
  with_deadline 2000 "$SMIX" sim boot --device "$E2E_ANDROID" --wait-ms 1800000 >/dev/null 2>&1 || cannot_judge "sim boot --device $E2E_ANDROID"
  SERIAL="$("$SMIX" sim resolve --device "$E2E_ANDROID" 2>/dev/null | tail -1)"
fi
case "$SERIAL" in emulator-*) : ;; *) cannot_judge "$E2E_ANDROID is '$SERIAL', not an emulator" ;; esac
with_deadline 180 "$SMIX" sim install --device "$SERIAL" "$APK" >/dev/null 2>&1 || fail "3: sim install"
"$ADB" -s "$SERIAL" shell "run-as $PKG sh -c 'mkdir -p shared_prefs && echo x > shared_prefs/smix-e2e.xml'"
"$ADB" -s "$SERIAL" shell "run-as $PKG ls shared_prefs/smix-e2e.xml" >/dev/null 2>&1 \
  || cannot_judge "3: the prefs file written is not there"
with_deadline 60 "$SMIX" sim clear-data --device "$SERIAL" --app "$PKG" >"$WORK_OUT" 2>&1 \
  || fail "3: sim clear-data: $(cat "$WORK_OUT")"
if "$ADB" -s "$SERIAL" shell "run-as $PKG ls shared_prefs/smix-e2e.xml" >/dev/null 2>&1; then
  fail "3: shared_prefs/smix-e2e.xml is still there"
fi
"$ADB" -s "$SERIAL" shell pm path "$PKG" | grep -q '^package:' || fail "3: the app is no longer installed"
log "3: clear-data emptied the emulator app's data and left it installed"

"$ADB" -s "$SERIAL" uninstall "$PKG" >/dev/null 2>&1 || true
SERIAL=""
if [ "$WE_BOOTED_EMU" = 1 ]; then "$SMIX" sim shutdown --device "$E2E_ANDROID" >/dev/null 2>&1 || true; WE_BOOTED_EMU=0; fi

fi

if [ "$ONLY" != android ]; then
UDID="$("$SMIX" sim resolve --device "$E2E_IOS" 2>/dev/null | tail -1)" || cannot_judge "no simulator $E2E_IOS"
if [ "$(simulator_state "$UDID")" != Booted ]; then
  WE_BOOTED_SIM=1
  with_deadline 2000 "$SMIX" sim boot --device "$E2E_IOS" --wait-ms 1800000 >/dev/null 2>&1 || cannot_judge "sim boot --device $E2E_IOS"
fi

# 1. uninstall takes the domain with the app
with_deadline 120 "$SMIX" sim install --device "$UDID" "$APP" >/dev/null || fail "1: sim install"
xcrun simctl spawn "$UDID" defaults write "$BUNDLE" "$KEY" r20
[ "$(read_key)" = r20 ] || cannot_judge "1: the key written does not read back: $(read_key)"
with_deadline 60 "$SMIX" sim uninstall --device "$UDID" --app "$BUNDLE" >/dev/null || fail "1: sim uninstall"
GOT="$(read_key)"
[ "$GOT" = absent ] || fail "1: after uninstall the domain still answers $KEY=$GOT"
log "1: uninstall took the defaults domain with the app"

# 2. clear-data empties the data of a running app and keeps the app
with_deadline 120 "$SMIX" sim install --device "$UDID" "$APP" >/dev/null || fail "2: sim install"
# an app that never wrote a preference has no domain, which is the state asked for
[ "$(read_key)" = absent ] || cannot_judge "2: a fresh install already answers $KEY=$(read_key)"
with_deadline 60 "$SMIX" sim clear-data --device "$UDID" --app "$BUNDLE" >"$WORK_OUT" 2>&1 \
  || fail "2: sim clear-data of an app with no preferences: $(cat "$WORK_OUT")"
DATA="$(xcrun simctl get_app_container "$UDID" "$BUNDLE" data)"
mkdir -p "$DATA/Documents"
echo kept >"$DATA/Documents/smix-e2e.txt"
xcrun simctl spawn "$UDID" defaults write "$BUNDLE" "$KEY" r21
with_deadline 60 "$SMIX" sim launch --device "$UDID" --app "$BUNDLE" >/dev/null || fail "2: sim launch"
running || cannot_judge "2: the fixture is not listed as running after launch"
with_deadline 60 "$SMIX" sim clear-data --device "$UDID" --app "$BUNDLE" >"$WORK_OUT" 2>&1 \
  || fail "2: sim clear-data: $(cat "$WORK_OUT")"
GOT="$(read_key)"
[ "$GOT" = absent ] || fail "2: after clear-data the domain still answers $KEY=$GOT"
[ ! -e "$DATA/Documents/smix-e2e.txt" ] || fail "2: Documents/smix-e2e.txt is still there"
xcrun simctl get_app_container "$UDID" "$BUNDLE" app >/dev/null 2>&1 || fail "2: the app is no longer installed"
if running; then fail "2: the fixture is still running"; fi
log "2: clear-data emptied a running app's defaults and files, and left it installed"

fi
log "PASS"
