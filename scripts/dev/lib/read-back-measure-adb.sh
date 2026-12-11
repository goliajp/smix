#!/usr/bin/env bash
# The only place the measurement scripts send a raw adb call from.
#
# Every call names the serial the job recorded when smix booted the
# emulator, and is sent only after `adb -s <serial> emu avd name` says that
# serial is smix's own AVD (MADB_AVD). Anything else prints
# `MEASURE-ADB-REFUSED <why>` on stderr and exits 3 having sent nothing: a serial is
# a slot, and a slot can be somebody else's emulator or a phone.
#
#   madb_do <serial> <args…>    a call that changes the device: forward,
#                               am force-stop of the runner, reboot (only in
#                               measure-reboot, at most 5), input, pm
#   madb_read <serial> <args…>  a call that only reads; the AVD name is read
#                               again once a round, a round at most 10 s
#   madb_round <serial>         reads the AVD name in the job's own shell at
#                               the start of a polling round, so the reads in
#                               command substitutions after it are covered
#
# A refusal inside a command substitution also ends the job's own shell:
# the subshell's exit alone would let the job go on.
#
# MADB_DEADLINE=<secs>, set for one call, sends it under with_deadline
# (scripts/lib/deadline.sh): a device mid-boot or mid-reboot can hold a
# call that never answers.

MADB_AVD=sim-smix-mini2-android
# the runner's two packages: the only ones force-stop may name
MADB_RUNNER_PKGS="dev.smix.runner dev.smix.runner.test"
MADB_REBOOTS=0
MADB_REBOOT_MAX=5
MADB_NAMED_AT=""

madb_refuse() {
  printf 'MEASURE-ADB-REFUSED %s\n' "$*" >&2
  [ "$BASH_SUBSHELL" = 0 ] || kill -TERM "$$"
  exit 3
}

# madb_ours <serial>: the serial is our AVD, read now
madb_ours() {
  local name
  [ -n "$1" ] || madb_refuse "no serial"
  name="$("${ADB:-adb}" -s "$1" emu avd name 2>/dev/null | head -1 | tr -d '\r')"
  [ "$name" = "$MADB_AVD" ] || madb_refuse "$1 is not $MADB_AVD: emu avd name says '${name}'"
  MADB_NAMED_AT=$SECONDS
}

madb_round() { madb_ours "$1"; }

madb_do() {
  local serial="$1"
  shift
  case "$*" in
    "forward "*) ;;
    "shell am force-stop "*)
      case " $MADB_RUNNER_PKGS " in *" $4 "*) ;; *) madb_refuse "force-stop of $4: only the runner's packages" ;; esac
      [ $# = 4 ] || madb_refuse "force-stop of more than one package: $*"
      ;;
    reboot)
      [ "${MEASURE_KIND:-}" = measure-reboot ] || madb_refuse "reboot outside measure-reboot (${MEASURE_KIND:-no kind})"
      [ "$MADB_REBOOTS" -lt "$MADB_REBOOT_MAX" ] || madb_refuse "a reboot past the $MADB_REBOOT_MAX this job may send"
      MADB_REBOOTS=$((MADB_REBOOTS + 1))
      ;;
    "shell input "* | "shell pm "*) ;;
    *) madb_refuse "not a call madb_do sends: $*" ;;
  esac
  madb_ours "$serial"
  ${MADB_DEADLINE:+with_deadline "$MADB_DEADLINE"} "${ADB:-adb}" -s "$serial" "$@"
}

madb_read() {
  local serial="$1"
  shift
  case "$*" in
    # the one `am` form that only reads: the task list the runner's /window-size reads back
    "shell am stack list") ;;
    "shell am "* | "shell input "* | "shell pm "* | "shell reboot"* | "shell svc "* | "shell settings put "*)
      madb_refuse "madb_read only reads: $*" ;;
    "shell "* | "exec-out screencap"* | get-state | "forward --list" | "logcat -d"*) ;;
    *) madb_refuse "not a call madb_read sends: $*" ;;
  esac
  if [ -z "$MADB_NAMED_AT" ] || [ $((SECONDS - MADB_NAMED_AT)) -ge 10 ]; then
    madb_ours "$serial"
  fi
  ${MADB_DEADLINE:+with_deadline "$MADB_DEADLINE"} "${ADB:-adb}" -s "$serial" "$@"
}
