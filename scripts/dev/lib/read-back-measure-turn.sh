#!/usr/bin/env bash
# The emulator turned to landscape forty times over two jobs of twenty
# (measure_turn_a and measure_turn_b), each answer held against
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
# itself right after the trace first reads it wide; a trace that does not
# read that as a turn back prints MEASURE-UNJUDGED. One look takes 0.5-1 s,
# so a turn back at a fixed 300 ms after the answer landed before the
# first look and was never seen. Each round's reading carries the measured
# gaps between screenshots and how long after the answer the first one was
# taken: a turn back shorter than one gap may be missed, one longer than
# the largest gap is seen, and one that is over before the first
# screenshot is not seen at all; "no round bounced" holds only for turns
# back longer than the largest gap that start after the first screenshot.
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
PUSH_ROUNDS=10
PUSH_WATCH_MS=30000

load1() { sysctl -n vm.loadavg | awk '{print $2}'; }

# turn_tall_within <secs>: a screenshot taller than wide within that long;
# TURN_ON_UNANSWERED, when set, runs when a look's console did not answer
turn_tall_within() {
  local end=$((SECONDS + $1)) shape
  while [ "$SECONDS" -lt "$end" ]; do
    MADB_AVD="$AND" madb_round "$SERIAL" || ${TURN_ON_UNANSWERED:-:}
    shape="$(turn_adb 20 exec-out screencap -p 2>/dev/null | python3 -c '
import struct, sys
print("%dx%d" % struct.unpack(">II", sys.stdin.buffer.read(24)[16:24]))' 2>/dev/null)"
    ! shape_is tall "$shape" || return 0
    sleep 0.5
  done
  return 1
}

# turn_back_control <id>: `sim orientation portrait`, run by the trace
# right after its first wide look; kept apart from the round's own turn
# back after the trace (<id>-control-back)
turn_back_control() {
  msmix "$1-control-turned-back" 60 sim orientation portrait --device "$SERIAL" --runner-port "$TURN_PORT"
  TURN_CONTROL_BACK_RC="$RC"
}

# turn_stop_unanswered <step>: the series stops with exit 75 (no retry);
# armed only after the control, inside a round, which is not counted
turn_stop_unanswered() {
  printf 'MEASURE-STOP reason=after-control-unanswered step=%s\n' "$1"
  tally_round 1 || true
  exit 75
}

# turn_answered <tag>: after the control, a turn the runner did not answer
# stops the series
turn_answered() {
  [ -n "${TURN_ARMED:-}" ] && [ "$RC" != 0 ] || return 0
  ! grep -qs "no answer came back" "$OUT/$1.json" "$OUT/$1.err" || turn_stop_unanswered "$1"
}

# turn_gaps_summary: the gaps between screenshots every round so far, and
# the longest wait from an answer to its first screenshot, as
# gaps=<n> gap_ms_median=<ms> gap_ms_max=<ms> answer_to_first_look_ms_max=<ms>
turn_gaps_summary() {
  python3 -c 'import statistics, sys
g = sorted(int(x) for x in sys.argv[1].split())
f = sorted(int(x) for x in sys.argv[2].split() if x != "-")
print("gaps=%d gap_ms_median=%s gap_ms_max=%s answer_to_first_look_ms_max=%s" % (
    len(g), int(statistics.median(g)) if g else "-", g[-1] if g else "-", f[-1] if f else "-"))' "${TURN_ALL_GAPS:-}" "${TURN_ALL_FIRST:-}"
}

# turn_once <id> <round> [command…]: one turn to landscape, traced, then back
turn_once() {
  local id="$1" r="$2" rc verified b0 t0
  shift 2
  t0="$(now_ms)"
  msmix "$id-$r" 120 sim orientation landscape --device "$SERIAL" --runner-port "$TURN_PORT"
  turn_answered "$id-$r"
  TURN_ANSWERED_MS="$(now_ms)" rc="$RC" b0="${TURN_BOUNCES:-0}"
  verified="$(mfield "$id-$r" 'r["verified"]')"
  # after the control, a look whose console did not answer stops the series
  TURN_ON_UNANSWERED="${TURN_ARMED:+turn_stop_unanswered console-$id-$r}"
  turn_trace "$@"
  TURN_ON_UNANSWERED=""
  TURN_BOUNCED=$((TURN_BOUNCES - b0)) TURN_ALL_GAPS="${TURN_ALL_GAPS:-}$TRACE_GAPS" TURN_ALL_FIRST="${TURN_ALL_FIRST:-} $TRACE_FIRST_MS"
  reading "$id round=$r exit=$rc verified=${verified:-none} wide=$WIDE tall=$TALL unread=$UNREAD bounced=$TURN_BOUNCED answer_to_first_look_ms=$TRACE_FIRST_MS gaps_ms=\"${TRACE_GAPS# }\" trace=\"$TRACE\""
  msmix "$id-$r-back" 120 sim orientation portrait --device "$SERIAL" --runner-port "$TURN_PORT"
  turn_answered "$id-$r-back"
  TURN_ON_UNANSWERED="${TURN_ARMED:+turn_stop_unanswered console-$id-$r-back}"
  turn_tall_within 15 || reading "$id round=$r back_exit=$RC no screenshot within 15 s is taller than wide"
  TURN_ON_UNANSWERED=""
  # a round counts when the turn answered 0 and at least one screenshot was read
  TURN_ROUND_COUNTS=1
  [ "$rc" != 0 ] || [ $((WIDE + TALL)) = 0 ] || TURN_ROUND_COUNTS=0
  TURN_ROUND_MS=$(($(now_ms) - t0))
  [ "$TURN_ROUND_MS" -le "${TURN_LONGEST_MS:-0}" ] || TURN_LONGEST_MS=$TURN_ROUND_MS
  reading "$id round=$r round_ms=$TURN_ROUND_MS"
}

# turn_control: require both successful control commands and a wide-to-tall trace.
turn_control() {
  local id="$1" TURN_CONTROL_BACK_RC=not-run
  turn_once "$id" control turn_back_control "$id"
  if [ "$TURN_CONTROL_BACK_RC" = not-run ]; then
    unjudged "$id the display never read wide in the control round, so the control did not run: $TRACE"
  elif [ "$TURN_CONTROL_BACK_RC" != 0 ] || [ "$TURN_ROUND_COUNTS" != 0 ]; then
    unjudged "$id a control turn did not succeed (portrait exit=$TURN_CONTROL_BACK_RC): $TRACE"
  elif [ "$TURN_BOUNCED" -ge 1 ]; then
    reading "$id-control turned back right after the first wide look: the trace read $TURN_BOUNCED turn(s) back"
    control_judged
    return 0
  else
    unjudged "$id the control turned the display back right after the first wide look and the trace did not read a turn back: $TRACE"
  fi
  return 1
}

# The second job keeps raw observations. Only its matching first job
# can establish the control needed to judge the combined series.
turn_series() {
  local id="$1" from="$2" to="$3" r bounced=0 unread=0 done=0 control=external
  TURN_ARMED="" TURN_LONGEST_MS=0
  if [ "${4:-}" = control ]; then
    if turn_control "$id"; then control=matched; else control=unjudged; fi
  else
    unjudged "$id this job did not run a control; judge these observations only with the matching first job's control"
  fi
  TURN_ARMED=1
  for r in $(seq "$from" "$to"); do
    # between two rounds: the next one must fit, estimated by the longest so far
    if [ "$TURN_LONGEST_MS" != 0 ] && ! measure_room "$done" $((to - from + 1)) "$TURN_LONGEST_MS"; then
      reading "$id rounds=$from-$((from + done - 1)) of=$TURN_ROUNDS partial=yes bounced=$bounced rounds_with_unread_screenshots=$unread control=$control resolution: $(turn_gaps_summary)"
      exit 75
    fi
    round_started
    turn_once "$id" "$r"
    if [ "$control" != matched ] && [ "$TURN_ROUND_COUNTS" = 0 ]; then
      tally_round 2 || true
    else
      tally_round "$TURN_ROUND_COUNTS" || true
    fi
    done=$((done + 1))
    [ "$TURN_BOUNCED" = 0 ] || bounced=$((bounced + 1))
    [ "$UNREAD" = 0 ] || unread=$((unread + 1))
  done
  TURN_ARMED=""
  reading "$id rounds=$from-$to of=$TURN_ROUNDS bounced=$bounced rounds_with_unread_screenshots=$unread control=$control resolution: $(turn_gaps_summary); a turn back shorter than one gap may be missed, one longer than gap_ms_max is seen"
}

# turn_runner_up: the runner on a free port of this machine, as TURN_PORT
turn_runner_up() {
  TURN_PORT="$(free_port)" MADB_RUNNER_PORT="$TURN_PORT"
  runner_up_on "$TURN_PORT" || { unjudged "$1 runner up exit $RC on port $TURN_PORT"; return 1; }
}

# turn_start <id>: the runner up and the fixture launched on its first
# screen, the state a series of turns starts from
turn_start() {
  # the first job turns 1 to TURN_HALF, the second the rest
  WORK="$OUT" AND="$MADB_AVD" DEV="$SERIAL" TURN_HALF=$((TURN_ROUNDS / 2))
  reading "$1 load1_start=$(load1)"
  turn_runner_up "$1" || return 1
  msmix "$1-launch" 120 sim launch --device "$SERIAL" --app "$FIXTURE_PKG"
}

# turn_b_start <id>: the second job's emulator put in the state the first
# job's twentieth turn left: the runner up, the fixture on its first
# screen, the display turned back to portrait
turn_b_start() {
  local launched
  turn_start "$1" || return 1
  launched="$RC"
  msmix "$1-portrait" 120 sim orientation portrait --device "$SERIAL" --runner-port "$TURN_PORT"
  reading "$1 turns-from=$((TURN_HALF + 1)) re-established the state turn $TURN_HALF left in the other job: runner up on $TURN_PORT, launch_exit=$launched, portrait_exit=$RC; judged by that job's control"
}

# measure_turn_a: M8's control and turns 1 to 20 on the fixture's first screen
measure_turn_a() {
  turn_start M8 || return "$MEASURE_NOT_COUNTED_RC"
  turn_series M8 1 "$TURN_HALF" control
  reading "M8 load1_end=$(load1)"
}

# measure_turn_b: M8's turns 21 to 40, then the push readings
measure_turn_b() {
  turn_b_start M8 || return "$MEASURE_NOT_COUNTED_RC"
  turn_series M8 $((TURN_HALF + 1)) "$TURN_ROUNDS"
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
    turn_again_setup_read "EARLIER-TERMINATE-$i" verified || return 1
    msmix "EARLIER-TREE-GONE-$i" 60 tree --device "$SERIAL" --runner-port "$TURN_PORT"
    turn_again_setup_read "EARLIER-TREE-GONE-$i" ok || return 1
    msmix "EARLIER-LAUNCH-$i" 120 sim launch --device "$SERIAL" --app "$FIXTURE_PKG"
    turn_again_setup_read "EARLIER-LAUNCH-$i" verified || return 1
    msmix "EARLIER-TREE-$i" 60 tree --device "$SERIAL" --runner-port "$TURN_PORT"
    turn_again_setup_read "EARLIER-TREE-$i" ok || return 1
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

turn_again_setup_read() {
  local tag=$1 field=$2
  if [ "$RC" = 0 ] && jq -e --arg field "$field" '.ok == true and .[$field] == true' "$OUT/$tag.json" >/dev/null; then
    return 0
  fi
  unjudged "M8-again stopped before the series: $tag exit=$RC did not read $field=true"
  return 1
}

# turn_again_start: the steps above, then each step's answer
turn_again_start() {
  local f
  WORK="$OUT" AND="$MADB_AVD" DEV="$SERIAL" TURN_HALF=$((TURN_ROUNDS / 2))
  reading "M8-again load1_start=$(load1)"
  turn_again_steps || return 1
  for f in "$OUT"/EARLIER-*.json; do
    reading "M8-again step=$(basename "$f" .json) said=$(one_line "$f")"
  done
}

# measure_turn_again_a: M8-again, the steps, the control and turns 1 to 20
measure_turn_again_a() {
  turn_again_start || return "$MEASURE_NOT_COUNTED_RC"
  turn_series M8-again 1 "$TURN_HALF" control
  reading "M8-again load1_end=$(load1)"
}

# measure_turn_again_b: the same steps taken the same way on the second
# job's emulator, then turns 21 to 40
measure_turn_again_b() {
  turn_again_start || return "$MEASURE_NOT_COUNTED_RC"
  reading "M8-again turns-from=$((TURN_HALF + 1)) re-established by the same steps; judged by the other job's control"
  turn_series M8-again $((TURN_HALF + 1)) "$TURN_ROUNDS"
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
