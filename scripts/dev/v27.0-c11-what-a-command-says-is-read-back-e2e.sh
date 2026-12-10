#!/usr/bin/env bash
# What a command says about its change, held against the device.
#
# Every state-changing command is asked with `--json` on an emulator and
# on a simulator. Where its result says `verified: true`, the script reads
# the same fact another way and prints how far that reading is from the
# product's own: [independent] (the app's own label, another tool),
# [same-runner] (another route of the runner the product asked) or
# [same-source] (the store the product reads, asked by the script). Where
# the table of commands says a change is never read, `why` must be the
# table's sentence word for word; the table is read from
# crates/smix-cli/src/outcome/changes.rs of this checkout.
#
# One line a check on stdout: `C11 <TAG> PASS|FAIL|RECORD|SKIP <reading>`.
# RECORD is a reading with no verdict; SKIP a check this device cannot be
# asked. A failed check does not stop the run. The last line is
# `C11-RESULTS-PASS`, or `C11-RESULTS-FAIL n=<failed checks>`.
#
#   v27.0-c11-what-a-command-says-is-read-back-e2e.sh [--no-reboots] [--no-capsule] [--android-only | --ios-only]
#
#   --android-only, --ios-only  drive one of the two devices; the other is
#                 neither read nor booted, and the summary names what ran
#   --no-reboots  leave out the six rounds of `sim boot` followed at once by
#                 `sim install` on the emulator (about fifteen minutes)
#   --no-capsule  leave out `capsule up` and `capsule down` on the simulator
#   SMIX_E2E_EVIDENCE=<directory>  every line that is not a PASS leaves the
#                 command's whole answer, a screenshot and the tree under it
#
# Only E2E_ANDROID and E2E_IOS are driven (SMIX_E2E_ANDROID, SMIX_E2E_IOS),
# both off on arrival and both off again at the end; the emulator goes
# first and is shut down before the simulator boots. Exit 0 judged and
# passed, 1 judged and failed, 2 could not judge.
set -uo pipefail

# a suite is a place nobody names a phone
unset SMIX_E2E_PHYSICAL_ANDROID SMIX_E2E_PHYSICAL_IOS

# shellcheck disable=SC2034  # CAPSULE is read by lib/read-back-ios.sh
REBOOTS=1 CAPSULE=1 LEGS="android ios"
for arg in "$@"; do
  case "$arg" in
    --no-reboots) REBOOTS=0 ;;
    --no-capsule) CAPSULE=0 ;;
    --android-only) [ "$LEGS" = "android ios" ] || { echo "one of --android-only and --ios-only" >&2; exit 2; }; LEGS="android" ;;
    --ios-only) [ "$LEGS" = "android ios" ] || { echo "one of --android-only and --ios-only" >&2; exit 2; }; LEGS="ios" ;;
    *) sed -n '2,30p' "$0" >&2; exit 2 ;;
  esac
done

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source=../lib/e2e-binary.sh
source "$ROOT/scripts/lib/e2e-binary.sh"
# shellcheck source=../lib/gate-port.sh
source "$ROOT/scripts/lib/gate-port.sh"
# shellcheck source=../lib/deadline.sh
source "$ROOT/scripts/lib/deadline.sh"
# shellcheck source=../lib/e2e-devices.sh
source "$ROOT/scripts/lib/e2e-devices.sh"
# shellcheck source=lib/read-back-checks.sh
source "$ROOT/scripts/dev/lib/read-back-checks.sh"
# shellcheck source=lib/read-back-android-turn.sh
source "$ROOT/scripts/dev/lib/read-back-android-turn.sh"

AND="$E2E_ANDROID"
IOS="$E2E_IOS"
AND_PORT="$SMIX_RUNNER_PORT"
gate_free_port IOS_PORT
AND_APPID="dev.smix.fixture"
AND_RUNNER="dev.smix.runner"
IOS_APPID="jp.golia.smix.fixture"
APK="$ROOT/test-fixtures/android-app/app/build/outputs/apk/debug/app-debug.apk"
APP="$ROOT/test-fixtures/demo-app/build/SmixFixture.app"
TYPED="read back 27"

log() { printf '[c11-results] %s\n' "$*" >&2; }
cannot_judge() { printf '[c11-results] CANNOT JUDGE: %s\n' "$*" >&2; exit 2; }
# the setup this run owns did not come up: nothing after it can be asked
fail() {
  flunk SETUP "$*"
  echo "C11-RESULTS-FAIL n=$FAILS"
  exit 1
}

WORK="$(mktemp -d)"
: >"$WORK/verbs"
SERIAL="" UDID="" DEV="" PORT="" POPUP="" BUTTON=""
AND_UP=0 IOS_UP=0 AND_WE_BOOTED=0 IOS_WE_BOOTED=0 AND_INSTALLED=0 IOS_INSTALLED=0
APPEARANCE_WAS="" APPEARANCE_ON="" AND_TURNED=0 IOS_TURNED=0 HK_WAS="" RECORDING=0 CAPSULE_UP=0 STAY_AWAKE_SET=0 FULL_ACCESS_SET=0
# $1 what was not done, then the smix arguments; a teardown step that fails says so
or_warn() {
  local what="$1" said
  shift
  if ! said="$("$SMIX" "$@" 2>&1)"; then printf 'warning: %s:\n%s\n' "$what" "$said" >&2; fi
}
cleanup() {
  [ "$RECORDING" = 0 ] || or_warn "the recording on $UDID was not stopped" record stop --device "$UDID"
  [ -z "$HK_WAS" ] || or_warn "the hardware keyboard of $UDID was not put back to $HK_WAS" \
    sim settings --device "$UDID" "hardware-keyboard=$HK_WAS"
  [ -z "$APPEARANCE_WAS" ] || or_warn "the appearance of $APPEARANCE_ON was not put back to $APPEARANCE_WAS" \
    sim settings --device "$APPEARANCE_ON" "appearance=$APPEARANCE_WAS"
  [ "$STAY_AWAKE_SET" = 0 ] || or_warn "$SERIAL was left staying awake" sim stay-awake --device "$SERIAL" off
  [ "$FULL_ACCESS_SET" = 0 ] || or_warn "Full Keyboard Access on $UDID was left on" sim keyboard --device "$UDID" --full-access off
  [ "$AND_TURNED" = 0 ] || or_warn "$SERIAL was not turned back to portrait" \
    sim orientation --device "$SERIAL" portrait --runner-port "$AND_PORT"
  [ "$IOS_TURNED" = 0 ] || or_warn "$UDID was not turned back to portrait" \
    sim orientation --device "$UDID" portrait --runner-port "$IOS_PORT"
  [ "$CAPSULE_UP" = 0 ] || or_warn "the capsule on $UDID was not taken down" \
    capsule down --device "$UDID" --runner-port "$IOS_PORT"
  [ "$AND_UP" = 0 ] || or_warn "the Android runner was not stopped" \
    runner down --platform android --device "$SERIAL" --runner-port "$AND_PORT"
  [ "$IOS_UP" = 0 ] || or_warn "the iOS runner was not stopped" runner down --device "$UDID" --runner-port "$IOS_PORT"
  [ "$AND_INSTALLED" = 0 ] || or_warn "$AND_APPID was not taken off $SERIAL" sim uninstall --device "$SERIAL" --app "$AND_APPID"
  if [ "$IOS_INSTALLED" = 1 ] && [ "$(simulator_state "$UDID")" = Booted ]; then
    or_warn "$IOS_APPID was not taken off $UDID" sim uninstall --device "$UDID" --app "$IOS_APPID"
  fi
  [ "$AND_WE_BOOTED" = 0 ] || or_warn "$AND was not shut down" sim shutdown --device "$AND"
  if [ "$IOS_WE_BOOTED" = 1 ] && [ "$(simulator_state "$UDID")" = Booted ]; then
    or_warn "$UDID was not shut down" sim shutdown --device "$UDID"
  fi
  keep_answers
  rm -rf "${WORK:?}"
}
trap cleanup EXIT

# on <tag> <seconds> <command and its arguments>: `ask` it of the device
# and runner port in DEV and PORT
on() {
  local tag="$1" secs="$2"
  shift 2
  ask "$tag" "$secs" "$@" --device "$DEV" --runner-port "$PORT"
}
# runner_fields <tag> <port> <true|false>: the three fields a runner command reads
runner_fields() {
  holds "$1-FIELDS" "$1" "after.port is $2, after.recorded and after.answers are both $3" \
    'r["after"]["port"] == int(a.split()[0]) and r["after"]["recorded"] is (a.split()[1] == "true") and r["after"]["answers"] is (a.split()[1] == "true")' "$2 $3"
}
# reconcile <tag>: `lease reconcile` on a device in use: verified exactly when the ledger is free
reconcile() {
  ask "$1" 60 lease reconcile --device "$DEV"
  holds "$1" "$1" "lease reconcile names the ledger's state, and is verified exactly when that is free with nothing owed" \
    'r["ok"] is True and r["after"]["ledger"] in ("free", "adoptable", "held", "abandoned") and (r["verified"] is True) == (r["after"]["ledger"] == "free" and r["after"]["owed"] == 0) and (r["verified"] or bool(r["why"]))'
}

# ---- Android ---------------------------------------------------------------
and_sh() { with_deadline 20 adb -s "$SERIAL" shell "$@" 2>/dev/null | tr -d '\r'; }
adb_lists() { adb devices 2>/dev/null | awk -v s="$1" '$1 == s { f = 1 } END { exit !f }'; }
adb_gone() { SAW="adb devices"; ! adb_lists "$1"; }
adb_is_device() { SAW="adb get-state says $(adb -s "$SERIAL" get-state 2>&1)"; [ "$SAW" = "adb get-state says device" ]; }
and_has() { SAW="pm path $1: $(and_sh pm path "$1")"; case "$SAW" in *package:*) return 0 ;; *) return 1 ;; esac; }
and_lacks() { ! and_has "$1"; }
resumed_has() {
  SAW="$(and_sh dumpsys activity activities | grep -m1 'ResumedActivity:')"
  case "$SAW" in *"$1"*) return 0 ;; *) return 1 ;; esac
}
and_night() {
  SAW="settings get secure ui_night_mode says $(and_sh settings get secure ui_night_mode) (2 is dark, 1 light)"
  case "$1:$SAW" in dark:*"says 2 "* | light:*"says 1 "*) return 0 ;; *) return 1 ;; esac
}
ime_shown() {
  SAW="dumpsys input_method says $(and_sh dumpsys input_method | grep -o 'mInputShown=[a-z]*' | head -1)"
  [ "$SAW" = "dumpsys input_method says mInputShown=$1" ]
}
and_shape() {
  with_deadline 20 adb -s "$SERIAL" exec-out screencap -p >"$WORK/shot.png" 2>/dev/null || return 1
  SAW="$(python3 -c '
import struct, sys
w, h = struct.unpack(">II", open(sys.argv[1], "rb").read(24)[16:24])
print("%dx%d" % (w, h))' "$WORK/shot.png" 2>/dev/null)"
  shape_is "$1" "$SAW"
}
# reverse_listed <yes|no>: whether `adb reverse --list` has the device port REV_PORT
reverse_listed() {
  local out
  # a list that was not read answers neither question
  out="$(with_deadline 20 adb -s "$SERIAL" reverse --list 2>&1)" || { SAW="adb reverse --list failed: $out"; return 1; }
  SAW="adb reverse --list says $(printf '%s' "$out" | tr '\n' ';')"
  case "$1:$SAW" in yes:*" tcp:$REV_PORT tcp:"*) return 0 ;; yes:*) return 1 ;; *" tcp:$REV_PORT tcp:"*) return 1 ;; *) return 0 ;; esac
}
# stays_on <on|off>: what the device's own setting reads
stays_on() {
  local v
  v="$(and_sh settings get global stay_on_while_plugged_in)"
  SAW="settings get global stay_on_while_plugged_in says $v"
  case "$1:$v" in on:0 | on:null | on:) return 1 ;; on:*) return 0 ;; off:0) return 0 ;; *) return 1 ;; esac
}
camera_granted() {
  SAW="$(and_sh dumpsys package "$AND_APPID" | grep -m1 'android.permission.CAMERA: granted=')"
  case "$SAW" in *"granted=$1"*) return 0 ;; *) return 1 ;; esac
}

# notification_listed <title>: `sim notification list` has one with the title
notification_listed() {
  if ! "$SMIX" sim notification list --device "$SERIAL" --app "$AND_APPID" --json >"$WORK/and-listed.json" 2>"$WORK/and-listed.err"; then
    SAW="sim notification list failed: $(head -c 300 "$WORK/and-listed.err")"
    return 1
  fi
  SAW="$(head -c 400 "$WORK/and-listed.json")"
  python3 -c 'import json, sys; sys.exit(0 if any(n.get("title") == sys.argv[2] for n in json.load(open(sys.argv[1]))["notifications"]) else 1)' \
    "$WORK/and-listed.json" "$1"
}

android_leg() {
  local pre was i s listed took="" own
  log "android: $AND"
  command -v adb >/dev/null 2>&1 || cannot_judge "no adb on PATH"
  [ -f "$APK" ] || cannot_judge "no fixture apk — run: bash scripts/dev/build-android-fixture.sh"
  # an AVD that is off resolves to nothing, and has no run to end
  pre="$("$SMIX" sim resolve --device "$AND" 2>/dev/null | tail -1)"
  case "$pre" in
    emulator-*) ! adb_lists "$pre" || cannot_judge "$AND ($pre) is running on arrival — this boots it from nothing" ;;
  esac
  AND_WE_BOOTED=1
  ask AND-BOOT 900 sim boot --device "$AND" --wait-ms 600000
  SERIAL="$(field AND-BOOT 'r["device"]["id"]')"
  case "$SERIAL" in emulator-*) ;; *) fail "sim boot --json named no emulator: exit $RC :: $(said AND-BOOT)" ;; esac
  DEV="$SERIAL" PORT="$AND_PORT"
  verified AND-BOOT "sim boot"
  holds AND-BOOT-ID AND-BOOT "after.bootId names the boot" 'bool(r["after"]["bootId"])'
  witness AND-BOOT-WITNESS independent "adb has the serial as a device" 10 adb_is_device
  e2e_yield_if_held "$SERIAL"
  was="$(e2e_android_screen_problem_of "$SERIAL")"
  [ -z "$was" ] || cannot_judge "$SERIAL cannot show an app: $was"

  was=1; and_has "$AND_APPID" || was=0
  ask AND-INSTALL 240 sim install --device "$SERIAL" "$APK"
  [ "$was" = 1 ] || AND_INSTALLED=1
  verified AND-INSTALL "sim install"
  holds AND-INSTALL-APP AND-INSTALL "after.app is the package installed" 'r["after"]["app"] == a' "$AND_APPID"
  witness AND-INSTALL-WITNESS same-source "pm has a path for the package (the product reads pm's list)" 15 and_has "$AND_APPID"
  appearance_checks AND "$SERIAL" and_night independent "the secure setting, which the product's \`cmd uimode night\` read does not ask"

  ask AND-RUNNER-UP 600 runner up --device "$SERIAL" --platform android --app "$AND_APPID" --runner-port "$AND_PORT"
  AND_UP=1
  verified AND-RUNNER-UP "runner up"
  runner_fields AND-RUNNER-UP "$AND_PORT" true
  witness AND-RUNNER-UP-WITNESS independent "the port answers /health to curl" 15 health_answers "$AND_PORT"

  # a launch, then at once a tree that names no app: it must read the app launched. The runner's tree carries
  # resource ids without their package (`fixture_input`), so the app's elements are the ones named `fixture_…`;
  # the same count read after the terminate must be 0, or the count could not tell the app from the launcher
  for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do
    ask "AND-TERMINATE-$i" 90 sim terminate --device "$SERIAL" --app "$AND_APPID"
    if [ "$i" = 1 ]; then
      verified AND-TERMINATE-1 "sim terminate"
      SAW="pidof says \"$(and_sh pidof "$AND_APPID")\""
      if [ "$SAW" = 'pidof says ""' ]; then pass AND-TERMINATE-WITNESS "[same-source] $SAW"; else flunk AND-TERMINATE-WITNESS "[same-source] $SAW"; fi
    fi
    look "$SERIAL" "$AND_PORT"
    gone="$(tree_counts fixture_)"
    ask "AND-LAUNCH-$i" 120 sim launch --device "$SERIAL" --app "$AND_APPID"
    look "$SERIAL" "$AND_PORT"
    own="$(tree_counts fixture_)"
    took="$took $(cat "$WORK/AND-LAUNCH-$i.took")"
    if [ "$RC" = 0 ] && is "AND-LAUNCH-$i" 'r["verified"] is True and r["after"]["readThrough"] == a' "the runner's window list" && [ "${own%% *}" -gt 0 ] && [ "${gone%% *}" = 0 ]; then
      pass "AND-LAUNCH-WIN-$i" "sim launch took $(cat "$WORK/AND-LAUNCH-$i.took") s and the tree read next has ${own%% *} element(s) of $AND_APPID (elements, all, keyboards: $own); after the terminate it had ${gone%% *} ($gone)"
    else
      flunk "AND-LAUNCH-WIN-$i" "sim launch exit $RC in $(cat "$WORK/AND-LAUNCH-$i.took") s :: $(said "AND-LAUNCH-$i") :: the tree read next has (elements of $AND_APPID, all, keyboards) = ($own), and after the terminate ($gone) $(tail -1 "$WORK/tree.err")"
    fi
  done
  note AND-LAUNCH-WIN-TOOK "seconds each sim launch took:$took"
  witness AND-LAUNCH-WITNESS independent "adb dumpsys activity names the app as resumed (the product read the runner's window list)" 15 resumed_has " $AND_APPID/"

  fill_checks AND fixture_input "$TYPED"
  if until_ok 10 ime_shown true; then
    on AND-HIDE-KEYBOARD 90 hide-keyboard
    verified AND-HIDE-KEYBOARD "hide-keyboard"
    holds AND-HIDE-KEYBOARD-FIELD AND-HIDE-KEYBOARD "after.keyboard is false" 'r["after"]["keyboard"] is False'
    witness AND-HIDE-KEYBOARD-WITNESS independent "the input method service says no keyboard is shown" 10 ime_shown false
  else
    left_out AND-HIDE-KEYBOARD "no soft keyboard came up after the fill ($SAW), so there is none to hide"
  fi
  on AND-TAP-SUBMIT 120 tap id:fixture_submit
  verified AND-TAP-SUBMIT "tap id:fixture_submit"
  witness AND-FILL-WITNESS-APP independent "the app shows the text it was given once Submit is pressed" 15 app_says fixture_result "$TYPED"
  if scroll_stage AND label:open-scroll; then
    witness AND-BACK-WITNESS independent "the first screen is back in the tree" 15 app_has fixture_submit ""
  fi

  on AND-ORIENTATION 120 sim orientation landscape
  AND_TURNED=1
  verified AND-ORIENTATION "sim orientation landscape"
  holds AND-ORIENTATION-FIELD AND-ORIENTATION "after.orientation is landscapeLeft, which \`landscape\` asks for" 'r["after"]["orientation"] == "landscapeLeft"'
  witness AND-ORIENTATION-WITNESS independent "a screenshot adb takes is wider than tall" 15 and_shape wide
  on AND-ORIENTATION-BACK 120 sim orientation portrait
  verified AND-ORIENTATION-BACK "sim orientation portrait"
  [ "$RC" != 0 ] || AND_TURNED=0
  witness AND-ORIENTATION-BACK-WITNESS independent "a screenshot adb takes is taller than wide" 15 and_shape tall
  turn_rounds "${SMIX_E2E_TURN_ROUNDS:-8}"

  ask AND-PERMISSION-RESET 90 sim permission --device "$SERIAL" --app "$AND_APPID" camera reset
  verified AND-PERMISSION-RESET "sim permission camera reset"
  holds AND-PERMISSION-RESET-STATE AND-PERMISSION-RESET "after.state is not asked" 'r["after"]["state"] == "not asked"'
  ask AND-LAUNCH-ASK 120 sim launch --device "$SERIAL" --app "$AND_APPID"
  on AND-TAP-ASK 120 tap id:fixture_ask_camera
  verified AND-TAP-ASK "tap id:fixture_ask_camera"
  if until_ok 20 popup_listed "while using|only this time|allow"; then
    pass AND-PERMISSION-RESET-WITNESS "[independent] the system asks for the camera, which it does only while the permission is unanswered :: $SAW"
    on AND-POPUP-ACTION 90 system-popup-action "$POPUP" "$BUTTON"
    verified AND-POPUP-ACTION "system-popup-action $POPUP $BUTTON"
    holds AND-POPUP-ACTION-FIELDS AND-POPUP-ACTION "before.popups lists the popup pressed" 'a in r["before"]["popups"]' "$POPUP"
    witness AND-POPUP-ACTION-WITNESS independent "the package's line has the camera granted, which only the button pressed does" 15 camera_granted true
  else
    flunk AND-PERMISSION-RESET-WITNESS "[independent] no system dialog with an allowing button after the app asked for the camera :: $SAW"
  fi
  ask AND-PERMISSION-REVOKE 90 sim permission --device "$SERIAL" --app "$AND_APPID" camera revoke
  verified AND-PERMISSION-REVOKE "sim permission camera revoke"
  holds AND-PERMISSION-REVOKE-STATE AND-PERMISSION-REVOKE "after.state is denied" 'r["after"]["state"] == "denied"'
  witness AND-PERMISSION-REVOKE-WITNESS same-source "the package's line has the camera not granted" 15 camera_granted false

  # two changes read back with one look, because the tool answers after it
  # has made them: each is driven once so an answer that is not so shows
  REV_PORT=$((AND_PORT + 1))
  ask AND-REVERSE 60 sim reverse --device "$SERIAL" "$REV_PORT"
  verified AND-REVERSE "sim reverse $REV_PORT"
  witness AND-REVERSE-WITNESS same-source "adb reverse --list has device port $REV_PORT" 10 reverse_listed yes
  ask AND-REVERSE-REMOVE 60 sim reverse --device "$SERIAL" "$REV_PORT" --remove
  verified AND-REVERSE-REMOVE "sim reverse $REV_PORT --remove"
  witness AND-REVERSE-REMOVE-WITNESS same-source "adb reverse --list no longer has device port $REV_PORT" 10 reverse_listed no
  if stays_on off; then
    ask AND-STAY-AWAKE 60 sim stay-awake --device "$SERIAL" on
    STAY_AWAKE_SET=1
    verified AND-STAY-AWAKE "sim stay-awake on"
    witness AND-STAY-AWAKE-WITNESS same-source "the device's setting reads on" 10 stays_on on
    ask AND-STAY-AWAKE-BACK 60 sim stay-awake --device "$SERIAL" off
    verified AND-STAY-AWAKE-BACK "sim stay-awake off"
    witness AND-STAY-AWAKE-BACK-WITNESS same-source "the device's setting reads off again" 10 stays_on off
    # only a setting read off is left to itself at the end
    if stays_on off; then STAY_AWAKE_SET=0; fi
  else
    left_out AND-STAY-AWAKE "$SERIAL already stays awake ($SAW), and this check only turns on what it can turn back off"
  fi

  if [ "$(and_sh su 0 id -u)" = 0 ]; then
    ask AND-PERMISSION-GRANT 90 sim permission --device "$SERIAL" --app "$AND_APPID" notifications grant
    verified AND-PERMISSION-GRANT "sim permission notifications grant"
    printf '{"message":{"notification":{"title":"Read back","body":"one"},"data":{"kind":"results"}}}' >"$WORK/fcm.json"
    ask AND-PUSH 90 sim push --device "$SERIAL" --app "$AND_APPID" --payload "$WORK/fcm.json"
    unverified AND-PUSH "sim push" "sim push"
    # the app posts the notification some time after the push was accepted,
    # and `sim notification tap` reads the list once: it is asked only once
    # the list has the notification
    witness AND-PUSH-LISTED same-source "sim notification list has the notification the push posted" 30 notification_listed "Read back"
    if notification_listed "Read back"; then
      ask AND-NOTIFICATION-TAP 120 sim notification tap --device "$SERIAL" --app "$AND_APPID" --title "Read back" --runner-port "$AND_PORT"
      verified AND-NOTIFICATION-TAP "sim notification tap"
      holds AND-NOTIFICATION-TAP-FIELDS AND-NOTIFICATION-TAP "after.opened is the title, after.front the app, read through adb dumpsys activity" \
        'r["after"]["opened"] == "Read back" and r["after"]["front"] == a and r["after"]["readThrough"] == "adb dumpsys activity"' "$AND_APPID"
    else
      flunk AND-NOTIFICATION-TAP "sim notification tap was not asked: the list never had the notification :: $SAW"
    fi
    witness AND-NOTIFICATION-TAP-WITNESS independent "the app's own label shows the message it was opened with (this also witnesses the push)" 20 app_has push_opened "Read back"
  else
    left_out AND-PUSH "$SERIAL gives no root shell, and an FCM message is delivered as root; sim notification tap has no notification to open either"
  fi

  reconcile AND-RECONCILE
  ask AND-CLEAR-DATA 120 sim clear-data --device "$SERIAL" --app "$AND_APPID"
  unverified AND-CLEAR-DATA "sim clear-data on Android" "sim clear-data"
  ask AND-RUNNER-DOWN 120 runner down --platform android --device "$SERIAL" --runner-port "$AND_PORT"
  [ "$RC" != 0 ] || AND_UP=0
  verified AND-RUNNER-DOWN "runner down"
  runner_fields AND-RUNNER-DOWN "$AND_PORT" false
  holds AND-RUNNER-DOWN-RUNNING AND-RUNNER-DOWN "after.running is false: the runner's process is off the device" 'r["after"]["running"] is False'
  witness AND-RUNNER-DOWN-WITNESS independent "the port no longer answers /health to curl" 15 health_silent "$AND_PORT"
  note AND-RUNNER-DOWN-PROCESSES "processes on the device with the runner's name: $(and_sh ps -A -o NAME | grep -c "$AND_RUNNER")"
  ask AND-RUNNER-UNINSTALL 120 runner uninstall --platform android --device "$SERIAL"
  verified AND-RUNNER-UNINSTALL "runner uninstall"
  holds AND-RUNNER-UNINSTALL-FIELD AND-RUNNER-UNINSTALL "after.installed is false" 'r["after"]["installed"] is False'
  witness AND-RUNNER-UNINSTALL-WITNESS same-source "pm has no path for the runner's package" 15 and_lacks "$AND_RUNNER"

  if [ "$REBOOTS" = 1 ]; then
    for i in 1 2 3 4 5 6; do
      ask "AND-REBOOT-SHUTDOWN-$i" 240 sim shutdown --device "$AND"
      until_ok 90 adb_gone "$SERIAL" || { flunk "AND-BOOT-INSTALL-$i" "sim shutdown exit $RC and adb still lists $SERIAL :: $(said "AND-REBOOT-SHUTDOWN-$i")"; break; }
      AND_WE_BOOTED=1
      ask "AND-REBOOT-$i" 900 sim boot --device "$AND" --wait-ms 600000
      s="$(field "AND-REBOOT-$i" 'r["device"]["id"]')"
      pre="exit $RC in $(cat "$WORK/AND-REBOOT-$i.took") s as ${s:-no serial}, verified $(field "AND-REBOOT-$i" 'r["verified"]')"
      case "$s" in emulator-*) SERIAL="$s" DEV="$s" ;; *) flunk "AND-BOOT-INSTALL-$i" "sim boot named no emulator: $pre :: $(said "AND-REBOOT-$i")"; break ;; esac
      listed=no; ! adb_lists "$s" || listed=yes
      ask "AND-REINSTALL-$i" 240 sim install --device "$s" "$APK"
      note "AND-BOOT-INSTALL-$i" "sim boot $pre; adb devices listed it before the install: $listed; sim install at once: exit $RC in $(cat "$WORK/AND-REINSTALL-$i.took") s :: $(said "AND-REINSTALL-$i") :: adb get-state afterwards: $(adb -s "$s" get-state 2>&1)"
    done
  else
    left_out AND-BOOT-INSTALL "--no-reboots: sim boot followed at once by sim install was not run"
  fi

  if [ "$AND_INSTALLED" = 1 ]; then
    ask AND-UNINSTALL 120 sim uninstall --device "$SERIAL" --app "$AND_APPID"
    [ "$RC" != 0 ] || AND_INSTALLED=0
    verified AND-UNINSTALL "sim uninstall"
    witness AND-UNINSTALL-WITNESS same-source "pm has no path for the package" 15 and_lacks "$AND_APPID"
  fi
  ask AND-SHUTDOWN 240 sim shutdown --device "$AND"
  verified AND-SHUTDOWN "sim shutdown"
  if until_ok 90 adb_gone "$SERIAL"; then
    AND_WE_BOOTED=0
    pass AND-SHUTDOWN-WITNESS "[same-source] adb devices no longer lists $SERIAL"
  else
    flunk AND-SHUTDOWN-WITNESS "[same-source] adb devices still lists $SERIAL"
  fi
}

# ---- iOS -------------------------------------------------------------------
# shellcheck source=lib/read-back-ios.sh
source "$ROOT/scripts/dev/lib/read-back-ios.sh"

ios_leg() {
  local state was rc
  log "ios: $IOS"
  command -v xcrun >/dev/null 2>&1 || cannot_judge "no xcrun"
  [ -d "$APP" ] || cannot_judge "no iOS fixture — run: bash scripts/dev/build-fixture-app.sh"
  UDID="$("$SMIX" sim resolve --device "$IOS" 2>/dev/null | tail -1)" || cannot_judge "no iOS simulator registered as $IOS"
  [ -n "$UDID" ] || cannot_judge "$IOS resolves to nothing"
  e2e_yield_if_held "$UDID"
  state="$(simulator_state "$UDID")"
  [ "$state" = Shutdown ] || cannot_judge "$UDID is $state on arrival — this boots it from nothing"
  DEV="$UDID" PORT="$IOS_PORT"

  # without --json: the line a script reads the device from comes last
  IOS_WE_BOOTED=1
  timed "$WORK/ios-boot.took" 900 "$SMIX" sim boot --device "$UDID" --wait-ms 600000 >"$WORK/ios-boot.out" 2>"$WORK/ios-boot.err"
  rc=$?
  [ "$(simulator_state "$UDID")" = Booted ] || fail "sim boot exited $rc and $UDID is $(simulator_state "$UDID"): $(tail -3 "$WORK/ios-boot.err")"
  if [ "$rc" = 0 ] && [ "$(tail -1 "$WORK/ios-boot.out")" = "booted: $UDID" ]; then
    pass IOS-BOOT-LINES "sim boot without --json ends on \`booted: <udid>\`; its lines: $(tr '\n' '|' <"$WORK/ios-boot.out")"
  else
    flunk IOS-BOOT-LINES "sim boot without --json exited $rc and does not end on \`booted: $UDID\`; its lines: $(tr '\n' '|' <"$WORK/ios-boot.out")"
  fi

  was=1; ios_has || was=0
  ask IOS-INSTALL 240 sim install --device "$UDID" "$APP"
  [ "$was" = 1 ] || IOS_INSTALLED=1
  verified IOS-INSTALL "sim install"
  holds IOS-INSTALL-APP IOS-INSTALL "after.app is the bundle id installed" 'r["after"]["app"] == a' "$IOS_APPID"
  witness IOS-INSTALL-WITNESS same-source "simctl has an app container for the bundle id" 15 ios_has
  appearance_checks IOS "$UDID" ios_appearance same-source "\`simctl ui appearance\`, which is also what the product reads"

  ios_permission_and_launch
  ios_screen
  ios_keyboard
  ios_unread_and_books
  ios_power
}

# lock, off, on again with --json, the capsule, and off for good
ios_power() {
  ask IOS-LOCK 60 sim lock --device "$UDID"
  verified IOS-LOCK "sim lock"
  holds IOS-LOCK-FIELD IOS-LOCK "after.locked is true" 'r["after"]["locked"] is True'
  witness IOS-LOCK-WITNESS same-source "SpringBoard's lock state, asked with notifyutil" 10 ios_locked
  ask IOS-SHUTDOWN 240 sim shutdown --device "$UDID"
  verified IOS-SHUTDOWN "sim shutdown"
  witness IOS-SHUTDOWN-WITNESS same-source "simctl's device list" 30 sim_is Shutdown
  IOS_WE_BOOTED=1
  ask IOS-BOOT 900 sim boot --device "$UDID" --wait-ms 600000
  verified IOS-BOOT "sim boot --json"
  witness IOS-BOOT-WITNESS same-source "simctl's device list" 30 sim_is Booted
  ios_capsule
  if [ "$IOS_INSTALLED" = 1 ]; then
    # capsule down shuts down a simulator smix booted; the app comes off a running one
    if [ "$(simulator_state "$UDID")" != Booted ]; then
      IOS_WE_BOOTED=1
      ask IOS-BOOT-AGAIN 900 sim boot --device "$UDID" --wait-ms 600000
    fi
    ask IOS-UNINSTALL 120 sim uninstall --device "$UDID" --app "$IOS_APPID"
    [ "$RC" != 0 ] || IOS_INSTALLED=0
    verified IOS-UNINSTALL "sim uninstall"
    witness IOS-UNINSTALL-WITNESS same-source "simctl has no app container for the bundle id" 15 ios_lacks
  fi
  ask IOS-SHUTDOWN-END 240 sim shutdown --device "$UDID"
  verified IOS-SHUTDOWN-END "sim shutdown, at the end"
  if until_ok 30 sim_is Shutdown; then
    IOS_WE_BOOTED=0
    pass IOS-SHUTDOWN-END-WITNESS "[same-source] $SAW"
  else
    flunk IOS-SHUTDOWN-END-WITNESS "[same-source] $SAW"
  fi
}

# the emulator goes before the simulator boots: a 24 GB host has room for one
table_read "$ROOT/crates/smix-cli/src/outcome/changes.rs"
[ "$(grep -c . "$WORK/table.tsv")" -gt 0 ] || cannot_judge "the table of commands in crates/smix-cli/src/outcome/changes.rs read as empty"
case " $LEGS " in *" android "*) android_leg ;; esac
case " $LEGS " in *" ios "*) ios_leg ;; esac

note LEGS "devices driven by this run: $LEGS"
note TABLE-NOT-ASKED "commands of the table this run did not ask: $(table_not_asked)"
note SUMMARY "passed $PASSES, failed $FAILS, skipped $SKIPS"
if [ "$FAILS" = 0 ]; then
  echo "C11-RESULTS-PASS"
else
  echo "C11-RESULTS-FAIL n=$FAILS"
  exit 1
fi
