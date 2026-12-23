# shellcheck shell=bash
# Sourced by read-back-ios.sh: `sim launch` on a simulator, before a runner
# is up and with one.
#
# launchd says the app has a process. Whether it is in front is XCUITest's
# word, which takes a runner: without one the launch is ok and unread.
#
# Needs read-back-checks.sh, UDID and IOS_APPID.

# launch_fresh <tag> [launch arguments…]: end the app and launch it again
launch_fresh() {
  local tag="$1"
  shift
  ask "$tag-TERMINATE" 90 sim terminate --device "$UDID" --app "$IOS_APPID"
  ask "$tag" 120 sim launch --device "$UDID" --app "$IOS_APPID" "$@"
}

# launch_without_a_runner: asked before `runner up`
launch_without_a_runner() {
  local tag=IOS-LAUNCH
  ask "$tag" 120 sim launch --device "$UDID" --app "$IOS_APPID"
  if [ "$RC" = 0 ] && is "$tag" 'r["ok"] is True and r["verified"] is False and r["readOutcome"] == "unread" and "no runner is up for the device" in r["why"]'; then
    pass "$tag" "sim launch with no runner up: exit 0, ok, not verified, unread, why says no runner is up :: $(said "$tag")"
  else
    flunk "$tag" "sim launch with no runner up: exit $RC, expected exit 0, ok, verified false, readOutcome unread and why saying no runner is up for the device :: $(said "$tag")"
  fi
  holds "$tag-FIELDS" "$tag" "after.running is the app, read through the simulator's launchd alone" \
    'r["after"]["running"] == a.split("|")[0] and r["after"]["readThrough"] == a.split("|")[1]' "$IOS_APPID|the simulator's launchd"
  witness "$tag-WITNESS-LAUNCHD" same-source "launchd on the simulator lists a process of the app" 15 ios_running
}

# launch_with_a_runner <tag>: the launch asked last, with a runner up
launch_with_a_runner() {
  local tag="$1"
  if [ "$RC" = 0 ] && is "$tag" 'r["ok"] is True and r["verified"] is True and r["readOutcome"] == "matched" and r["why"] is None and r["readOnce"] is True and r["after"]["front"] == a.split("|")[0] and r["after"]["readThrough"] == a.split("|")[1]' "$IOS_APPID|the simulator's launchd, XCUITest"; then
    pass "$tag" "sim launch with a runner up: exit 0, matched, read once, after.front is the app, read through launchd and XCUITest :: $(said "$tag")"
  else
    flunk "$tag" "sim launch with a runner up: exit $RC, expected exit 0, ok, verified, readOutcome matched, readOnce true, after.front $IOS_APPID and after.readThrough \"the simulator's launchd, XCUITest\" :: $(said "$tag")"
  fi
}
