#!/usr/bin/env bash
# Source this after e2e-binary.sh and deadline.sh: one session of
# scripts/dev/_mcp_sessions.py driven through smix-mcp and judged.

# the server is told a port by every session, and finds none of another
# project's behind the default one if a session binds nothing
# shellcheck source=gate-port.sh
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/gate-port.sh"

_mcp_dev="$(cd "$(dirname "${BASH_SOURCE[0]}")/../dev" && pwd)"
PATH="$PATH:${ANDROID_HOME:-$HOME/Library/Android/sdk}/platform-tools"

# mcp_session <session> <calls> <deadline-s> <device> <port> <bundle> <workdir> [name=value ...]
# Returns what mcp-session-judge.py says: 0 as wanted, 1 not, 2 cannot be
# judged. A session that did not reach its end is judged like any other, and
# the first call without an answer is named.
#
# No SMIX_UDID: with it the server is bound before the first call, and a
# session that binds its device proves nothing.
mcp_session() {
  local session="$1" calls="$2" secs="$3" device="$4" port="$5" bundle="$6" work="$7" rc=0
  shift 7
  # the server is a child of the driver, and may be building or starting a
  # runner when the time is over
  with_group_deadline "$secs" env -u SMIX_UDID python3 "$_mcp_dev/mcp-session-driver.py" \
    "$SMIX_MCP" "$device" "$port" "$bundle" "$work" "$session" "$@" || rc=$?
  if [ "$rc" != 0 ]; then
    printf 'the %s session stopped before its end (exit %s; %s is its deadline of %ss)\n' \
      "$session" "$rc" "$DEADLINE_STATUS" "$secs" >&2
    tail -10 "$work/err.log" >&2 || true
  fi
  [ -f "$work/looks.jsonl" ] || : >"$work/looks.jsonl"
  [ -f "$work/out.jsonl" ] || : >"$work/out.jsonl"
  python3 "$_mcp_dev/mcp-session-judge.py" "$session" "$work" --calls "$calls" \
    ${MCP_SESSION_READINGS:+--readings} "device=$device" "port=$port" "bundle=$bundle" "$@"
}

# mcp_session_keep <workdir> <name>: the transcript outlives the script, or a
# failure costs a whole run again to be looked at.
mcp_session_keep() {
  local f
  for f in out.jsonl looks.jsonl err.log; do
    cp "$1/$f" "${TMPDIR:-/tmp}/$2-$f" 2>/dev/null || true
  done
}
