#!/usr/bin/env bash
# An app's data goes when smix is asked to take it: with the app on
# `sim uninstall`, without it on `sim clear-data`.
#
#   1. simulator, uninstall: a defaults key the fixture's domain held is
#      gone afterwards, and the app installed again finds nothing of what
#      it wrote before
#   2. simulator, clear-data of an app that never wrote a preference passes
#      (iOS 26 and 27 word that answer differently); then, with the app
#      running, the app's next start finds nothing of what it wrote, a file
#      in Documents is gone, the app is still installed and no longer running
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

# in_time SECS WHAT cmd...: a command that did not answer is no word on smix
in_time() {
  local secs="$1" what="$2" rc=0
  shift 2
  with_deadline "$secs" "$@" >"$WORK_OUT" 2>&1 || rc=$?
  [ "$rc" != "$DEADLINE_STATUS" ] || cannot_judge "$what did not end in $secs s"
  [ "$rc" = 0 ] || fail "$what: $(cat "$WORK_OUT")"
}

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
# starts the fixture anew, has it write $1 as its preference, and prints what
# it found there before: `nothing`, a value, or `unseen` when it never said.
# The app is asked and not `defaults`: under the bundle's name defaults finds
# none of an installed app's preferences, whatever the app still reads.
found_by_the_app() {
  local data end=$((SECONDS + 30))
  with_deadline 60 "$SMIX" sim terminate --device "$UDID" --app "$BUNDLE" >/dev/null 2>&1 || true
  with_deadline 60 "$SMIX" sim launch --device "$UDID" --app "$BUNDLE" -- -write-pref -pref-value "$1" >/dev/null 2>&1 \
    || { echo unseen; return; }
  data="$(xcrun simctl get_app_container "$UDID" "$BUNDLE" data)" || { echo unseen; return; }
  while [ "$SECONDS" -lt "$end" ]; do
    if [ "$(plutil -extract readBack raw "$data/Documents/pref-seen.json" 2>/dev/null)" = "$1" ]; then
      plutil -extract before raw "$data/Documents/pref-seen.json" 2>/dev/null \
        || plutil -extract secondBefore raw "$data/Documents/pref-seen.json" 2>/dev/null || echo nothing
      return
    fi
    sleep 0.2
  done
  echo unseen
}
# $1 is the step, $2 the value the app wrote last: with nothing taken away it
# is found again, or the app finding nothing later would say nothing
app_finds_its_own() {
  local got
  got="$(found_by_the_app "$2-again")"
  [ "$got" = "$2" ] || cannot_judge "$1: nothing was taken away, and the app found '$got' and not '$2'"
}
app_finds_nothing() {
  local got
  got="$(found_by_the_app "$2")"
  case "$got" in
    nothing) : ;;
    unseen) cannot_judge "$1: the app never said what it found" ;;
    *) fail "$1: the app still found its old preference: $got" ;;
  esac
}
running() {
  local list
  list="$(xcrun simctl spawn "$UDID" launchctl list)" || cannot_judge "launchctl list was not read"
  grep -q "^[0-9][0-9]*[[:space:]].*UIKitApplication:$BUNDLE\[" <<<"$list"
}

if [ "$ONLY" != ios ]; then
# 3. on an emulator, clear-data is pm clear and keeps the app
if ! SERIAL="$("$SMIX" sim resolve --device "$E2E_ANDROID" 2>/dev/null | tail -1)" || [ -z "$SERIAL" ]; then
  WE_BOOTED_EMU=1
  with_deadline 2000 "$SMIX" sim boot --device "$E2E_ANDROID" --wait-ms 1800000 >/dev/null 2>&1 || cannot_judge "sim boot --device $E2E_ANDROID"
  SERIAL="$("$SMIX" sim resolve --device "$E2E_ANDROID" 2>/dev/null | tail -1)"
fi
case "$SERIAL" in emulator-*) : ;; *) cannot_judge "$E2E_ANDROID is '$SERIAL', not an emulator" ;; esac
in_time 180 "3: sim install" "$SMIX" sim install --device "$SERIAL" "$APK"
"$ADB" -s "$SERIAL" shell "run-as $PKG sh -c 'mkdir -p shared_prefs && echo x > shared_prefs/smix-e2e.xml'"
"$ADB" -s "$SERIAL" shell "run-as $PKG ls shared_prefs/smix-e2e.xml" >/dev/null 2>&1 \
  || cannot_judge "3: the prefs file written is not there"
in_time 60 "3: sim clear-data" "$SMIX" sim clear-data --device "$SERIAL" --app "$PKG"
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
in_time 120 "1: sim install" "$SMIX" sim install --device "$UDID" "$APP"
xcrun simctl spawn "$UDID" defaults write "$BUNDLE" "$KEY" r20
[ "$(read_key)" = r20 ] || cannot_judge "1: the key written does not read back: $(read_key)"
found_by_the_app r20 >/dev/null
app_finds_its_own 1 r20
in_time 60 "1: sim uninstall" "$SMIX" sim uninstall --device "$UDID" --app "$BUNDLE"
GOT="$(read_key)"
[ "$GOT" = absent ] || fail "1: after uninstall the domain still answers $KEY=$GOT"
in_time 120 "1: sim install again" "$SMIX" sim install --device "$UDID" "$APP"
app_finds_nothing 1 r20-new
in_time 60 "1: the second sim uninstall" "$SMIX" sim uninstall --device "$UDID" --app "$BUNDLE"
log "1: uninstall took the defaults domain with the app"

# 2. clear-data empties the data of a running app and keeps the app
in_time 120 "2: sim install" "$SMIX" sim install --device "$UDID" "$APP"
# an app that never wrote a preference has none, which is the state asked for
in_time 60 "2: sim clear-data of an app with no preferences" "$SMIX" sim clear-data --device "$UDID" --app "$BUNDLE"
found_by_the_app r21 >/dev/null
app_finds_its_own 2 r21
DATA="$(xcrun simctl get_app_container "$UDID" "$BUNDLE" data)"
mkdir -p "$DATA/Documents"
echo kept >"$DATA/Documents/smix-e2e.txt"
running || cannot_judge "2: the fixture is not listed as running after launch"
in_time 60 "2: sim clear-data" "$SMIX" sim clear-data --device "$UDID" --app "$BUNDLE"
[ ! -e "$DATA/Documents/smix-e2e.txt" ] || fail "2: Documents/smix-e2e.txt is still there"
xcrun simctl get_app_container "$UDID" "$BUNDLE" app >/dev/null 2>&1 || fail "2: the app is no longer installed"
if running; then fail "2: the fixture is still running"; fi
app_finds_nothing 2 r21-new
log "2: clear-data emptied a running app's preferences and files, and left it installed"

fi
log "PASS"
