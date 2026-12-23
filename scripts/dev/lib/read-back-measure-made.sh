#!/usr/bin/env bash
# `sim create` and `sim delete` on both platforms (M5), sourced by the
# device job: an iOS simulator and an AVD made for the purpose, never
# booted, each deleted in the same job and read back as gone.
#
# The checks themselves are the device check's (read-back-ios-made.sh,
# judged by read-back-checks.sh); this turns them into readings. The
# control is the device's record on disk: there after the create, gone
# after the delete. A platform whose two disk witnesses did not both
# pass prints MEASURE-UNJUDGED with what they read.
#
# The job sets SMIX, OUT, SMIX_E2E_IOS and SMIX_E2E_ANDROID, and leaves
# SMIX_E2E_MAKES_NO_SIMULATOR unset for this kind alone.
# shellcheck disable=SC2034  # WORK, AND and UDID are read by the sourced checks

MADE_LIB="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=SCRIPTDIR/read-back-measure-android.sh
source "$MADE_LIB/read-back-measure-android.sh"
# shellcheck source=SCRIPTDIR/../../lib/e2e-devices.sh
source "$MADE_LIB/../../lib/e2e-devices.sh"
# shellcheck source=SCRIPTDIR/read-back-checks.sh
source "$MADE_LIB/read-back-checks.sh"
# shellcheck source=SCRIPTDIR/read-back-ios-made.sh
source "$MADE_LIB/read-back-ios-made.sh"

# m5_reading <platform> <P>: the platform's two answers as a reading, when
# its record on disk was read there after the create and gone after the delete
m5_reading() {
  local lines="$OUT/M5-$1.lines"
  if grep -q "^C11 $2-CREATE-WITNESS-DISK PASS" "$lines" && grep -q "^C11 $2-DELETE-WITNESS-DISK PASS" "$lines"; then
    reading "M5 platform=$1 create=$(one_line "$WORK/$2-CREATE.json") delete=$(one_line "$WORK/$2-DELETE.json") lines=$lines"
    control_judged
    tally_round 0
  else
    unjudged "M5 platform=$1 the record on disk was not read there after the create and gone after the delete: $(grep -E "^C11 $2-(CREATE|DELETE)" "$lines" | cut -c1-300 | tr '\n' '|')"
    tally_round 2
  fi
}

measure_made() {
  WORK="$OUT" AND="$SMIX_E2E_ANDROID"
  : >"$WORK/verbs"
  UDID="$("$SMIX" sim resolve --device "$SMIX_E2E_IOS" 2>/dev/null | tail -1)"
  ios_made >"$OUT/M5-ios.lines"
  android_made >"$OUT/M5-android.lines"
  round_started
  m5_reading ios IOS
  round_started
  m5_reading android AND
  reading "M5 left made_ios='${MADE:-}' made_avd='${MADE_AVD:-}'"
}
