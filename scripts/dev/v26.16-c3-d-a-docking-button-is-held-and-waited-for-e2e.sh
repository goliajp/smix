#!/usr/bin/env bash
# `stays` and `extendedWaitUntil: { shown }` tell a floating button that
# docks itself when idle from one that does not, on both platforms.
#
# Each fixture has a button that is wholly on screen after `wake` and two
# seconds later docks itself with about 40% past the right edge, staying
# visible the whole time (the Android edge screen, the iOS `-dock` screen).
# On each platform:
#   1. after wake, `stays: shown atLeast 0.9 for 1.2s` passes and
#      `extendedWaitUntil: shown below 0.7` passes within 2.5 s: the pair
#      that says "not before, but by"
#   2. after wake, `stays: shown atLeast 0.9 for 3.5s` fails, naming what
#      it read: the button docks inside that span. Without this the first
#      check could pass on a reading that never changes.
#
# Exit: 0 judged and passed, 1 judged and failed, 2 could not judge.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
source "$ROOT/scripts/lib/e2e-binary.sh"
source "$ROOT/scripts/lib/gate-port.sh"
source "$ROOT/scripts/lib/deadline.sh"
source "$ROOT/scripts/lib/e2e-devices.sh"
source "$ROOT/scripts/lib/judged-run.sh"
APK="$ROOT/test-fixtures/android-app/app/build/outputs/apk/debug/app-debug.apk"
FIXTURE="$ROOT/test-fixtures/demo-app/build/SmixFixture.app"
PROJECT="${SMIX_C3D_RUNNER_PROJECT:-$ROOT/swift-bridge/SmixRunner.xcodeproj}"
WORK="$(mktemp -d)"
PORT="" IOS_PORT=""
gate_free_port PORT
gate_free_port IOS_PORT

log()  { printf '[c3-d] %s\n' "$*" >&2; }
fail() { printf '[c3-d] FAIL: %s\n' "$*" >&2; exit 1; }
cannot_judge() { printf '[c3-d] CANNOT JUDGE: %s\n' "$*" >&2; exit 2; }

SERIAL="" UP=0 WE_BOOTED=0 UDID="" IOS_UP=0 IOS_BOOTED=0
cleanup() {
  if [ "$UP" = 1 ]; then
    "$SMIX" runner down --platform android --device "$SERIAL" --runner-port "$PORT" >/dev/null 2>&1 || true
  fi
  if [ "$WE_BOOTED" = 1 ]; then "$SMIX" sim shutdown --device "$E2E_ANDROID" >/dev/null 2>&1 || true; fi
  if [ "$IOS_UP" = 1 ]; then "$SMIX" runner down --device "$UDID" --runner-port "$IOS_PORT" >/dev/null 2>&1 || true; fi
  if [ "$IOS_BOOTED" = 1 ]; then "$SMIX" sim shutdown --device "$UDID" >/dev/null 2>&1 || true; fi
  rm -rf "${WORK:?}"
}
trap cleanup EXIT

# both checks on one platform: $1 a name, $2 the flow's head (what opens
# the screen and wakes the button), $3 the button's id, then the command
# that runs a flow file
judge() {
  local name="$1" head="$2" fab="$3"
  shift 3
  printf '%s\n- stays:\n    shown: { id: %s, atLeast: 0.9 }\n    for: 1200ms\n- extendedWaitUntil:\n    shown: { id: %s, below: 0.7 }\n    timeout: 2500\n' \
    "$head" "$fab" "$fab" > "$WORK/$name-pair.yaml"
  "$@" "$WORK/$name-pair.yaml" >"$WORK/$name-pair.log" 2>&1 \
    || fail "$name 1: the pair failed: $(grep -m1 -E 'error|FAIL' "$WORK/$name-pair.log")"
  log "$name 1: held whole for 1.2 s, then docked within 2.5 s"
  printf '%s\n- stays:\n    shown: { id: %s, atLeast: 0.9 }\n    for: 3500ms\n' "$head" "$fab" > "$WORK/$name-long.yaml"
  if "$@" "$WORK/$name-long.yaml" >"$WORK/$name-long.log" 2>&1; then
    fail "$name 2: a button that docks two seconds after wake held at least 0.9 for 3.5 s"
  fi
  grep -q "showed 0\.[0-8][0-9] of itself" "$WORK/$name-long.log" \
    || fail "$name 2: the failure does not say how much of it showed: $(grep -m1 -E 'error|FAIL' "$WORK/$name-long.log")"
  log "$name 2: refused, $(grep -o 'showed 0\.[0-9]* of itself ([^)]*), [0-9]* ms into the span' "$WORK/$name-long.log" | head -1)"
}

PLATFORMS="${SMIX_C3D_PLATFORMS:-both}"
case "$PLATFORMS" in android | ios | both) : ;; *) fail "SMIX_C3D_PLATFORMS is '$PLATFORMS' — it takes 'both', 'android' or 'ios'" ;; esac

# ---- Android ----------------------------------------------------------
if [ "$PLATFORMS" != ios ]; then
[ -f "$APK" ] || cannot_judge "no fixture apk — run: bash scripts/dev/build-android-fixture.sh"
if ! SERIAL="$("$SMIX" sim resolve --device "$E2E_ANDROID" 2>/dev/null | tail -1)" || [ -z "$SERIAL" ]; then
  WE_BOOTED=1
  with_deadline 300 "$SMIX" sim boot --device "$E2E_ANDROID" >/dev/null 2>&1 || cannot_judge "sim boot --device $E2E_ANDROID"
  SERIAL="$("$SMIX" sim resolve --device "$E2E_ANDROID" 2>/dev/null | tail -1)"
fi
case "$SERIAL" in emulator-*) : ;; *) cannot_judge "$E2E_ANDROID is '$SERIAL', not an emulator" ;; esac
with_deadline 180 "$SMIX" sim install --device "$E2E_ANDROID" "$APK" >/dev/null 2>&1 || fail "sim install"
with_deadline 300 "$SMIX" runner up --device "$E2E_ANDROID" --platform android --runner-port "$PORT" >"$WORK/up.log" 2>&1 \
  || fail "runner up: $(tail -3 "$WORK/up.log")"
UP=1
run_android() {
  with_deadline 60 "${ANDROID_HOME:-$HOME/Library/Android/sdk}/platform-tools/adb" -s "$SERIAL" shell am start -S -W -n dev.smix.fixture/.EdgeActivity >/dev/null 2>&1 \
    || cannot_judge "could not open the fixture's edge screen"
  SMIX_RUNNER_PORT="$PORT" with_deadline 120 "$SMIX_RUN" --device "$SERIAL" --platform android --no-launch "$1"
}
judge android "appId: dev.smix.fixture
---
- tapOn: { id: edge_wake }" edge_button run_android

fi
[ "$PLATFORMS" = android ] && { log "C3-D-PASS (Android only, as SMIX_C3D_PLATFORMS asked)"; exit 0; }

# ---- iOS --------------------------------------------------------------
command -v xcrun >/dev/null 2>&1 || cannot_judge "no xcrun"
[ -d "$FIXTURE" ] || cannot_judge "no iOS fixture at $FIXTURE (bash scripts/dev/build-fixture-app.sh)"
UDID="$("$SMIX" sim resolve --device "$E2E_IOS" 2>/dev/null | tr -d '[:space:]')" || true
[ -n "$UDID" ] || cannot_judge "no simulator resolves '$E2E_IOS'"
if [ "$(simulator_state "$UDID")" != Booted ]; then
  IOS_BOOTED=1
  with_deadline 300 "$SMIX" sim boot --device "$UDID" >"$WORK/ios-boot.log" 2>&1 || cannot_judge "boot: $(tail -3 "$WORK/ios-boot.log")"
fi
with_deadline 180 "$SMIX" sim install --device "$UDID" "$FIXTURE" >/dev/null 2>&1 || fail "install the iOS fixture"
SMIX_RUNNER_PORT="$IOS_PORT" with_deadline 600 "$SMIX" runner up --device "$UDID" --app jp.golia.smix.fixture --runner-port "$IOS_PORT" \
  --runner-project "$PROJECT" >"$WORK/ios-up.log" 2>&1 || fail "iOS runner up: $(tail -5 "$WORK/ios-up.log")"
IOS_UP=1
run_ios() { SMIX_RUNNER_PORT="$IOS_PORT" with_deadline 120 "$SMIX_RUN" --device "$UDID" "$1"; }
judge ios "appId: jp.golia.smix.fixture
---
- launchApp:
    arguments: [\"-dock\"]
- tapOn: { id: dock-wake }" dock-fab run_ios

if [ "$PLATFORMS" = ios ]; then
  log "C3-D-PASS (iOS only, as SMIX_C3D_PLATFORMS asked)"
else
  log "C3-D-PASS (a docking button is held and waited for on both platforms)"
fi
