# shellcheck shell=bash
# HK_WAS is read by the teardown of the script that sources this
# shellcheck disable=SC2034
# Sourced by read-back-ios.sh: `hide-keyboard` on the simulator, judged on
# three screens of the fixture by what each lets a keyboard do.
#
#   -live                    the field's Return key lets go of the keyboard
#   -uikit-signin-taps-away  the return key is Go, which submits and is not
#                            pressed; a touch on an empty spot ends editing
#   -hardware-keys           Return is taken and the field keeps its focus,
#                            nothing scrolls, no touch ends editing: the
#                            keyboard cannot be put away without acting on
#                            the screen, and the command says so and fails
#
# Each screen carries the app's own word on its keyboard, set from UIKit's
# keyboardDidShow and keyboardDidHide; that label is the witness.
#
# Needs read-back-checks.sh, `launch_fresh`, the script's `on`, and UDID,
# IOS_PORT, DEV, PORT. Sets HK_WAS for the script's teardown.

# no_keyboard <tag> <field id> <on|off|"">: no software keyboard came up on
# a field that was tapped. With a hardware keyboard connected none is due
# and the check is left out; otherwise the check has failed.
no_keyboard() {
  if [ "$3" = off ]; then
    flunk "$1" "no software keyboard came up on $2 with no hardware keyboard connected ($SAW)"
  else
    left_out "$1" "no software keyboard came up on $2 ($SAW; sim settings reads hardware-keyboard as ${3:-nothing}), so there is none to hide"
  fi
}

# keyboard_closes <TAG> <launch argument> <field id> <the app's keyboard
# label> <strategy> <on|off|"">: with `--json` the answer is ok and verified
# and the app saw the keyboard go; asked again without `--json`, the line
# names the strategy this screen lets close it
keyboard_closes() {
  local tag="$1" field="$3" label="$4" by="$5" hk="$6"
  launch_fresh "$tag-LAUNCH" -- "$2"
  until_ok 30 app_has "$field" "" || { flunk "$tag" "the screen $2 opens did not come up :: $SAW"; return 0; }
  on "$tag-TAP-FIELD" 120 tap "id:$field"
  until_ok 10 app_says "$label" "keyboard shown" || { no_keyboard "$tag" "$field" "$hk"; return 0; }
  on "$tag" 90 hide-keyboard
  verified "$tag" "hide-keyboard on $field ($2)"
  holds "$tag-FIELD" "$tag" "after.keyboard is false" 'r["after"]["keyboard"] is False'
  witness "$tag-WITNESS" independent "the app's own label, set from UIKit's keyboardDidHide" 15 app_says "$label" "keyboard hidden"

  on "$tag-TAP-AGAIN" 120 tap "id:$field"
  until_ok 10 app_says "$label" "keyboard shown" || { no_keyboard "$tag-SAID" "$field" "$hk"; return 0; }
  tell "$tag-SAID" 90 hide-keyboard --device "$DEV" --runner-port "$PORT"
  if [ "$RC" = 0 ] && grep -F "dismissed by $by" "$WORK/$tag-SAID.out" >/dev/null; then
    pass "$tag-SAID" "hide-keyboard without --json: exit 0 and it names $by :: $(whole "$tag-SAID" out) stderr: $(whole "$tag-SAID" err)"
  else
    flunk "$tag-SAID" "hide-keyboard without --json: exit $RC, expected exit 0 and \`dismissed by $by\` :: $(whole "$tag-SAID" out) stderr: $(whole "$tag-SAID" err)"
  fi
  witness "$tag-SAID-WITNESS" independent "the app's own label, set from UIKit's keyboardDidHide" 15 app_says "$label" "keyboard hidden"
}

# keyboard_refused <on|off|"">: on hk_field the command presses Return, which
# the field takes without letting go, finds nothing else to try that does
# not act on the screen, and fails naming what it tried and who holds focus
keyboard_refused() {
  local tag=IOS-HIDE-KEYBOARD-REFUSED before after
  launch_fresh IOS-LAUNCH-KEYS -- -hardware-keys
  until_ok 30 app_has hk_field "" || { flunk "$tag" "the screen with hk_field did not come up :: $SAW"; return 1; }
  on IOS-TAP-FIELD 120 tap id:hk_field
  until_ok 10 app_says hk_keyboard "keyboard shown" || { no_keyboard "$tag" hk_field "$1"; return 0; }
  before="$(node hk_counts said)"
  on "$tag" 90 hide-keyboard
  if [ "$RC" = 1 ] && is "$tag" 'r["ok"] is False' && grep -F "keyboard_did_not_close" "$WORK/$tag.err" >/dev/null; then
    pass "$tag" "hide-keyboard on a field that keeps its focus: exit 1, ok false, and the failure is keyboard_did_not_close :: stdout: $(whole "$tag" json) stderr: $(whole "$tag" err)"
  else
    flunk "$tag" "hide-keyboard on a field that keeps its focus: exit $RC, expected exit 1, ok false and keyboard_did_not_close :: stdout: $(whole "$tag" json) stderr: $(whole "$tag" err)"
  fi
  SAW="$(grep -o 'tried [^;]*; focus: [^;]*' "$WORK/$tag.err" | head -1)"
  case "$SAW" in
    "tried "*key:Return*"; focus: hk_field"*) pass "$tag-SAW" "the failure names what was tried, Return among it, and hk_field as holding focus :: $SAW" ;;
    *) flunk "$tag-SAW" "the failure does not name Return as tried and hk_field as holding focus :: saw \"$SAW\" in stderr: $(whole "$tag" err)" ;;
  esac
  look "$UDID" "$IOS_PORT"
  after="$(node hk_counts said)"
  SAW="hk_keyboard says \"$(node hk_keyboard said)\", hk_field_echo says \"$(node hk_field_echo said)\""
  case "$SAW" in
    'hk_keyboard says "keyboard shown", hk_field_echo says "'*'editing true"') pass "$tag-WITNESS" "[independent] the app still shows its keyboard and the field still edits :: $SAW" ;;
    *) flunk "$tag-WITNESS" "[independent] the command said the keyboard stayed, and the app does not say so :: $SAW $(tail -1 "$WORK/tree.err")" ;;
  esac
  case "$before -> $after" in
    *" submit 0 layer "*" -> "*" submit 1 layer "*) pass "$tag-RETURN-KEY" "[independent] the field received one Return, the key the command says it tried :: hk_counts \"$before\" -> \"$after\"" ;;
    *) flunk "$tag-RETURN-KEY" "[independent] the field's count of Return did not go from 0 to 1 :: hk_counts \"$before\" -> \"$after\"" ;;
  esac
  on "$tag-RESET" 120 tap id:hk_reset
  until_ok 10 app_says hk_keyboard "keyboard hidden" || note "$tag-RESET" "hk_reset was tapped (exit $RC) and the keyboard did not go :: $SAW"
}

# hide-keyboard where a keyboard can go and where it cannot, then what it
# says while a hardware keyboard is connected: readings, no verdict
ios_keyboard() {
  local was set_rc
  rewrites_check IOS
  ask IOS-Q-MINIMISED-READ 90 sim settings --device "$UDID"
  was="$(field IOS-Q-MINIMISED-READ '{True: "on", False: "off"}[r["settings"]["hardware-keyboard"]]')"
  keyboard_closes IOS-HIDE-KEYBOARD-RETURN -live live-input live-keyboard key:Return "$was"
  # asked only where a keyboard came up to hide; where none did, keyboard_closes has said so
  [ ! -f "$WORK/IOS-HIDE-KEYBOARD-RETURN.json" ] || holds IOS-HIDE-KEYBOARD-READ-ONCE IOS-HIDE-KEYBOARD-RETURN \
    "hide-keyboard is verified, and says with readOnce that the keyboard it read gone was read once" \
    'r["ok"] is True and r["verified"] is True and r.get("readOnce") is True'
  keyboard_closes IOS-HIDE-KEYBOARD-TOUCH -uikit-signin-taps-away uks_email uks_keyboard tap-above-keyboard "$was"
  keyboard_refused "$was" || return 0

  [ -n "$was" ] || { note IOS-Q-MINIMISED "sim settings does not read hardware-keyboard, so the question was not asked :: $(said IOS-Q-MINIMISED-READ)"; return 0; }
  HK_WAS="$was"
  ask IOS-Q-MINIMISED-SET 120 sim settings --device "$UDID" hardware-keyboard=on
  set_rc="$RC"
  on IOS-Q-MINIMISED-TAP 120 tap id:hk_field
  keyboard_in_tree yes
  look "$UDID" "$IOS_PORT"
  note IOS-Q-MINIMISED-BEFORE "hardware-keyboard=on (exit $set_rc, verified $(field IOS-Q-MINIMISED-SET 'r["verified"]')), hk_field tapped (exit $RC): $SAW; the app says \"$(node hk_keyboard said)\""
  on IOS-Q-MINIMISED 90 hide-keyboard
  note IOS-Q-MINIMISED "hide-keyboard with the hardware keyboard connected: exit $RC :: $(said IOS-Q-MINIMISED)"
  ask IOS-Q-MINIMISED-BACK 120 sim settings --device "$UDID" "hardware-keyboard=$was"
  [ "$RC" != 0 ] || HK_WAS=""
}
