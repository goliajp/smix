#!/usr/bin/env bash
# smix_clear_app_data on a simulator says `verified: true`, and the file the
# app wrote is gone from its container: the app is started so that it writes
# Documents/hk_state.json, the file is seen there, the tool is called, and the
# container is looked at again. No screen of the fixture reads a file back, so
# the look is at the container of the app that was started again.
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
BUNDLE=jp.golia.smix.fixture
APP="$ROOT/test-fixtures/demo-app/build/SmixFixture.app"
WRITES=Documents/hk_state.json
WORK="$(mktemp -d)"

log()  { printf '[mcp-clear-ios] %s\n' "$*" >&2; }
fail() { printf '[mcp-clear-ios] FAIL: %s\n' "$*" >&2; exit 1; }
cannot_judge() { printf '[mcp-clear-ios] cannot judge: %s\n' "$*" >&2; exit 2; }

UDID="" WE_BOOTED=0
cleanup() {
  end_group_deadlines
  mcp_session_keep "$WORK" mcp-clear-ios
  "$SMIX" runner down --runner-port "$PORT" >/dev/null 2>&1 || true
  if [ "$WE_BOOTED" = 1 ]; then "$SMIX" sim shutdown --device "$UDID" >/dev/null 2>&1 || true; fi
  rm -rf "${WORK:?}"
}
trap cleanup EXIT

[ -x "$SMIX_MCP" ] || fail "no smix-mcp at $SMIX_MCP (cargo build -p smix-mcp)"
UDID="$("$SMIX" sim resolve --device "$E2E_IOS" 2>/dev/null | tr -d '[:space:]')" || true
[ -n "$UDID" ] || cannot_judge "no simulator registered as '$E2E_IOS'"
e2e_yield_if_held "$UDID"

bash "$ROOT/scripts/dev/build-fixture-app.sh" >"$WORK/fixture.log" 2>&1 \
  || fail "fixture build: $(tail -5 "$WORK/fixture.log")"
if [ "$(simulator_state "$UDID")" != Booted ]; then
  WE_BOOTED=1
  "$SMIX" sim boot --device "$UDID" >"$WORK/boot.log" 2>&1 || fail "sim boot: $(tail -3 "$WORK/boot.log")"
fi
xcrun simctl install "$UDID" "$APP" >"$WORK/install.log" 2>&1 || fail "install: $(cat "$WORK/install.log")"

"$SMIX" sim launch --device "$UDID" --app "$BUNDLE" -- -hardware-keys >&2 || fail "the app did not start on the screen that writes the file"
DATA="$(xcrun simctl get_app_container "$UDID" "$BUNDLE" data)" || fail "the app has no data container"
for _ in $(seq 1 30); do [ -f "$DATA/$WRITES" ] && break; sleep 1; done
[ -f "$DATA/$WRITES" ] || cannot_judge "the app did not write $WRITES in 30 s, so there is nothing to clear"

log "smix_clear_app_data on $UDID, port $PORT"
rc=0
mcp_session ios-clear 5 900 "$UDID" "$PORT" "$BUNDLE" "$WORK" >&2 || rc=$?
case "$rc" in
  0) log "PASS" ;;
  1) fail "the data was not cleared as the tool says, see WRONG above" ;;
  *) cannot_judge "the judge exited $rc" ;;
esac
