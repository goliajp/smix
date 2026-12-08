#!/usr/bin/env bash
# A `notVisible` wait for an element that is not there says it waited for
# nothing, and says it before a later step fails.
#
# The wait passes at once when the element is absent, which is right, and
# is also how a wait for an id no screen carries ends up written as a
# pause. Its warning used to be printed only once the whole run had
# passed, so a run that failed later never showed it. This drives Settings
# on one of smix's own simulators through two flows: one waits for an id
# that is not there and then fails an assertion — exit non-zero, and the
# warning naming the id is on stderr above the failed step; the other
# waits for an element that is there and stays — exit non-zero at the
# timeout, and no such warning (the half that shows the warning is not
# printed for every wait).
#
# Only E2E_IOS is driven, in an isolated machine directory. Exit 0 judged
# and passed, 1 judged and failed, 2 could not judge.
set -uo pipefail

# a suite is a place nobody names a phone
unset SMIX_E2E_PHYSICAL_ANDROID SMIX_E2E_PHYSICAL_IOS

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
source "$ROOT/scripts/lib/e2e-binary.sh"
source "$ROOT/scripts/lib/gate-port.sh"
source "$ROOT/scripts/lib/deadline.sh"
# shellcheck source=../lib/e2e-devices.sh
source "$ROOT/scripts/lib/e2e-devices.sh"

IOS="${SMIX_C2C_IOS:-$E2E_IOS}"
APP="com.apple.Preferences"
GONE="c2-never-there"
gate_free_port PORT

log()  { printf '[c2c-wait-for-nothing] %s\n' "$*" >&2; }
step() { log "--- $*"; }
fail() { printf '[c2c-wait-for-nothing] FAIL: %s\n' "$*" >&2; exit 1; }
cannot_judge() { printf '[c2c-wait-for-nothing] CANNOT JUDGE: %s\n' "$*" >&2; exit 2; }

WORK="$(mktemp -d)"
WE_BOOTED=0 UPPED=0 UDID=""
cleanup() {
  if [ "$UPPED" = 1 ]; then
    if ! said="$("$SMIX" runner down --device "$UDID" 2>&1)"; then
      printf 'warning: the iOS runner was not stopped:\n%s\n' "$said" >&2
    fi
  fi
  if [ "$WE_BOOTED" = 1 ] && [ "$(simulator_state "$UDID")" = Booted ]; then
    if ! said="$("$SMIX" sim shutdown --device "$UDID" 2>&1)"; then
      printf 'warning: %s was not shut down:\n%s\n' "$UDID" "$said" >&2
    fi
  fi
  rm -rf "${WORK:?}"
}
trap cleanup EXIT

# run flow $1, stderr in $WORK/$1.err; the exit code is the function's
run_flow() {
  with_deadline 300 "$SMIX_RUN" --device "$UDID" --runner-port "$PORT" "$WORK/$1.yaml" \
    >"$WORK/$1.out" 2>"$WORK/$1.err"
}

step "$IOS, booted by smix in an isolated machine directory, with a runner on $PORT"
command -v xcrun >/dev/null 2>&1 || cannot_judge "no xcrun"
# resolved in the real registry, before the machine directory is swapped
UDID="$("$SMIX" sim resolve --device "$IOS" 2>/dev/null | tail -1)" \
  || cannot_judge "no iOS simulator registered as $IOS"
[ -n "$UDID" ] || cannot_judge "$IOS resolves to nothing"
case "$(simulator_name "$UDID")" in
  sim-smix-*) ;;
  *) cannot_judge "$UDID is not one of smix's own simulators (named '$(simulator_name "$UDID")')" ;;
esac
[ "$(simulator_state "$UDID")" = Shutdown ] \
  || cannot_judge "$UDID is not shut down on arrival — this boots it from nothing"
e2e_isolate_machine "$WORK"
mkdir -p "$WORK/ws/.smix"
cd "$WORK/ws" || cannot_judge "no workspace at $WORK/ws"
out="$("$SMIX" sim register c2c-ios --device "$UDID" 2>&1)" || fail "sim register failed:
$out"
WE_BOOTED=1
out="$(with_deadline 900 "$SMIX" sim boot --device "$UDID" --wait-ms 600000 2>&1)"
rc=$?
[ "$rc" = "$DEADLINE_STATUS" ] && cannot_judge "sim boot --device $UDID did not return in 900 s"
[ "$rc" = 0 ] || fail "sim boot --device $UDID failed (exit $rc):
$out"
out="$(with_deadline 600 "$SMIX" runner up --device "$UDID" --runner-port "$PORT" --app "$APP" 2>&1)"
rc=$?
[ "$rc" = "$DEADLINE_STATUS" ] && cannot_judge "runner up did not return in 600 s"
[ "$rc" = 0 ] || fail "runner up on $UDID failed (exit $rc):
$out"
UPPED=1

step "an element Settings carries, to wait on in the second flow"
out="$(with_deadline 120 "$SMIX" sim launch --device "$UDID" --app "$APP" 2>&1)"
rc=$?
[ "$rc" = 0 ] || fail "sim launch --app $APP exited $rc:
$out"
# stdout only: notes and warnings go to stderr, and mixed in they are not JSON
with_deadline 120 "$SMIX" tree --device "$UDID" --runner-port "$PORT" --json >"$WORK/tree.json" 2>"$WORK/tree.err"
rc=$?
[ "$rc" = 0 ] || cannot_judge "smix tree --json exited $rc: $(cat "$WORK/tree.err")"
THERE="$(python3 -c '
import json, sys
def walk(n):
    if isinstance(n, dict):
        # the app itself carries its bundle id, and a selector never names the app
        if n.get("identifier") not in (None, "", sys.argv[2]) and n.get("visible", True):
            yield n["identifier"]
        for v in n.values():
            yield from walk(v)
    elif isinstance(n, list):
        for v in n:
            yield from walk(v)
print(next(walk(json.load(open(sys.argv[1]))), ""))' "$WORK/tree.json" "$APP")" \
  || cannot_judge "smix tree --json did not answer JSON: $(head -c 300 "$WORK/tree.json")"
[ -n "$THERE" ] || cannot_judge "Settings shows no element with an id"
log "waiting on $THERE in the second flow"

step "flow 1: a wait for $GONE, then an assertion that fails"
cat >"$WORK/gone.yaml" <<EOF
appId: $APP
---
- launchApp
- extendedWaitUntil:
    notVisible:
      id: $GONE
    timeout: 3000
- assertVisible:
    id: c2-also-never-there
EOF
run_flow gone
rc=$?
[ "$rc" = "$DEADLINE_STATUS" ] && cannot_judge "flow 1 did not return in 300 s"
[ "$rc" != 0 ] || fail "flow 1 exited 0 with an assertion that cannot hold:
$(cat "$WORK/gone.err")"
warned="$(grep -n "^WARN: .*$GONE.*waited for nothing" "$WORK/gone.err" | head -1 | cut -d: -f1)"
[ -n "$warned" ] || fail "flow 1's stderr has no WARN line naming $GONE and \"waited for nothing\":
$(cat "$WORK/gone.err")"
failed="$(grep -n '^STEP 3: .*FAILED' "$WORK/gone.err" | head -1 | cut -d: -f1)"
[ -n "$failed" ] || fail "flow 1's stderr has no \`STEP 3: … FAILED\` line:
$(cat "$WORK/gone.err")"
[ "$warned" -lt "$failed" ] || fail "the warning (line $warned) came after STEP 3 failed (line $failed):
$(cat "$WORK/gone.err")"
log "flow 1: exit $rc, the warning on line $warned, STEP 3 failed on line $failed"

step "flow 2: a wait for $THERE, which stays"
cat >"$WORK/there.yaml" <<EOF
appId: $APP
---
- extendedWaitUntil:
    notVisible:
      id: "$THERE"
    timeout: 1500
EOF
run_flow there
rc=$?
[ "$rc" = "$DEADLINE_STATUS" ] && cannot_judge "flow 2 did not return in 300 s"
[ "$rc" != 0 ] || fail "flow 2 exited 0 while $THERE stayed on screen:
$(cat "$WORK/there.err")"
if grep -q "waited for nothing" "$WORK/there.err"; then
  fail "flow 2 waited on an element that was there and still said it waited for nothing:
$(cat "$WORK/there.err")"
fi
log "flow 2: exit $rc at the timeout, no warning"

step "runner down and shut $UDID down"
out="$(with_deadline 120 "$SMIX" runner down --device "$UDID" 2>&1)"
rc=$?
[ "$rc" = 0 ] || fail "runner down exited $rc:
$out"
UPPED=0
out="$(with_deadline 120 "$SMIX" sim shutdown --device "$UDID" 2>&1)"
rc=$?
[ "$rc" = 0 ] || fail "sim shutdown --device $UDID exited $rc:
$out"
WE_BOOTED=0

log "C2C-WAIT-FOR-NOTHING-E2E-PASS (the wait for nothing was said before the later step failed, and not said for a wait on something there)"
