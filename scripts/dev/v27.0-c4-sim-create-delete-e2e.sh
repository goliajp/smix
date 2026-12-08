#!/usr/bin/env bash
# `smix sim delete` removes only a device `smix sim create` made, and only
# while it is off.
#
# In a machine directory of this run's own, empty at the start, so no
# device on this Mac is one smix made as far as this run can see:
#   1. `sim delete --device E2E_IOS` is refused with the sentence that says why, and
#      simctl still lists it
#   2. an iOS simulator made by `sim create --ios`, booted: `sim delete`
#      refuses it while it runs; shut down, `sim delete` removes it and
#      simctl no longer lists it
#   3. an AVD made by `sim create --android` from the image the tier's
#      emulator runs, never started: `sim delete` removes it and
#      `emulator -list-avds` no longer lists it
# One device is on at a time, and no physical device is touched. Exit 0
# judged and passed, 1 judged and failed, 2 could not judge.
set -uo pipefail

unset SMIX_E2E_PHYSICAL_ANDROID SMIX_E2E_PHYSICAL_IOS

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
source "$ROOT/scripts/lib/e2e-binary.sh"
# shellcheck source=../lib/e2e-devices.sh
source "$ROOT/scripts/lib/e2e-devices.sh"

log()  { printf '[c4-create-delete] %s\n' "$*" >&2; }
fail() { printf '[c4-create-delete] FAIL: %s\n' "$*" >&2; exit 1; }
cannot_judge() { printf '[c4-create-delete] CANNOT JUDGE: %s\n' "$*" >&2; exit 2; }

command -v xcrun >/dev/null 2>&1 || cannot_judge "no xcrun"

WORK="$(mktemp -d)"
SMIX_MACHINE_DIR="$(mktemp -d)"
export SMIX_MACHINE_DIR
NEW_UDID="" WE_BOOTED=0 NEW_AVD=""
cleanup() {
  if [ "$WE_BOOTED" = 1 ] && [ "$(simulator_state "$NEW_UDID")" = Booted ]; then
    "$SMIX" sim shutdown --device "$NEW_UDID" >/dev/null 2>&1 || printf 'warning: %s was not shut down\n' "$NEW_UDID" >&2
  fi
  if [ -n "$NEW_UDID" ] && [ "$(simulator_state "$NEW_UDID")" != absent ]; then
    "$SMIX" sim delete --device "$NEW_UDID" >/dev/null 2>&1 || printf 'warning: %s was left on this Mac\n' "$NEW_UDID" >&2
  fi
  if [ -n "$NEW_AVD" ] && emulator_avds | grep -qx "$NEW_AVD"; then
    "$SMIX" sim delete --device "$NEW_AVD" >/dev/null 2>&1 || printf 'warning: AVD %s was left on this Mac\n' "$NEW_AVD" >&2
  fi
  rm -rf "${WORK:?}" "${SMIX_MACHINE_DIR:?}"
}
trap cleanup EXIT

emulator_avds() {
  "${ANDROID_HOME:-$HOME/Library/Android/sdk}/emulator/emulator" -list-avds 2>/dev/null
}

[ -z "$(ls -A "$SMIX_MACHINE_DIR")" ] || fail "the machine directory is not empty at the start"

log "1. a device smix did not make is refused"
OLD="$("$SMIX" sim resolve --device "$E2E_IOS" 2>/dev/null | tail -1)"
[ -n "$OLD" ] || cannot_judge "E2E_IOS ($E2E_IOS) does not resolve"
if said="$("$SMIX" sim delete --device "$OLD" 2>&1)"; then fail "sim delete --device $OLD went ahead: $said"; fi
case "$said" in
  *"only removes a device smix sim create made"*) ;;
  *) fail "the refusal does not say why: $said" ;;
esac
[ "$(simulator_state "$OLD")" != absent ] || fail "$OLD is gone after a refused delete"

log "2. an iOS simulator smix made"
"$SMIX" sim create --ios --profile "iPhone 16" --name "smix-e2e-delete-$$" >"$WORK/create.log" 2>"$WORK/create.err" \
  || fail "sim create --ios: $(tail -3 "$WORK/create.err")"
NEW_UDID="$(tail -1 "$WORK/create.log")"
[ "$(simulator_state "$NEW_UDID")" = Shutdown ] || fail "the new simulator $NEW_UDID is not listed off"
WE_BOOTED=1
"$SMIX" sim boot --device "$NEW_UDID" >"$WORK/boot.log" 2>&1 || fail "boot: $(tail -3 "$WORK/boot.log")"
if said="$("$SMIX" sim delete --device "$NEW_UDID" 2>&1)"; then fail "sim delete removed a running simulator: $said"; fi
case "$said" in
  *"smix sim shutdown --device $NEW_UDID"*) ;;
  *) fail "the refusal of a running simulator does not say to shut it down: $said" ;;
esac
"$SMIX" sim shutdown --device "$NEW_UDID" >"$WORK/shutdown.log" 2>&1 || fail "shutdown: $(tail -3 "$WORK/shutdown.log")"
WE_BOOTED=0
"$SMIX" sim delete --device "$NEW_UDID" >"$WORK/delete.log" 2>&1 || fail "sim delete: $(tail -3 "$WORK/delete.log")"
[ "$(simulator_state "$NEW_UDID")" = absent ] || fail "simctl still lists $NEW_UDID after sim delete"

log "3. an AVD smix made"
SDK="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
INI="${ANDROID_AVD_HOME:-$HOME/.android/avd}/$E2E_ANDROID.avd/config.ini"
[ -f "$INI" ] || cannot_judge "no config.ini for $E2E_ANDROID at $INI"
SYSDIR="$(sed -n 's/^image\.sysdir\.1[[:space:]]*=[[:space:]]*//p' "$INI" | tr -d '\r')"
IMAGE="$(printf '%s' "${SYSDIR%/}" | tr '/' ';')"
[ -n "$IMAGE" ] || fail "no image.sysdir.1 in $INI"
NEW_AVD="smix-e2e-delete-$$"
"$SMIX" sim create --android --image "$IMAGE" --profile pixel_8 --name "$NEW_AVD" >"$WORK/avd.log" 2>&1 \
  || fail "sim create --android ($IMAGE in $SDK): $(tail -3 "$WORK/avd.log")"
emulator_avds | grep -qx "$NEW_AVD" || fail "emulator -list-avds does not list $NEW_AVD after sim create"
"$SMIX" sim delete --device "$NEW_AVD" >"$WORK/avd-delete.log" 2>&1 || fail "sim delete --device $NEW_AVD: $(tail -3 "$WORK/avd-delete.log")"
if emulator_avds | grep -qx "$NEW_AVD"; then fail "emulator -list-avds still lists $NEW_AVD"; fi

log "V27.0-C4-SIM-CREATE-DELETE-PASS"
