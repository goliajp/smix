#!/usr/bin/env bash
# An MCP client that knows nothing drives an Android emulator from smix_devices
# to smix_release: 17 calls, in the order of the "android" session of
# _mcp_sessions.py. Each answer is held to what its tool says it reads back,
# and to what the device says beside it: the keyboard, the screen in front,
# the rows that moved, the file the app had, the port let go.
#
# Drives one named emulator, $SMIX_E2E_ANDROID, and nothing else on the bus.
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
# shellcheck source=../lib/mcp-session.sh
source "$ROOT/scripts/lib/mcp-session.sh"
gate_free_port PORT

# the whole session, or the short one mcp-short-android-e2e.sh asks for
case "${SMIX_MCP_SESSION_ANDROID:-}" in
  "") SESSION=android CALLS=17 ;;
  short) SESSION=android-short CALLS=6 ;;
  *) echo "SMIX_MCP_SESSION_ANDROID is empty or short, not '$SMIX_MCP_SESSION_ANDROID'" >&2; exit 2 ;;
esac
PKG=dev.smix.fixture
APK="$ROOT/test-fixtures/android-app/app/build/outputs/apk/debug/app-debug.apk"
WORK="$(mktemp -d)"

log()  { printf '[mcp-android] %s\n' "$*" >&2; }
fail() { printf '[mcp-android] FAIL: %s\n' "$*" >&2; exit 1; }
cannot_judge() { printf '[mcp-android] cannot judge: %s\n' "$*" >&2; exit 2; }

SERIAL="" WE_BOOTED=0 WE_UPPED=0
cleanup() {
  end_group_deadlines
  mcp_session_keep "$WORK" mcp-android
  if [ "$WE_UPPED" = 1 ]; then
    "$SMIX" runner down --platform android --device "$SERIAL" --runner-port "$PORT" >/dev/null 2>&1 || true
  fi
  if [ "$WE_BOOTED" = 1 ]; then "$SMIX" sim shutdown --device "$E2E_ANDROID" >/dev/null 2>&1 || true; fi
  rm -rf "${WORK:?}"
}
trap cleanup EXIT

[ -x "$SMIX_MCP" ] || fail "no smix-mcp at $SMIX_MCP (cargo build -p smix-mcp)"
[ -f "$APK" ] || cannot_judge "no fixture apk, run: bash scripts/dev/build-android-fixture.sh"
python3 "$ROOT/scripts/dev/fixture-apk-stamp.py" --check >&2 || cannot_judge "the fixture apk is not of these sources"

SERIAL="$("$SMIX" sim resolve --device "$E2E_ANDROID" 2>/dev/null | tail -1)" || true
if [ -z "$SERIAL" ]; then
  WE_BOOTED=1
  with_deadline 2000 "$SMIX" sim boot --device "$E2E_ANDROID" --wait-ms 1800000 >&2 || cannot_judge "sim boot --device $E2E_ANDROID"
  SERIAL="$("$SMIX" sim resolve --device "$E2E_ANDROID" 2>/dev/null | tail -1)"
fi
case "$SERIAL" in emulator-*) : ;; *) cannot_judge "$E2E_ANDROID is '$SERIAL', not an emulator" ;; esac
e2e_yield_if_held "$SERIAL"
with_deadline 300 "$SMIX" sim install --device "$SERIAL" "$APK" >&2 || fail "sim install"

log "$CALLS calls on $E2E_ANDROID ($SERIAL), port $PORT"
rc=0
WE_UPPED=1
mcp_session "$SESSION" "$CALLS" 1500 "$SERIAL" "$PORT" "$PKG" "$WORK" >&2 || rc=$?
case "$rc" in
  0) log "PASS" ;;
  1) fail "a call did not come out as wanted, see WRONG above" ;;
  *) cannot_judge "the judge exited $rc" ;;
esac
