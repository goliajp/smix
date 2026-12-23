# shellcheck shell=bash
# MADE is read by the teardown of the script that sources this
# shellcheck disable=SC2034
# Sourced by the script that holds what a command says about its change
# against the device: `sim create` and `sim delete`, on a simulator this
# run makes for the purpose and never boots.
#
# The new simulator is made like the one the run drives: its device type
# and runtime are read from that simulator's own record on disk, so
# neither is a name this machine may lack. `sim create` writes down that
# smix made the device and `sim delete` removes only a device written
# down so; both are given a book of this run's own, and the machine's is
# left as it was.
#
# SMIX_E2E_MAKES_NO_SIMULATOR, when set, is the reason this run may not
# make one (a machine whose simulators are someone's to keep): the two
# commands are then not run and the reason is the skip's words.
#
# `sim budget` is read before the create, as for the Android half below.
# Needs scripts/dev/lib/read-back-checks.sh, `simulator_state`, UDID and
# WORK. Sets MADE, the UDID of the simulator made, for the script's
# teardown; it is empty again once the delete was witnessed.
#
# The Android half (`android_made`) makes an AVD from the image and the
# hardware profile of the AVD the run drives (AND), read from that AVD's
# own config.ini, and never starts it; `sim budget` is read first. Sets
# MADE_AVD the same way.

SIM_RECORDS="$HOME/Library/Developer/CoreSimulator/Devices"

# in_made_book <command…>: with the book the made simulator is written in
in_made_book() { SMIX_MACHINE_DIR="$WORK/made-book" "$@"; }
# record_of <udid> <key>: a value of the simulator's record on disk, or nothing
record_of() { plutil -extract "$2" raw -o - "$SIM_RECORDS/$1/device.plist" 2>/dev/null; }
# made_named <name>: the UDID of the simulator whose record on disk has the name
made_named() {
  local p
  for p in "$SIM_RECORDS"/*/device.plist; do
    [ "$(plutil -extract name raw -o - "$p" 2>/dev/null)" = "$1" ] || continue
    basename "$(dirname "$p")"
    return 0
  done
}

# predicates for `witness`, each over the simulator in MADE
# made_listed <state|absent>: what simctl's list says of it; a list that was not read says neither
made_listed() { SAW="simctl lists $MADE as $(simulator_state "$MADE")"; [ "$SAW" = "simctl lists $MADE as $1" ]; }
made_on_disk() {
  SAW="$SIM_RECORDS/$MADE/device.plist names it \"$(record_of "$MADE" name)\""
  [ "$(record_of "$MADE" name)" = "$1" ]
}
# a directory of simulators that is not there cannot say one of them is gone
made_off_disk() { SAW="$SIM_RECORDS/$MADE"; [ -d "$SIM_RECORDS" ] && [ ! -e "$SIM_RECORDS/$MADE" ]; }

# `sim create --ios`, then `sim delete` of what it made
ios_made() {
  local type runtime name="smix-read-back-$$"
  if [ -n "${SMIX_E2E_MAKES_NO_SIMULATOR:-}" ]; then
    left_out IOS-CREATE "sim create and sim delete were not run, so neither has a reading here: $SMIX_E2E_MAKES_NO_SIMULATOR"
    return 0
  fi
  type="$(record_of "$UDID" deviceType)"
  runtime="$(record_of "$UDID" runtime)"
  if [ -z "$type" ] || [ -z "$runtime" ]; then
    left_out IOS-CREATE "the record of $UDID on disk ($SIM_RECORDS/$UDID/device.plist) gives no device type and runtime to make another simulator from (read \"$type\" and \"$runtime\"), so sim create and sim delete were not run"
    return 0
  fi
  ask IOS-CREATE-BUDGET 60 sim budget
  if [ "$RC" != 0 ]; then
    left_out IOS-CREATE "sim budget exit $RC, read before making a simulator, so none was made :: $(said IOS-CREATE-BUDGET)"
    return 0
  fi
  mkdir -p "$WORK/made-book"
  in_made_book ask IOS-CREATE 180 sim create --ios --profile "$type" --runtime "$runtime" --name "$name"
  MADE="$(field IOS-CREATE 'r["device"]["id"]')"
  # an answer that names no device may still have left one: it is looked for under the name only this run uses
  [ -n "$MADE" ] || MADE="$(made_named "$name")"
  verified IOS-CREATE "sim create --ios --profile $type --runtime $runtime --name $name"
  if [ -z "$MADE" ]; then
    flunk IOS-CREATE-WITNESS "sim create named no simulator and no record on disk is named $name, so there is none to read or to delete" IOS-CREATE
    return 0
  fi
  witness IOS-CREATE-WITNESS same-source "simctl's device list has it, shut down as one never booted is" 15 made_listed Shutdown
  witness IOS-CREATE-WITNESS-DISK independent "its record on disk carries the name asked for" 15 made_on_disk "$name"
  in_made_book ask IOS-DELETE 180 sim delete --device "$MADE"
  verified IOS-DELETE "sim delete"
  witness IOS-DELETE-WITNESS same-source "simctl's device list no longer has it" 15 made_listed absent
  witness IOS-DELETE-WITNESS-DISK independent "its directory is gone from the simulators on disk" 15 made_off_disk
  # only a simulator simctl no longer lists is left to itself at the end
  if made_listed absent; then MADE=""; fi
}

# where the emulator looks for AVDs: ANDROID_AVD_HOME, then
# ANDROID_USER_HOME/avd, then ~/.android/avd. smix's own avd_home reads
# ANDROID_AVD_HOME and then ~/.android/avd, so with ANDROID_USER_HOME set
# alone the two differ, and the witness reads where the emulator does
if [ -n "${ANDROID_AVD_HOME:-}" ]; then AVD_HOME="$ANDROID_AVD_HOME"
elif [ -n "${ANDROID_USER_HOME:-}" ]; then AVD_HOME="$ANDROID_USER_HOME/avd"
else AVD_HOME="$HOME/.android/avd"; fi
# avd_config <avd> <key>: a value of the AVD's config.ini, found through the
# path its own .ini names, or nothing
avd_config() {
  local dir
  dir="$(sed -n 's/^path=//p' "$AVD_HOME/$1.ini" 2>/dev/null | head -1 | tr -d '\r')"
  [ -n "$dir" ] || return 0
  sed -n "s/^$2[[:space:]]*=[[:space:]]*//p" "$dir/config.ini" 2>/dev/null | head -1 | tr -d '\r'
}
# predicates for `witness`, each over the AVD in MADE_AVD
avd_ini_there() { SAW="$AVD_HOME/$MADE_AVD.ini: $(head -c 300 "$AVD_HOME/$MADE_AVD.ini" 2>&1 | tr '\n' ';')"; [ -f "$AVD_HOME/$MADE_AVD.ini" ]; }
# a directory of AVDs that is not there cannot say one of them is gone
avd_ini_gone() { SAW="$AVD_HOME/$MADE_AVD.ini"; [ -d "$AVD_HOME" ] && [ ! -e "$AVD_HOME/$MADE_AVD.ini" ]; }

# `sim create --android`, then `sim delete` of what it made
android_made() {
  local image profile name="smix-read-back-$$"
  if [ -n "${SMIX_E2E_MAKES_NO_SIMULATOR:-}" ]; then
    left_out AND-CREATE "sim create and sim delete were not run, so neither has a reading here: $SMIX_E2E_MAKES_NO_SIMULATOR"
    return 0
  fi
  # the image as sdkmanager names it: the directory under the SDK, its slashes made semicolons
  image="$(avd_config "$AND" image.sysdir.1)"
  image="${image%/}"
  image="${image//\//;}"
  profile="$(avd_config "$AND" hw.device.name)"
  if [ -z "$image" ] || [ -z "$profile" ]; then
    left_out AND-CREATE "the config.ini of $AND under $AVD_HOME gives no image and hardware profile to make another AVD from (read \"$image\" and \"$profile\"), so sim create and sim delete were not run"
    return 0
  fi
  ask AND-CREATE-BUDGET 60 sim budget
  if [ "$RC" != 0 ]; then
    left_out AND-CREATE "sim budget exit $RC, read before making an AVD, so none was made :: $(said AND-CREATE-BUDGET)"
    return 0
  fi
  mkdir -p "$WORK/made-book"
  in_made_book ask AND-CREATE 300 sim create --android --image "$image" --profile "$profile" --name "$name"
  MADE_AVD="$name"
  verified AND-CREATE "sim create --android --image $image --profile $profile --name $name"
  witness AND-CREATE-WITNESS-DISK independent "the new AVD's .ini is in $AVD_HOME" 15 avd_ini_there
  in_made_book ask AND-DELETE 180 sim delete --device "$MADE_AVD"
  verified AND-DELETE "sim delete"
  witness AND-DELETE-WITNESS-DISK independent "the AVD's .ini is gone from $AVD_HOME" 15 avd_ini_gone
  if avd_ini_gone; then MADE_AVD=""; fi
}
