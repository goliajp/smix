#!/usr/bin/env bash
# An MCP server that gets no command gives its emulator back: with
# SMIX_MCP_IDLE_RELEASE=30s, after 30 s the runner's port refuses, the ledger
# names no holder, and the next tool call says the device was given back and
# names smix_use. While it drives, both are read the other way round.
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
PKG=dev.smix.fixture
APK="$ROOT/test-fixtures/android-app/app/build/outputs/apk/debug/app-debug.apk"
WORK="$(mktemp -d)"

log()  { printf '[mcp-idle-android] %s\n' "$*" >&2; }
fail() { printf '[mcp-idle-android] FAIL: %s\n' "$*" >&2; exit 1; }
cannot_judge() { printf '[mcp-idle-android] cannot judge: %s\n' "$*" >&2; exit 2; }

SERIAL="" WE_BOOTED=0 WE_UPPED=0
cleanup() {
  end_group_deadlines
  mcp_session_keep "$WORK" mcp-idle-android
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

export SMIX_MCP_IDLE_RELEASE=30s
log "bound, then quiet, on $E2E_ANDROID ($SERIAL), port $PORT"
rc=0
WE_UPPED=1
mcp_session android-idle 4 1200 "$SERIAL" "$PORT" "$PKG" "$WORK" >&2 || rc=$?
case "$rc" in
  0) log "PASS" ;;
  1) fail "the emulator was not given back, see WRONG above" ;;
  *) cannot_judge "the judge exited $rc" ;;
esac
