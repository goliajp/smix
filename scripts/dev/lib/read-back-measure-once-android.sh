#!/usr/bin/env bash
# M10-M14 on the emulator; sourced by read-back-measure-once.sh, which has
# the helpers. Every raw call to the debug bridge goes through madb_read or
# madb_do with the job's serial.
# shellcheck disable=SC2153,SC2034  # SERIAL, SMIX and OUT are the job's; T0 is read by look_after

M10_ROUNDS="${M10_ROUNDS:-10}" M10_WINDOW_MS="${M10_WINDOW_MS:-3000}"
M11_ROUNDS="${M11_ROUNDS:-10}" M11_WINDOW_MS="${M11_WINDOW_MS:-3000}"
M12_ROUNDS="${M12_ROUNDS:-10}" M12_WINDOW_MS="${M12_WINDOW_MS:-8000}" M12_IDLE_ROUNDS="${M12_IDLE_ROUNDS:-3}"
M13_ROUNDS="${M13_ROUNDS:-10}" M13_WINDOW_MS="${M13_WINDOW_MS:-5000}"
M13_WAKE_ROUNDS="${M13_WAKE_ROUNDS:-3}" M13_WAKE_WINDOW_MS="${M13_WAKE_WINDOW_MS:-10000}" M13_WAKE_EVERY_MS="${M13_WAKE_EVERY_MS:-1000}"
M14_ROUNDS="${M14_ROUNDS:-10}" M14_WINDOW_MS="${M14_WINDOW_MS:-5000}"
# a control waits longer than a round for what it put back: it is there to
# prove the instrument reads the other outcome, not to time it
CONTROL_WINDOW_MS="${CONTROL_WINDOW_MS:-10000}"

# probes: each prints `as-asked …`, `back …` or `unread …`

# the fixture's process, asked of the emulator; asked gone
and_pid_probe() {
  local said
  said="$(madb_read "$SERIAL" shell pidof "$FIXTURE_PKG" 2>&1 | tr -d '\r' | tr '\n' ' ')"
  case "$said" in
    "") echo "as-asked no-process" ;;
    [0-9]*) echo "back pid=${said% }" ;;
    *) echo "unread pidof-said=\"$said\"" ;;
  esac
}

# the power manager's wakefulness and whether the keyguard shows, the two
# places sim lock reads; asked asleep and locked, or asleep alone where
# the lock's own answer said the device has no lock screen (LOCKED=false)
and_lock_probe() {
  local w k
  w="$(madb_read "$SERIAL" shell dumpsys power 2>&1 | tr -d '\r' | grep -o 'mWakefulness=[A-Za-z]*' | head -1)"
  k="$(madb_read "$SERIAL" shell dumpsys window 2>&1 | tr -d '\r' | grep -E '^[[:space:]]*isKeyguardShowing=' | head -1 | tr -d ' ')"
  w="${w#mWakefulness=}" k="${k#isKeyguardShowing=}"
  if [ -z "$w" ] || [ -z "$k" ]; then
    echo "unread wakefulness=${w:--} keyguard=${k:--}"
  elif [ "$w" = Awake ] || { [ "$k" = false ] && [ "${LOCKED:-}" != false ]; }; then
    echo "back wakefulness=$w keyguard=$k"
  else
    echo "as-asked wakefulness=$w keyguard=$k"
  fi
}

# wakefulness alone; asked awake
and_wake_probe() {
  local w
  w="$(madb_read "$SERIAL" shell dumpsys power 2>&1 | tr -d '\r' | grep -o 'mWakefulness=[A-Za-z]*' | head -1)"
  case "${w#mWakefulness=}" in
    Awake) echo "as-asked wakefulness=Awake" ;;
    Asleep | Dozing) echo "back wakefulness=${w#mWakefulness=}" ;;
    *) echo "unread wakefulness=-" ;;
  esac
}

# the app as a script reads it: what an app reads of the screen reader
and_a11y_probe() {
  msmix once-a11y 30 sim accessibility --device "$SERIAL"
  case "$RC:$(field_of once-a11y 'o["app"]["touchExploration"]')" in
    0:true) echo "as-asked touchExploration=true" ;;
    0:false) echo "back touchExploration=false" ;;
    *) echo "unread exit=$RC said=$(answer once-a11y)" ;;
  esac
}

and_push() { "$SMIX" sim push --device "$SERIAL" --app "$FIXTURE_PKG" --payload "$OUT/fcm.json" --json; }
and_launch() { "$SMIX" sim launch --device "$SERIAL" --app "$FIXTURE_PKG" --json; }
and_screen_reader_off() { "$SMIX" sim accessibility --device "$SERIAL" --screen-reader off --json; }
and_camera_again() {
  "$SMIX" sim permission --device "$SERIAL" --app "$FIXTURE_PKG" camera reset --json &&
    "$SMIX" tap id:fixture_ask_camera --device "$SERIAL" --runner-port "$PORT" --json
}

# m10_android_round <round> <entry> <window> [control <at> <act…>]: the camera asked
# for from <entry> while unasked, refused, and the popups looked at after
m10_android_round() {
  local r="$1" entry="$2" span="$3"
  shift 3
  msmix "M10-r$r-reset" 90 sim permission --device "$SERIAL" --app "$FIXTURE_PKG" camera reset
  msmix "M10-r$r-tap" 60 tap "id:$entry" --device "$SERIAL" --runner-port "$PORT"
  until_ok 20 popup_listed "don|deny" || { reading "M10-android round=$r no-popup tap_exit=$RC saw=\"$SAW\""; return 1; }
  ONCE_TITLE="$(popup_title)"
  msmix "M10-r$r-action" 60 system-popup-action "$POPUP" "$BUTTON" --device "$SERIAL" --runner-port "$PORT"
  T0="$(now_ms)"
  answered "M10-r$r-action" || { reading "M10-android round=$r not-counted exit=$RC said=$(answer "M10-r$r-action")"; return 1; }
  reading "M10-android round=$r answered title=\"$ONCE_TITLE\" entry=$entry"
  look_after M10-android "$r" 0 "$span" popup_probe "$@"
}

m10_android() {
  local r backs=()
  # the control: the entry that asks once, the permission put back and asked again by the script
  if ! m10_android_round control fixture_ask_camera "$CONTROL_WINDOW_MS" control 300 and_camera_again || [ -z "$BACK_MS" ]; then
    unjudged "M10-android the control did not read the popup come back after the script asked again"
    return
  fi
  until_ok 10 popup_listed "don|deny" && msmix M10-control-clear 60 system-popup-action "$POPUP" "$BUTTON" --device "$SERIAL" --runner-port "$PORT"
  control_judged
  for r in $(seq 1 "$M10_ROUNDS"); do
    measure_next M10-android "$r" "$M10_ROUNDS"
    m10_android_round "$r" fixture_ask_camera_again "$M10_WINDOW_MS"
    tally_round $? || continue
    backs+=("${BACK_MS:--}")
    # the entry asks again once: a popup it raised is answered before the next round
    ! popup_listed "don|deny" || msmix "M10-r$r-clear" 60 system-popup-action "$POPUP" "$BUTTON" --device "$SERIAL" --runner-port "$PORT"
  done
  summary M10-android decides ${backs[@]+"${backs[@]}"}
}

# m11_android_round <round> [control] <at> <act…>: the app launched, stopped with
# sim terminate, and its process looked for after
m11_android_round() {
  local r="$1"
  shift
  msmix "M11-r$r-launch" 120 sim launch --device "$SERIAL" --app "$FIXTURE_PKG"
  msmix "M11-r$r" 90 sim terminate --device "$SERIAL" --app "$FIXTURE_PKG"
  T0="$(now_ms)"
  answered "M11-r$r" || { reading "M11-android round=$r not-counted exit=$RC said=$(answer "M11-r$r")"; return 1; }
  madb_round "$SERIAL"
  look_after M11-android "$r" 100 "$M11_WINDOW_MS" and_pid_probe "$@"
}

m11_android() {
  local r backs=()
  if ! m11_android_round control control 300 and_launch || [ -z "$BACK_MS" ]; then
    unjudged "M11-android the control did not read the process come back after the script launched the app"
    return
  fi
  control_judged
  for r in $(seq 1 "$M11_ROUNDS"); do
    measure_next M11-android "$r" "$M11_ROUNDS"
    m11_android_round "$r" 200 and_push
    tally_round $? || continue
    backs+=("${BACK_MS:--}")
  done
  summary M11-android decides ${backs[@]+"${backs[@]}"}
}

# m12_round <round> <sticky|idle> [control <at> <act…>]: the app launched, the
# sticky service started or not, sent home, ended with --reclaim
m12_round() {
  local r="$1" how="$2" before ask
  shift 2
  msmix "M12-r$r-launch" 120 sim launch --device "$SERIAL" --app "$FIXTURE_PKG"
  [ "$how" != sticky ] || msmix "M12-r$r-sticky" 60 tap id:fixture_start_sticky --device "$SERIAL" --runner-port "$PORT"
  msmix "M12-r$r-home" 60 press-key home --device "$SERIAL" --runner-port "$PORT"
  # with --json the answer is the same for `reclaimed` and `not running`:
  # the process is read before, and only a round that ended one counts
  before="$(and_pid_probe)"
  # counted from the answer: --reclaim answers only after it read the
  # process gone, at least 300 ms after it ended it, so a count from the
  # ask would add that wait to every round
  ask="$(now_ms)"
  msmix "M12-r$r" 90 sim terminate --reclaim --device "$SERIAL" --app "$FIXTURE_PKG"
  T0="$(now_ms)"
  # t0_from_ask beside answered_ms shows where the count starts: an origin
  # taken late (after the look's own setup) would leave a gap between them
  reading "M12-$how round=$r counted-from=answer answered_ms=$TOOK t0_from_ask=$((T0 - ask))"
  case "$before" in back*) ;; *)
    reading "M12-$how round=$r not-counted before=\"$before\" exit=$RC said=$(answer "M12-r$r")"
    return 1 ;;
  esac
  answered "M12-r$r" || { reading "M12-$how round=$r not-counted exit=$RC said=$(answer "M12-r$r")"; return 1; }
  madb_round "$SERIAL"
  look_after "M12-$how" "$r" 100 "$M12_WINDOW_MS" and_pid_probe "$@"
}

m12() {
  local r backs=() idle_back=0 idle=0
  # the controls before the service is ever started: with no service the
  # process stays away, and launched by the script it is read coming back
  for r in $(seq 1 "$M12_IDLE_ROUNDS"); do
    measure_next M12-idle "$r" "$M12_IDLE_ROUNDS" control
    m12_round "idle-$r" idle || continue
    idle=$((idle + 1))
    [ -z "$BACK_MS" ] || idle_back=$((idle_back + 1))
  done
  if [ "$idle" = 0 ] || [ "$idle_back" != 0 ]; then
    unjudged "M12 the control with no service read $idle_back of $idle rounds coming back; it must read none of at least one"
    return
  fi
  if ! m12_round control idle control 300 and_launch || [ -z "$BACK_MS" ]; then
    unjudged "M12 the control did not read the process come back after the script launched the app"
    return
  fi
  control_judged
  for r in $(seq 1 "$M12_ROUNDS"); do
    measure_next M12 "$r" "$M12_ROUNDS"
    m12_round "$r" sticky
    tally_round $? || continue
    backs+=("${BACK_MS:--}")
  done
  summary M12 decides ${backs[@]+"${backs[@]}"}
}
