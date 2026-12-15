# shellcheck shell=bash
# Measurements on the iOS simulator taken before a read-back changes,
# sourced by the device job: a tap aimed at a button under the keyboard
# (M2) and what the keyboard does after `hide-keyboard` answered (M3 ①).
# read-back-measure-ios-fill.sh and read-back-measure-ios-misc.sh hold the
# others and source this file for the shared steps.
#
# Each measurement prints `MEASURE <id> …` readings and carries a control
# that proves the instrument can read the other outcome; a control that did
# not read it prints `MEASURE-UNJUDGED <id> <why>`.
#
# The job sets SMIX (the binary, through the job's wrapper), OUT (its output
# directory) and SMIX_E2E_IOS, the UDID of smix's own simulator: the only
# device asked, never one read from a listing. Each measurement boots it,
# installs the fixture, brings a runner up on a port nobody listens on, and
# shuts it down at its end.

MIOS_LIB="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=SCRIPTDIR/read-back-measure-common.sh
source "$MIOS_LIB/read-back-measure-common.sh"
MIOS_APP_ID=jp.golia.smix.fixture
MIOS_APP="$MIOS_LIB/../../../test-fixtures/demo-app/build/SmixFixture.app"
MIOS_POLL="$MIOS_LIB/read-back-measure-poll.py"
UDID="${SMIX_E2E_IOS:-}"
PORT=""
# how many rounds, and how long each poll reads, in milliseconds
M2_ROUNDS=5 M3_ROUNDS=20 M3_RECORDED_ROUNDS=5 M3_POLL_MS=2000 M3_CONTROL_POLL_MS=4000

# mios_up <id>: boot, install the fixture, runner up; a step that fails
# says so as MEASURE-UNJUDGED <id> and the caller stops
mios_up() {
  [ -n "$UDID" ] || { unjudged "$1 SMIX_E2E_IOS names no simulator"; return 1; }
  msmix "$1-boot" 900 sim boot --device "$UDID" --wait-ms 600000
  [ "$RC" = 0 ] || { unjudged "$1 sim boot exit $RC $(one_line "$OUT/$1-boot.json")"; return 1; }
  msmix "$1-install" 240 sim install --device "$UDID" "$MIOS_APP"
  [ "$RC" = 0 ] || { unjudged "$1 sim install exit $RC $(one_line "$OUT/$1-install.json")"; return 1; }
  PORT="$(free_port)"
  mios_runner_up "$1"
}

mios_runner_up() {
  msmix "$1-runner-up" 900 runner up --device "$UDID" --app "$MIOS_APP_ID" --runner-port "$PORT"
  [ "$RC" = 0 ] || { unjudged "$1 runner up exit $RC $(one_line "$OUT/$1-runner-up.json")"; return 1; }
}

mios_runner_down() { msmix "$1-runner-down" 120 runner down --device "$UDID" --runner-port "$PORT"; }

# mios_down <id>: the runner and the simulator off again
mios_down() {
  mios_runner_down "$1-end"
  msmix "$1-shutdown" 240 sim shutdown --device "$UDID"
  reading "$1 shutdown exit=$RC"
}

# on <tag> <secs> <command…>: msmix against the simulator and its runner
on() {
  local tag="$1" secs="$2"
  shift 2
  msmix "$tag" "$secs" "$@" --device "$UDID" --runner-port "$PORT"
}

# mios_launch <tag> [-- <launch arguments…>]: end the app and launch it again
mios_launch() {
  local tag="$1"
  shift
  msmix "$tag-terminate" 90 sim terminate --device "$UDID" --app "$MIOS_APP_ID"
  msmix "$tag-launch" 120 sim launch --device "$UDID" --app "$MIOS_APP_ID" "$@"
}

# mios_tree <tag> [--keyboard]: the tree now, as $OUT/<tag>.tree.json
mios_tree() {
  local tag="$1"
  shift
  with_deadline 90 "$SMIX" tree --json "$@" --device "$UDID" --runner-port "$PORT" \
    >"$OUT/$tag.tree.json" 2>"$OUT/$tag.tree.err" </dev/null
}

# mios_node <tree file> <id> <said|box>: the first element carrying the id;
# its words, or `x,y,w,h`; `-` when no element has it
mios_node() {
  python3 -c '
import json, sys
want, how = sys.argv[2], sys.argv[3]
def walk(n):
    if (n.get("identifier") or "").split("/")[-1] == want:
        if how == "said":
            print(n.get("label") or n.get("title") or n.get("text") or n.get("value") or "")
        else:
            b = n["bounds"]
            print("%d,%d,%d,%d" % (round(b["x"]), round(b["y"]), round(b["w"]), round(b["h"])))
        sys.exit(0)
    for c in n.get("children") or []:
        walk(c)
try:
    walk(json.load(open(sys.argv[1]))["root"])
except (ValueError, KeyError):
    pass
print("-")' "$1" "$2" "$3"
}

# mios_says <tag> <id> <text> <secs>: the element says exactly the text
# within the seconds; SAW is the last thing it said
mios_says() {
  local tag="$1" id="$2" want="$3" until=$((SECONDS + $4))
  while :; do
    mios_tree "$tag"
    SAW="$(mios_node "$OUT/$tag.tree.json" "$id" said)"
    [ "$SAW" != "$want" ] || return 0
    [ "$SECONDS" -lt "$until" ] || return 1
  done
}

# mios_read <tag> <id>: what the element says now, in SAW
mios_read() {
  mios_tree "$1"
  SAW="$(mios_node "$OUT/$1.tree.json" "$2" said)"
}

# mios_popups <tag>: `<count>:<first title>` of the system popups listed now
mios_popups() {
  with_deadline 30 "$SMIX" system-popups --json --device "$UDID" --runner-port "$PORT" \
    >"$OUT/$1.popups.json" 2>"$OUT/$1.popups.err" </dev/null
  jfield "$OUT/$1.popups.json" '"%d:%s" % (len(r["popups"]), (r["popups"][0].get("title") or "").replace(" ", "_") if r["popups"] else "")'
}

# mios_answer_popup <tag>: the first popup listed answered with its last button
mios_answer_popup() {
  local popup button
  popup="$(jfield "$OUT/$1.popups.json" 'r["popups"][0]["id"]')"
  button="$(jfield "$OUT/$1.popups.json" 'r["popups"][0]["buttons"][-1]["id"]')"
  [ "$popup" != - ] || return 0
  on "$1-answer" 90 system-popup-action "$popup" "$button"
  reading "$1 answered popup=$popup button=$button exit=$RC"
}

asks_of() { printf '%s' "$1" | sed -n 's/^asks \([0-9][0-9]*\).*/\1/p'; }

# m2_frames <tree file>: the keyboard's frame, each of its ancestors', the button's
m2_frames() {
  python3 -c '
import json, sys
def box(n):
    b = n["bounds"]
    return "%d,%d,%d,%d" % (round(b["x"]), round(b["y"]), round(b["w"]), round(b["h"]))
def find(n, path, test):
    if test(n):
        return path + [n]
    for c in n.get("children") or []:
        hit = find(c, path + [n], test)
        if hit:
            return hit
    return None
try:
    root = json.load(open(sys.argv[1]))["root"]
except (ValueError, KeyError):
    print("tree=unread"); sys.exit()
kb = find(root, [], lambda n: n.get("rawType") == "keyboard" or n.get("role") == "keyboard")
bt = find(root, [], lambda n: (n.get("identifier") or "").split("/")[-1] == "fixture-ask-notifications")
print("keyboard=%s ancestors=%s button=%s" % (
    box(kb[-1]) if kb else "none",
    ";".join(box(n) for n in kb[:-1]) if kb else "none",
    box(bt[-1]) if bt else "none"))' "$1"
}

# m2_round <i>: the ask from a fresh state, aimed under the keyboard, then
# after hide-keyboard (the control: that tap is counted)
m2_round() {
  local i="$1" t="M2-r$1" k a0 a1 a2 a3 a4 up text down hid under=unread
  mios_runner_down "$t"
  msmix "$t-revoke" 180 sim permission --device "$UDID" --app "$MIOS_APP_ID" notifications revoke
  msmix "$t-reset" 180 sim permission --device "$UDID" --app "$MIOS_APP_ID" notifications reset
  mios_launch "$t"
  mios_runner_up "$t" || { tally_round 2; return 0; }
  mios_says "$t-fresh" fixture-ask-count "asks 0 unanswered" 30 \
    || { unjudged "M2 round=$i the first screen did not say asks 0 unanswered: $SAW"; tally_round 2; return 0; }
  for k in 1 2 3; do on "$t-fill-$k" 120 fill id:fixture-input --text "m2 round $i fill $k"; done
  mios_tree "$t-before" --keyboard
  msmix "$t-shot" 60 sim screenshot --device "$UDID" "$OUT/$t-before.png"
  reading "M2 round=$i at-the-tap $(m2_frames "$OUT/$t-before.tree.json") shot=$t-before.png"
  a0="$(asks_of "$(mios_node "$OUT/$t-before.tree.json" fixture-ask-count said)")"
  on "$t-tap" 120 tap id:fixture-ask-notifications
  up="exit=$RC verified=$(jfield "$OUT/$t-tap.json" 'r["verified"]')"
  mios_read "$t-after-tap" fixture-ask-count
  a1="$(asks_of "$SAW")"
  up="$up asks=$a0->$a1 popups=$(mios_popups "$t-tap")"
  mios_answer_popup "$t-tap"
  # the same tap without --json, for the line naming what it was aimed inside
  with_deadline 120 "$SMIX" tap id:fixture-ask-notifications --device "$UDID" --runner-port "$PORT" \
    >"$OUT/$t-text.out" 2>&1 </dev/null
  text="exit=$? aimed=\"$(grep -m1 'aimed inside' "$OUT/$t-text.out" | tr ' ' '_')\""
  mios_read "$t-after-text" fixture-ask-count
  a2="$(asks_of "$SAW")"
  text="$text asks=$a1->$a2 popups=$(mios_popups "$t-text")"
  mios_answer_popup "$t-text"
  on "$t-hide" 90 hide-keyboard
  hid="$RC"
  mios_read "$t-hidden" fixture-ask-count
  a3="$(asks_of "$SAW")"
  on "$t-tap-down" 120 tap id:fixture-ask-notifications
  down="exit=$RC verified=$(jfield "$OUT/$t-tap-down.json" 'r["verified"]') hide-keyboard-exit=$hid"
  mios_read "$t-after-down" fixture-ask-count
  a4="$(asks_of "$SAW")"
  down="$down asks=$a3->$a4 popups=$(mios_popups "$t-tap-down")"
  mios_answer_popup "$t-tap-down"
  reading "M2 round=$i keyboard-up $up text $text keyboard-down $down"
  if [ -n "$a3" ] && [ -n "$a4" ] && [ "$a4" = $((a3 + 1)) ]; then
    [ -z "$a0" ] || [ -z "$a1" ] || under="$([ "$a1" -gt "$a0" ] && echo yes || echo no)"
    reading "M2 round=$i control=counted judged=yes counted-under-keyboard=$under"
    control_judged
    [ "$under" != unread ] || { unjudged "M2 round=$i the count was not read around the tap under the keyboard: $a0->$a1"; tally_round 2; return 0; }
    tally_round 0
  else
    unjudged "M2 round=$i the tap after hide-keyboard was not counted once: asks $a3->$a4"
    tally_round 2
  fi
}

# measure_keyboard_ios: M2's iOS half, five rounds
measure_keyboard_ios() {
  local i
  mios_up M2 || return 0
  for i in $(seq 1 "$M2_ROUNDS"); do round_started; m2_round "$i"; done
  mios_down M2
}

# m3_round <screen> <field> <label> <i> <for-ms> [control]: hide-keyboard,
# then /keyboard-state every 50 ms; a control taps the field again once
# the first read is in, and M3_BACK is its reads judged around that tap
# (read-back-measure-poll.py judge), which must see the focus come back. An
# answer of `verified: true` and a first value that is not `none` is a
# keyboard undone before the first read. 1 when hide-keyboard did not
# answer, 2 when the answer claimed nothing and no read was `none`, 3 when
# no read said a value
m3_round() {
  local screen="$1" field="$2" label="$3" t="M3-1-$1-r$4" mark="" hid poller verified first early="" ended took
  on "$t-tap-field" 120 tap "id:$field"
  mios_says "$t-shown" "$label" "keyboard shown" 10 || { reading "M3-1 screen=$screen round=$4 no-keyboard said=\"$SAW\""; return 1; }
  on "$t" 90 hide-keyboard
  hid="$RC"
  [ -z "${6:-}" ] || { mark="$OUT/$t.first"; rm -f "${mark:?}"; }
  python3 "$MIOS_POLL" route "$PORT" "$MIOS_APP_ID" /keyboard-state focused 50 "$5" ${mark:+"$mark"} >"$OUT/$t.poll" 2>&1 &
  poller=$!
  if [ -n "$mark" ]; then
    until [ -e "$mark" ] || ! kill -0 "$poller" 2>/dev/null; do python3 -c 'import time; time.sleep(0.02)'; done
    on "$t-tap-back" 120 tap "id:$field"
    ended="$ENDED_MS" took="$TOOK"
  fi
  wait "$poller"
  [ -z "$mark" ] || M3_BACK="$(python3 "$MIOS_POLL" judge "$OUT/$t.poll" $((ended - took)) "$ended")"
  mios_read "$t-label" "$label"
  verified="$(jfield "$OUT/$t.json" 'r["verified"]')"
  first="$(poll_first "$OUT/$t.poll")"
  case "$verified $first" in
    "true none" | "true ") ;;
    true*) early=" left_ms=0 left_to=$first before_first_read=yes" ;;
  esac
  reading "M3-1 screen=$screen round=$4${6:+ control=yes} exit=$hid verified=$verified $(tail -1 "$OUT/$t.poll")$early app-label=\"$SAW\""
  command_answered "$hid" "$t" || return 1
  [ -n "$first" ] || return 3
  [ "$verified" = true ] || grep -q ' said=none$' "$OUT/$t.poll" || return 2
}

# m3_screen <launch argument> <field> <label> <rounds> <judged|recorded>
m3_screen() {
  local screen="${1#-}" i rc
  mios_launch "M3-1-$screen" -- "$1"
  for i in $(seq 1 "$4"); do
    round_started
    rc=0
    m3_round "$screen" "$2" "$3" "$i" "$M3_POLL_MS" || rc=$?
    case "$rc $5" in
      # on the recorded screen a hide that is refused is what is read
      "2 recorded") rc=0 ;;
      2*) unjudged "M3-1 screen=$screen round=$i its answer claimed no change and no read had the value asked for" ;;
      3*) unjudged "M3-1 screen=$screen round=$i $NO_VALUE_READ"; rc=2 ;;
    esac
    tally_round "$rc" || true
  done
  [ "$5" = judged ] || return 0
  # the focus came back: none before the tap, the field in a read begun after its answer
  M3_BACK=""
  if m3_round "$screen" "$2" "$3" control "$M3_CONTROL_POLL_MS" control \
    && case "$M3_BACK" in *" start=none "*" after="*"|$2|"*" judged=yes") ;; *) false ;; esac; then
    reading "M3-1 screen=$screen control=read-the-focus-come-back judged=yes"
    control_judged
  else
    unjudged "M3-1 screen=$screen the control's reads did not see the focus come back: ${M3_BACK:-no reads around the tap}"
  fi
}

# measure_hide_ios: M3 ①, twenty rounds on the two screens whose keyboard
# goes, five recorded on the one whose field keeps its focus
measure_hide_ios() {
  mios_up M3-1 || return 0
  m3_screen -live live-input live-keyboard "$M3_ROUNDS" judged
  m3_screen -uikit-signin-taps-away uks_email uks_keyboard "$M3_ROUNDS" judged
  m3_screen -hardware-keys hk_field hk_keyboard "$M3_RECORDED_ROUNDS" recorded
  mios_down M3-1
}
