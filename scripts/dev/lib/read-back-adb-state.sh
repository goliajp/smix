#!/usr/bin/env bash
# Whether adb has one serial, asked of that serial alone.
#
# `adb devices` lists every device on the bus, phones included; a job asks
# only about the serial smix answered when it started the emulator. A
# non-zero `get-state` (`error: device '<serial>' not found`, or an
# offline device) means the serial is not there: it is a reading, never a
# failure of the job. SAW keeps what adb said.

# adb_lists <serial>: adb has the serial in some state
# shellcheck disable=SC2034  # SAW is read by the caller
adb_lists() {
  local said
  if said="$(adb -s "$1" get-state 2>&1)"; then
    SAW="adb -s $1 get-state says $said"
    return 0
  fi
  SAW="adb -s $1 get-state says $said"
  return 1
}
# adb_gone <serial>: adb no longer has the serial
adb_gone() { ! adb_lists "$1"; }
