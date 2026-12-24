#!/usr/bin/env bash
# `runner up` on a simulator, then `runner uninstall`: afterwards simctl lists
# neither of the runner's two apps, and before it listed both.
#
# Only the simulator E2E_IOS names is used, off on arrival and off again at the
# end. Exit 0 judged and passed, 1 judged and failed, 2 could not judge.
set -uo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
source "$ROOT/scripts/lib/e2e-binary.sh"
source "$ROOT/scripts/lib/gate-port.sh"
source "$ROOT/scripts/lib/deadline.sh"
# shellcheck source=../lib/e2e-devices.sh
source "$ROOT/scripts/lib/e2e-devices.sh"
# shellcheck source=../lib/runner-verbs.sh
source "$ROOT/scripts/lib/runner-verbs.sh"

PORT="$SMIX_RUNNER_PORT"

log() { printf '[runner-uninstall] %s\n' "$*" >&2; }
cannot_judge() { printf '[runner-uninstall] CANNOT JUDGE: %s\n' "$*" >&2; exit 2; }
fail() { printf '[runner-uninstall] FAIL: %s\n' "$*" >&2; exit 1; }

WORK="$(mktemp -d)"
udid="" UP=0 WE_BOOTED=0
cleanup() {
  end_group_deadlines
  [ "$UP" = 0 ] || "$SMIX" runner down --device "$udid" --runner-port "$PORT" >/dev/null 2>&1 \
    || printf 'warning: the runner on %s was not stopped\n' "$udid" >&2
  [ "$WE_BOOTED" = 0 ] || "$SMIX" sim shutdown --device "$udid" >/dev/null 2>&1 \
    || printf 'warning: %s was not shut down\n' "$udid" >&2
  rm -rf "${WORK:?}"
}
trap cleanup EXIT
trap 'exit 143' TERM INT HUP

command -v xcrun >/dev/null 2>&1 || cannot_judge "no xcrun"
udid="$("$SMIX" sim resolve --device "$E2E_IOS" 2>/dev/null | tail -1)"
[ -n "$udid" ] || cannot_judge "no simulator registered as $E2E_IOS"
e2e_yield_if_held "$udid"
[ "$(simulator_state "$udid")" = Shutdown ] || cannot_judge "$udid is not off on arrival — this boots it itself"
WE_BOOTED=1
in_time "sim boot" "$WORK/boot.out" 900 sim boot --device "$udid" --wait-ms 600000

# the runner's apps among all that simctl lists, and how many it lists: a
# listing that came to nothing is no app gone
listed() {
  local rc=0
  xcrun simctl listapps "$udid" >"$WORK/apps.plist" 2>"$WORK/apps.err" || rc=$?
  say "$1" "$rc" "$(plutil -convert json -o - "$WORK/apps.plist" | python3 -c '
import json, sys
apps = json.load(sys.stdin)
ours = {"dev.smix.SmixRunner", "dev.smix.SmixRunnerUITests.xctrunner"}
print(json.dumps({"listed": len(apps), "apps": sorted(ours & set(apps))}))')"
}

log "runner up and runner uninstall on $udid, port $PORT"
UP=1
said up 900 runner up --device "$udid" --app com.apple.Preferences --runner-port "$PORT" || stopped_early ios-uninstall
listed installed
said uninstall 180 runner uninstall --device "$udid" && UP=0
listed gone
judged ios-uninstall RUNNER-UNINSTALL-IOS-E2E-PASS
