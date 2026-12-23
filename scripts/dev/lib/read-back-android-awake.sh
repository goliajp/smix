# shellcheck shell=bash
# STAY_AWAKE_RAW is read by the teardown of the script that sources this
# shellcheck disable=SC2034
# Sourced by the script that holds what a command says about its change
# against the device: `sim stay-awake` turned off, on, and back to what
# the emulator had on arrival, so the change to on is asked whatever the
# setting read when the run came.
#
# Each answer is held against two readings: the setting itself, which is
# what the product reads, and the copy of it the power service keeps and
# acts on, which the product does not ask.
#
# Needs scripts/dev/lib/read-back-checks.sh, the script's `and_sh`, SERIAL
# and AND, the AVD the script booted. Sets STAY_AWAKE_RAW, what the setting read on arrival, for the
# script's teardown; it is empty again once the setting reads exactly that.

# shellcheck source=SCRIPTDIR/../../lib/avd-name-read.sh
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/../../lib/avd-name-read.sh"

# stays_on <on|off>: what the device's own setting reads
stays_on() {
  local v
  v="$(and_sh settings get global stay_on_while_plugged_in)"
  SAW="settings get global stay_on_while_plugged_in says $v"
  case "$1:$v" in on:0 | on:null | on:) return 1 ;; on:*) return 0 ;; off:0) return 0 ;; *) return 1 ;; esac
}
# power_holds <on|off>: the power service's copy of the setting; POWER_READ
# is 0 when its dump had no such line
power_holds() {
  local v
  v="$(and_sh dumpsys power | awk -F= '/^ *mStayOnWhilePluggedInSetting=/ { print $2; exit }' | tr -d ' ')"
  POWER_READ=1
  case "$v" in "" | *[!0-9]*) POWER_READ=0 ;; esac
  SAW="dumpsys power says mStayOnWhilePluggedInSetting=${v:-(no such line)}"
  case "$POWER_READ:$1:$v" in 1:on:0 | 1:off:[!0]* | 0:*) return 1 ;; *) return 0 ;; esac
}
# power_witness <tag> <on|off> <what>: a dump without the line is a device
# that cannot be asked, and is not a pass
power_witness() {
  SAW="" POWER_READ=0
  if until_ok 10 power_holds "$2"; then
    pass "$1" "[independent] $3 :: $SAW"
  elif [ "$POWER_READ" = 0 ]; then
    left_out "$1" "$SAW, so the power service's copy of the setting cannot be read on $SERIAL"
  else
    flunk "$1" "[independent] $3: not within 10 s :: $SAW"
  fi
}

# awake_ours: SERIAL is still the AVD the script booted, by the AVD name
# adb reads of that serial now; the setting is changed by adb only then, a
# serial being a slot that can by now be another emulator
# (timed like every name read, avd-name-read.sh)
awake_ours() {
  local name
  name="$(avd_name_timed "$SERIAL" /dev/null with_deadline 10 adb -s "$SERIAL" emu avd name)"
  [ "$name" = "$AND" ] && return 0
  SAW="$SERIAL says its AVD is '$name', not $AND, so stay_on_while_plugged_in was not changed by adb"
  return 1
}

# stay_awake_restore: the setting put back by adb to exactly what it read
# on arrival (STAY_AWAKE_RAW; `null` is a setting that was not there) and
# read again. The command under test writes 0 or a number of the device's
# own choosing, so it cannot put back a 1.
stay_awake_restore() {
  [ -n "$STAY_AWAKE_RAW" ] || return 0
  awake_ours || return 1
  if [ "$STAY_AWAKE_RAW" = null ]; then
    and_sh settings delete global stay_on_while_plugged_in >/dev/null
  else
    and_sh settings put global stay_on_while_plugged_in "$STAY_AWAKE_RAW" >/dev/null
  fi
  SAW="settings get global stay_on_while_plugged_in says $(and_sh settings get global stay_on_while_plugged_in), and it read $STAY_AWAKE_RAW on arrival"
  [ "$SAW" = "settings get global stay_on_while_plugged_in says $STAY_AWAKE_RAW, and it read $STAY_AWAKE_RAW on arrival" ] || return 1
  STAY_AWAKE_RAW=""
}

stay_awake_checks() {
  local raw was
  raw="$(and_sh settings get global stay_on_while_plugged_in)"
  case "$raw" in
    null | 0) was=off ;;
    "" | *[!0-9]*)
      flunk AND-STAY-AWAKE "settings get global stay_on_while_plugged_in says \"$raw\" on arrival, neither a number nor null: what to put back is not known, so the setting was not changed"
      return 0
      ;;
    *) was=on ;;
  esac
  note AND-STAY-AWAKE-ARRIVAL "stay_on_while_plugged_in reads $raw on arrival, taken as $was; dumpsys power then says $(and_sh dumpsys power | grep -m1 'mStayOn=' | tr -d ' ' | grep . || echo "nothing of mStayOn")"
  STAY_AWAKE_RAW="$raw"
  ask AND-STAY-AWAKE-OFF 60 sim stay-awake --device "$SERIAL" off
  verified AND-STAY-AWAKE-OFF "sim stay-awake off"
  holds AND-STAY-AWAKE-OFF-FIELD AND-STAY-AWAKE-OFF "after.stayAwake is false" 'r["after"]["stayAwake"] is False'
  witness AND-STAY-AWAKE-OFF-WITNESS same-source "the device's setting reads off" 10 stays_on off
  power_witness AND-STAY-AWAKE-OFF-POWER off "the power service holds the setting as 0"
  ask AND-STAY-AWAKE 60 sim stay-awake --device "$SERIAL" on
  verified AND-STAY-AWAKE "sim stay-awake on"
  holds AND-STAY-AWAKE-FIELD AND-STAY-AWAKE "after.stayAwake is true" 'r["after"]["stayAwake"] is True'
  witness AND-STAY-AWAKE-WITNESS same-source "the device's setting reads on" 10 stays_on on
  power_witness AND-STAY-AWAKE-POWER on "the power service holds the setting as other than 0"
  ask AND-STAY-AWAKE-BACK 60 sim stay-awake --device "$SERIAL" "$was"
  verified AND-STAY-AWAKE-BACK "sim stay-awake $was, as on arrival"
  witness AND-STAY-AWAKE-BACK-WITNESS same-source "the device's setting reads $was again" 10 stays_on "$was"
  power_witness AND-STAY-AWAKE-BACK-POWER "$was" "the power service holds the setting as $was again"
  # the run leaves the setting exactly as it found it; teardown tries again when this did not
  if stay_awake_restore; then
    pass AND-STAY-AWAKE-RESTORED "[same-source] the setting is put back by adb to what it read on arrival :: $SAW"
  else
    flunk AND-STAY-AWAKE-RESTORED "[same-source] the setting was not put back to what it read on arrival :: $SAW"
  fi
}
