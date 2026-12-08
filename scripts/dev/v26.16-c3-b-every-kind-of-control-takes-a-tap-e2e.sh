#!/usr/bin/env bash
# An Android tap is one click to every kind of control an app takes a tap
# with, and a double tap is one double tap.
#
# A tap holds the finger down one frame, not the 100 ms `UiDevice.click`
# holds it. The fixture's press screen counts each control's clicks apart:
# a View button, a plain View with a click listener, a check box, a Compose
# button, `clickable`, `detectTapGestures`, a `combinedClickable` that also
# takes long presses, a button in a web page, and a `combinedClickable`
# that takes a double tap apart from a single one.
#   1. `smix tap` on each of the eight counts one click on it, none on any
#      other, and no long press
#   2. `doubleTapOn` counts one double tap and no single tap
#
# Exit: 0 judged and passed, 1 judged and failed, 2 could not judge.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
source "$ROOT/scripts/lib/e2e-binary.sh"
source "$ROOT/scripts/lib/gate-port.sh"
source "$ROOT/scripts/lib/deadline.sh"
source "$ROOT/scripts/lib/e2e-devices.sh"
source "$ROOT/scripts/lib/judged-run.sh"
ALIAS="$E2E_ANDROID"
APK="$ROOT/test-fixtures/android-app/app/build/outputs/apk/debug/app-debug.apk"
WORK="$(mktemp -d)"
PORT=""
gate_free_port PORT

log()  { printf '[c3-b] %s\n' "$*" >&2; }
fail() { printf '[c3-b] FAIL: %s\n' "$*" >&2; exit 1; }
cannot_judge() { printf '[c3-b] CANNOT JUDGE: %s\n' "$*" >&2; exit 2; }

SERIAL="" UP=0 WE_BOOTED=0
cleanup() {
  if [ "$UP" = 1 ]; then
    "$SMIX" runner down --platform android --device "$SERIAL" --runner-port "$PORT" >/dev/null 2>&1 || true
  fi
  if [ "$WE_BOOTED" = 1 ]; then "$SMIX" sim shutdown --device "$ALIAS" >/dev/null 2>&1 || true; fi
  rm -rf "${WORK:?}"
}
trap cleanup EXIT

[ -f "$APK" ] || cannot_judge "no fixture apk — run: bash scripts/dev/build-android-fixture.sh"

if ! SERIAL="$("$SMIX" sim resolve --device "$ALIAS" 2>/dev/null | tail -1)" || [ -z "$SERIAL" ]; then
  WE_BOOTED=1
  with_deadline 300 "$SMIX" sim boot --device "$ALIAS" >/dev/null 2>&1 || cannot_judge "sim boot --device $ALIAS"
  SERIAL="$("$SMIX" sim resolve --device "$ALIAS" 2>/dev/null | tail -1)"
fi
case "$SERIAL" in emulator-*) : ;; *) cannot_judge "$ALIAS is '$SERIAL', not an emulator" ;; esac
with_deadline 180 "$SMIX" sim install --device "$ALIAS" "$APK" >/dev/null 2>&1 || fail "sim install"
with_deadline 300 "$SMIX" runner up --device "$ALIAS" --platform android --runner-port "$PORT" >"$WORK/up.log" 2>&1 \
  || fail "runner up: $(tail -3 "$WORK/up.log")"
UP=1
with_deadline 60 "${ANDROID_HOME:-$HOME/Library/Android/sdk}/platform-tools/adb" -s "$SERIAL" shell am start -W -n dev.smix.fixture/.PressActivity >/dev/null 2>&1 \
  || cannot_judge "could not open the fixture's press screen"

# the counts line as `name=count` words, one per line
counts() {
  "$SMIX" tree --device "$SERIAL" --runner-port "$PORT" --platform android --json 2>/dev/null | python3 -c '
import json, sys
def walk(n):
    if n.get("identifier") == "press_counts":
        words = (n.get("text") or n.get("label") or "").split()
        for k, v in zip(words[::2], words[1::2]):
            print(f"{k}={v}")
        return True
    return any(walk(c) for c in n.get("children") or [])
walk(json.load(sys.stdin)["root"])'
}
of() { sed -n "s/^$1=//p" "$2"; }
# `am start -W` returns before the screen is drawn: wait for its counts
for _ in $(seq 1 20); do
  counts > "$WORK/before"
  [ -s "$WORK/before" ] && break
  sleep 0.5
done
[ -s "$WORK/before" ] || cannot_judge "the press screen shows no counts after 10 s"
[ "$(wc -l < "$WORK/before" | tr -d ' ')" = 11 ] || cannot_judge "the press screen shows $(wc -l < "$WORK/before" | tr -d ' ') counts, not 11"

log "1. a tap is one click to each of eight kinds of control"
judged=0
for kind in vbtn vview vcheck cbtn cclick ctap ccombined web; do
  counts > "$WORK/b"
  with_deadline 60 "$SMIX" tap --device "$SERIAL" --runner-port "$PORT" --platform android "id:press_$kind" \
    >/dev/null 2>"$WORK/tap.err" || fail "1: tap on press_$kind failed: $(grep -m1 -i error "$WORK/tap.err")"
  # a web page's click reaches the app through the page's script: let it
  for _ in $(seq 1 10); do
    counts > "$WORK/a"
    [ "$(of "$kind" "$WORK/a")" != "$(of "$kind" "$WORK/b")" ] && break
    sleep 0.3
  done
  while IFS='=' read -r name was; do
    now="$(of "$name" "$WORK/a")"
    want="$was"
    [ "$name" = "$kind" ] && want=$((was + 1))
    [ "$now" = "$want" ] || fail "1: after a tap on press_$kind, $name counts $now, not $want"
  done < "$WORK/b"
  judged=$((judged + 1))
done
[ "$judged" = 8 ] || fail "1: judged $judged kinds, not 8"
log "eight kinds, one click each, no long press"

log "2. doubleTapOn is one double tap and no single tap"
counts > "$WORK/b"
printf 'appId: dev.smix.fixture\n---\n- doubleTapOn:\n    id: press_cdouble\n' > "$WORK/double.yaml"
SMIX_RUNNER_PORT="$PORT" with_deadline 120 "$SMIX_RUN" --device "$SERIAL" --no-launch "$WORK/double.yaml" >/dev/null 2>&1 \
  || fail "2: doubleTapOn failed"
sleep 1
counts > "$WORK/a"
[ "$(of cdouble "$WORK/a")" = "$(( $(of cdouble "$WORK/b") + 1 ))" ] || fail "2: the double tap counts $(of cdouble "$WORK/a"), not one more than $(of cdouble "$WORK/b")"
[ "$(of csingle "$WORK/a")" = "$(of csingle "$WORK/b")" ] || fail "2: a double tap also counted $(of csingle "$WORK/a") single taps"
log "one double tap, no single tap"

log "C3-B-PASS (every kind of control takes a tap as one click)"
