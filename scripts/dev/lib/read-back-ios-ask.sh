# shellcheck shell=bash
# Sourced by read-back-ios.sh: the app asks for notifications, the system's
# prompt is answered, and a push is sent to the app that was allowed.
#
# The first screen of the fixture counts the presses its ask button
# received and shows what the system answered the request with, in
# `fixture-ask-count`: `asks 0 unanswered`, then `asks 1 pending` while a
# prompt stands, then `asks 1 granted` or `asks 1 denied`. With no prompt
# listed, that label says which of three things happened: the tap never
# reached the button, the system answered without prompting, or a prompt
# stands that the runner does not list.
#
# Needs read-back-checks.sh, read-back-ios-launch.sh, the script's `on`, and UDID,
# IOS_APPID, IOS_PORT, DEV, PORT, TYPED.

NOTIFICATIONS_ALLOWED=0 NOTIFICATIONS_SAID="nothing: the label was never read"

# ask_labels: the two labels of the ask, from a tree read now
ask_labels() {
  look "$UDID" "$IOS_PORT" || { printf 'the tree could not be read (%s)' "$(tail -1 "$WORK/tree.err")"; return 0; }
  printf '"%s", "%s"' "$(node fixture-ask-count said)" "$(node fixture-notifications said)"
}
# keyboard_box: `x y w h` of the keyboard in the tree last read, or nothing
keyboard_box() {
  python3 -c '
import json, sys
def walk(n):
    if n.get("rawType") == "keyboard" or n.get("role") == "keyboard":
        b = n["bounds"]
        print("%d %d %d %d" % (round(b["x"]), round(b["y"]), round(b["w"]), round(b["h"])))
        sys.exit(0)
    for c in n.get("children") or []:
        walk(c)
try:
    walk(json.load(open(sys.argv[1]))["root"])
except (ValueError, KeyError):
    pass' "$WORK/tree.json"
}
# whether the app says it may notify, kept for the push
notifications_read() {
  NOTIFICATIONS_ALLOWED=0
  ! app_says fixture-notifications "notifications allowed" || NOTIFICATIONS_ALLOWED=1
  NOTIFICATIONS_SAID="$SAW"
}

# the ask, on a launch of its own. The fills before it leave the keyboard
# up, and the row of the ask button is where a keyboard's top edge falls;
# those checks are done by then and a launch takes nothing from them.
# `hide-keyboard` would put it away too, and is itself judged in this run:
# its failure would become this check's.
ios_ask() {
  local tag=IOS-POPUP-ACTION before kb after why
  launch_fresh IOS-LAUNCH-ASK
  launch_with_a_runner IOS-LAUNCH-ASK
  until_ok 30 app_says fixture-ask-count "asks 0 unanswered" || { flunk "$tag" "the first screen did not come up with its ask count at zero :: $SAW"; return 0; }
  keyboard_in_tree no
  kb="$SAW"
  before="$(ask_labels)"
  on IOS-TAP-ASK 120 tap id:fixture-ask-notifications
  verified IOS-TAP-ASK "tap id:fixture-ask-notifications"
  witness IOS-TAP-ASK-WITNESS independent "the app counted one press of its ask button" 15 app_has fixture-ask-count "asks 1 "
  if until_ok 20 popup_listed "allow"; then
    on "$tag" 90 system-popup-action "$POPUP" "$BUTTON"
    verified "$tag" "system-popup-action $POPUP $BUTTON"
    holds "$tag-FIELDS" "$tag" "before.popups lists the popup pressed" 'a in r["before"]["popups"]' "$POPUP"
    witness "$tag-WITNESS" independent "the app's own label, read from the system's setting once the prompt answered" 20 app_says fixture-notifications "notifications allowed"
    witness "$tag-WITNESS-ANSWER" independent "the app's own request came back granted" 20 app_says fixture-ask-count "asks 1 granted"
  else
    why="$SAW"
    after="$(ask_labels)"
    case "$after" in
      '"asks 0 '*) why="the app counted no press: the tap did not reach the button :: the runner's list: $why" ;;
      '"asks 1 pending"'*) why="the app asked and its request is unanswered: a prompt should stand :: the runner's list: $why" ;;
      '"asks 1 '*) why="the app asked and the system answered at once, without a prompt :: the runner's list: $why" ;;
      *) why="the app's count reads as neither one press nor none :: the runner's list: $why" ;;
    esac
    flunk "$tag" "no system prompt with an Allow button listed within 20 s of the tap: $why :: the app's labels before the tap: $before ($kb); after: $after"
  fi
}

# a tap whose target lies under the keyboard, the row above its keys
# included, touches nothing; once the keyboard is put away the same tap
# lands. Placed after the prompt was answered: the button no longer
# prompts then, and its count still counts. Asked with `--json` for the
# code, and without for the sentence.
ios_tap_under_keyboard() {
  local tag=IOS-Q-TAP-UNDER-KEYBOARD before after count read_as
  on "$tag-FILL" 120 fill id:fixture-input --text "$TYPED"
  keyboard_in_tree yes
  before="$(ask_labels)"
  note "$tag-BEFORE" "after a fill (exit $RC) $SAW; as x y w h the ask button is at ($(node fixture-ask-notifications box)) and the keyboard at ($(keyboard_box)); the app's labels: $before"
  on "$tag" 120 tap id:fixture-ask-notifications
  after="$(ask_labels)"
  if [ "$RC" = 1 ] && is "$tag" 'r["code"] == "NOT_VISIBLE"' && [ "$after" = "$before" ]; then
    pass "$tag" "tap id:fixture-ask-notifications with the keyboard up: exit 1, NOT_VISIBLE, the app's labels stayed $after :: $(whole "$tag" json)"
  else
    flunk "$tag" "tap id:fixture-ask-notifications with the keyboard up: expected exit 1, NOT_VISIBLE and the app's labels unchanged; exit $RC :: stdout: $(whole "$tag" json) stderr: $(whole "$tag" err) :: the app's labels went from $before to $after"
  fi
  before="$after"
  tell "$tag-TEXT" 120 tap id:fixture-ask-notifications --device "$DEV" --runner-port "$PORT"
  after="$(ask_labels)"
  if [ "$RC" = 1 ] && cat "$WORK/$tag-TEXT.out" "$WORK/$tag-TEXT.err" | grep -q 'is under the keyboard' && [ "$after" = "$before" ]; then
    pass "$tag-TEXT" "the same tap without --json: exit 1, says it is under the keyboard, the app's labels stayed $after"
  else
    flunk "$tag-TEXT" "the same tap without --json: expected exit 1, a sentence saying it is under the keyboard and the app's labels unchanged; exit $RC :: stdout: $(whole "$tag-TEXT" out) stderr: $(whole "$tag-TEXT" err) :: the app's labels went from $before to $after"
  fi
  # a prompt these taps raised would stand over every screen after this
  if popup_listed "allow"; then
    on "$tag-POPUP" 90 system-popup-action "$POPUP" "$BUTTON"
    note "$tag-POPUP" "a prompt stood after the taps under the keyboard and was answered: exit $RC :: $SAW"
  fi
  on "$tag-HIDE" 120 hide-keyboard
  note "$tag-HIDE" "hide-keyboard before the same tap: exit $RC :: $(said "$tag-HIDE")"
  count=""
  if look "$DEV" "$PORT"; then
    read_as="the tree holds fixture-ask-count as \"$(node fixture-ask-count said)\""
    count="$(node fixture-ask-count said | awk '{ print $2 }')"
  else
    read_as="the tree could not be read (exit $?): $(tail -1 "$WORK/tree.err")"
  fi
  on "$tag-HIDDEN" 120 tap id:fixture-ask-notifications
  verified "$tag-HIDDEN" "tap id:fixture-ask-notifications once the keyboard was put away"
  # without the count before, the label the app already shows would pass
  if [[ "$count" =~ ^[0-9]+$ ]]; then
    witness "$tag-HIDDEN-WITNESS" independent "the app counted one more press than its $count before" 15 app_has fixture-ask-count "asks $((count + 1)) "
  else
    flunk "$tag-HIDDEN-WITNESS" "the app's press count before the tap could not be read, so one more press cannot be told from none: $read_as"
  fi
  notifications_read
}

# sim push is refused for an app that was not allowed to notify, so it is
# asked only of one that says it was
ios_push() {
  if [ "$NOTIFICATIONS_ALLOWED" != 1 ]; then
    left_out IOS-PUSH "sim push is asked of an app allowed to notify, and this one was not (IOS-POPUP-ACTION): it last said $NOTIFICATIONS_SAID"
    return 0
  fi
  printf '{"aps":{"alert":{"title":"Read back","body":"one"}}}' >"$WORK/apns.json"
  ask IOS-PUSH 90 sim push --device "$UDID" --app "$IOS_APPID" --payload "$WORK/apns.json"
  # accepted, and nothing reads the delivery: `unverified` holds readOutcome to unread
  unverified IOS-PUSH "sim push" "sim push"
  ask IOS-PUSH-LISTED 60 sim notification list --device "$UDID" --app "$IOS_APPID"
  note IOS-PUSH-LISTED "sim notification list afterwards: $(head -c 400 "$WORK/IOS-PUSH-LISTED.json")"
}
