#!/usr/bin/env bash
# A tap by id reaches an Android control that sticks out past the screen's
# edge.
#
# The fixture's edge screen has a View button placed most of the way past
# the right edge with `translationX`, as a consumer's docked floating
# button is: its whole frame is wider than the part that shows. The host
# used to hand the runner the whole frame and the runner compared it with
# the part that shows, so the button read as moved before every touch and
# the tap gave up with "kept moving" after 5 s.
#   0. the premise: the tree has the button's shown part narrower than its
#      frame
#   1. `smix tap id:edge_button` counts one click
#   2. back on screen but for its last few pixels, a second tap counts one
#      more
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

log()  { printf '[c3-c] %s\n' "$*" >&2; }
fail() { printf '[c3-c] FAIL: %s\n' "$*" >&2; exit 1; }
cannot_judge() { printf '[c3-c] CANNOT JUDGE: %s\n' "$*" >&2; exit 2; }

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
with_deadline 60 "${ANDROID_HOME:-$HOME/Library/Android/sdk}/platform-tools/adb" -s "$SERIAL" shell am start -S -W -n dev.smix.fixture/.EdgeActivity >/dev/null 2>&1 \
  || cannot_judge "could not open the fixture's edge screen"

# `count` the button's clicks; `widths` its frame's width and its shown width
look() {
  "$SMIX" tree --device "$SERIAL" --runner-port "$PORT" --platform android --json 2>/dev/null | python3 -c '
import json, sys
def walk(n):
    i = n.get("identifier") or ""
    if i.endswith("edge_count"):
        print("count=" + (n.get("text") or n.get("label") or "").split()[-1])
    if i.endswith("edge_button"):
        b, v = n["bounds"], n.get("visibleBounds") or n["bounds"]
        print("widths=%d %d" % (round(b["w"]), round(v["w"])))
    for c in n.get("children") or []:
        walk(c)
walk(json.load(sys.stdin)["root"])'
}
of() { sed -n "s/^$1=//p" "$2"; }
# `am start -W` returns before the screen is drawn: wait for the count
for _ in $(seq 1 20); do
  look > "$WORK/before"
  [ -n "$(of count "$WORK/before")" ] && [ -n "$(of widths "$WORK/before")" ] && break
  sleep 0.5
done
[ -n "$(of widths "$WORK/before")" ] || cannot_judge "the edge screen shows no edge_button after 10 s"
[ "$(of count "$WORK/before")" = 0 ] || cannot_judge "the edge screen opened with $(of count "$WORK/before") clicks, not 0"

log "0. the button shows less of itself than its frame"
read -r whole shown <<< "$(of widths "$WORK/before")"
[ "$shown" -lt "$whole" ] || cannot_judge "edge_button shows ${shown} of ${whole} wide: it does not stick out, so this proves nothing"
log "frame ${whole} wide, ${shown} of it on screen"

tap_counts() {
  with_deadline 60 "$SMIX" tap --device "$SERIAL" --runner-port "$PORT" --platform android "id:edge_button" \
    >/dev/null 2>"$WORK/tap.err" || fail "$1: tap on edge_button failed: $(grep -m1 -i -E 'error|kept moving' "$WORK/tap.err")"
  for _ in $(seq 1 10); do
    look > "$WORK/a"
    [ "$(of count "$WORK/a")" = "$2" ] && return 0
    sleep 0.3
  done
  fail "$1: after the tap edge_button counts $(of count "$WORK/a"), not $2"
}

log "1. a tap by id on the button past the edge is one click"
tap_counts 1 1
log "one click"

log "2. back on screen but for a few pixels, a tap is one more"
with_deadline 60 "$SMIX" tap --device "$SERIAL" --runner-port "$PORT" --platform android "id:edge_inset" >/dev/null 2>&1 \
  || cannot_judge "could not bring the button back on screen"
tap_counts 2 2
log "two clicks"

log "C3-C-PASS (a control past the edge takes a tap)"
