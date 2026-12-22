#!/usr/bin/env bash
# What an Android control says of its state is its `value` in the tree, on both
# ways smix reads an app: accessibility alone, and the probe in the app. The
# fixture is installed without its probe, read, installed with it, and read
# again. A field's `value` stays what it holds, and a state does not stand in
# for it; a form still leads to the one field in it; a row is still found by
# the words on it, not only by its state.
#
# android-state-description-judge.py says what is held to what.
#
# Drives one named emulator, $SMIX_E2E_ANDROID, and nothing else on the bus.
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
gate_free_port PORT
PKG=dev.smix.fixture
SCREEN="$PKG/.StateWordsActivity"
ADB="${ANDROID_HOME:-$HOME/Library/Android/sdk}/platform-tools/adb"
WORK="$(mktemp -d)"

log()  { printf '[state-words] %s\n' "$*" >&2; }
fail() { printf '[state-words] FAIL: %s\n' "$*" >&2; exit 1; }
cannot_judge() { printf '[state-words] cannot judge: %s\n' "$*" >&2; exit 2; }

SERIAL="" WE_BOOTED=0 WE_UPPED=0
cleanup() {
  end_group_deadlines
  if [ "$WE_UPPED" = 1 ]; then
    "$SMIX" runner down --platform android --device "$SERIAL" --runner-port "$PORT" >/dev/null 2>&1 || true
  fi
  if [ "$WE_BOOTED" = 1 ]; then "$SMIX" sim shutdown --device "$E2E_ANDROID" >/dev/null 2>&1 || true; fi
  rm -rf "${WORK:?}"
}
trap cleanup EXIT

WITH="$(bash "$ROOT/scripts/dev/build-android-fixture.sh")" || fail "the fixture did not build"
WITHOUT="$(bash "$ROOT/scripts/dev/build-android-fixture-without-probe.sh")" || fail "the fixture without its probe did not build"

SERIAL="$("$SMIX" sim resolve --device "$E2E_ANDROID" 2>/dev/null | tail -1)" || true
if [ -z "$SERIAL" ]; then
  WE_BOOTED=1
  with_deadline 2000 "$SMIX" sim boot --device "$E2E_ANDROID" --wait-ms 1800000 >&2 || cannot_judge "sim boot --device $E2E_ANDROID"
  SERIAL="$("$SMIX" sim resolve --device "$E2E_ANDROID" 2>/dev/null | tail -1)"
fi
case "$SERIAL" in emulator-*) : ;; *) cannot_judge "$E2E_ANDROID is '$SERIAL', not an emulator" ;; esac
e2e_yield_if_held "$SERIAL"

# said <name> <smix words...>: its stdout and its exit code, for the judge
said() {
  local name="$1" rc=0
  shift
  with_deadline 180 "$SMIX" "$@" --json --device "$SERIAL" --runner-port "$PORT" \
    >"$OUT/$name.json" 2>"$OUT/$name.err" || rc=$?
  printf '%s\n' "$rc" >"$OUT/$name.rc"
}

# read_screen <road> <apk>: everything the judge reads of one way
read_screen() {
  OUT="$WORK/$1"
  mkdir "$OUT"
  with_deadline 300 "$SMIX" sim install --device "$SERIAL" "$2" >&2 || fail "$1: sim install"
  WE_UPPED=1
  with_group_deadline 1200 "$SMIX" runner up --platform android --device "$SERIAL" --runner-port "$PORT" >&2 \
    || fail "$1: runner up"
  with_deadline 60 "$ADB" -s "$SERIAL" shell am start -S -W -n "$SCREEN" >"$OUT/start" 2>&1 || true
  grep -q '^Status: ok' "$OUT/start" || cannot_judge "$1: $SCREEN did not start: $(tail -3 "$OUT/start")"
  with_deadline 60 "$SMIX" wait-for id:words_steps --device "$SERIAL" --runner-port "$PORT" >&2 \
    || fail "$1: the screen has no words_steps"
  said tree tree
  said state find "text:3 of 5"
  said tap tap "text:Wi-Fi"
  said fill fill id:words_form --text Osaka
  said filled tree
  said row fill "text:Wi-Fi" --text Kyoto
  said last tree
  "$SMIX" runner down --platform android --device "$SERIAL" --runner-port "$PORT" >&2 || fail "$1: runner down"
}

log "without the probe, on $E2E_ANDROID ($SERIAL)"
read_screen a11y "$WITHOUT"
log "with the probe"
read_screen probe "$WITH"

rc=0
python3 "$ROOT/scripts/dev/android-state-description-judge.py" "$WORK" >&2 || rc=$?
case "$rc" in
  0) log "PASS" ;;
  1)
    KEPT="${TMPDIR:-/tmp}/state-words-read"
    rm -rf "${KEPT:?}"
    mkdir "$KEPT"
    cp -R "$WORK/a11y" "$WORK/probe" "$KEPT/"
    fail "see WRONG above; what was read is in $KEPT"
    ;;
  *) cannot_judge "the judge exited $rc" ;;
esac
