#!/usr/bin/env bash
# A teardown that cannot read who holds a device leaves the device alone.
#
# `smix down`, `runner down` and `runner up` used to read a ledger they
# could not parse, or a holder pid the process table did not answer for,
# as "nobody holds it", and went ahead: `smix down` shut a simulator down,
# Android `runner down` force-stopped the instrumentation. `--take-over`
# skipped the read altogether on Android.
#
# The subject is built, not waited for: each leg boots one of smix's own
# devices in an isolated machine directory, breaks that device's ledger,
# and asks for the teardown. Refused, with the device named and the
# commands to check by hand, and the device still up — then, with the
# ledger put back, the same teardown goes through (the half that shows the
# refusal came from the broken ledger and not from something else).
#
# Only E2E_IOS_SECOND and E2E_ANDROID_SECOND are driven, on ports asked of
# the OS. Exit 0 judged and passed, 1 judged and failed, 2 could not judge.
set -uo pipefail

# a suite is a place nobody names a phone
unset SMIX_E2E_PHYSICAL_ANDROID SMIX_E2E_PHYSICAL_IOS

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
source "$ROOT/scripts/lib/e2e-binary.sh"
source "$ROOT/scripts/lib/gate-port.sh"
source "$ROOT/scripts/lib/deadline.sh"
# shellcheck source=../lib/e2e-devices.sh
source "$ROOT/scripts/lib/e2e-devices.sh"

IOS_UDID="${SMIX_C1A_IOS:-$E2E_IOS_SECOND}"
AND_ALIAS="${SMIX_C1A_ANDROID:-$E2E_ANDROID_SECOND}"
gate_free_port AND_PORT

log()  { printf '[c1a-unreadable] %s\n' "$*" >&2; }
step() { log "--- $*"; }
fail() { printf '[c1a-unreadable] FAIL: %s\n' "$*" >&2; exit 1; }
cannot_judge() { printf '[c1a-unreadable] CANNOT JUDGE: %s\n' "$*" >&2; exit 2; }

WORK="$(mktemp -d)"
REAL_MACHINE="${SMIX_MACHINE_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/smix}"
WE_BOOTED_IOS=0 WE_BOOTED_AND=0 AND_UPPED=0 SERIAL="" LEDGER="" SAVED=""
cleanup() {
  # a ledger this run broke is put back before anything reads it again
  if [ -n "$SAVED" ] && [ -f "$SAVED" ]; then cp "$SAVED" "$LEDGER"; fi
  if [ "$AND_UPPED" = 1 ]; then
    if ! said="$(SMIX_MACHINE_DIR="$WORK/android/machine" "$SMIX" runner down --platform android \
      --device "$SERIAL" --runner-port "$AND_PORT" 2>&1)"; then
      printf 'warning: the Android runner was not stopped:\n%s\n' "$said" >&2
    fi
  fi
  if [ "$WE_BOOTED_AND" = 1 ]; then
    if ! said="$(SMIX_MACHINE_DIR="$WORK/android/machine" "$SMIX" sim shutdown --device "$AND_ALIAS" 2>&1)"; then
      printf 'warning: %s was not shut down:\n%s\n' "$AND_ALIAS" "$said" >&2
    fi
  fi
  if [ "$WE_BOOTED_IOS" = 1 ] && [ "$(simulator_state "$IOS_UDID")" = Booted ]; then
    if ! said="$(SMIX_MACHINE_DIR="$WORK/ios/machine" "$SMIX" sim shutdown --device "$IOS_UDID" 2>&1)"; then
      printf 'warning: %s was not shut down:\n%s\n' "$IOS_UDID" "$said" >&2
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

break_ledger() {
  LEDGER="$1"
  [ -f "$LEDGER" ] || fail "no ledger at $LEDGER"
  SAVED="$WORK/saved-ledger.json"
  cp "$LEDGER" "$SAVED" || cannot_judge "could not copy $LEDGER"
  printf '{not json' > "$LEDGER"
}

restore_ledger() {
  cp "$SAVED" "$LEDGER" || cannot_judge "could not put $LEDGER back"
  SAVED=""
}

health_answers() {
  curl -s -m 3 -o /dev/null "http://127.0.0.1:$1/health"
}

# ---- iOS: smix down -----------------------------------------------------
step "iOS: $IOS_UDID, booted by smix in an isolated machine directory"
command -v xcrun >/dev/null 2>&1 || cannot_judge "no xcrun"
case "$(simulator_name "$IOS_UDID")" in
  sim-smix-*) ;;
  *) cannot_judge "$IOS_UDID is not one of smix's own simulators (named '$(simulator_name "$IOS_UDID")')" ;;
esac
[ "$(simulator_state "$IOS_UDID")" = Shutdown ] \
  || cannot_judge "$IOS_UDID is not shut down on arrival — this boots it from nothing, so it is not ours to tear down now"
mkdir -p "$WORK/ios/ws/.smix"
export SMIX_MACHINE_DIR="$WORK/ios/machine"
mkdir -p "$SMIX_MACHINE_DIR"
cd "$WORK/ios/ws" || cannot_judge "no workspace at $WORK/ios/ws"
out="$("$SMIX" sim register c1a-ios --device "$IOS_UDID" 2>&1)" || fail "sim register failed:
$out"
# it was Shutdown on arrival, so whatever this boot starts is ours to stop
WE_BOOTED_IOS=1
out="$(with_deadline 900 "$SMIX" sim boot --device "$IOS_UDID" --wait-ms 600000 2>&1)"
rc=$?
[ "$rc" = "$DEADLINE_STATUS" ] && cannot_judge "sim boot --device $IOS_UDID did not return in 900 s"
[ "$rc" = 0 ] || fail "sim boot --device $IOS_UDID failed (exit $rc):
$out"
[ "$(simulator_state "$IOS_UDID")" = Booted ] || fail "sim boot returned 0 and $IOS_UDID is not Booted"
break_ledger "$(e2e_ledger_path "$IOS_UDID")"

step "iOS: smix down with the ledger broken stops and leaves $IOS_UDID up"
out="$(with_deadline 300 "$SMIX" down 2>&1)"
rc=$?
[ "$rc" = "$DEADLINE_STATUS" ] && cannot_judge "smix down did not return in 300 s"
[ "$rc" != 0 ] || fail "smix down exited 0 with $IOS_UDID's ledger unreadable:
$out"
must_say "smix down" "$out" "$IOS_UDID" "smix lease list"
[ "$(simulator_state "$IOS_UDID")" = Booted ] \
  || fail "smix down shut $IOS_UDID down while its ledger could not be read:
$out"
log "refused (exit $rc), named $IOS_UDID, left it Booted"

step "iOS: the same smix down with the ledger put back shuts it down"
restore_ledger
out="$(with_deadline 300 "$SMIX" down 2>&1)"
rc=$?
[ "$rc" = 0 ] || fail "smix down with a readable ledger exited $rc:
$out"
[ "$(simulator_state "$IOS_UDID")" = Shutdown ] \
  || fail "smix down exited 0 and $IOS_UDID is $(simulator_state "$IOS_UDID"):
$out"
WE_BOOTED_IOS=0
log "ledger back: smix down exited 0 and $IOS_UDID is Shutdown"
cd "$ROOT" || exit 2

# ---- Android: runner down, with and without --take-over -----------------
step "Android: $AND_ALIAS and its runner on port $AND_PORT, in an isolated machine directory"
command -v adb >/dev/null 2>&1 || cannot_judge "no adb on PATH"
[ -d "$HOME/.android/avd/$AND_ALIAS.avd" ] || cannot_judge "the AVD $AND_ALIAS does not exist on this machine"
if pgrep -f "qemu-system.* -avd $AND_ALIAS( |$)" >/dev/null 2>&1; then
  cannot_judge "$AND_ALIAS is already running — this boots it from nothing"
fi
# the registrations come along as a copy: which port the AVD is
# registered on is how smix boots it
export SMIX_MACHINE_DIR="$WORK/android/machine"
mkdir -p "$SMIX_MACHINE_DIR"
cp -R "$REAL_MACHINE/devices" "$SMIX_MACHINE_DIR/devices" \
  || cannot_judge "could not copy the registrations from $REAL_MACHINE/devices"
# it was not running on arrival, so whatever this boot starts is ours to stop
WE_BOOTED_AND=1
out="$(with_deadline 900 "$SMIX" sim boot --device "$AND_ALIAS" --wait-ms 600000 2>&1)"
rc=$?
[ "$rc" = "$DEADLINE_STATUS" ] && cannot_judge "sim boot --device $AND_ALIAS did not return in 900 s"
[ "$rc" = 0 ] || fail "sim boot --device $AND_ALIAS failed (exit $rc):
$out"
SERIAL="$(printf '%s\n' "$out" | sed -n 's/^booted: \(emulator-[0-9]*\).*/\1/p' | tail -1)"
case "$SERIAL" in
  emulator-*) ;;
  *) fail "sim boot printed no \`booted: emulator-…\` line:
$out" ;;
esac
out="$(with_deadline 300 "$SMIX" runner up --device "$AND_ALIAS" --platform android --runner-port "$AND_PORT" 2>&1)"
rc=$?
[ "$rc" = 0 ] || fail "runner up on $SERIAL failed (exit $rc):
$out"
AND_UPPED=1
health_answers "$AND_PORT" || fail "runner up exited 0 and nothing answers /health on $AND_PORT"
break_ledger "$(e2e_ledger_path "$SERIAL")"

for flag in "" --take-over; do
  step "Android: runner down --device ${flag:-(no flag)} with the ledger broken stops"
  out="$(with_deadline 120 "$SMIX" runner down --platform android --device "$SERIAL" \
    --runner-port "$AND_PORT" ${flag:+"$flag"} 2>&1)"
  rc=$?
  [ "$rc" != 0 ] || fail "runner down --device ${flag} exited 0 with $SERIAL's ledger unreadable:
$out"
  must_say "runner down --device ${flag}" "$out" "$SERIAL" "smix lease list" "$LEDGER"
  health_answers "$AND_PORT" \
    || fail "runner down --device ${flag} refused and the runner on $AND_PORT stopped answering anyway"
  log "refused ${flag:-without --take-over} (exit $rc), runner still answers"
done

step "Android: runner down with the ledger put back stops the runner"
restore_ledger
out="$(with_deadline 120 "$SMIX" runner down --platform android --device "$SERIAL" --runner-port "$AND_PORT" 2>&1)"
rc=$?
[ "$rc" = 0 ] || fail "runner down with a readable ledger exited $rc:
$out"
AND_UPPED=0
if health_answers "$AND_PORT"; then
  fail "runner down exited 0 and /health still answers on $AND_PORT"
fi
out="$(with_deadline 120 "$SMIX" sim shutdown --device "$AND_ALIAS" 2>&1)"
rc=$?
[ "$rc" = 0 ] || fail "sim shutdown --device $AND_ALIAS exited $rc:
$out"
WE_BOOTED_AND=0
log "ledger back: runner down exited 0, /health silent, $AND_ALIAS shut down"

log "C1A-UNREADABLE-HOLDER-E2E-PASS (smix down and Android runner down, with and without --take-over, stopped on an unreadable ledger and went through once it was put back)"
