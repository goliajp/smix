# shellcheck shell=bash
# Sourced by the script that holds what a command says about its change
# against the device: `sim launch` with the runner up, where the app's
# window comes and where it never does, and what the app is given.
#
# The fixture's `fixture_hand_over_next_launch` leaves a mark, and the
# app's next cold start opens the system settings at once and clears it.
# The settings run in a task of their own, so `sim launch` with the runner
# up reads another app in front: once it has stayed resumed for 2 s the
# launch fails (exit 1) and names it in `read`. A launch that answered
# `verified: true` without reading is red here, where a launch that did
# come up cannot tell it from one that read.
#
# Needs scripts/dev/lib/read-back-checks.sh, the script's `and_sh` and
# `resumed_has`, SERIAL, AND_PORT and AND_APPID.

# and_launch_window: twenty launches, each read in the tree taken next
and_launch_window() {
  local i gone own took=""
  # a launch, then at once a tree that names no app: it must read the app launched. The runner's tree carries
  # resource ids without their package (`fixture_input`), so the app's elements are the ones named `fixture_…`;
  # the same count read after the terminate must be 0, or the count could not tell the app from the launcher
  for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do
    ask "AND-TERMINATE-$i" 90 sim terminate --device "$SERIAL" --app "$AND_APPID"
    if [ "$i" = 1 ]; then
      verified AND-TERMINATE-1 "sim terminate"
      SAW="pidof says \"$(and_sh pidof "$AND_APPID")\""
      if [ "$SAW" = 'pidof says ""' ]; then pass AND-TERMINATE-WITNESS "[same-source] $SAW"; else flunk AND-TERMINATE-WITNESS "[same-source] $SAW"; fi
    fi
    look "$SERIAL" "$AND_PORT"
    gone="$(tree_counts fixture_)"
    ask "AND-LAUNCH-$i" 120 sim launch --device "$SERIAL" --app "$AND_APPID"
    look "$SERIAL" "$AND_PORT"
    own="$(tree_counts fixture_)"
    took="$took $(cat "$WORK/AND-LAUNCH-$i.took")"
    if [ "$RC" = 0 ] && is "AND-LAUNCH-$i" 'r["verified"] is True and r["after"]["readThrough"] == a' "adb dumpsys activity, the runner's window list" && [ "${own%% *}" -gt 0 ] && [ "${gone%% *}" = 0 ]; then
      pass "AND-LAUNCH-WIN-$i" "sim launch took $(cat "$WORK/AND-LAUNCH-$i.took") s and the tree read next has ${own%% *} element(s) of $AND_APPID (elements, all, keyboards: $own); after the terminate it had ${gone%% *} ($gone)"
    else
      flunk "AND-LAUNCH-WIN-$i" "sim launch exit $RC in $(cat "$WORK/AND-LAUNCH-$i.took") s :: $(said "AND-LAUNCH-$i") :: the tree read next has (elements of $AND_APPID, all, keyboards) = ($own), and after the terminate ($gone) $(tail -1 "$WORK/tree.err")"
    fi
  done
  holds AND-LAUNCH-READ-ONCE AND-LAUNCH-1 "a launch with a runner up says with readOnce that it was read once" \
    'r["verified"] is True and r["readOnce"] is True'
  note AND-LAUNCH-WIN-TOOK "seconds each sim launch took:$took"
  witness AND-LAUNCH-WITNESS same-source "adb dumpsys activity names the app as resumed (the product reads it too, and the runner's window list)" 15 resumed_has " $AND_APPID/"
}

# hands_over_said <tag>: the answer a launch into the hand-over gives:
# another app read in front, in a task of its own and not over the app's
hands_over_said() {
  is "$1" 'r["ok"] is False and r["verified"] is False and r["readOutcome"] == "differs" and r["cause"] == "device" and r["read"] == {"resumed": a} and r["after"]["front"] == a and "over" not in r["after"]' com.android.settings
}

and_launch_hands_over() {
  local tag=AND-LAUNCH-HANDS-OVER
  ask "$tag-ARM-TERMINATE" 90 sim terminate --device "$SERIAL" --app "$AND_APPID"
  ask "$tag-ARM-LAUNCH" 120 sim launch --device "$SERIAL" --app "$AND_APPID"
  ask "$tag-ARM" 120 tap id:fixture_hand_over_next_launch --device "$SERIAL" --runner-port "$AND_PORT"
  [ "$RC" = 0 ] || { flunk "$tag" "the hand-over was not armed: tap id:fixture_hand_over_next_launch exit $RC :: $(said "$tag-ARM")" "$tag-ARM"; return 0; }
  ask "$tag-TERMINATE" 90 sim terminate --device "$SERIAL" --app "$AND_APPID"
  ask "$tag" 120 sim launch --device "$SERIAL" --app "$AND_APPID"
  if [ "$RC" = 1 ] && hands_over_said "$tag"; then
    pass "$tag" "sim launch into an app that hands over to another package: exit 1, not ok, not verified, differs, and read and after.front name the settings :: $(said "$tag")"
  else
    flunk "$tag" "sim launch into an app that hands over to another package: exit $RC, expected exit 1, ok false, verified false, readOutcome differs, cause device, read {\"resumed\": \"com.android.settings\"}, after.front com.android.settings and no after.over :: $(said "$tag")"
  fi
  witness "$tag-WITNESS" same-source "adb dumpsys activity names the system settings as resumed" 15 resumed_has " com.android.settings/"
  # the mark is cleared by the start that handed over: the next one is the app's own
  ask "$tag-BACK-TERMINATE" 90 sim terminate --device "$SERIAL" --app "$AND_APPID"
  ask "$tag-BACK" 120 sim launch --device "$SERIAL" --app "$AND_APPID"
  verified "$tag-BACK" "sim launch after the hand-over"
}

# and_launch_words: launch arguments with what a shell takes for its own,
# read from the app's label: the device's `sh` is given the whole command as
# one line, and only the app can say what came through it
and_launch_words() {
  local tag=AND-LAUNCH-WORDS
  ask "$tag-TERMINATE" 90 sim terminate --device "$SERIAL" --app "$AND_APPID"
  # shellcheck disable=SC2016  # the dollar is to reach the app as it is
  ask "$tag" 120 sim launch --device "$SERIAL" --app "$AND_APPID" -- \
    word.space "two words" word.single "it's" word.double 'say "hi"' word.dollar '$HOME'
  verified "$tag" "sim launch with a space, both quotes and a dollar in its arguments"
  # shellcheck disable=SC2016
  witness "$tag-WITNESS" independent "the app's own label shows each argument as it was given" 15 \
    app_says fixture_given_words 'dollar=$HOME | double=say "hi" | single=it'"'"'s | space=two words'
  # the checks after this one start from the usual screen
  ask "$tag-BACK-TERMINATE" 90 sim terminate --device "$SERIAL" --app "$AND_APPID"
  ask "$tag-BACK" 120 sim launch --device "$SERIAL" --app "$AND_APPID"
  verified "$tag-BACK" "sim launch without arguments again"
}
