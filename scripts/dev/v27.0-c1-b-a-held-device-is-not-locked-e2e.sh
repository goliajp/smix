#!/usr/bin/env bash
# A command that changes a whole device's state asks who holds it first.
#
# `sim lock` turned a simulator's screen off through simctl, and `sim
# settings` wrote its preferences, without reading the device's ledger:
# a run somebody else had on the device lost its screen or had its
# settings changed under it, and a ledger that could not be read was not
# even looked at. Both now go through the device's lease.
#
# Each command is asked three times on one of smix's own simulators,
# booted in an isolated machine directory: with its ledger broken
# (refused, the device named, nothing changed), with its ledger naming a
# live process that is not this one (refused, that pid named, nothing
# changed), and with the ledger as `sim boot` left it (done, and read back
# done — the half that shows the refusals came from the holder and not
# from something else).
#
# Only E2E_IOS_SECOND is driven. Exit 0 judged and passed, 1 judged and
# failed, 2 could not judge.
set -uo pipefail

# a suite is a place nobody names a phone
unset SMIX_E2E_PHYSICAL_ANDROID SMIX_E2E_PHYSICAL_IOS

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
source "$ROOT/scripts/lib/e2e-binary.sh"
source "$ROOT/scripts/lib/read-back.sh"
source "$ROOT/scripts/lib/deadline.sh"
# shellcheck source=../lib/e2e-devices.sh
source "$ROOT/scripts/lib/e2e-devices.sh"

UDID="${SMIX_C1B_IOS:-$E2E_IOS_SECOND}"

log()  { printf '[c1b-held] %s\n' "$*" >&2; }
step() { log "--- $*"; }
fail() { printf '[c1b-held] FAIL: %s\n' "$*" >&2; exit 1; }
cannot_judge() { printf '[c1b-held] CANNOT JUDGE: %s\n' "$*" >&2; exit 2; }

WORK="$(mktemp -d)"
WE_BOOTED=0 LEDGER="" SAVED="" HOLDER_PID="" BOLD_BEFORE=""
cleanup() {
  if [ -n "$HOLDER_PID" ]; then kill "$HOLDER_PID" 2>/dev/null; wait "$HOLDER_PID" 2>/dev/null; fi
  # a ledger this run rewrote is put back before anything reads it again
  if [ -n "$SAVED" ] && [ -f "$SAVED" ]; then cp "$SAVED" "$LEDGER"; fi
  if [ "$WE_BOOTED" = 1 ] && [ -n "$BOLD_BEFORE" ]; then
    if ! read_back "$WORK/restore.json" sim settings --device "$UDID" "bold-text=$BOLD_BEFORE"; then
      printf 'warning: bold-text on %s was not put back to %s, or was not read back:\n%s\n' \
        "$UDID" "$BOLD_BEFORE" "$(cat "$WORK/restore.json" "$WORK/restore.json.err")" >&2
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

# $1 what was asked, $2 its output; every needle after that must be in it
must_say() {
  local what="$1" said="$2" needle
  shift 2
  for needle in "$@"; do
    case "$said" in
      *"$needle"*) ;;
      *) fail "$what did not say \"$needle\":
$said" ;;
    esac
  done
}

lock_state() {
  local said
  said="$(xcrun simctl spawn "$UDID" notifyutil -g com.apple.springboard.lockstate 2>&1)" \
    || cannot_judge "the lock state of $UDID could not be read: $said"
  printf '%s\n' "${said##* }"
}

bold_text() {
  local said err value
  err="$WORK/settings.err"
  # stdout only: a refusal or a warning about the ledger goes to stderr, and mixed in it is not JSON
  said="$("$SMIX" sim settings --device "$UDID" --json 2>"$err")" \
    || cannot_judge "sim settings --device $UDID --json failed: $said $(cat "$err")"
  value="$(printf '%s' "$said" | python3 -c '
import json, sys
v = json.load(sys.stdin)["settings"].get("bold-text")
print({True: "on", False: "off"}.get(v, "unknown"))')" \
    || cannot_judge "sim settings --device $UDID --json did not answer JSON: $said $(cat "$err")"
  printf '%s\n' "$value"
}

save_ledger() {
  SAVED="$WORK/saved-ledger.json"
  cp "$LEDGER" "$SAVED" || cannot_judge "could not copy $LEDGER"
}

restore_ledger() {
  cp "$SAVED" "$LEDGER" || cannot_judge "could not put $LEDGER back"
  SAVED=""
}

step "$UDID, booted by smix in an isolated machine directory"
command -v xcrun >/dev/null 2>&1 || cannot_judge "no xcrun"
case "$(simulator_name "$UDID")" in
  sim-smix-*) ;;
  *) cannot_judge "$UDID is not one of smix's own simulators (named '$(simulator_name "$UDID")')" ;;
esac
[ "$(simulator_state "$UDID")" = Shutdown ] \
  || cannot_judge "$UDID is not shut down on arrival — this boots it from nothing"
mkdir -p "$WORK/ws/.smix"
export SMIX_MACHINE_DIR="$WORK/machine"
mkdir -p "$SMIX_MACHINE_DIR"
cd "$WORK/ws" || cannot_judge "no workspace at $WORK/ws"
out="$("$SMIX" sim register c1b-ios --device "$UDID" 2>&1)" || fail "sim register failed:
$out"
# it was Shutdown on arrival, so whatever this boot starts is ours to stop
WE_BOOTED=1
out="$(with_deadline 900 "$SMIX" sim boot --device "$UDID" --wait-ms 600000 2>&1)"
rc=$?
[ "$rc" = "$DEADLINE_STATUS" ] && cannot_judge "sim boot --device $UDID did not return in 900 s"
[ "$rc" = 0 ] || fail "sim boot --device $UDID failed (exit $rc):
$out"
[ "$(simulator_state "$UDID")" = Booted ] || fail "sim boot returned 0 and $UDID is not Booted"
LEDGER="$(e2e_ledger_path "$UDID")" || cannot_judge "no ledger path for $UDID"
[ -f "$LEDGER" ] || fail "sim boot left no ledger at $LEDGER"
[ "$(lock_state)" = 0 ] || cannot_judge "$UDID is locked straight after its boot"
BOLD_BEFORE="$(bold_text)"
case "$BOLD_BEFORE" in
  on) BOLD_WANT=off ;;
  off) BOLD_WANT=on ;;
  *) cannot_judge "bold-text on $UDID reads as $BOLD_BEFORE" ;;
esac

# $1 the case, then the needles the refusals must carry
both_refused() {
  local case="$1" out rc
  shift
  out="$(with_deadline 120 "$SMIX" sim lock --device "$UDID" 2>&1)"
  rc=$?
  [ "$rc" = "$DEADLINE_STATUS" ] && cannot_judge "sim lock did not return in 120 s ($case)"
  [ "$rc" != 0 ] || fail "sim lock exited 0 ($case):
$out"
  must_say "sim lock ($case)" "$out" "$@"
  [ "$(lock_state)" = 0 ] || fail "sim lock was refused ($case) and $UDID is locked anyway"
  out="$(with_deadline 120 "$SMIX" sim settings --device "$UDID" "bold-text=$BOLD_WANT" 2>&1)"
  rc=$?
  [ "$rc" = "$DEADLINE_STATUS" ] && cannot_judge "sim settings did not return in 120 s ($case)"
  [ "$rc" != 0 ] || fail "sim settings bold-text=$BOLD_WANT exited 0 ($case):
$out"
  must_say "sim settings ($case)" "$out" "$@"
  [ "$(bold_text)" = "$BOLD_BEFORE" ] \
    || fail "sim settings was refused ($case) and bold-text changed anyway"
  log "$case: sim lock and sim settings refused, nothing changed"
}

step "the ledger broken: both refused"
save_ledger
printf '{not json' > "$LEDGER"
both_refused "ledger not JSON" "$UDID"
restore_ledger

step "the ledger names a live process that is not this one: both refused, naming it"
sleep 600 &
HOLDER_PID=$!
STARTED="$(LC_ALL=C ps -o lstart= -p "$HOLDER_PID" | sed 's/^ *//;s/ *$//')"
[ -n "$STARTED" ] || cannot_judge "the start time of pid $HOLDER_PID could not be read"
save_ledger
python3 - "$LEDGER" "$HOLDER_PID" "$STARTED" <<'PYEOF' || cannot_judge "could not write the holder into $LEDGER"
import json, sys
path, pid, started = sys.argv[1], int(sys.argv[2]), sys.argv[3]
lease = json.load(open(path))
holder = {"pid": pid, "startedAt": started, "cmd": "c1b-held-e2e (the live holder)"}
lease["holder"] = holder
# a live holder with only a boot row is not using the device; one driving it has a runner
lease["resources"].append({"kind": "runner", "port": 1, "proc": holder})
json.dump(lease, open(path, "w"))
PYEOF
both_refused "held by pid $HOLDER_PID" "$UDID" "pid $HOLDER_PID"
restore_ledger
kill "$HOLDER_PID" 2>/dev/null
wait "$HOLDER_PID" 2>/dev/null
HOLDER_PID=""

step "the ledger as sim boot left it: both go through and read back"
out="$(with_deadline 120 "$SMIX" sim settings --device "$UDID" "bold-text=$BOLD_WANT" 2>&1)"
rc=$?
[ "$rc" = 0 ] || fail "sim settings bold-text=$BOLD_WANT with nobody holding $UDID exited $rc:
$out"
[ "$(bold_text)" = "$BOLD_WANT" ] || fail "sim settings exited 0 and bold-text reads $(bold_text)"
out="$(with_deadline 120 "$SMIX" sim lock --device "$UDID" 2>&1)"
rc=$?
[ "$rc" = 0 ] || fail "sim lock with nobody holding $UDID exited $rc:
$out"
must_say "sim lock" "$out" "lock: $UDID"
[ "$(lock_state)" != 0 ] || fail "sim lock exited 0 and $UDID reads unlocked"
log "nobody holding it: bold-text is $BOLD_WANT, $UDID is locked"
cd "$ROOT" || exit 2

log "C1B-HELD-DEVICE-E2E-PASS (sim lock and sim settings refused on an unreadable ledger and on a live holder, and went through once nobody held $UDID)"
