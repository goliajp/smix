#!/usr/bin/env bash
# M13 and M14 on the emulator; sourced by read-back-measure-once.sh after
# read-back-measure-once-android.sh, whose probes and settings it uses.
# shellcheck disable=SC2153,SC2034  # SERIAL, SMIX and OUT are the job's; T0 is read by look_after

# awake_and_open: the screen woken and an insecure keyguard put away
# (the menu key does that on an emulator with no lock set), then read
awake_and_open() {
  msmix "$1-wake" 60 sim wake --device "$SERIAL"
  madb_do "$SERIAL" shell input keyevent 82
  and_lock_probe
}

# m13_android_round <round>: sim lock from an awake, open screen, a push
# 300 ms after the answer; counted only when the screen read open before
# and the first look after read it locked. An unlock that does not read
# the screen open makes the round unjudged, said with what was read
m13_android_round() {
  local r="$1" pre
  pre="$(awake_and_open "M13-r$r")"
  reading "M13-android round=$r before $pre"
  case "$pre" in "back wakefulness=Awake keyguard=false") ;; *)
    unjudged "M13-android round=$r the unlock before the lock did not read it open: $pre"
    return 2 ;;
  esac
  msmix "M13-r$r" 60 sim lock --device "$SERIAL"
  T0="$(now_ms)"
  answered "M13-r$r" || { reading "M13-android round=$r not-counted exit=$RC said=$(answer "M13-r$r")"; return 1; }
  madb_round "$SERIAL"
  look_after M13-android "$r" 200 "$M13_WINDOW_MS" and_lock_probe 300 and_push
  case "$FIRST_SAID" in as-asked*) ;; *) reading "M13-android round=$r not-counted the first look did not read it locked"; return 1 ;; esac
}

m13_android() {
  local r backs=()
  for r in $(seq 1 "$M13_ROUNDS"); do
    measure_next M13-android "$r" "$M13_ROUNDS"
    m13_android_round "$r"
    # a round that counted read the screen open before and locked after: its own control
    tally_round $? || continue
    control_judged
    backs+=("${BACK_MS:--}")
  done
  # the control: a round counts only when the instrument read the screen
  # open before the lock and locked after it, so a count of none is unjudged
  if [ ${#backs[@]} = 0 ]; then
    unjudged "M13-android no round read the screen open before sim lock and locked after it"
    return
  fi
  summary M13-android decides "${backs[@]}"
}

# sim wake: recorded only, with the two settings that decide when the screen sleeps again
m13_wake() {
  local r backs=()
  reading "M13-wake screen_off_timeout=$(madb_read "$SERIAL" shell settings get system screen_off_timeout 2>&1 | tr -d '\r')"
  reading "M13-wake stay_on_while_plugged_in=$(madb_read "$SERIAL" shell settings get global stay_on_while_plugged_in 2>&1 | tr -d '\r')"
  for r in $(seq 1 "$M13_WAKE_ROUNDS"); do
    measure_next M13-wake "$r" "$M13_WAKE_ROUNDS"
    msmix "M13-wake-r$r-lock" 60 sim lock --device "$SERIAL"
    msmix "M13-wake-r$r" 60 sim wake --device "$SERIAL"
    T0="$(now_ms)"
    answered "M13-wake-r$r" || { reading "M13-wake round=$r not-counted exit=$RC said=$(answer "M13-wake-r$r")"; tally_round 1; continue; }
    tally_round 0
    madb_round "$SERIAL"
    look_after M13-wake "$r" "$M13_WAKE_EVERY_MS" "$M13_WAKE_WINDOW_MS" and_wake_probe
    backs+=("${BACK_MS:--}")
  done
  summary M13-wake recorded ${backs[@]+"${backs[@]}"}
}

# m14_android_round <round> [<at> <act…>]: the screen reader switched on,
# what an app reads looked at, the switch put back off and read
m14_android_round() {
  local r="$1"
  shift
  msmix "M14-r$r" 60 sim accessibility --device "$SERIAL" --screen-reader on
  T0="$(now_ms)"
  local on=1
  if answered "M14-r$r"; then
    on=0
    look_after M14-android "$r" 0 "$M14_WINDOW_MS" and_a11y_probe "$@"
  else
    reading "M14-android round=$r not-counted exit=$RC said=$(answer "M14-r$r")"
  fi
  msmix "M14-r$r-off" 60 sim accessibility --device "$SERIAL" --screen-reader off
  reading "M14-android round=$r off exit=$RC said=$(answer "M14-r$r-off")"
  return "$on"
}

m14_android() {
  local r backs=()
  # the control: switched back off by the script, an app must be read reading it off
  if ! m14_android_round control 300 and_screen_reader_off; then
    reading "M14-android unreadable sim accessibility --screen-reader on did not answer verified: true: $(answer M14-rcontrol)"
    return
  fi
  if [ -z "$BACK_MS" ]; then
    unjudged "M14-android the control did not read an app see the screen reader off after the script switched it off"
    return
  fi
  control_judged
  for r in $(seq 1 "$M14_ROUNDS"); do
    measure_next M14-android "$r" "$M14_ROUNDS"
    m14_android_round "$r"
    tally_round $? || continue
    backs+=("${BACK_MS:--}")
  done
  summary M14-android decides ${backs[@]+"${backs[@]}"}
}
