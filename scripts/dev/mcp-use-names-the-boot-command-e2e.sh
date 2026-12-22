#!/usr/bin/env bash
# smix_use on an emulator that is off says how to start it: `smix sim boot
# --device <alias>`. Nothing is booted here, and an emulator that is on is not
# turned off for this: somebody may be using it.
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
WORK="$(mktemp -d)"

log()  { printf '[mcp-off] %s\n' "$*" >&2; }
fail() { printf '[mcp-off] FAIL: %s\n' "$*" >&2; exit 1; }
cannot_judge() { printf '[mcp-off] cannot judge: %s\n' "$*" >&2; exit 2; }
ASKED=0
cleanup() {
  end_group_deadlines
  mcp_session_keep "$WORK" mcp-off
  # one that was only slow to answer is bound after all, and has a runner
  if [ "$ASKED" = 1 ]; then
    case "$("$SMIX" sim resolve --device "$E2E_ANDROID" 2>/dev/null | tail -1)" in
      emulator-*) "$SMIX" runner down --platform android --device "$E2E_ANDROID" --runner-port "$PORT" >/dev/null 2>&1 || true ;;
    esac
  fi
  rm -rf "${WORK:?}"
}
trap cleanup EXIT

[ -x "$SMIX_MCP" ] || fail "no smix-mcp at $SMIX_MCP (cargo build -p smix-mcp)"
"$SMIX" sim list --registered >"$WORK/registered" 2>&1 || cannot_judge "sim list --registered: $(tail -3 "$WORK/registered")"
grep -qwF -- "$E2E_ANDROID" "$WORK/registered" || cannot_judge "$E2E_ANDROID is not registered on this machine"
if SERIAL="$("$SMIX" sim resolve --device "$E2E_ANDROID" 2>/dev/null | tail -1)" && [ -n "$SERIAL" ]; then
  cannot_judge "$E2E_ANDROID is on, as $SERIAL. Turn it off when nobody uses it, and run this again"
fi

log "smix_use on $E2E_ANDROID, which is off"
rc=0
ASKED=1
mcp_session android-off 2 300 "$E2E_ANDROID" "$PORT" dev.smix.fixture "$WORK" >&2 || rc=$?
case "$rc" in
  0) log "PASS" ;;
  1) fail "the refusal does not say how to start it, see WRONG above" ;;
  *) cannot_judge "the judge exited $rc" ;;
esac
