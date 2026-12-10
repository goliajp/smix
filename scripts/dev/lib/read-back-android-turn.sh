# shellcheck shell=bash
# The emulator turned again and again, each answer held against what adb
# sees for the seconds after it. Sourced by the read-back e2e; uses its
# `ask`, `is`, `said`, `pass`, `flunk`, `note`, `until_ok`, `and_shape`.
#
# One screenshot right after the answer can agree with a display that
# turns back a moment later, so every round reads the display for
# TURN_TRACE_LOOKS seconds: `verified: true` holds only when every
# screenshot of the round is wider than tall, and `verified: false` only
# when one of them is not.

TURN_TRACE_LOOKS=5

# turn_trace: the display once a second from now, as adb reads it — the
# screenshot's size, the rotation the window manager holds, what the app
# in front asks for and the user's rotation. TRACE is the readings; WIDE,
# TALL and UNREAD count the screenshots.
turn_trace() {
  local i shape wm
  TRACE="" WIDE=0 TALL=0 UNREAD=0
  for i in $(seq 0 "$TURN_TRACE_LOOKS"); do
    shape=unread
    if with_deadline 20 adb -s "$SERIAL" exec-out screencap -p >"$WORK/trace.png" 2>/dev/null; then
      shape="$(python3 -c '
import struct, sys
w, h = struct.unpack(">II", open(sys.argv[1], "rb").read(24)[16:24])
print("%dx%d" % (w, h))' "$WORK/trace.png" 2>/dev/null)" || shape=unread
    fi
    if [ "$shape" = unread ] || [ -z "$shape" ]; then
      shape=unread UNREAD=$((UNREAD + 1))
    elif shape_is wide "$shape"; then
      WIDE=$((WIDE + 1))
    else
      TALL=$((TALL + 1))
    fi
    # shellcheck disable=SC2016  # the device's shell expands these
    wm="$(with_deadline 10 adb -s "$SERIAL" shell 'dumpsys window displays | grep -Eo "mCurrentRotation=[A-Z_0-9]+|mLastOrientation=-?[0-9]+|mUserRotation=[A-Z_0-9]+|mUserRotationMode=[A-Z_0-9]+" | tr "\n" " "; echo accelerometer_rotation=$(settings get system accelerometer_rotation) user_rotation=$(settings get system user_rotation)' 2>/dev/null | tr '\n' ' ')"
    TRACE="$TRACE | +${i}s $shape ${wm:-window manager unread}"
    [ "$i" = "$TURN_TRACE_LOOKS" ] || sleep 1
  done
}

# turn_rounds <rounds>: `sim orientation landscape` and back, that many
# times; DEV and PORT name the emulator and its runner
turn_rounds() {
  local rounds="$1" r tag yes=0 untrue_yes=0 no=0 untrue_no=0 unjudged=0
  for r in $(seq 1 "$rounds"); do
    tag="AND-TURN-$r"
    ask "$tag" 120 sim orientation landscape --device "$DEV" --runner-port "$PORT"
    AND_TURNED=1
    turn_trace
    if [ "$RC" != 0 ] || ! is "$tag" 'r["ok"] is True and isinstance(r["verified"], bool)'; then
      unjudged=$((unjudged + 1))
      flunk "$tag" "sim orientation landscape: exit $RC, and the answer is not an ok result :: $(said "$tag") :: adb saw$TRACE"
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
      note "$tag" "[independent] the answer says not verified in $(cat "$WORK/$tag.took") s, and $TALL of $((WIDE + TALL)) screenshots are not wider than tall :: $(said "$tag") :: adb saw$TRACE"
    else
      untrue_no=$((untrue_no + 1))
      flunk "$tag" "[independent] the answer says not verified, and all $WIDE screenshots adb took over the next $TURN_TRACE_LOOKS s are wider than tall :: $(said "$tag") :: adb saw$TRACE"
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
  note AND-TURN-RATE "of $rounds turns to landscape: $yes verified with the display wide throughout, $untrue_yes verified while a screenshot was tall, $no not verified with a tall screenshot, $untrue_no not verified with the display wide throughout, $unjudged not judged"
}
