#!/usr/bin/env bash
# A tap reads the tree once and returns as soon as the touch is in, and is
# still a tap on the element it was aimed at.
#
# Two waits were taken out of every tap. The Android runner waited half a
# second for accessibility events to stop after each touch; the host read
# the tree a second time, 100 ms after the first, to see the target had
# stopped moving. The second reading now happens in the runner, the
# moment before the touch, against the frame the host aimed at.
#
#   1. Android, main thread busy every frame: a tree read straight after
#      each tap sees that tap's effect, each tap is one request, and no
#      settle wait is spent.
#   2. iOS: a UIKit button whose title carries its name is not taken for
#      a target that moved, and a button still sliding in on a pushed
#      screen is pressed once.
#
# Exit: 0 judged and passed, 1 judged and failed, 2 could not judge.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
source "$ROOT/scripts/lib/e2e-binary.sh"
source "$ROOT/scripts/lib/gate-port.sh"
source "$ROOT/scripts/lib/deadline.sh"
source "$ROOT/scripts/lib/e2e-devices.sh"
source "$ROOT/scripts/lib/judged-run.sh"
AND_ALIAS="$E2E_ANDROID"
IOS_ALIAS="$E2E_IOS"
APK="$ROOT/test-fixtures/android-app/app/build/outputs/apk/debug/app-debug.apk"
APP="$ROOT/test-fixtures/demo-app/build/SmixFixture.app"
WORK="$(mktemp -d)"
AND_PORT="" IOS_PORT=""
gate_free_port AND_PORT
gate_free_port IOS_PORT

log()  { printf '[c3-a] %s\n' "$*" >&2; }
fail() { printf '[c3-a] FAIL: %s\n' "$*" >&2; exit 1; }
cannot_judge() { printf '[c3-a] CANNOT JUDGE: %s\n' "$*" >&2; exit 2; }

SERIAL="" UDID="" AND_UP=0 IOS_UP=0 WE_BOOTED_AND=0 WE_BOOTED_IOS=0
cleanup() {
  if [ "$AND_UP" = 1 ]; then
    "$SMIX" runner down --platform android --device "$SERIAL" --runner-port "$AND_PORT" >/dev/null 2>&1 || true
  fi
  if [ "$IOS_UP" = 1 ]; then "$SMIX" runner down --device "$UDID" --runner-port "$IOS_PORT" >/dev/null 2>&1 || true; fi
  if [ "$WE_BOOTED_AND" = 1 ]; then "$SMIX" sim shutdown --device "$AND_ALIAS" >/dev/null 2>&1 || true; fi
  if [ "$WE_BOOTED_IOS" = 1 ]; then "$SMIX" sim shutdown --device "$UDID" >/dev/null 2>&1 || true; fi
  rm -rf "${WORK:?}"
}
trap cleanup EXIT

[ -f "$APK" ] || cannot_judge "no fixture apk — run: bash scripts/dev/build-android-fixture.sh"
[ -d "$APP" ] || cannot_judge "no iOS fixture — run: bash scripts/dev/build-fixture-app.sh"

# $1 device $2 port $3 platform $4 identifier: the node's text or label
text_of() {
  "$SMIX" tree --device "$1" --runner-port "$2" --platform "$3" --json 2>/dev/null | python3 -c '
import json, sys
want = sys.argv[1]
def walk(n):
    if isinstance(n, dict):
        if n.get("identifier") == want:
            print(n.get("text") or n.get("label") or n.get("value") or "")
            return True
        return any(walk(c) for c in n.get("children") or [])
walk(json.load(sys.stdin)["root"])' "$4"
}

# $1 file of SMIX_TIMING output: how many tap requests, and the settle span
taps_in() { grep -c 'http /tap-at-norm-coord$' "$1" || true; }
settle_ms() { sed -nE 's/^timing: +[0-9]+ ms +([0-9]+) ms  settle$/\1/p' "$1" | head -1; }

log "1. Android, busy main thread: each tap is seen at once, one request, no settle wait"
if ! SERIAL="$("$SMIX" sim resolve --device "$AND_ALIAS" 2>/dev/null | tail -1)" || [ -z "$SERIAL" ]; then
  WE_BOOTED_AND=1
  with_deadline 300 "$SMIX" sim boot --device "$AND_ALIAS" >/dev/null 2>&1 || cannot_judge "sim boot --device $AND_ALIAS"
  SERIAL="$("$SMIX" sim resolve --device "$AND_ALIAS" 2>/dev/null | tail -1)"
fi
case "$SERIAL" in emulator-*) : ;; *) cannot_judge "$AND_ALIAS is '$SERIAL', not an emulator" ;; esac
with_deadline 180 "$SMIX" sim install --device "$AND_ALIAS" "$APK" >/dev/null 2>&1 || fail "android sim install"
with_deadline 300 "$SMIX" runner up --device "$AND_ALIAS" --platform android --runner-port "$AND_PORT" >"$WORK/aup.log" 2>&1 \
  || fail "android runner up: $(tail -3 "$WORK/aup.log")"
AND_UP=1
printf 'appId: dev.smix.fixture\n---\n- launchApp\n' > "$WORK/alaunch.yaml"
SMIX_RUNNER_PORT="$AND_PORT" with_deadline 180 "$SMIX_RUN" --device "$SERIAL" "$WORK/alaunch.yaml" >/dev/null 2>&1 \
  || fail "android launchApp"
with_deadline 60 "${ANDROID_HOME:-$HOME/Library/Android/sdk}/platform-tools/adb" -s "$SERIAL" shell am start -W -n dev.smix.fixture/.HoldActivity --ez busy true >/dev/null 2>&1 \
  || cannot_judge "could not open the fixture's busy hold screen"
count() { text_of "$SERIAL" "$AND_PORT" android hold_result | sed -nE 's/.*clicked ([0-9]+).*/\1/p'; }
# `am start -W` returns before the screen is drawn: wait for its count
before=""
for _ in $(seq 1 20); do
  before="$(count)"
  [ -n "$before" ] && break
  sleep 0.5
done
[ -n "$before" ] || cannot_judge "the hold screen shows no click count after 10 s"
for i in 1 2 3 4 5; do
  SMIX_TIMING=1 with_deadline 60 "$SMIX" tap --device "$SERIAL" --runner-port "$AND_PORT" --platform android id:hold_plain \
    >/dev/null 2>"$WORK/atap.$i" || fail "1: tap $i failed: $(grep -m1 error "$WORK/atap.$i")"
  now="$(count)"
  [ "$now" = "$((before + i))" ] || fail "1: right after tap $i the screen shows $now clicks, not $((before + i))"
  [ "$(taps_in "$WORK/atap.$i")" = 1 ] || fail "1: tap $i took $(taps_in "$WORK/atap.$i") requests (refused as moved?)"
  s="$(settle_ms "$WORK/atap.$i")"
  [ -n "$s" ] && [ "$s" -lt 50 ] || fail "1: tap $i spent '${s:-no}' ms settling"
done
log "android: five taps, each seen at once, one request each, no settle wait"

log "2. iOS: a titled UIKit button and a button still sliding in are each pressed once"
UDID="$("$SMIX" sim resolve --device "$IOS_ALIAS" 2>/dev/null | tail -1)" || cannot_judge "no simulator registered as $IOS_ALIAS"
if [ "$(simulator_state "$UDID")" != Booted ]; then
  WE_BOOTED_IOS=1
  with_deadline 300 "$SMIX" sim boot --device "$IOS_ALIAS" >/dev/null 2>&1 || cannot_judge "sim boot --device $IOS_ALIAS"
fi
with_deadline 180 "$SMIX" sim install --device "$UDID" "$APP" >/dev/null 2>&1 || fail "ios sim install"
with_deadline 600 "$SMIX" runner up --device "$UDID" --app jp.golia.smix.fixture --runner-port "$IOS_PORT" >"$WORK/iup.log" 2>&1 \
  || fail "ios runner up: $(tail -3 "$WORK/iup.log")"
IOS_UP=1
printf 'appId: jp.golia.smix.fixture\n---\n- tapOn:\n    id: arrive-open\n- tapOn:\n    id: arrive-press\n' > "$WORK/arrive.yaml"
"$SMIX" sim terminate --device "$UDID" --app jp.golia.smix.fixture >/dev/null 2>&1 || true
"$SMIX" sim launch --device "$UDID" --app jp.golia.smix.fixture -- -arrive >/dev/null 2>&1 || fail "could not launch the fixture"
for _ in $(seq 1 20); do
  [ "$(text_of "$UDID" "$IOS_PORT" ios arrive-open)" = "Open slowly" ] && break
  sleep 0.5
done
[ "$(text_of "$UDID" "$IOS_PORT" ios arrive-open)" = "Open slowly" ] || cannot_judge "the -arrive screen never showed"
# raw run: the timing report is read from this run's own stderr
SMIX_TIMING=1 SMIX_RUNNER_PORT="$IOS_PORT" with_deadline 120 "$SMIX" run --device "$UDID" --no-launch "$WORK/arrive.yaml" \
  >"$WORK/arrive.out" 2>"$WORK/arrive.err" || fail "2: $(grep -m1 -E 'FAIL|error' "$WORK/arrive.out" "$WORK/arrive.err")"
[ "$(taps_in "$WORK/arrive.err")" = 2 ] || fail "2: two taps took $(taps_in "$WORK/arrive.err") requests"
sleep 2
c="$(text_of "$UDID" "$IOS_PORT" ios arrive-count)"
[ "$c" = "pressed 1" ] || fail "2: the arriving button says '$c', not 'pressed 1'"
log "ios: the titled button and the arriving one, one request each, pressed once"

log "C3-A-PASS (a tap reads the tree once and lands)"
