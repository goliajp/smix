#!/usr/bin/env bash
# The flow step `setOrientation` turns an emulator's activity that follows
# the gravity sensor and ignores the user's rotation: the Android fixture's
# `SensorActivity` (`sensorLandscape`), which says which rotation it is on.
# `smix sim orientation` laid the sensor before; the flow step did not, and
# failed on this activity with `rotation_did_not_take`.
#
#   1. LANDSCAPE_RIGHT: the activity reads rotation 3
#   2. LANDSCAPE_LEFT: it reads rotation 1, a turn the sensor alone makes
#      happen for this activity
#
# The emulator is turned back to portrait (display and sensor) afterwards.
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
ADB="${ANDROID_HOME:-$HOME/Library/Android/sdk}/platform-tools/adb"
WORK="$(mktemp -d)"
PORT=""
gate_free_port PORT

log()  { printf '[c3-i] %s\n' "$*" >&2; }
fail() { printf '[c3-i] FAIL: %s\n' "$*" >&2; exit 1; }
cannot_judge() { printf '[c3-i] CANNOT JUDGE: %s\n' "$*" >&2; exit 2; }

SERIAL="" UP=0 WE_BOOTED=0 TURNED=0
cleanup() {
  if [ "$TURNED" = 1 ]; then
    SMIX_RUNNER_PORT="$PORT" "$SMIX" sim orientation --device "$SERIAL" portrait --runner-port "$PORT" >/dev/null 2>&1 || true
  fi
  if [ "$UP" = 1 ]; then
    "$SMIX" runner down --platform android --device "$SERIAL" --runner-port "$PORT" >/dev/null 2>&1 || true
  fi
  if [ "$WE_BOOTED" = 1 ]; then "$SMIX" sim shutdown --device "$E2E_ANDROID" >/dev/null 2>&1 || true; fi
  rm -rf "${WORK:?}"
}
trap cleanup EXIT

[ -f "$APK" ] || cannot_judge "no fixture apk — run: bash scripts/dev/build-android-fixture.sh"
if ! SERIAL="$("$SMIX" sim resolve --device "$E2E_ANDROID" 2>/dev/null | tail -1)" || [ -z "$SERIAL" ]; then
  WE_BOOTED=1
  with_deadline 2000 "$SMIX" sim boot --device "$E2E_ANDROID" --wait-ms 1800000 >/dev/null 2>&1 || cannot_judge "sim boot --device $E2E_ANDROID"
  SERIAL="$("$SMIX" sim resolve --device "$E2E_ANDROID" 2>/dev/null | tail -1)"
fi
case "$SERIAL" in emulator-*) : ;; *) cannot_judge "$E2E_ANDROID is '$SERIAL', not an emulator" ;; esac
with_deadline 180 "$SMIX" sim install --device "$E2E_ANDROID" "$APK" >/dev/null 2>&1 || fail "sim install"
with_deadline 300 "$SMIX" runner up --device "$E2E_ANDROID" --platform android --runner-port "$PORT" >"$WORK/up.log" 2>&1 \
  || fail "runner up: $(tail -3 "$WORK/up.log")"
UP=1
with_deadline 60 "$ADB" -s "$SERIAL" shell am start -S -W -n dev.smix.fixture/.SensorActivity >/dev/null 2>&1 \
  || cannot_judge "could not open the fixture's sensor screen"

TURNED=1
printf '%s\n' "appId: dev.smix.fixture
---
- assertVisible: { id: sensor_rotation }
- setOrientation: LANDSCAPE_RIGHT
- assertVisible: \"rotation 3\"
- setOrientation: LANDSCAPE_LEFT
- assertVisible: \"rotation 1\"" >"$WORK/turn.yaml"
SMIX_RUNNER_PORT="$PORT" with_deadline 180 "$SMIX_RUN" --device "$SERIAL" --platform android --no-launch "$WORK/turn.yaml" >"$WORK/turn.log" 2>&1 \
  || fail "$(grep -m4 -E 'error|FAIL|code|reason' "$WORK/turn.log")"
log "1: LANDSCAPE_RIGHT turned the sensor-following activity to rotation 3"
log "2: LANDSCAPE_LEFT turned it to rotation 1"
log "C3-I-PASS (a flow's setOrientation turns an activity that follows the sensor)"
