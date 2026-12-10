# shellcheck shell=bash
# the flags set here are read by the teardown of the script that sources this
# shellcheck disable=SC2034
# Sourced by the script that holds what a command says about its change
# against the device: the simulator's checks between its boot and its
# shutdown. Booting and shutting down stay in the script itself, where
# `teardown-restores-scan` reads them.
#
# Needs scripts/dev/lib/read-back-checks.sh, the script's `on`,
# `runner_fields`, `reconcile` and its simulator predicates, and UDID,
# IOS_APPID, IOS_PORT, TYPED, CAPSULE. Sets IOS_UP, IOS_TURNED, HK_WAS,
# RECORDING and CAPSULE_UP for the script's teardown.

# predicates for `witness` that ask the simulator without a runner
ios_has() { SAW="simctl get_app_container"; xcrun simctl get_app_container "$UDID" "$IOS_APPID" app >/dev/null 2>&1; }
ios_lacks() { ! ios_has; }
# launchd's whole answer first: a grep that stops at its first match ends the pipe under the listing
ios_running() {
  SAW="launchctl list on the simulator"
  xcrun simctl spawn "$UDID" launchctl list >"$WORK/launchd.out" 2>/dev/null || return 1
  grep -q "^[0-9][0-9]*[[:space:]].*UIKitApplication:$IOS_APPID\[" "$WORK/launchd.out"
}
ios_stopped() { ! ios_running; }
ios_appearance() { SAW="simctl ui appearance says $(xcrun simctl ui "$UDID" appearance 2>&1)"; [ "$SAW" = "simctl ui appearance says $1" ]; }
sim_is() { SAW="simctl lists it as $(simulator_state "$UDID")"; [ "$SAW" = "simctl lists it as $1" ]; }
ios_locked() {
  SAW="$(xcrun simctl spawn "$UDID" notifyutil -g com.apple.springboard.lockstate 2>&1)"
  [ "$SAW" = "com.apple.springboard.lockstate 1" ]
}
pid_alive() { SAW="pid $1"; kill -0 "$1" 2>/dev/null; }
pid_gone() { ! pid_alive "$1"; }
file_gone() { SAW="$1"; [ ! -e "$1" ]; }

# launch_fresh <tag> [launch arguments…]: end the app and launch it again
launch_fresh() {
  local tag="$1"
  shift
  ask "$tag-TERMINATE" 90 sim terminate --device "$UDID" --app "$IOS_APPID"
  ask "$tag" 120 sim launch --device "$UDID" --app "$IOS_APPID" "$@"
}

# `sim permission notifications` both ways, each read from the app's own
# label, and `sim launch` read from launchd. The permission is refused
# while a runner is up, so the runner comes down in between.
ios_permission_and_launch() {
  ask IOS-PERMISSION-REVOKE 180 sim permission --device "$UDID" --app "$IOS_APPID" notifications revoke
  verified IOS-PERMISSION-REVOKE "sim permission notifications revoke"
  holds IOS-PERMISSION-REVOKE-STATE IOS-PERMISSION-REVOKE "after.state is denied" 'r["after"]["state"] == "denied"'

  ask IOS-LAUNCH 120 sim launch --device "$UDID" --app "$IOS_APPID"
  verified IOS-LAUNCH "sim launch"
  holds IOS-LAUNCH-FIELDS IOS-LAUNCH "after.running names what runs, read through the simulator's launchd" \
    'bool(r["after"]["running"]) and r["after"]["readThrough"] == a' "the simulator's launchd"
  witness IOS-LAUNCH-WITNESS-LAUNCHD same-source "launchd on the simulator lists a process of the app" 15 ios_running

  ask IOS-RUNNER-UP 900 runner up --device "$UDID" --app "$IOS_APPID" --runner-port "$IOS_PORT"
  IOS_UP=1
  verified IOS-RUNNER-UP "runner up"
  runner_fields IOS-RUNNER-UP "$IOS_PORT" true
  witness IOS-RUNNER-UP-WITNESS independent "the port answers /health to curl" 15 health_answers "$IOS_PORT"
  witness IOS-LAUNCH-WITNESS-APP independent "the tree has the app's first screen" 30 app_has fixture-submit ""
  witness IOS-PERMISSION-REVOKE-WITNESS independent "the app's own label, read from UNUserNotificationCenter at launch" 20 app_says fixture-notifications "notifications denied"

  ask IOS-RUNNER-DOWN-FIRST 120 runner down --device "$UDID" --runner-port "$IOS_PORT"
  [ "$RC" != 0 ] || IOS_UP=0
  verified IOS-RUNNER-DOWN-FIRST "runner down"
  ask IOS-PERMISSION-RESET 180 sim permission --device "$UDID" --app "$IOS_APPID" notifications reset
  verified IOS-PERMISSION-RESET "sim permission notifications reset"
  holds IOS-PERMISSION-RESET-STATE IOS-PERMISSION-RESET "after.state is not asked" 'r["after"]["state"] == "not asked"'
  ask IOS-TERMINATE 90 sim terminate --device "$UDID" --app "$IOS_APPID"
  verified IOS-TERMINATE "sim terminate"
  witness IOS-TERMINATE-WITNESS same-source "launchd on the simulator lists no process of the app" 15 ios_stopped
  ask IOS-RELAUNCH 120 sim launch --device "$UDID" --app "$IOS_APPID"
  ask IOS-RUNNER-UP-AGAIN 900 runner up --device "$UDID" --app "$IOS_APPID" --runner-port "$IOS_PORT"
  IOS_UP=1
  verified IOS-RUNNER-UP-AGAIN "runner up, a second time"
  witness IOS-PERMISSION-RESET-WITNESS independent "the app's own label, read from UNUserNotificationCenter at launch" 30 app_says fixture-notifications "notifications unasked"
}

# fill, tap, scroll, swipe, the system's prompt and the two landscapes
ios_screen() {
  local way
  # what a field showing only its placeholder reads as, and what fill says
  # of text equal to the placeholder and of no text: readings, no verdict
  look "$UDID" "$IOS_PORT"
  note IOS-Q-PLACEHOLDER-EMPTY "the empty field (placeholder \"type here\") reads $(node fixture-input raw)"
  on IOS-Q-PLACEHOLDER-FILL 120 fill id:fixture-input --text "type here"
  look "$UDID" "$IOS_PORT"
  note IOS-Q-PLACEHOLDER-FILL "fill with the placeholder's own words: exit $RC :: $(said IOS-Q-PLACEHOLDER-FILL) :: the field then reads $(node fixture-input raw)"
  on IOS-Q-PLACEHOLDER-SUBMIT 120 tap id:fixture-submit
  look "$UDID" "$IOS_PORT"
  note IOS-Q-PLACEHOLDER-SUBMIT "after Submit the app says it holds \"$(node fixture-result said)\""
  on IOS-Q-PLACEHOLDER-CLEAR 120 fill id:fixture-input --text ""
  look "$UDID" "$IOS_PORT"
  note IOS-Q-PLACEHOLDER-CLEAR "fill with no text: exit $RC :: $(said IOS-Q-PLACEHOLDER-CLEAR) :: the field then reads $(node fixture-input raw)"

  fill_checks IOS fixture-input "$TYPED"
  on IOS-TAP-SUBMIT 120 tap id:fixture-submit
  verified IOS-TAP-SUBMIT "tap id:fixture-submit"
  witness IOS-FILL-WITNESS-APP independent "the app shows the text it was given once Submit is pressed" 15 app_says fixture-result "$TYPED"

  on IOS-TAP-ASK 120 tap id:fixture-ask-notifications
  verified IOS-TAP-ASK "tap id:fixture-ask-notifications"
  if until_ok 20 popup_listed "allow"; then
    on IOS-POPUP-ACTION 90 system-popup-action "$POPUP" "$BUTTON"
    verified IOS-POPUP-ACTION "system-popup-action $POPUP $BUTTON"
    holds IOS-POPUP-ACTION-FIELDS IOS-POPUP-ACTION "before.popups lists the popup pressed" 'a in r["before"]["popups"]' "$POPUP"
    witness IOS-POPUP-ACTION-WITNESS independent "the app's own label, set from the answer the prompt gave it" 20 app_says fixture-notifications "notifications allowed"
  else
    flunk IOS-POPUP-ACTION "no system prompt with an Allow button after the app asked for notifications :: $SAW"
  fi

  if scroll_stage IOS id:fixture-open-scroll; then
    witness IOS-BACK-WITNESS independent "the first screen is back in the tree" 15 app_has fixture-submit ""
  fi

  # the device's orientation, not the layout's: the app reads UIDevice,
  # which names a landscape the opposite way from the interface
  launch_fresh IOS-LAUNCH-ROTATING
  on IOS-TAP-ROTATING 120 tap id:rotating-enter
  verified IOS-TAP-ROTATING "tap id:rotating-enter"
  for way in landscapeLeft landscapeRight; do
    on "IOS-ORIENTATION-$way" 120 sim orientation "$way"
    IOS_TURNED=1
    verified "IOS-ORIENTATION-$way" "sim orientation $way"
    holds "IOS-ORIENTATION-$way-FIELD" "IOS-ORIENTATION-$way" "after.orientation is the way asked" 'r["after"]["orientation"] == a' "$way"
    witness "IOS-ORIENTATION-$way-WITNESS-APP" independent "the app reads UIDevice.current.orientation as the way asked" 15 app_says rotating-device "device $way"
    witness "IOS-ORIENTATION-$way-WITNESS-TREE" same-runner "the tree's root is wider than tall" 15 root_is wide
  done
  on IOS-ORIENTATION-BACK 120 sim orientation portrait
  verified IOS-ORIENTATION-BACK "sim orientation portrait"
  [ "$RC" != 0 ] || IOS_TURNED=0
  witness IOS-ORIENTATION-BACK-WITNESS-APP independent "the app reads UIDevice.current.orientation as portrait" 15 app_says rotating-device "device portrait"
  witness IOS-ORIENTATION-BACK-WITNESS-TREE same-runner "the tree's root is taller than wide" 15 root_is tall
}

# hide-keyboard against the app's own keyboard notifications, then what it
# says while a hardware keyboard is connected: readings, no verdict
ios_keyboard() {
  local was set_rc
  launch_fresh IOS-LAUNCH-KEYS -- -hardware-keys
  until_ok 30 app_has hk_field "" || { flunk IOS-HIDE-KEYBOARD "the screen with hk_field did not come up :: $SAW"; return 0; }
  on IOS-TAP-FIELD 120 tap id:hk_field
  if until_ok 10 app_says hk_keyboard "keyboard shown"; then
    on IOS-HIDE-KEYBOARD 90 hide-keyboard
    verified IOS-HIDE-KEYBOARD "hide-keyboard"
    holds IOS-HIDE-KEYBOARD-FIELD IOS-HIDE-KEYBOARD "after.keyboard is false" 'r["after"]["keyboard"] is False'
    witness IOS-HIDE-KEYBOARD-WITNESS independent "the app's own label, set from UIKit's keyboardDidHide" 15 app_says hk_keyboard "keyboard hidden"
  else
    left_out IOS-HIDE-KEYBOARD "no software keyboard came up on hk_field ($SAW), so there is none to hide"
  fi

  ask IOS-Q-MINIMISED-READ 90 sim settings --device "$UDID"
  was="$(field IOS-Q-MINIMISED-READ '{True: "on", False: "off"}[r["settings"]["hardware-keyboard"]]')"
  [ -n "$was" ] || { note IOS-Q-MINIMISED "sim settings does not read hardware-keyboard, so the question was not asked :: $(said IOS-Q-MINIMISED-READ)"; return 0; }
  HK_WAS="$was"
  ask IOS-Q-MINIMISED-SET 120 sim settings --device "$UDID" hardware-keyboard=on
  set_rc="$RC"
  on IOS-Q-MINIMISED-TAP 120 tap id:hk_field
  keyboard_in_tree yes
  look "$UDID" "$IOS_PORT"
  note IOS-Q-MINIMISED-BEFORE "hardware-keyboard=on (exit $set_rc, verified $(field IOS-Q-MINIMISED-SET 'r["verified"]')), hk_field tapped (exit $RC): $SAW; the app says \"$(node hk_keyboard said)\""
  on IOS-Q-MINIMISED 90 hide-keyboard
  note IOS-Q-MINIMISED "hide-keyboard with the hardware keyboard connected: exit $RC :: $(said IOS-Q-MINIMISED)"
  ask IOS-Q-MINIMISED-BACK 120 sim settings --device "$UDID" "hardware-keyboard=$was"
  [ "$RC" != 0 ] || HK_WAS=""
}

# the three that are never read, and the commands that read this
# machine's own books
ios_unread_and_books() {
  local pid data
  printf '{"aps":{"alert":{"title":"Read back","body":"one"}}}' >"$WORK/apns.json"
  ask IOS-PUSH 90 sim push --device "$UDID" --app "$IOS_APPID" --payload "$WORK/apns.json"
  unverified IOS-PUSH "sim push" "sim push"
  ask IOS-PUSH-LISTED 60 sim notification list --device "$UDID" --app "$IOS_APPID"
  note IOS-PUSH-LISTED "sim notification list afterwards: $(head -c 400 "$WORK/IOS-PUSH-LISTED.json")"
  ask IOS-KEYCHAIN-RESET 120 sim keychain-reset --device "$UDID"
  unverified IOS-KEYCHAIN-RESET "sim keychain-reset" "sim keychain-reset"
  ask IOS-PERMISSION-FACEID 120 sim permission --device "$UDID" --app "$IOS_APPID" faceid grant
  # `simctl privacy` has no faceid service and answers `Operation not permitted`: the command refuses by name and sends nothing
  if [ "$RC" = 1 ] && grep -F "faceid cannot be set on a simulator" "$WORK/IOS-PERMISSION-FACEID.err" >/dev/null && ! grep -F "simctl privacy $UDID" "$WORK/IOS-PERMISSION-FACEID.err" >/dev/null; then
    pass IOS-PERMISSION-FACEID "sim permission faceid on a simulator is refused by name, exit 1, and simctl was not asked :: $(said IOS-PERMISSION-FACEID)"
  else
    flunk IOS-PERMISSION-FACEID "sim permission faceid: exit $RC, expected exit 1 and the refusal by name :: $(said IOS-PERMISSION-FACEID)"
  fi

  ask IOS-RECORD-START 90 record start --device "$UDID" --output "$WORK/recording.mp4"
  [ "$RC" != 0 ] || RECORDING=1
  verified IOS-RECORD-START "record start"
  holds IOS-RECORD-START-FIELDS IOS-RECORD-START "after.recording is true and after.output is the file asked for" \
    'r["after"]["recording"] is True and r["after"]["output"].endswith("/recording.mp4") and r["after"]["pid"] > 0'
  pid="$(field IOS-RECORD-START 'r["after"]["pid"]')"
  witness IOS-RECORD-START-WITNESS independent "the pid the result names is a live process" 5 pid_alive "${pid:-0}"
  ask IOS-RECORD-STOP 120 record stop --device "$UDID"
  [ "$RC" != 0 ] || RECORDING=0
  verified IOS-RECORD-STOP "record stop"
  holds IOS-RECORD-STOP-FIELDS IOS-RECORD-STOP "after.recording is false and after.running is false" 'r["after"]["recording"] is False and r["after"]["running"] is False'
  witness IOS-RECORD-STOP-WITNESS independent "the recorder's pid is gone" 10 pid_gone "${pid:-0}"
  note IOS-RECORD-FILE "the file recorded: $(wc -c <"$WORK/recording.mp4" 2>&1 | tr -d ' ') bytes"

  ask IOS-RUNNER-CYCLE 900 runner cycle --device "$UDID"
  # a cycle that started another runner process is read from the ledger naming it; one that restarted the runner
  # inside the process it had changes nothing the host reads, and the answer for it is not verified, with the process named
  if [ "$RC" = 0 ] && is IOS-RUNNER-CYCLE 'r["ok"] is True and (r["before"]["pid"], r["before"]["startedAt"]) != (r["after"]["pid"], r["after"]["startedAt"]) and r["verified"] is True and r["why"] is None'; then
    pass IOS-RUNNER-CYCLE "runner cycle: exit 0, another runner process than before, verified in $(cat "$WORK/IOS-RUNNER-CYCLE.took") s :: $(said IOS-RUNNER-CYCLE)"
  elif [ "$RC" = 0 ] && is IOS-RUNNER-CYCLE 'r["ok"] is True and (r["before"]["pid"], r["before"]["startedAt"]) == (r["after"]["pid"], r["after"]["startedAt"]) and r["verified"] is False and ("pid %d" % r["after"]["pid"]) in r["why"]'; then
    pass IOS-RUNNER-CYCLE "runner cycle: exit 0, the same runner process as before, not verified and the reason names it :: $(said IOS-RUNNER-CYCLE)"
  else
    flunk IOS-RUNNER-CYCLE "runner cycle: exit $RC, and the answer is neither another process and verified nor the same process and not verified :: $(said IOS-RUNNER-CYCLE)"
  fi
  holds IOS-RUNNER-CYCLE-FIELDS IOS-RUNNER-CYCLE "the runner after is on the same port and answers" \
    'r["after"]["port"] == int(a) and r["after"]["answers"] is True' "$IOS_PORT"
  witness IOS-RUNNER-CYCLE-WITNESS independent "the port answers /health to curl" 60 health_answers "$IOS_PORT"
  reconcile IOS-RECONCILE

  # a file planted in the sandbox, read from the host's file system
  data="$(xcrun simctl get_app_container "$UDID" "$IOS_APPID" data 2>/dev/null)"
  if [ -d "$data/Documents" ] && : >"$data/Documents/read-back-marker"; then
    ask IOS-CLEAR-DATA 180 sim clear-data --device "$UDID" --app "$IOS_APPID"
    verified IOS-CLEAR-DATA "sim clear-data"
    witness IOS-CLEAR-DATA-WITNESS independent "the file planted in the app's Documents is gone from the host's disk" 10 file_gone "$data/Documents/read-back-marker"
  else
    left_out IOS-CLEAR-DATA "simctl gave no data container with a Documents directory to plant a file in (${data:-no path})"
  fi

  ask IOS-RUNNER-DOWN 120 runner down --device "$UDID" --runner-port "$IOS_PORT"
  [ "$RC" != 0 ] || IOS_UP=0
  verified IOS-RUNNER-DOWN "runner down"
  runner_fields IOS-RUNNER-DOWN "$IOS_PORT" false
  witness IOS-RUNNER-DOWN-WITNESS independent "the port no longer answers /health to curl" 15 health_silent "$IOS_PORT"

}

# capsule up and down, on a simulator with no runner up
ios_capsule() {
  if [ "$CAPSULE" = 0 ]; then
    left_out IOS-CAPSULE "--no-capsule: capsule up and capsule down were not run"
    return 0
  fi
  ask IOS-CAPSULE-UP 900 capsule up --device "$UDID" --app "$IOS_APPID" --runner-port "$IOS_PORT" --soft --no-capture
  [ "$RC" != 0 ] || CAPSULE_UP=1
  verified IOS-CAPSULE-UP "capsule up --soft --no-capture"
  holds IOS-CAPSULE-UP-FIELDS IOS-CAPSULE-UP "after.active, after.runnerPort and after.answers say the capsule is up" \
    'r["after"]["active"] is True and r["after"]["runnerPort"] == int(a) and r["after"]["answers"] is True' "$IOS_PORT"
  witness IOS-CAPSULE-UP-WITNESS independent "the port answers /health to curl" 15 health_answers "$IOS_PORT"
  ask IOS-CAPSULE-DOWN 300 capsule down --device "$UDID" --runner-port "$IOS_PORT"
  [ "$RC" != 0 ] || CAPSULE_UP=0
  verified IOS-CAPSULE-DOWN "capsule down"
  holds IOS-CAPSULE-DOWN-FIELDS IOS-CAPSULE-DOWN "after.active is false and after.answers is false" 'r["after"]["active"] is False and r["after"]["answers"] is False'
  witness IOS-CAPSULE-DOWN-WITNESS independent "the port no longer answers /health to curl" 15 health_silent "$IOS_PORT"
  note IOS-CAPSULE-DOWN-STATE "after capsule down simctl lists the simulator as $(simulator_state "$UDID")"
}
