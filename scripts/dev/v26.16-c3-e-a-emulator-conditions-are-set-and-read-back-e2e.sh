#!/usr/bin/env bash
# `smix sim settings` sets an emulator's conditions, reads each back, and
# two of them change what the system does to the fixture app.
#
#   1. network-speed, network-delay, airplane-mode, battery-level, charging,
#      battery-saver, dont-keep-activities, background-process-limit and
#      auto-rotate in one command: it passes, and each reads as asked
#   2. battery-saver=on while charging is refused, naming `charging=off`,
#      and nothing else in that command was changed
#   3. dont-keep-activities=on: the fixture's activity, left for home, is
#      destroyed (the event log says `always-finish`); off, it is only
#      stopped. The setting row alone does not do this, so this is the
#      check that the system was told.
#   4. background-process-limit=0: the fixture's process, pushed into the
#      background by two other screens, is ended; with `default` it lives
#
# The conditions read at the start are put back at the end.
#
# Exit: 0 judged and passed, 1 judged and failed, 2 could not judge.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
source "$ROOT/scripts/lib/e2e-binary.sh"
source "$ROOT/scripts/lib/read-back.sh"
source "$ROOT/scripts/lib/deadline.sh"
source "$ROOT/scripts/lib/e2e-devices.sh"
APK="$ROOT/test-fixtures/android-app/app/build/outputs/apk/debug/app-debug.apk"
ADB="${ANDROID_HOME:-$HOME/Library/Android/sdk}/platform-tools/adb"
PKG=dev.smix.fixture
WORK="$(mktemp -d)"

log()  { printf '[c3-e] %s\n' "$*" >&2; }
fail() { printf '[c3-e] FAIL: %s\n' "$*" >&2; exit 1; }
cannot_judge() { printf '[c3-e] CANNOT JUDGE: %s\n' "$*" >&2; exit 2; }

KEYS="network-speed network-delay airplane-mode battery-level charging battery-saver dont-keep-activities background-process-limit auto-rotate"
SERIAL="" WE_BOOTED=0 RESTORE=""
cleanup() {
  if [ -n "$RESTORE" ]; then
    # shellcheck disable=SC2086 # one word per setting
    "$SMIX" sim settings --device "$SERIAL" $RESTORE >/dev/null 2>&1 || log "could not put back: $RESTORE"
  fi
  if [ "$WE_BOOTED" = 1 ]; then "$SMIX" sim shutdown --device "$E2E_ANDROID" >/dev/null 2>&1 || true; fi
  rm -rf "${WORK:?}"
}
trap cleanup EXIT

[ -f "$APK" ] || cannot_judge "no fixture apk — run: bash scripts/dev/build-android-fixture.sh"
if ! SERIAL="$("$SMIX" sim resolve --device "$E2E_ANDROID" 2>/dev/null | tail -1)" || [ -z "$SERIAL" ]; then
  WE_BOOTED=1
  with_deadline 300 "$SMIX" sim boot --device "$E2E_ANDROID" >/dev/null 2>&1 || cannot_judge "sim boot --device $E2E_ANDROID"
  SERIAL="$("$SMIX" sim resolve --device "$E2E_ANDROID" 2>/dev/null | tail -1)"
fi
case "$SERIAL" in emulator-*) : ;; *) cannot_judge "$E2E_ANDROID is '$SERIAL', not an emulator" ;; esac
with_deadline 180 "$SMIX" sim install --device "$E2E_ANDROID" "$APK" >/dev/null 2>&1 || fail "sim install"

# $1: a json file of `sim settings --json`; prints `name=value` for KEYS
words_of() {
  python3 - "$1" "$KEYS" <<'PY'
import json, sys
said = json.load(open(sys.argv[1]))
# a change answers with what it read afterwards under `after`
s = said["after"]["settings"] if "after" in said else said["settings"]
def word(v):
    return ("on" if v else "off") if isinstance(v, bool) else (str(int(v)) if isinstance(v, float) and v.is_integer() else str(v))
print(" ".join(f"{k}={word(s[k])}" for k in sys.argv[2].split()))
PY
}
with_deadline 60 "$SMIX" sim settings --device "$SERIAL" --json >"$WORK/before.json" || cannot_judge "could not read the settings"
RESTORE="$(words_of "$WORK/before.json")"
log "read at the start: $RESTORE"

# 1. all nine, read back
ASK="network-speed=edge network-delay=100:300 airplane-mode=on battery-level=15 charging=off battery-saver=on dont-keep-activities=off background-process-limit=2 auto-rotate=off"
# shellcheck disable=SC2086
with_deadline 60 "$SMIX" sim settings --device "$SERIAL" $ASK --json >"$WORK/set.json" 2>"$WORK/set.err" \
  || fail "1: the command failed: $(cat "$WORK/set.err")"
GOT="$(words_of "$WORK/set.json")"
[ "$GOT" = "$ASK" ] || fail "1: asked $ASK, read $GOT"
log "1: nine conditions set and read back as asked"

# 2. battery saver on the charger is refused before anything changes
if "$SMIX" sim settings --device "$SERIAL" airplane-mode=off charging=on battery-saver=on >"$WORK/refused.out" 2>&1; then
  fail "2: battery-saver=on with charging=on passed"
fi
grep -q "add charging=off" "$WORK/refused.out" || fail "2: the refusal does not say what to add: $(cat "$WORK/refused.out")"
with_deadline 60 "$SMIX" sim settings --device "$SERIAL" --json >"$WORK/after.json"
[ "$(words_of "$WORK/after.json")" = "$ASK" ] \
  || fail "2: the refused command changed something: now $(words_of "$WORK/after.json")"
log "2: refused with 'add charging=off', nothing changed"

# 3. dont-keep-activities: what happens to an activity left for home
left_for_home() {
  "$ADB" -s "$SERIAL" shell am force-stop "$PKG"
  "$ADB" -s "$SERIAL" logcat -b events -c
  with_deadline 60 "$ADB" -s "$SERIAL" shell am start -W -n "$PKG/.MainActivity" >/dev/null 2>&1 \
    || cannot_judge "could not open the fixture"
  "$ADB" -s "$SERIAL" shell input keyevent KEYCODE_HOME
  # the stop comes when home is drawn; wait for it, not for a time
  local i
  for i in $(seq 1 20); do
    "$ADB" -s "$SERIAL" logcat -d -b events | grep -q "wm_stop_activity.*$PKG" && break
    sleep 0.5
  done
  "$ADB" -s "$SERIAL" logcat -d -b events | grep -E "wm_(stop|destroy)_activity" | grep "$PKG" || true
}
read_back "$WORK/dka-on.json" sim settings --device "$SERIAL" dont-keep-activities=on \
  || fail "3: dont-keep-activities=on failed or was not read back: $(cat "$WORK/dka-on.json" "$WORK/dka-on.json.err")"
ON="$(left_for_home)"
echo "$ON" | grep -q "wm_stop_activity" || cannot_judge "3: the fixture was never stopped: $ON"
echo "$ON" | grep -q "wm_destroy_activity.*always-finish" || fail "3: with dont-keep-activities on, the activity was not destroyed: $ON"
read_back "$WORK/dka-off.json" sim settings --device "$SERIAL" dont-keep-activities=off \
  || fail "3: dont-keep-activities=off failed or was not read back: $(cat "$WORK/dka-off.json" "$WORK/dka-off.json.err")"
OFF="$(left_for_home)"
echo "$OFF" | grep -q "wm_stop_activity" || cannot_judge "3: the fixture was never stopped: $OFF"
if echo "$OFF" | grep -q "wm_destroy_activity"; then fail "3: with it off, the activity was destroyed anyway: $OFF"; fi
log "3: on, the activity left for home is destroyed (always-finish); off, only stopped"

# 4. background-process-limit: the fixture pushed into the background
pushed_back() {
  "$ADB" -s "$SERIAL" shell am force-stop "$PKG"
  with_deadline 60 "$ADB" -s "$SERIAL" shell am start -W -n "$PKG/.MainActivity" >/dev/null 2>&1 || cannot_judge "could not open the fixture"
  [ -n "$("$ADB" -s "$SERIAL" shell pidof "$PKG" | tr -d '\r')" ] || cannot_judge "4: the fixture has no process after start"
  with_deadline 60 "$ADB" -s "$SERIAL" shell am start -W -a android.settings.SETTINGS >/dev/null 2>&1 || cannot_judge "could not open Settings"
  with_deadline 60 "$ADB" -s "$SERIAL" shell am start -W -a android.intent.action.MAIN -c android.intent.category.HOME >/dev/null 2>&1 || cannot_judge "could not go home"
}
alive_after() {
  # $1 seconds of looking, twice a second; prints the pid, empty once gone
  local i pid=""
  for i in $(seq 1 $(($1 * 2))); do
    pid="$("$ADB" -s "$SERIAL" shell pidof "$PKG" | tr -d '\r')"
    [ -z "$pid" ] && break
    sleep 0.5
  done
  echo "$pid"
}
read_back "$WORK/bpl-0.json" sim settings --device "$SERIAL" background-process-limit=0 \
  || fail "4: background-process-limit=0 failed or was not read back: $(cat "$WORK/bpl-0.json" "$WORK/bpl-0.json.err")"
pushed_back
[ -z "$(alive_after 10)" ] || fail "4: with background-process-limit=0 the fixture's process still runs in the background"
read_back "$WORK/bpl-default.json" sim settings --device "$SERIAL" background-process-limit=default \
  || fail "4: background-process-limit=default failed or was not read back: $(cat "$WORK/bpl-default.json" "$WORK/bpl-default.json.err")"
pushed_back
[ -n "$(alive_after 5)" ] || fail "4: with the default limit the fixture's process was ended too, so 0 was not what ended it"
log "4: limit 0 ends the backgrounded process; the default keeps it"

log "C3-E-PASS"
