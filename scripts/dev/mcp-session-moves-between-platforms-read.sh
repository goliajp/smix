#!/usr/bin/env bash
# What one MCP session leaves on the device it moves away from: smix_use on an
# iOS simulator, smix_use on an Android emulator, smix_release, and after each
# call whether each device's runner still answers and who holds its lease.
#
# A reading, not a verdict, which is why the name does not end in -e2e.sh: the
# device layer of a release runs every scripts/dev/*-e2e.sh that e2e-lanes.py
# does not leave out, and this has nothing to pass or fail. Exit 0 the readings were made, 2 they were not.
#
# Both devices are named, $SMIX_E2E_IOS and $SMIX_E2E_ANDROID, and are on with
# the fixture app in them before this starts; it boots neither.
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
gate_free_port IOS_PORT
gate_free_port PORT
BUNDLE=jp.golia.smix.fixture
PKG=dev.smix.fixture
WORK="$(mktemp -d)"

log()  { printf '[mcp-moves] %s\n' "$*" >&2; }
cannot_judge() { printf '[mcp-moves] not read: %s\n' "$*" >&2; exit 2; }

UDID="" SERIAL=""
cleanup() {
  end_group_deadlines
  mcp_session_keep "$WORK" mcp-moves
  if [ -n "$SERIAL" ]; then
    "$SMIX" runner down --platform android --device "$SERIAL" --runner-port "$PORT" >/dev/null 2>&1 || true
    "$SMIX" runner down --device "$UDID" --runner-port "$IOS_PORT" >/dev/null 2>&1 || true
  fi
  rm -rf "${WORK:?}"
}
trap cleanup EXIT

[ -x "$SMIX_MCP" ] || cannot_judge "no smix-mcp at $SMIX_MCP (cargo build -p smix-mcp)"
UDID="$("$SMIX" sim resolve --device "$E2E_IOS" 2>/dev/null | tr -d '[:space:]')" || true
[ -n "$UDID" ] || cannot_judge "no simulator registered as '$E2E_IOS'"
[ "$(simulator_state "$UDID")" = Booted ] || cannot_judge "$E2E_IOS is off: smix sim boot --device $E2E_IOS"
ANDROID="$("$SMIX" sim resolve --device "$E2E_ANDROID" 2>/dev/null | tail -1)" || true
case "$ANDROID" in
  emulator-*) : ;;
  "") cannot_judge "$E2E_ANDROID is off: smix sim boot --device $E2E_ANDROID" ;;
  *) cannot_judge "$E2E_ANDROID is '$ANDROID', not an emulator" ;;
esac
e2e_yield_if_held "$UDID"
e2e_yield_if_held "$ANDROID"
SERIAL="$ANDROID"
xcrun simctl get_app_container "$UDID" "$BUNDLE" >/dev/null 2>&1 || cannot_judge "$BUNDLE is not installed on $E2E_IOS"

log "iOS $UDID on port $IOS_PORT, then Android $SERIAL on port $PORT"
MCP_SESSION_READINGS=1 mcp_session moves 3 1500 "$SERIAL" "$PORT" "$PKG" "$WORK" \
  "ios=$UDID" "ios_port=$IOS_PORT" "ios_bundle=$BUNDLE" || cannot_judge "see NOT READ above"
