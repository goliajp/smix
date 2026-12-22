#!/usr/bin/env bash
# The Android emulator the MCP sessions run on, made ready and left running:
# booted without a window, the fixture app in it, the runner built and
# installed. What the scripts after it measure is then no build.
#
# The emulator is $SMIX_E2E_ANDROID. Turn it off when the last one is done:
#   smix sim shutdown --device <alias>
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source=../lib/e2e-binary.sh
source "$ROOT/scripts/lib/e2e-binary.sh"
# shellcheck source=../lib/e2e-devices.sh
source "$ROOT/scripts/lib/e2e-devices.sh"
# shellcheck source=../lib/deadline.sh
source "$ROOT/scripts/lib/deadline.sh"
# shellcheck source=../lib/gate-port.sh
source "$ROOT/scripts/lib/gate-port.sh"
gate_free_port PORT
PKG=dev.smix.fixture
ADB="${ANDROID_HOME:-$HOME/Library/Android/sdk}/platform-tools/adb"

log()  { printf '[mcp-ready] %s\n' "$*" >&2; }
fail() { printf '[mcp-ready] FAIL: %s\n' "$*" >&2; exit 1; }
cannot_judge() { printf '[mcp-ready] cannot: %s\n' "$*" >&2; exit 2; }

BUILT="$(bash "$ROOT/scripts/dev/build-android-fixture.sh")" || fail "the fixture did not build"

SERIAL="$("$SMIX" sim resolve --device "$E2E_ANDROID" 2>/dev/null | tail -1)" || true
if [ -z "$SERIAL" ]; then
  log "booting $E2E_ANDROID, without a window"
  with_deadline 2000 "$SMIX" sim boot --device "$E2E_ANDROID" --wait-ms 1800000 >&2 || fail "sim boot --device $E2E_ANDROID"
  SERIAL="$("$SMIX" sim resolve --device "$E2E_ANDROID" 2>/dev/null | tail -1)"
fi
case "$SERIAL" in emulator-*) : ;; *) cannot_judge "$E2E_ANDROID is '$SERIAL', not an emulator" ;; esac
e2e_yield_if_held "$SERIAL"

# a build signed elsewhere is not replaced by an install
if [ -n "$("$ADB" -s "$SERIAL" shell pm list packages "$PKG")" ]; then
  "$ADB" -s "$SERIAL" uninstall "$PKG" >/dev/null || fail "uninstall $PKG"
fi
with_deadline 300 "$SMIX" sim install --device "$SERIAL" "$BUILT" >&2 || fail "sim install"

log "the runner: built, installed and answering once"
stop_runner() { end_group_deadlines; "$SMIX" runner down --platform android --device "$SERIAL" --runner-port "$PORT" >/dev/null 2>&1 || true; }
trap stop_runner EXIT
with_group_deadline 1200 "$SMIX" runner up --platform android --device "$SERIAL" --runner-port "$PORT" >&2 \
  || fail "runner up on $SERIAL"
"$SMIX" runner down --platform android --device "$SERIAL" --runner-port "$PORT" >&2 || fail "runner down on $SERIAL"
trap - EXIT

log "$E2E_ANDROID is ready as $SERIAL and stays on"
