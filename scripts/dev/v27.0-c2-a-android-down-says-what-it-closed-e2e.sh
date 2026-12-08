#!/usr/bin/env bash
# Android `runner down` says which forwards it closed, and only those.
#
# It used to drop the force-stop's result, filter a forward whose removal
# failed out of the list it printed, and clear the ledger row whatever had
# happened. This brings a runner up on one of smix's own emulators, reads
# the forwards adb holds for it, and holds `runner down` to them: the ports
# it says it closed are exactly the ones adb listed (and the asked port is
# among them — the half that shows the list was read at all), none of them
# is still forwarded, /health is silent and the ledger row is gone. A
# second `runner down` has nothing to close and says so.
#
# Only E2E_ANDROID is driven, on a port asked of the OS, in an isolated
# machine directory. Exit 0 judged and passed, 1 judged and failed, 2 could
# not judge.
set -uo pipefail

# a suite is a place nobody names a phone
unset SMIX_E2E_PHYSICAL_ANDROID SMIX_E2E_PHYSICAL_IOS

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
source "$ROOT/scripts/lib/e2e-binary.sh"
source "$ROOT/scripts/lib/gate-port.sh"
source "$ROOT/scripts/lib/deadline.sh"
# shellcheck source=../lib/e2e-devices.sh
source "$ROOT/scripts/lib/e2e-devices.sh"

AND_ALIAS="${SMIX_C2A_ANDROID:-$E2E_ANDROID}"
gate_free_port PORT

log()  { printf '[c2a-android-down] %s\n' "$*" >&2; }
step() { log "--- $*"; }
fail() { printf '[c2a-android-down] FAIL: %s\n' "$*" >&2; exit 1; }
cannot_judge() { printf '[c2a-android-down] CANNOT JUDGE: %s\n' "$*" >&2; exit 2; }

WORK="$(mktemp -d)"
REAL_MACHINE="${SMIX_MACHINE_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/smix}"
WE_BOOTED=0 UPPED=0 SERIAL=""
cleanup() {
  if [ "$UPPED" = 1 ]; then
    if ! said="$("$SMIX" runner down --platform android --device "$SERIAL" 2>&1)"; then
      printf 'warning: the Android runner was not stopped:\n%s\n' "$said" >&2
    fi
  fi
  if [ "$WE_BOOTED" = 1 ]; then
    if ! said="$("$SMIX" sim shutdown --device "$AND_ALIAS" 2>&1)"; then
      printf 'warning: %s was not shut down:\n%s\n' "$AND_ALIAS" "$said" >&2
    fi
  fi
  rm -rf "${WORK:?}"
}
trap cleanup EXIT

health_answers() {
  curl -s -m 3 -o /dev/null "http://127.0.0.1:$1/health"
}

# the host ports adb forwards from this serial onto the runner's device port
our_forwards() {
  local list
  list="$(adb forward --list)" || return 1
  printf '%s\n' "$list" | awk -v s="$SERIAL" '$1 == s && $3 == "tcp:28080" { sub("tcp:", "", $2); print $2 }' | sort -n
}

step "$AND_ALIAS and its runner on port $PORT, in an isolated machine directory"
command -v adb >/dev/null 2>&1 || cannot_judge "no adb on PATH"
[ -d "$HOME/.android/avd/$AND_ALIAS.avd" ] || cannot_judge "the AVD $AND_ALIAS does not exist on this machine"
if pgrep -f "qemu-system.* -avd $AND_ALIAS( |$)" >/dev/null 2>&1; then
  cannot_judge "$AND_ALIAS is already running — this boots it from nothing"
fi
# the registrations come along as a copy: which port the AVD is registered
# on is how smix boots it
export SMIX_MACHINE_DIR="$WORK/machine"
mkdir -p "$SMIX_MACHINE_DIR"
cp -R "$REAL_MACHINE/devices" "$SMIX_MACHINE_DIR/devices" \
  || cannot_judge "could not copy the registrations from $REAL_MACHINE/devices"
# it was not running on arrival, so whatever this boot starts is ours to stop
WE_BOOTED=1
out="$(with_deadline 900 "$SMIX" sim boot --device "$AND_ALIAS" --wait-ms 600000 2>"$WORK/boot.err")"
rc=$?
[ "$rc" = "$DEADLINE_STATUS" ] && cannot_judge "sim boot --device $AND_ALIAS did not return in 900 s"
[ "$rc" = 0 ] || fail "sim boot --device $AND_ALIAS failed (exit $rc):
$out
$(cat "$WORK/boot.err")"
SERIAL="$(printf '%s\n' "$out" | sed -n 's/^booted: \(emulator-[0-9]*\).*/\1/p' | tail -1)"
case "$SERIAL" in
  emulator-*) ;;
  *) fail "sim boot printed no \`booted: emulator-…\` line:
$out" ;;
esac
out="$(with_deadline 300 "$SMIX" runner up --device "$AND_ALIAS" --platform android --runner-port "$PORT" 2>&1)"
rc=$?
[ "$rc" = 0 ] || fail "runner up on $SERIAL failed (exit $rc):
$out"
UPPED=1
health_answers "$PORT" || fail "runner up exited 0 and nothing answers /health on $PORT"

step "the forwards adb holds for $SERIAL before down"
before="$(our_forwards)" || cannot_judge "adb forward --list failed"
[ -n "$before" ] || fail "adb lists no forward from $SERIAL onto the runner after runner up"
grep -qx "$PORT" <<<"$before" \
  || fail "the asked port $PORT is not among $SERIAL's forwards: $(printf '%s' "$before" | tr '\n' ' ')"
log "forwards before down: $(printf '%s' "$before" | tr '\n' ' ')"

step "runner down names exactly those ports"
out="$(with_deadline 120 "$SMIX" runner down --platform android --device "$SERIAL" 2>"$WORK/down.err")"
rc=$?
[ "$rc" = "$DEADLINE_STATUS" ] && cannot_judge "runner down did not return in 120 s"
[ "$rc" = 0 ] || fail "runner down exited $rc:
$out
$(cat "$WORK/down.err")"
UPPED=0
said="$(printf '%s\n' "$out" | sed -n "s/^runner down: device=$SERIAL host ports\{0,1\} \(.*\) closed$/\1/p" \
  | tr ',' '\n' | tr -d ' ' | sed '/^$/d' | sort -n)"
[ -n "$said" ] || fail "runner down printed no \`host port(s) … closed\` line:
$out"
[ "$said" = "$before" ] || fail "runner down says it closed $(printf '%s' "$said" | tr '\n' ' ') but adb had $(printf '%s' "$before" | tr '\n' ' '):
$out"
after="$(our_forwards)" || cannot_judge "adb forward --list failed after down"
[ -z "$after" ] || fail "runner down exited 0 and these are still forwarded: $(printf '%s' "$after" | tr '\n' ' ')"
if health_answers "$PORT"; then
  fail "runner down exited 0 and /health still answers on $PORT"
fi
ledger="$(e2e_ledger_path "$SERIAL")"
if [ -f "$ledger" ] && grep -q '"kind": *"androidRunner"' "$ledger"; then
  fail "runner down exited 0 and the ledger still has an androidRunner row:
$(cat "$ledger")"
fi
log "down closed $(printf '%s' "$said" | tr '\n' ' '), nothing forwarded, /health silent, no runner row"

step "a second runner down has nothing to close"
out="$(with_deadline 120 "$SMIX" runner down --platform android --device "$SERIAL" 2>"$WORK/down2.err")"
rc=$?
[ "$rc" = 0 ] || fail "the second runner down exited $rc:
$out
$(cat "$WORK/down2.err")"
case "$out" in
  *"no forward to close"*) ;;
  *) fail "the second runner down did not say \"no forward to close\":
$out" ;;
esac

step "shut $AND_ALIAS down"
out="$(with_deadline 120 "$SMIX" sim shutdown --device "$AND_ALIAS" 2>&1)"
rc=$?
[ "$rc" = 0 ] || fail "sim shutdown --device $AND_ALIAS exited $rc:
$out"
WE_BOOTED=0

log "C2A-ANDROID-DOWN-E2E-PASS (runner down named exactly the forwards adb held, closed them all, and said so again when there was nothing left)"
