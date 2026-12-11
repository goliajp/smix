#!/usr/bin/env bash
# The emulator turned to landscape forty times, each answer held against
# what adb sees for five seconds after it (M8), the same again after the
# app was taken through the steps of the device check that came before a
# turn once seen to bounce back (M8-again), and how long a pushed
# notification takes to reach the app's notification list (M9, recorded
# only). Sourced by the device job.
#
# The trace is the device check's own (read-back-android-turn.sh): a
# screenshot, the window manager's rotations and the rotation settings
# once a second, and the window state and logcat kept whenever a tall
# screenshot follows a wide one. The control turns the display back
# itself 300 ms after a landscape answer; a trace that does not read that
# as a turn back prints MEASURE-UNJUDGED.
#
# The job sets SMIX, OUT, SERIAL (from smix's answer when it booted the
# AVD) and has installed the fixture; these functions bring the runner up.
# shellcheck disable=SC2034  # WORK, AND and DEV are read by the sourced trace

TURN_LIB="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=SCRIPTDIR/read-back-measure-boot.sh
source "$TURN_LIB/read-back-measure-boot.sh"
# shellcheck source=SCRIPTDIR/read-back-checks.sh
source "$TURN_LIB/read-back-checks.sh"
# shellcheck source=SCRIPTDIR/read-back-android-turn.sh
source "$TURN_LIB/read-back-android-turn.sh"

TURN_ROUNDS=40
TURN_BACK_MS=300
PUSH_ROUNDS=10
PUSH_WATCH_MS=30000

load1() { sysctl -n vm.loadavg | awk '{print $2}'; }

# turn_tall_within <secs>: a screenshot taller than wide within that long
turn_tall_within() {
  local end=$((SECONDS + $1)) shape
  while [ "$SECONDS" -lt "$end" ]; do
    MADB_AVD="$AND" madb_round "$SERIAL"
    shape="$(turn_adb 20 exec-out screencap -p 2>/dev/null | python3 -c '
import struct, sys
print("%dx%d" % struct.unpack(">II", sys.stdin.buffer.read(24)[16:24]))' 2>/dev/null)"
    ! shape_is tall "$shape" || return 0
    sleep 0.5
  done
  return 1
}

# turn_back_control <id>: `sim orientation portrait`, TURN_BACK_MS after
# the landscape answer at TURN_ANSWERED_MS
turn_back_control() {
  local wait_ms=$((TURN_ANSWERED_MS + TURN_BACK_MS - $(now_ms)))
  [ "$wait_ms" -le 0 ] || sleep "0.$(printf '%03d' "$wait_ms")"
  msmix "$1-control-back" 60 sim orientation portrait --device "$SERIAL" --runner-port "$TURN_PORT"
}

# turn_once <id> <round> [command…]: one turn to landscape, traced, then back
turn_once() {
  local id="$1" r="$2" rc verified b0
  shift 2
  msmix "$id-$r" 120 sim orientation landscape --device "$SERIAL" --runner-port "$TURN_PORT"
  TURN_ANSWERED_MS="$(now_ms)" rc="$RC" b0="${TURN_BOUNCES:-0}"
  verified="$(mfield "$id-$r" 'r["verified"]')"
  turn_trace "$@"
  TURN_BOUNCED=$((TURN_BOUNCES - b0))
  reading "$id round=$r exit=$rc verified=${verified:-none} wide=$WIDE tall=$TALL unread=$UNREAD bounced=$TURN_BOUNCED trace=\"$TRACE\""
  msmix "$id-$r-back" 120 sim orientation portrait --device "$SERIAL" --runner-port "$TURN_PORT"
  turn_tall_within 15 || reading "$id round=$r back_exit=$RC no screenshot within 15 s is taller than wide"
}

# turn_series <id>: the control, then TURN_ROUNDS turns, then their count
turn_series() {
  local id="$1" r bounced=0 unread=0
  turn_once "$id" control turn_back_control "$id"
  if [ "$TURN_BOUNCED" -ge 1 ]; then
    reading "$id-control turned back ${TURN_BACK_MS} ms after the answer: the trace read $TURN_BOUNCED turn(s) back"
  else
    unjudged "$id the control turned the display back ${TURN_BACK_MS} ms after the landscape answer and the trace did not read a turn back: $TRACE"
  fi
  for r in $(seq 1 "$TURN_ROUNDS"); do
    turn_once "$id" "$r"
    [ "$TURN_BOUNCED" = 0 ] || bounced=$((bounced + 1))
    [ "$UNREAD" = 0 ] || unread=$((unread + 1))
  done
  reading "$id rounds=$TURN_ROUNDS bounced=$bounced rounds_with_unread_screenshots=$unread"
}

# turn_runner_up: the runner on a free port of this machine, as TURN_PORT
turn_runner_up() {
  TURN_PORT="$(free_port)"
  runner_up_on "$TURN_PORT" || { unjudged "$1 runner up exit $RC on port $TURN_PORT"; return 1; }
}

# measure_turn: M8 on the fixture's first screen, then the push readings
measure_turn() {
  WORK="$OUT" AND="$MADB_AVD" DEV="$SERIAL"
  reading "M8 load1_start=$(load1)"
  turn_runner_up M8 || return 0
  msmix M8-launch 120 sim launch --device "$SERIAL" --app "$FIXTURE_PKG"
  turn_series M8
  reading "M8 load1_end=$(load1)"
  measure_push
}

# the steps the device check took before the turn that bounced back, in its
# order: appearance there and back, the runner, twenty terminate-and-launch
# rounds with a tree read after each, the fill, the keyboard, the submit,
# and the scrolling screen there and back
turn_again_steps() {
  local was other i
  msmix EARLIER-APPEARANCE-READ 90 sim settings --device "$SERIAL"
  was="$(mfield EARLIER-APPEARANCE-READ 'r["settings"]["appearance"]')"
  case "$was" in light) other=dark ;; *) other=light ;; esac
  msmix EARLIER-APPEARANCE 120 sim settings --device "$SERIAL" "appearance=$other"
  msmix EARLIER-APPEARANCE-BACK 120 sim settings --device "$SERIAL" "appearance=${was:-light}"
  turn_runner_up M8-again || return 1
  for i in $(seq 1 20); do
    msmix "EARLIER-TERMINATE-$i" 90 sim terminate --device "$SERIAL" --app "$FIXTURE_PKG"
    msmix "EARLIER-TREE-GONE-$i" 60 tree --device "$SERIAL" --runner-port "$TURN_PORT"
    msmix "EARLIER-LAUNCH-$i" 120 sim launch --device "$SERIAL" --app "$FIXTURE_PKG"
    msmix "EARLIER-TREE-$i" 60 tree --device "$SERIAL" --runner-port "$TURN_PORT"
  done
  msmix EARLIER-FILL 120 fill id:fixture_input --text "read back 27" --device "$SERIAL" --runner-port "$TURN_PORT"
  msmix EARLIER-HIDE-KEYBOARD 90 hide-keyboard --device "$SERIAL" --runner-port "$TURN_PORT"
  msmix EARLIER-TAP-SUBMIT 120 tap id:fixture_submit --device "$SERIAL" --runner-port "$TURN_PORT"
  msmix EARLIER-TAP-OPEN 120 tap label:open-scroll --device "$SERIAL" --runner-port "$TURN_PORT"
  msmix EARLIER-TAP 120 tap id:scroll_row_0 --device "$SERIAL" --runner-port "$TURN_PORT"
  msmix EARLIER-SCROLL 240 scroll id:scroll_row_30 --direction down --device "$SERIAL" --runner-port "$TURN_PORT"
  msmix EARLIER-TAP-SCROLLED 120 tap id:scroll_row_30 --device "$SERIAL" --runner-port "$TURN_PORT"
  msmix EARLIER-SWIPE 90 swipe --direction down --device "$SERIAL" --runner-port "$TURN_PORT"
  msmix EARLIER-BACK 90 press-key back --device "$SERIAL" --runner-port "$TURN_PORT"
}

# measure_turn_again: M8-again, the forty turns after the steps above
measure_turn_again() {
  local f
  WORK="$OUT" AND="$MADB_AVD" DEV="$SERIAL"
  reading "M8-again load1_start=$(load1)"
  turn_again_steps || return 0
  for f in "$OUT"/EARLIER-*.json; do
    reading "M8-again step=$(basename "$f" .json) said=$(one_line "$f")"
  done
  turn_series M8-again
  reading "M8-again load1_end=$(load1)"
}

# push_listed <title>: `sim notification list` has one with the title
push_listed() {
  "$SMIX" sim notification list --device "$SERIAL" --app "$FIXTURE_PKG" --json >"$OUT/M9-list.json" 2>/dev/null &&
    python3 -c 'import json, sys
sys.exit(0 if any(n.get("title") == sys.argv[2] for n in json.load(open(sys.argv[1]))["notifications"]) else 1)' \
      "$OUT/M9-list.json" "$1" 2>/dev/null
}

# measure_push: ten pushes, each followed by a read of the list every 100 ms
measure_push() {
  local k t0 t listed n root rc
  MADB_AVD="$AND" madb_round "$SERIAL"
  root="$(MADB_DEADLINE=10 madb_read "$SERIAL" shell su 0 id -u 2>/dev/null | tr -d '\r\n')"
  if [ "$root" != 0 ]; then
    unjudged "M9-push not run: su 0 id -u says '$root', and the device check pushes only on a root shell"
    return 0
  fi
  msmix M9-grant 90 sim permission --device "$SERIAL" --app "$FIXTURE_PKG" notifications grant
  reading "M9-push grant exit=$RC said=$(one_line "$OUT/M9-grant.json")"
  for k in $(seq 1 "$PUSH_ROUNDS"); do
    printf '{"message":{"notification":{"title":"Measure %s","body":"one"},"data":{"kind":"measure"}}}' "$k" >"$OUT/M9-push-$k.payload.json"
    msmix "M9-push-$k" 90 sim push --device "$SERIAL" --app "$FIXTURE_PKG" --payload "$OUT/M9-push-$k.payload.json"
    rc="$RC" t0="$(now_ms)" listed=none n=0
    : >"$OUT/M9-push-$k.ticks"
    while t=$(($(now_ms) - t0)) && [ "$t" -lt "$PUSH_WATCH_MS" ]; do
      n=$((n + 1))
      echo "$t" >>"$OUT/M9-push-$k.ticks"
      if push_listed "Measure $k"; then listed=$t && break; fi
      sleep 0.1
    done
    reading "M9-push round=$k push_exit=$rc listed_after_ms=$listed reads=$n $(tick_intervals "$OUT/M9-push-$k.ticks")"
  done
}
