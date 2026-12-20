# shellcheck shell=bash
# The emulator turned again and again, each answer held against what adb
# sees for the seconds after it. Sourced by the read-back e2e; uses its
# `ask`, `is`, `said`, `pass`, `flunk`, `note`, `until_ok`, `and_shape`.
#
# One screenshot right after the answer can agree with a display that
# turns back a moment later, so every round reads the display for
# TURN_TRACE_LOOKS seconds: `verified: true` holds only when every
# screenshot of the round is wider than tall, and `unread` only when one of
# them is not. A turn read otherwise than asked exits 1 and fails the round.

TURN_TRACE_LOOKS=5
# seconds between one look's end and the next look
TURN_LOOK_PAUSE_S=1
# shellcheck source=read-back-measure-adb.sh
source "$(dirname "${BASH_SOURCE[0]}")/read-back-measure-adb.sh"

# turn_adb <secs> <adb arguments…>: a read of the emulator this run booted,
# by its serial, under a deadline, through madb_read with the run's own
# AVD name as the one the serial must report
# shellcheck disable=SC2153  # SERIAL and AND are the sourcing script's
turn_adb() {
  local secs="$1"
  shift
  MADB_AVD="$AND" MADB_DEADLINE="$secs" madb_read "$SERIAL" "$@"
}

# turn_trace [command…]: the display once a second from now, as adb reads
# it — the screenshot's size, the rotation the window manager holds, what
# the app in front asks for and the user's rotation. TRACE is the readings;
# WIDE, TALL and UNREAD count the screenshots, TURN_BOUNCES the times a
# tall screenshot followed a wide one. A command given is run once, right
# after the first look that reads the display wide (a measurement's
# control turns the display back with it: one look takes 0.5-1 s, so a
# turn back at a fixed few hundred ms lands before the first look and is
# never seen). TRACE_GAPS is the milliseconds between successive
# screenshots: a turn back shorter than one gap may be missed, one longer
# than the largest gap is seen. With TURN_ANSWERED_MS set (the moment the
# turn answered), TRACE_FIRST_MS is how long after it the first screenshot
# was taken: what happens before that is not seen at all. TRACE_FIRST is
# wide or tall, the first screenshot that could be read.
# shellcheck disable=SC2120  # the turn measurement's control passes one
turn_trace() {
  local i shape wm acc usr wide_at="" acted="" at last=""
  TRACE="" WIDE=0 TALL=0 UNREAD=0 TURN_BOUNCES=$((${TURN_BOUNCES:-0})) TRACE_GAPS="" TRACE_FIRST_MS=- TRACE_FIRST=""
  for i in $(seq 0 "$TURN_TRACE_LOOKS"); do
    # TURN_ON_UNANSWERED, when set, runs when the look's console did not answer its name
    MADB_AVD="$AND" madb_round "$SERIAL" || ${TURN_ON_UNANSWERED:-:}
    # the screenshot's moment, right before it is asked for
    at="$(perl -MTime::HiRes=time -e 'printf "%d\n", time * 1000')"
    [ -z "$last" ] || TRACE_GAPS="$TRACE_GAPS $((at - last))"
    # shellcheck disable=SC2034  # read by the turn measurement that sources this
    [ "$i" != 0 ] || [ -z "${TURN_ANSWERED_MS:-}" ] || TRACE_FIRST_MS=$((at - TURN_ANSWERED_MS))
    last="$at"
    shape=unread
    if turn_adb 20 exec-out screencap -p >"$WORK/trace.png" 2>/dev/null; then
      shape="$(python3 -c '
import struct, sys
w, h = struct.unpack(">II", open(sys.argv[1], "rb").read(24)[16:24])
print("%dx%d" % (w, h))' "$WORK/trace.png" 2>/dev/null)" || shape=unread
    fi
    if [ "$shape" = unread ] || [ -z "$shape" ]; then
      shape=unread UNREAD=$((UNREAD + 1))
    elif shape_is wide "$shape"; then
      WIDE=$((WIDE + 1)) TRACE_FIRST="${TRACE_FIRST:-wide}"
      [ -n "$wide_at" ] || wide_at=$i
    else
      # shellcheck disable=SC2034  # read by the turn measurement that sources this
      TALL=$((TALL + 1)) TRACE_FIRST="${TRACE_FIRST:-tall}"
      # tall again after a wide reading: the display turned back
      if [ -n "$wide_at" ]; then
        turn_bounce_evidence "$i" "$wide_at"
        wide_at=""
      fi
    fi
    # three reads, each one word per argument, filtered here: the wrapper
    # does not send a pipeline for the device's shell to run
    wm="$(turn_adb 10 shell dumpsys window displays 2>/dev/null \
      | grep -Eo 'mCurrentRotation=[A-Z_0-9]+|mLastOrientation=-?[0-9]+|mUserRotation=[A-Z_0-9]+|mUserRotationMode=[A-Z_0-9]+' | tr '\n' ' ')"
    acc="$(turn_adb 10 shell settings get system accelerometer_rotation 2>/dev/null | tr -d '\r\n')"
    usr="$(turn_adb 10 shell settings get system user_rotation 2>/dev/null | tr -d '\r\n')"
    [ -z "$wm$acc$usr" ] || wm="${wm}accelerometer_rotation=$acc user_rotation=$usr"
    TRACE="$TRACE | +${i}s $shape ${wm:-window manager unread}"
    if [ -z "$acted" ] && [ $# -gt 0 ] && shape_is wide "$shape"; then
      acted=1
      "$@"
      TRACE="$TRACE | after +${i}s (the first wide look) ran: $*"
      # the gap that held the command is not a gap the instrument reads at
      last=""
    fi
    [ "$i" = "$TURN_TRACE_LOOKS" ] || sleep "$TURN_LOOK_PAUSE_S"
  done
}

# turn_bounce_evidence <second> <first-wide-second>: the window state and
# the last 200 lines of logcat at the moment the display turned back, kept
# under SMIX_E2E_EVIDENCE (or the run's work directory), named in TRACE
turn_bounce_evidence() {
  local dir="${SMIX_E2E_EVIDENCE:-$WORK}"
  TURN_BOUNCES=$((TURN_BOUNCES + 1))
  mkdir -p "$dir"
  turn_adb 10 shell dumpsys window displays >"$dir/turn-bounce-$TURN_BOUNCES-window.txt" 2>&1
  turn_adb 20 logcat -d -t 200 >"$dir/turn-bounce-$TURN_BOUNCES-logcat.txt" 2>&1
  TRACE="$TRACE | +${1}s turned back after the first wide reading at +${2}s; window state and logcat in $dir/turn-bounce-$TURN_BOUNCES-{window,logcat}.txt"
}

# turn_rounds <rounds>: `sim orientation landscape` and back, that many
# times; DEV and PORT name the emulator and its runner
turn_rounds() {
  local rounds="$1" r tag yes=0 untrue_yes=0 no=0 untrue_no=0 unjudged=0
  for r in $(seq 1 "$rounds"); do
    tag="AND-TURN-$r"
    ask "$tag" 120 sim orientation landscape --device "$DEV" --runner-port "$PORT"
    AND_TURNED=1
    # shellcheck disable=SC2119  # these rounds run no control
    turn_trace
    if [ "$RC" != 0 ] || ! is "$tag" 'r["ok"] is True and (r["verified"], r["readOutcome"]) in ((True, "matched"), (False, "unread"))'; then
      unjudged=$((unjudged + 1))
      flunk "$tag" "sim orientation landscape: exit $RC, expected exit 0 and matched, or unread :: $(said "$tag") :: adb saw$TRACE"
    elif [ "$UNREAD" != 0 ]; then
      unjudged=$((unjudged + 1))
      flunk "$tag" "[independent] $UNREAD of $((TURN_TRACE_LOOKS + 1)) screenshots could not be taken, so the answer is not judged :: $(said "$tag") :: adb saw$TRACE"
    elif is "$tag" 'r["verified"] is True'; then
      if [ "$TALL" = 0 ]; then
        yes=$((yes + 1))
        pass "$tag" "[independent] verified in $(cat "$WORK/$tag.took") s, and all $WIDE screenshots adb took over the next $TURN_TRACE_LOOKS s are wider than tall :: adb saw$TRACE"
      else
        untrue_yes=$((untrue_yes + 1))
        flunk "$tag" "[independent] the answer says verified, and $TALL of $((WIDE + TALL)) screenshots adb took over the next $TURN_TRACE_LOOKS s are not wider than tall :: $(said "$tag") :: adb saw$TRACE"
      fi
    elif [ "$TALL" != 0 ]; then
      no=$((no + 1))
      note "$tag" "[independent] the answer says unread in $(cat "$WORK/$tag.took") s, and $TALL of $((WIDE + TALL)) screenshots are not wider than tall :: $(said "$tag") :: adb saw$TRACE"
    else
      untrue_no=$((untrue_no + 1))
      flunk "$tag" "[independent] the answer says unread, and all $WIDE screenshots adb took over the next $TURN_TRACE_LOOKS s are wider than tall :: $(said "$tag") :: adb saw$TRACE"
    fi
    ask "$tag-BACK" 120 sim orientation portrait --device "$DEV" --runner-port "$PORT"
    if [ "$RC" != 0 ]; then
      flunk "$tag-BACK" "sim orientation portrait: exit $RC :: $(said "$tag-BACK")"
    elif until_ok 15 and_shape tall; then
      # shellcheck disable=SC2034  # read by the e2e's cleanup
      AND_TURNED=0
    else
      flunk "$tag-BACK" "sim orientation portrait: exit 0, and no screenshot within 15 s is taller than wide :: $(said "$tag-BACK") :: $SAW"
    fi
  done
  note AND-TURN-RATE "of $rounds turns to landscape: $yes verified with the display wide throughout, $untrue_yes verified while a screenshot was tall, $no unread with a tall screenshot, $untrue_no unread with the display wide throughout, $unjudged not judged"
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
