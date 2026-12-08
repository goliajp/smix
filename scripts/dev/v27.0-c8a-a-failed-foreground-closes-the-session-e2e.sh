#!/usr/bin/env bash
# v27.0-C8a: a run whose foreground step fails still closes the session it
# opened.
#
# `smix run` opens a session on the runner, then brings the flow's app to
# the foreground. When that second step failed the run returned exit 3
# straight away, past the code that closes the session and puts the
# device's animations back, so the session stayed on the runner until its
# idle sweep.
#
# Judged on a real runner, from the runner's own account of itself: the
# `/diagnostic/dump` snapshot carries every open session and the counters
# `sessionCounters.openedTotal` / `closedTotal`, which advance on each open
# and close. The flow names an app that is not installed, so the session
# opens and the foreground step fails. Afterwards both counters have moved
# by one and no session for that app is left.
#
# The machine record is kept in a directory of this script's own.
#
# Exit 0 judged and passed, 1 judged and failed, 2 could not judge.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source=../lib/e2e-binary.sh
source "$ROOT/scripts/lib/e2e-binary.sh"
source "$ROOT/scripts/lib/e2e-devices.sh"
source "$ROOT/scripts/lib/deadline.sh"
source "$ROOT/scripts/lib/gate-port.sh"
gate_free_port PORT
APP="jp.golia.smix.fixture"
FIXTURE="$ROOT/test-fixtures/demo-app/build/SmixFixture.app"
ABSENT="jp.golia.smix.never-installed"
WORK="$(mktemp -d)"

log()  { printf '[v27.0-c8a] %s\n' "$*" >&2; }
fail() { printf '[v27.0-c8a] FAIL: %s\n' "$*" >&2; exit 1; }
cannot_judge() { printf '[v27.0-c8a] cannot judge: %s\n' "$*" >&2; exit 2; }

UDID="" UP=0 WE_BOOTED=0
cleanup() {
  local said
  # the runner and the boot were recorded before the ledger was isolated
  if [ "$UP" = 1 ] && ! said="$(env -u SMIX_MACHINE_DIR "$SMIX" runner down --device "$UDID" --runner-port "$PORT" 2>&1)"; then
    log "warning: the runner on $PORT was not stopped:"
    printf '%s\n' "$said" | tail -3 >&2
  fi
  if [ "$WE_BOOTED" = 1 ]; then env -u SMIX_MACHINE_DIR "$SMIX" sim shutdown --device "$UDID" >/dev/null 2>&1 || true; fi
  rm -rf "${WORK:?}"
}
trap cleanup EXIT

[ -x "$SMIX" ] || cannot_judge "no smix binary at $SMIX (cargo build -p smix-cli)"
[ -d "$FIXTURE" ] || cannot_judge "no fixture app — run: bash scripts/dev/build-fixture-app.sh"
UDID="$("$SMIX" sim resolve --device "$E2E_IOS" 2>/dev/null | tail -1 | tr -d '[:space:]')" || true
[ -n "$UDID" ] || cannot_judge "no simulator resolves '$E2E_IOS'"
case "$(simulator_name "$UDID")" in
  sim-smix-*) ;;
  *) cannot_judge "'$E2E_IOS' resolves to $UDID, which is not one of smix's own simulators" ;;
esac
if [ "$(simulator_state "$UDID")" != Booted ]; then
  WE_BOOTED=1
  with_deadline 300 "$SMIX" sim boot --device "$UDID" >"$WORK/boot.log" 2>&1 || fail "boot: $(tail -3 "$WORK/boot.log")"
fi
"$SMIX" sim install --device "$UDID" "$FIXTURE" >"$WORK/install.log" 2>&1 || fail "install: $(tail -3 "$WORK/install.log")"
"$SMIX" runner up --device "$UDID" --app "$APP" --runner-port "$PORT" >"$WORK/up.log" 2>&1 \
  || fail "runner up: $(tail -5 "$WORK/up.log")"
UP=1

export SMIX_MACHINE_DIR="$WORK/machine"
e2e_answer_for "$UDID" "a run on a runner this script started" \
  || fail "could not take $UDID on in this script's ledger"

# The premises, before the command they are about: the app really is
# absent, and the snapshot is the runner's own (a handler that failed
# answers with an empty fallback whose uptime is 0) with both counters in it.
if xcrun simctl get_app_container "$UDID" "$ABSENT" >/dev/null 2>&1; then
  cannot_judge "$ABSENT is installed on $UDID; this needs an app that is not"
fi
dump() {
  curl -s -m 10 -X POST -H 'content-type: application/json' -d '{}' \
    "http://127.0.0.1:$PORT/diagnostic/dump" >"$1"
}
read_counts() { # $1 snapshot: prints "<openedTotal> <closedTotal>", or fails
  python3 - "$1" "$ABSENT" <<'PY'
import json, sys
snap = json.load(open(sys.argv[1]))
c = snap.get("sessionCounters", {})
ok = (snap.get("uptimeMs", 0) > 0 and isinstance(snap.get("sessions"), list)
      and isinstance(c.get("openedTotal"), int) and isinstance(c.get("closedTotal"), int))
if not ok:
    sys.exit(f"not the runner's own snapshot: {json.dumps(snap)[:300]}")
left = [s for s in snap["sessions"] if s.get("bundleId") == sys.argv[2]]
print(c["openedTotal"], c["closedTotal"], len(left))
PY
}
# The runner keeps its sessions in the simulator, so one an earlier run
# left open for this app is still there for a new runner. Close it first.
dump "$WORK/left.json" || cannot_judge "the runner on $PORT did not answer /diagnostic/dump"
for sid in $(python3 -c 'import json, sys
for s in json.load(open(sys.argv[1])).get("sessions", []):
    if s.get("bundleId") == sys.argv[2]: print(s["sessionId"])' "$WORK/left.json" "$ABSENT"); do
  curl -s -m 10 -X POST -H 'content-type: application/json' -d "{\"sessionId\":\"$sid\"}" \
    "http://127.0.0.1:$PORT/session/close" >/dev/null || cannot_judge "could not close session $sid left by an earlier run"
  log "closed session $sid an earlier run left for $ABSENT"
done
dump "$WORK/before.json" || cannot_judge "the runner on $PORT did not answer /diagnostic/dump"
before="$(read_counts "$WORK/before.json")" || cannot_judge "the snapshot before the run cannot be read"
read -r opened0 closed0 left0 <<<"$before"
[ "$left0" = 0 ] || cannot_judge "a session for $ABSENT is open before the run"
log "before: openedTotal $opened0, closedTotal $closed0"

flow="$WORK/absent.yaml"
# shellcheck disable=SC2016 # `${1 == 1}` is the flow's own expression
printf 'appId: %s\n---\n- assertTrue: ${1 == 1}\n' "$ABSENT" >"$flow"
rc=0
# raw run: its exit code is what is judged (3, a failed foreground)
SMIX_RUNNER_PORT="$PORT" "$SMIX" run --device "$UDID" "$flow" >"$WORK/run.log" 2>&1 || rc=$?
grep -q "foreground($ABSENT) failed" "$WORK/run.log" \
  || { tail -8 "$WORK/run.log" >&2; fail "the run did not stop at the foreground step (exit $rc)"; }
[ "$rc" = 3 ] || { tail -8 "$WORK/run.log" >&2; fail "a failed foreground exits $rc, not 3"; }

dump "$WORK/after.json" || fail "the runner on $PORT did not answer /diagnostic/dump after the run"
after="$(read_counts "$WORK/after.json")" || fail "the snapshot after the run cannot be read"
read -r opened1 closed1 left1 <<<"$after"
log "after:  openedTotal $opened1, closedTotal $closed1, sessions for $ABSENT: $left1"
[ "$opened1" = "$((opened0 + 1))" ] || fail "openedTotal went $opened0 -> $opened1; the run opened one session"
[ "$closed1" = "$((closed0 + 1))" ] || fail "closedTotal went $closed0 -> $closed1; the session the run opened was not closed"
[ "$left1" = 0 ] || fail "$left1 session(s) for $ABSENT are still open on the runner"

log "V27.0-C8A-FOREGROUND-E2E-PASS on $UDID (exit 3, the session it opened is closed)"
