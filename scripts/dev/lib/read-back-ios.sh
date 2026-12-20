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
# IOS_APPID, IOS_PORT, TYPED, CAPSULE. Sets IOS_UP, IOS_TURNED, RECORDING
# and CAPSULE_UP for the script's teardown.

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

# ios_placeholder_filled: the placeholder's own words, filled in, read the
# same as a field left empty, so the fill says it could not tell
ios_placeholder_filled() {
  local tag=IOS-Q-PLACEHOLDER-FILL
  if [ "$RC" = 0 ] && is "$tag" 'r["ok"] is True and r["verified"] is False and r["readOutcome"] == "unread" and r["why"].startswith("the field reads its placeholder\x27s own text (9 characters)")'; then
    pass "$tag" "fill with the placeholder's own words: exit 0, unread, why says the field reads its placeholder's text :: $(said "$tag") :: the field then reads $(node fixture-input raw)"
  else
    flunk "$tag" "fill with the placeholder's own words: exit $RC, expected exit 0, verified false, readOutcome unread and why naming the placeholder's text :: $(said "$tag") :: the field then reads $(node fixture-input raw)"
  fi
}
# ios_placeholder_cleared: a fill of no text reads the field empty, or
# reads no value in it, which is how an empty field reads on iOS 27
ios_placeholder_cleared() {
  local tag=IOS-Q-PLACEHOLDER-CLEAR
  if [ "$RC" = 0 ] && field_empty fixture-input && is "$tag" 'r["ok"] is True and (r["verified"], r["readOutcome"], r["why"]) in ((True, "matched", None), (False, "unread", "the field has no value the runner can read"))'; then
    pass "$tag" "fill with no text: exit 0, read empty or with no value to read, and the tree has the field empty :: $(said "$tag")"
  else
    flunk "$tag" "fill with no text: exit $RC, expected exit 0, matched or unread for want of a value, and an empty field :: $(said "$tag") :: the field then reads $(node fixture-input raw)"
  fi
}

# fill, tap, scroll, swipe, the system's prompt and the two landscapes
ios_screen() {
  local way
  # what a field showing only its placeholder reads as, a reading with no
  # verdict, and what fill says of text equal to the placeholder and of none
  look "$UDID" "$IOS_PORT"
  note IOS-Q-PLACEHOLDER-EMPTY "the empty field (placeholder \"type here\") reads $(node fixture-input raw)"
  on IOS-Q-PLACEHOLDER-FILL 120 fill id:fixture-input --text "type here"
  look "$UDID" "$IOS_PORT"
  ios_placeholder_filled
  on IOS-Q-PLACEHOLDER-SUBMIT 120 tap id:fixture-submit
  look "$UDID" "$IOS_PORT"
  note IOS-Q-PLACEHOLDER-SUBMIT "after Submit the app says it holds \"$(node fixture-result said)\""
  on IOS-Q-PLACEHOLDER-CLEAR 120 fill id:fixture-input --text ""
  look "$UDID" "$IOS_PORT"
  ios_placeholder_cleared

  fill_checks IOS fixture-input "$TYPED"
  on IOS-TAP-SUBMIT 120 tap id:fixture-submit
  verified IOS-TAP-SUBMIT "tap id:fixture-submit"
  witness IOS-FILL-WITNESS-APP independent "the app shows the text it was given once Submit is pressed" 15 app_says fixture-result "$TYPED"

  ios_ask
  ios_tap_under_keyboard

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

# shellcheck source=read-back-ios-keyboard.sh
source "$(dirname "${BASH_SOURCE[0]}")/read-back-ios-keyboard.sh"
# shellcheck source=read-back-ios-ask.sh
source "$(dirname "${BASH_SOURCE[0]}")/read-back-ios-ask.sh"
# shellcheck source=read-back-ios-made.sh
source "$(dirname "${BASH_SOURCE[0]}")/read-back-ios-made.sh"

# full_access_reads <0|1|unset-or-0>: the preference the simulator holds.
# 0 and 1 are what was read; only unset-or-0 takes a read that gave
# nothing for off, as one never written reads
full_access_reads() {
  local v
  v="$(with_deadline 20 xcrun simctl spawn "$UDID" defaults read com.apple.Accessibility FullKeyboardAccessEnabled 2>/dev/null | tr -d '[:space:]')"
  SAW="defaults read com.apple.Accessibility FullKeyboardAccessEnabled says ${v:-nothing}"
  case "$1:$v" in unset-or-0: | unset-or-0:0 | 0:0 | 1:1) return 0 ;; *) return 1 ;; esac
}
# the three that are never read, and the commands that read this
# machine's own books
ios_unread_and_books() {
  local pid data
  ios_push
  # read back with one look, because the preference is written before the
  # tool answers: driven once so an answer that is not so shows
  if full_access_reads unset-or-0; then
    ask IOS-FULL-ACCESS 90 sim keyboard --device "$UDID" --full-access on
    FULL_ACCESS_SET=1
    verified IOS-FULL-ACCESS "sim keyboard --full-access on"
    holds IOS-FULL-ACCESS-FIELDS IOS-FULL-ACCESS "after reads it on, taking effect at the next boot" \
      'r["after"]["fullKeyboardAccess"] is True and r["after"]["takesEffect"] == "next boot"'
    witness IOS-FULL-ACCESS-WITNESS same-source "the simulator's preference reads 1" 10 full_access_reads 1
    ask IOS-FULL-ACCESS-BACK 90 sim keyboard --device "$UDID" --full-access off
    verified IOS-FULL-ACCESS-BACK "sim keyboard --full-access off"
    witness IOS-FULL-ACCESS-BACK-WITNESS same-source "the simulator's preference reads 0 again" 10 full_access_reads 0
    # only a preference read off is left to itself at the end
    if full_access_reads 0; then FULL_ACCESS_SET=0; fi
  else
    left_out IOS-FULL-ACCESS "Full Keyboard Access on $UDID does not read off ($SAW), and this check only turns on what it can turn back off"
  fi
  ask IOS-KEYCHAIN-RESET 120 sim keychain-reset --device "$UDID"
  unverified IOS-KEYCHAIN-RESET "sim keychain-reset" "sim keychain-reset"
  ask IOS-PERMISSION-FACEID 120 sim permission --device "$UDID" --app "$IOS_APPID" faceid grant
  # `simctl privacy` has no faceid service and answers `Operation not permitted`: the command refuses by name and sends nothing.
  # exit 2, not 1: the name was typed for a kind of device it cannot apply to, and nothing the device says decides it
  if [ "$RC" = 2 ] && grep -F "faceid cannot be set on a simulator" "$WORK/IOS-PERMISSION-FACEID.err" >/dev/null && ! grep -F "simctl privacy $UDID" "$WORK/IOS-PERMISSION-FACEID.err" >/dev/null; then
    pass IOS-PERMISSION-FACEID "sim permission faceid on a simulator is refused by name, exit 2, and simctl was not asked :: $(said IOS-PERMISSION-FACEID)"
  else
    flunk IOS-PERMISSION-FACEID "sim permission faceid: exit $RC, expected exit 2 and the refusal by name :: $(said IOS-PERMISSION-FACEID)"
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

  ios_runner_cycle
  reconcile IOS-RECONCILE runner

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

# ios_runner_cycle: `runner cycle` on the runner up and answering, then on
# one whose process ended under it
# The kind of an unread cycle, by what its why says; empty for any other answer.
CYCLE_UNREAD='"" if r["ok"] is not True or r["readOutcome"] != "unread" else next((k for k, s in (
  ("the service is not back and its process still runs", "still runs: it may still be restarting"),
  ("whether the process still runs was not read", "still runs could not be read"),
  ("the ledger was not read before the cycle", "ledger could not be read before the cycle"),
  ("the runner does not say its start", "does not say when its service started")) if s in r["why"]), "")'

ios_runner_cycle() {
  local pid kind
  ask IOS-RUNNER-CYCLE 900 runner cycle --device "$UDID"
  # a cycle is read from the service's start in /health, another one than before, or from the ledger naming
  # another process; an unread cycle was not obtained, and the run does not pass with it
  if [ "$RC" = 0 ] && is IOS-RUNNER-CYCLE 'r["ok"] is True and r["verified"] is True and r["readOutcome"] == "matched" and r["why"] is None and (r["before"]["pid"], r["before"]["startedAt"], r["before"]["startedAtMs"]) != (r["after"]["pid"], r["after"]["startedAt"], r["after"]["startedAtMs"])'; then
    pass IOS-RUNNER-CYCLE "runner cycle: exit 0, matched, another start or another process than before, in $(cat "$WORK/IOS-RUNNER-CYCLE.took") s :: $(said IOS-RUNNER-CYCLE)"
  elif [ "$RC" = 0 ] && kind="$(field IOS-RUNNER-CYCLE "$CYCLE_UNREAD")" && [ -n "$kind" ]; then
    flunk IOS-RUNNER-CYCLE "runner cycle: exit 0, not obtained ($kind) :: $(said IOS-RUNNER-CYCLE)"
  else
    flunk IOS-RUNNER-CYCLE "runner cycle: exit $RC, and the answer is not matched with another start or process, nor an unread of a kind named :: $(said IOS-RUNNER-CYCLE)"
  fi
  # a runner of this smix says its start; one that does not is a fault of the runner or of this check
  if is IOS-RUNNER-CYCLE 'r["after"]["startedAtMs"] is None'; then
    flunk IOS-RUNNER-CYCLE-FIELDS "not obtained (the runner does not say its start) :: $(said IOS-RUNNER-CYCLE)"
  else
    holds IOS-RUNNER-CYCLE-FIELDS IOS-RUNNER-CYCLE "the runner after is on the same port, answers and says its start, and readOutcome is matched" \
      'r["after"]["port"] == int(a) and r["after"]["answers"] is True and r["readOutcome"] == "matched"' "$IOS_PORT"
  fi
  witness IOS-RUNNER-CYCLE-WITNESS independent "the port answers /health to curl" 60 health_answers "$IOS_PORT"
  # with no runner answering there is no process to bounce in place: the cycle starts another, and reads it as another
  pid="$(field IOS-RUNNER-CYCLE 'r["after"]["pid"]')"
  case "$pid" in
    [1-9]*) kill -INT "$pid" 2>/dev/null ;;
    *) flunk IOS-RUNNER-CYCLE-HARD "the cycle before named no runner process to end :: $(said IOS-RUNNER-CYCLE)"; return 0 ;;
  esac
  until_ok 60 health_silent "$IOS_PORT" || { flunk IOS-RUNNER-CYCLE-HARD "the runner process $pid was sent SIGINT and its port still answers :: $SAW"; return 0; }
  ask IOS-RUNNER-CYCLE-HARD 900 runner cycle --device "$UDID"
  if [ "$RC" = 0 ] && is IOS-RUNNER-CYCLE-HARD 'r["ok"] is True and r["before"]["pid"] == int(a) and r["after"]["pid"] != int(a) and r["verified"] is True and r["readOutcome"] == "matched" and r["why"] is None' "$pid"; then
    pass IOS-RUNNER-CYCLE-HARD "runner cycle with the runner's process ended: exit 0, before.pid is $pid, after.pid another, verified :: $(said IOS-RUNNER-CYCLE-HARD)"
  else
    flunk IOS-RUNNER-CYCLE-HARD "runner cycle with the runner's process $pid ended: exit $RC, expected before.pid $pid, another after.pid, verified :: $(said IOS-RUNNER-CYCLE-HARD)"
  fi
  witness IOS-RUNNER-CYCLE-HARD-WITNESS independent "the port answers /health to curl" 60 health_answers "$IOS_PORT"
}

# ios_families: what --only names, on the simulator booted and the app on it
ios_families() {
  if wants launch; then
    ask IOS-LAUNCH 120 sim launch --device "$UDID" --app "$IOS_APPID"
    verified IOS-LAUNCH "sim launch"
    witness IOS-LAUNCH-WITNESS-LAUNCHD same-source "launchd on the simulator lists a process of the app" 15 ios_running
  fi
  wants runner-cycle || return 0
  ask IOS-RUNNER-UP 900 runner up --device "$UDID" --app "$IOS_APPID" --runner-port "$IOS_PORT"
  IOS_UP=1
  verified IOS-RUNNER-UP "runner up"
  ios_runner_cycle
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
