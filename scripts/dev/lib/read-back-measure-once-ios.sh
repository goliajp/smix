#!/usr/bin/env bash
# M10 (measure_once_ios_popup), M11, M13 and M14 on the simulator; sourced by
# read-back-measure-once.sh, which has the helpers. The process and the
# lock are read with the same simctl commands the product reads them with
# (read-back-ios.sh's ios_running and ios_locked).
# shellcheck disable=SC2153,SC2034  # UDID, SMIX and OUT are the job's; T0 is read by look_after

# shellcheck source=SCRIPTDIR/read-back-ios.sh
source "$ONCE_LIB/read-back-ios.sh"

IOS_APPID=jp.golia.smix.fixture
M10_IOS_ROUNDS="${M10_IOS_ROUNDS:-5}"

ios_pid_probe() {
  if ios_running; then
    echo "back $(grep -m1 "UIKitApplication:$IOS_APPID\[" "$WORK/launchd.out" | cut -f1 | sed 's/^/pid=/')"
  elif [ -s "$WORK/launchd.out" ]; then
    echo "as-asked no-process"
  else
    echo "unread launchctl-list-said-nothing"
  fi
}

# SpringBoard's lock state; asked locked
ios_lock_probe() {
  if ios_locked; then
    echo "as-asked $SAW"
  else
    case "$SAW" in *" 0") echo "back $SAW" ;; *) echo "unread said=\"$SAW\"" ;; esac
  fi
}

# what an app reads of reduce motion; asked on
ios_a11y_probe() {
  msmix once-a11y 30 sim accessibility --device "$UDID"
  case "$RC:$(field_of once-a11y 'o["app"]["reduceMotion"]')" in
    0:true) echo "as-asked reduceMotion=true" ;;
    0:false) echo "back reduceMotion=false" ;;
    *) echo "unread exit=$RC said=$(answer once-a11y)" ;;
  esac
}

ios_push() { "$SMIX" sim push --device "$UDID" --app "$IOS_APPID" --payload "$OUT/apns.json" --json; }
ios_launch() { "$SMIX" sim launch --device "$UDID" --app "$IOS_APPID" --json; }
ios_reduce_motion_off() { "$SMIX" sim accessibility --device "$UDID" --reduce-motion off --json; }

# ios_ask_fresh <tag>: the notifications permission put back to unasked
# (refused while a runner is up, so the runner comes down for it), the app
# started again and its ask button pressed; a popup offering Allow listed
ios_ask_fresh() {
  local tag="$1"
  msmix "$tag-down" 120 runner down --device "$UDID" --runner-port "$PORT"
  msmix "$tag-revoke" 180 sim permission --device "$UDID" --app "$IOS_APPID" notifications revoke
  msmix "$tag-reset" 180 sim permission --device "$UDID" --app "$IOS_APPID" notifications reset
  msmix "$tag-terminate" 90 sim terminate --device "$UDID" --app "$IOS_APPID"
  msmix "$tag-launch" 120 sim launch --device "$UDID" --app "$IOS_APPID"
  msmix "$tag-up" 900 runner up --device "$UDID" --app "$IOS_APPID" --runner-port "$PORT"
  [ "$RC" = 0 ] || { SAW="runner up exited $RC: $(answer "$tag-up")"; return 1; }
  msmix "$tag-tap" 120 tap id:fixture-ask-notifications --device "$UDID" --runner-port "$PORT"
  until_ok 20 popup_listed "allow"
}

# the app's own count of its ask, read from the tree now
asks_label() { look "$UDID" "$PORT" && node fixture-ask-count said; }

m10_ios_round() {
  local r="$1" before after again
  ios_ask_fresh "M10-ios-r$r" || { reading "M10-ios round=$r no-popup saw=\"$SAW\""; return 1; }
  ONCE_TITLE="$(popup_title)"
  msmix "M10-ios-r$r" 60 system-popup-action "$POPUP" "$BUTTON" --device "$UDID" --runner-port "$PORT"
  T0="$(now_ms)"
  answered "M10-ios-r$r" || { reading "M10-ios round=$r not-counted exit=$RC said=$(answer "M10-ios-r$r")"; return 1; }
  reading "M10-ios round=$r answered title=\"$ONCE_TITLE\""
  look_after M10-ios "$r" 0 "$M10_WINDOW_MS" popup_probe
  M10_BACK="${BACK_MS:--}"
  # whether iOS asks again for a permission it was answered: the button pressed once more
  before="$(asks_label)"
  msmix "M10-ios-r$r-again" 120 tap id:fixture-ask-notifications --device "$UDID" --runner-port "$PORT"
  T0="$(now_ms)" again="$RC"
  look_after M10-ios-again "$r" 0 "$M10_WINDOW_MS" popup_probe
  after="$(asks_label)"
  reading "M10-ios-again round=$r tap_exit=$again asks_before=\"$before\" asks_after=\"$after\" popup_back=$([ -n "$BACK_MS" ] && echo yes || echo no)"
  # a popup the second press raised is answered before the next round
  ! popup_listed "allow" || msmix "M10-ios-r$r-clear" 60 system-popup-action "$POPUP" "$BUTTON" --device "$UDID" --runner-port "$PORT"
}

m10_ios() {
  local r backs=() said
  # the control: answered, then revoke, reset, a new start and a press,
  # and the instrument must read the popup listed again
  if ! ios_ask_fresh M10-ios-c1; then
    unjudged "M10-ios the control raised no popup: $SAW"
    return
  fi
  ONCE_TITLE="$(popup_title)"
  msmix M10-ios-c1-action 60 system-popup-action "$POPUP" "$BUTTON" --device "$UDID" --runner-port "$PORT"
  if ios_ask_fresh M10-ios-c2; then said="$(popup_probe)"; else said="no-popup $SAW"; fi
  reading "M10-ios round=control after revoke, reset and a new start: $said"
  case "$said" in back*) ;; *)
    unjudged "M10-ios the control did not read the popup listed again after revoke, reset and a new start"
    return ;;
  esac
  msmix M10-ios-c2-action 60 system-popup-action "$POPUP" "$BUTTON" --device "$UDID" --runner-port "$PORT"
  control_judged
  for r in $(seq 1 "$M10_IOS_ROUNDS"); do
    measure_next M10-ios "$r" "$M10_IOS_ROUNDS"
    m10_ios_round "$r"
    tally_round $? || continue
    backs+=("$M10_BACK")
  done
  summary M10-ios decides ${backs[@]+"${backs[@]}"}
}

m11_ios_round() {
  local r="$1"
  shift
  msmix "M11-ios-r$r-launch" 120 sim launch --device "$UDID" --app "$IOS_APPID"
  msmix "M11-ios-r$r" 90 sim terminate --device "$UDID" --app "$IOS_APPID"
  T0="$(now_ms)"
  answered "M11-ios-r$r" || { reading "M11-ios round=$r not-counted exit=$RC said=$(answer "M11-ios-r$r")"; return 1; }
  look_after M11-ios "$r" 200 "$M11_WINDOW_MS" ios_pid_probe "$@"
}

m11_ios() {
  local r backs=()
  if ! m11_ios_round control 300 ios_launch || [ -z "$BACK_MS" ]; then
    unjudged "M11-ios the control did not read the process come back after the script launched the app"
    return
  fi
  control_judged
  for r in $(seq 1 "$M11_ROUNDS"); do
    measure_next M11-ios "$r" "$M11_ROUNDS"
    m11_ios_round "$r" 200 ios_push
    tally_round $? || continue
    backs+=("${BACK_MS:--}")
  done
  summary M11-ios decides ${backs[@]+"${backs[@]}"}
}

# m13_ios_round <round>: the home button through the runner opens a
# simulator with no passcode, read back as lockstate 0; sim lock from
# there, a push 300 ms after. An unlock that does not read 0 makes the
# round unjudged, said with what was read
m13_ios_round() {
  local r="$1" pre
  msmix "M13-ios-r$r-home" 60 press-key home --device "$UDID" --runner-port "$PORT"
  pre="$(ios_lock_probe)"
  reading "M13-ios round=$r before $pre"
  case "$pre" in back*) ;; *)
    unjudged "M13-ios round=$r the unlock before the lock did not read it open: $pre"
    return 2 ;;
  esac
  msmix "M13-ios-r$r" 60 sim lock --device "$UDID"
  T0="$(now_ms)"
  answered "M13-ios-r$r" || { reading "M13-ios round=$r not-counted exit=$RC said=$(answer "M13-ios-r$r")"; return 1; }
  look_after M13-ios "$r" 200 "$M13_WINDOW_MS" ios_lock_probe 300 ios_push
  case "$FIRST_SAID" in as-asked*) ;; *) reading "M13-ios round=$r not-counted the first look did not read it locked"; return 1 ;; esac
}

m13_ios() {
  local r backs=()
  for r in $(seq 1 "$M13_ROUNDS"); do
    measure_next M13-ios "$r" "$M13_ROUNDS"
    m13_ios_round "$r"
    # a round that counted read the simulator open before and locked after: its own control
    tally_round $? || continue
    control_judged
    backs+=("${BACK_MS:--}")
  done
  if [ ${#backs[@]} = 0 ]; then
    unjudged "M13-ios no round read the simulator open before sim lock and locked after it"
    return
  fi
  summary M13-ios decides "${backs[@]}"
}

m14_ios_round() {
  local r="$1"
  shift
  msmix "M14-ios-r$r" 60 sim accessibility --device "$UDID" --reduce-motion on
  T0="$(now_ms)"
  local on=1
  if answered "M14-ios-r$r"; then
    on=0
    look_after M14-ios "$r" 0 "$M14_WINDOW_MS" ios_a11y_probe "$@"
  else
    reading "M14-ios round=$r not-counted exit=$RC said=$(answer "M14-ios-r$r")"
  fi
  msmix "M14-ios-r$r-off" 60 sim accessibility --device "$UDID" --reduce-motion off
  reading "M14-ios round=$r off exit=$RC said=$(answer "M14-ios-r$r-off")"
  return "$on"
}

m14_ios() {
  local r backs=()
  if ! m14_ios_round control 300 ios_reduce_motion_off; then
    reading "M14-ios unreadable sim accessibility --reduce-motion on did not answer verified: true: $(answer M14-ios-rcontrol)"
    return
  fi
  if [ -z "$BACK_MS" ]; then
    unjudged "M14-ios the control did not read an app see reduce motion off after the script switched it off"
    return
  fi
  control_judged
  for r in $(seq 1 "$M14_ROUNDS"); do
    measure_next M14-ios "$r" "$M14_ROUNDS"
    m14_ios_round "$r"
    tally_round $? || continue
    backs+=("${BACK_MS:--}")
  done
  summary M14-ios decides ${backs[@]+"${backs[@]}"}
}
