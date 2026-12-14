# shellcheck shell=bash
# Sourced by the script that holds what a command says about its change
# against the device: `sim launch` with the runner up, where the app's
# window comes and where it never does.
#
# The fixture's `fixture_hand_over_next_launch` leaves a mark, and the
# app's next cold start opens the system settings at once and clears it.
# `sim launch` with the runner up then waits for a window of the app that
# is never listed: the answer is ok, not verified, and its `why` names the
# package resumed instead. A launch that answered `verified: true` without
# reading the window list is red here, where a launch that did come up
# cannot tell it from one that read.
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
    if [ "$RC" = 0 ] && is "AND-LAUNCH-$i" 'r["verified"] is True and r["after"]["readThrough"] == a' "the runner's window list" && [ "${own%% *}" -gt 0 ] && [ "${gone%% *}" = 0 ]; then
      pass "AND-LAUNCH-WIN-$i" "sim launch took $(cat "$WORK/AND-LAUNCH-$i.took") s and the tree read next has ${own%% *} element(s) of $AND_APPID (elements, all, keyboards: $own); after the terminate it had ${gone%% *} ($gone)"
    else
      flunk "AND-LAUNCH-WIN-$i" "sim launch exit $RC in $(cat "$WORK/AND-LAUNCH-$i.took") s :: $(said "AND-LAUNCH-$i") :: the tree read next has (elements of $AND_APPID, all, keyboards) = ($own), and after the terminate ($gone) $(tail -1 "$WORK/tree.err")"
    fi
  done
  note AND-LAUNCH-WIN-TOOK "seconds each sim launch took:$took"
  witness AND-LAUNCH-WITNESS independent "adb dumpsys activity names the app as resumed (the product read the runner's window list)" 15 resumed_has " $AND_APPID/"
}

# hands_over_said <tag>: the answer a launch into the hand-over gives; the
# package named resumed is package-shaped, so a why that says which app is
# resumed was not read names none
hands_over_said() {
  is "$1" 'r["ok"] is True and r["verified"] is False and any(p != a for p in __import__("re").findall(r"([A-Za-z]\w*(?:\.\w+)+) is resumed", r["why"] or ""))' "$AND_APPID"
}

and_launch_hands_over() {
  local tag=AND-LAUNCH-HANDS-OVER
  ask "$tag-ARM-TERMINATE" 90 sim terminate --device "$SERIAL" --app "$AND_APPID"
  ask "$tag-ARM-LAUNCH" 120 sim launch --device "$SERIAL" --app "$AND_APPID"
  ask "$tag-ARM" 120 tap id:fixture_hand_over_next_launch --device "$SERIAL" --runner-port "$AND_PORT"
  [ "$RC" = 0 ] || { flunk "$tag" "the hand-over was not armed: tap id:fixture_hand_over_next_launch exit $RC :: $(said "$tag-ARM")" "$tag-ARM"; return 0; }
  ask "$tag-TERMINATE" 90 sim terminate --device "$SERIAL" --app "$AND_APPID"
  ask "$tag" 120 sim launch --device "$SERIAL" --app "$AND_APPID"
  if [ "$RC" = 0 ] && hands_over_said "$tag"; then
    pass "$tag" "sim launch into an app that hands over to another package: exit 0, ok, not verified, and why names the package resumed instead :: $(said "$tag")"
  else
    flunk "$tag" "sim launch into an app that hands over to another package: exit $RC, expected ok, verified false and a why naming another package as resumed, not $AND_APPID :: $(said "$tag")"
  fi
  witness "$tag-WITNESS" independent "adb dumpsys activity names the system settings as resumed" 15 resumed_has " com.android.settings/"
  # the mark is cleared by the start that handed over: the next one is the app's own
  ask "$tag-BACK-TERMINATE" 90 sim terminate --device "$SERIAL" --app "$AND_APPID"
  ask "$tag-BACK" 120 sim launch --device "$SERIAL" --app "$AND_APPID"
  verified "$tag-BACK" "sim launch after the hand-over"
}
