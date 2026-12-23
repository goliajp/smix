# shellcheck shell=bash
# M9's iOS items on the simulator, sourced by the device job:
#
#   orientation   what the runner says after `sim orientation landscapeLeft`
#                 on a portrait-only page and on one that turns (the control:
#                 the page that turns must read a wide app frame)
#   push          how long a pushed notification takes to be listed (recorded)
#   settings-time how long a `sim settings` change with its read-back takes
#   hwkb          how many /keyboard-state requests the runner log shows for
#                 `hardware-keyboard=on` (the control: one request sent by
#                 this script must show up in the log)
#   keys          how long the focused element takes to change after tab and
#                 each arrow, and whether return and a letter change it
#
# Needs read-back-measure-ios.sh.

# shellcheck source=SCRIPTDIR/read-back-measure-ios.sh
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/read-back-measure-ios.sh"

M9_ROUNDS=5 M9_PUSHES=10 M9_PUSH_POLL_MS=5000 M9_SETTINGS=10 M9_KEY_ROUNDS=10 M9_KEY_POLL_MS=3000

# m9_space <tag>: the runner's /coordinate-space for the middle of the screen
m9_space() {
  curl -s -m 10 -H "App-Bundle-Id: $MIOS_APP_ID" "http://127.0.0.1:$PORT/coordinate-space?nx=0.5&ny=0.5" \
    >"$OUT/$1.space.json"
  printf 'app-frame=%s device-orientation=%s wide=%s' \
    "$(jfield "$OUT/$1.space.json" '"%dx%d" % (r["appFrame"]["w"], r["appFrame"]["h"])')" \
    "$(jfield "$OUT/$1.space.json" 'r["deviceOrientation"]')" \
    "$(jfield "$OUT/$1.space.json" '"yes" if r["appFrame"]["w"] > r["appFrame"]["h"] else "no"')"
}

# m9_orientation <page> <the id that opens it>: five turns to landscapeLeft
m9_orientation() {
  local i t space why wide=0
  for i in $(seq 1 "$M9_ROUNDS"); do
    t="M9-orientation-$1-r$i"
    round_started
    mios_launch "$t"
    on "$t-open" 120 tap "id:$2"
    on "$t" 120 sim orientation landscapeLeft
    space="$(m9_space "$t")"
    reading "M9-orientation page=$1 round=$i exit=$RC verified=$(jfield "$OUT/$t.json" 'r["verified"]')" \
      "after=$(jfield "$OUT/$t.json" 'r["after"]["orientation"]') $space"
    why=""
    case "$space" in *wide=yes) wide=$((wide + 1)) ;; *wide=-) why="$NO_VALUE_READ" ;; esac
    tally_unless "$RC" "$t" "M9-orientation page=$1 round=$i" "$why"
    on "$t-back" 120 sim orientation portrait
  done
  M9_WIDE="$wide"
}

m9_orientations() {
  m9_orientation turns rotating-enter
  if [ "$M9_WIDE" -gt 0 ]; then
    reading "M9-orientation control=the-page-that-turns-read-wide rounds=$M9_WIDE judged=yes"
    control_judged
  else
    unjudged "M9-orientation the page that turns never read a wide app frame in $M9_ROUNDS rounds"
  fi
  m9_orientation portrait-only portrait-enter
}

# m9_push: ten pushes, each listed when `sim notification list` names its title
m9_push() {
  local i t
  for i in $(seq 1 "$M9_PUSHES"); do
    t="M9-push-r$i"
    round_started
    printf '{"aps":{"alert":{"title":"m9 push r%s","body":"listed"}}}' "$i" >"$OUT/$t.apns.json"
    msmix "$t" 90 sim push --device "$UDID" --app "$MIOS_APP_ID" --payload "$OUT/$t.apns.json"
    local rc="$RC"
    python3 "$MIOS_POLL" cmd "\"title\": *\"m9 push r$i\"" 100 "$M9_PUSH_POLL_MS" -- \
      "$SMIX" sim notification list --device "$UDID" --app "$MIOS_APP_ID" --json >"$OUT/$t.poll" 2>&1
    reading "M9-push round=$i exit=$rc took=$TOOK $(tail -1 "$OUT/$t.poll")"
    tally_read "$rc" "$t" "M9-push round=$i"
  done
}

# m9_settings_time: ten appearance changes, each with its read-back
m9_settings_time() {
  local i way was
  msmix M9-settings-was 90 sim settings --device "$UDID"
  was="$(jfield "$OUT/M9-settings-was.json" 'r["settings"]["appearance"]')"
  for i in $(seq 1 "$M9_SETTINGS"); do
    way=dark; [ $((i % 2)) = 0 ] || way=light
    round_started
    msmix "M9-settings-r$i" 120 sim settings --device "$UDID" "appearance=$way"
    reading "M9-settings-time round=$i appearance=$way exit=$RC took=$TOOK verified=$(jfield "$OUT/M9-settings-r$i.json" 'r["verified"]')"
    tally_answered "$RC" "M9-settings-r$i"
  done
  [ "$was" = - ] || msmix M9-settings-back 120 sim settings --device "$UDID" "appearance=$was"
}

# m9_runner_log: the runner's log as the device's ledger records it, the
# row `runner up` wrote for the runner on PORT (`smix lease status`); `-`
# when no such row names one
m9_runner_log() {
  msmix M9-lease 30 lease status --device "$UDID"
  M9_RUNNER_LOG="$(jfield "$OUT/M9-lease.json" \
    'next((x["log"] for x in r["lease"]["resources"] if x.get("kind") == "runner" and x.get("port") == '"$PORT"' and x.get("log")), None)')"
}

# m9_log_count: /keyboard-state requests in the runner log so far
m9_log_count() {
  [ -f "$M9_RUNNER_LOG" ] || { echo 0; return; }
  # grep -c prints 0 and exits 1 when no line matches
  grep -c 'keyboard-state' "$M9_RUNNER_LOG" || true
}

# m9_hwkb: hardware-keyboard=on, the requests it made counted in the runner
# log; leaves the keyboard on for the keys and HK_WAS set to put it back
m9_hwkb() {
  local a b c
  m9_runner_log
  msmix M9-hwkb-was 90 sim settings --device "$UDID"
  HK_WAS="$(jfield "$OUT/M9-hwkb-was.json" '{True: "on", False: "off"}[r["settings"]["hardware-keyboard"]]')"
  if [ "$M9_RUNNER_LOG" = - ]; then
    msmix M9-hwkb 120 sim settings --device "$UDID" hardware-keyboard=on
    reading "M9-hwkb was=$HK_WAS exit=$RC verified=$(jfield "$OUT/M9-hwkb.json" 'r["verified"]') log-lines-for-the-setting=unread"
    unjudged "M9-hwkb no runner log to count in: smix lease status names no runner on port $PORT with a log: $(one_line "$OUT/M9-lease.json")"
    return
  fi
  a="$(m9_log_count)"
  curl -s -m 10 -H "App-Bundle-Id: $MIOS_APP_ID" "http://127.0.0.1:$PORT/keyboard-state" >"$OUT/M9-hwkb-control.json"
  b="$(m9_log_count)"
  msmix M9-hwkb 120 sim settings --device "$UDID" hardware-keyboard=on
  c="$(m9_log_count)"
  reading "M9-hwkb was=$HK_WAS exit=$RC verified=$(jfield "$OUT/M9-hwkb.json" 'r["verified"]') log-lines-for-the-setting=$((c - b)) log=$M9_RUNNER_LOG"
  if [ "$b" -gt "$a" ]; then
    reading "M9-hwkb control=a-request-of-this-script-is-in-the-log judged=yes"
    control_judged
  else
    unjudged "M9-hwkb one GET /keyboard-state sent by this script left no line naming it in $M9_RUNNER_LOG ($a -> $b)"
  fi
}

# m9_key <key> <i> [<verb…>]: the field focused, the key pressed (or the
# verb given asked) while /keyboard-state is read every 50 ms for three
# seconds from just before it. M9_KEY_SAID is the round judged on those
# reads (read-back-measure-poll.py judge): from the last value read before
# the key, over the reads begun after its answer
m9_key() {
  local key="$1" t="M9-keys-$1-r$2" poller mark ended took
  shift 2
  [ $# -gt 0 ] || set -- press-key "$key"
  on "$t-focus" 120 tap id:live-input
  mark="$OUT/$t.first"
  python3 "$MIOS_POLL" route "$PORT" "$MIOS_APP_ID" /keyboard-state focused 50 "$M9_KEY_POLL_MS" "$mark" >"$OUT/$t.poll" 2>&1 &
  poller=$!
  # the first read is the focus before the key
  until [ -e "$mark" ] || ! kill -0 "$poller" 2>/dev/null; do python3 -c 'import time; time.sleep(0.02)'; done
  on "$t" 60 "$@"
  ended="$ENDED_MS" took="$TOOK"
  wait "$poller"
  M9_KEY_SAID="$(python3 "$MIOS_POLL" judge "$OUT/$t.poll" $((ended - took)) "$ended")"
}

m9_keys() {
  local key i
  mios_launch M9-keys -- -live
  mios_says M9-keys-up live-keyboard "keyboard hidden" 30 || reading "M9-keys the -live screen said \"$SAW\""
  # the control: the script itself taps the second field, and the reads
  # must see the focus change
  m9_key control 1 tap id:live-password
  reading "M9-keys control round=1 exit=$RC $M9_KEY_SAID"
  case "$M9_KEY_SAID" in
    *" changed=0 "* | *" changed=- "* | "") unjudged "M9-keys the control tapped the second field and the reads did not see the focus change: $M9_KEY_SAID"; return ;;
  esac
  control_judged
  for key in tab left right up down return a; do
    for i in $(seq 1 "$M9_KEY_ROUNDS"); do
      round_started
      m9_key "$key" "$i"
      reading "M9-keys key=$key round=$i exit=$RC took=$TOOK verified=$(jfield "$OUT/M9-keys-$key-r$i.json" 'r["verified"]') $M9_KEY_SAID"
      tally_unless "$RC" "M9-keys-$key-r$i" "M9-keys key=$key round=$i" "$(judged_why "$M9_KEY_SAID")"
    done
  done
}

# measure_misc_ios: M9's iOS items; notifications are allowed first, which
# is refused while a runner is up
measure_misc_ios() {
  mios_up M9 || return 0
  mios_runner_down M9-grant
  msmix M9-grant 180 sim permission --device "$UDID" --app "$MIOS_APP_ID" notifications grant
  reading "M9 notifications grant exit=$RC"
  mios_runner_up M9-again || return 0
  m9_orientations
  m9_push
  m9_settings_time
  m9_hwkb
  m9_keys
  [ "$HK_WAS" = - ] || msmix M9-hwkb-back 120 sim settings --device "$UDID" "hardware-keyboard=$HK_WAS"
  mios_down M9
}
