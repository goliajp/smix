#!/usr/bin/env bash
# What a runner route's answer is followed by on the emulator: for a route
# that answers on its first read of the value it asked for, the same value
# read again at a fixed interval after the answer, to see whether the device
# turns it back. measure-routes-a: the Android `/foreground`, `/hide-keyboard`
# (read-back-measure-routes-hide.sh) and `sim launch` with a runner up, and a
# tap on a button the keyboard covers. measure-routes-b
# (read-back-measure-routes-b.sh): `/clear-text`, `/input-text`,
# `/window-size` and `fill` on fields that rewrite their input.
#
# Every route carries a control in which the script itself turns the value
# back right after its first read; a control the watch did not see leave
# prints `MEASURE-UNJUDGED`. MEASURE_ROUNDS (default 20) is how many times
# each route is asked; one round first tells how long the full count takes.
#
# The job sets SMIX, OUT and SERIAL (smix's own answer when it booted the
# emulator) and sources this file; the functions install the fixture and
# bring the runner up themselves.
# shellcheck disable=SC2153  # SERIAL, SMIX and OUT are the job's

ROUTES_LIB="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=SCRIPTDIR/read-back-measure-android.sh
source "$ROUTES_LIB/read-back-measure-android.sh"

ROUTE_RUNS="${MEASURE_ROUNDS:-20}"
FIXTURE_APK="$ROUTES_LIB/../../../test-fixtures/android-app/app/build/outputs/apk/debug/app-debug.apk"
PORT=""
ASKS=0
ROUND_MS=0

now_ms() { perl -MTime::HiRes=time -e 'printf "%d\n", time() * 1000'; }
pause_ms() { [ "$1" -le 0 ] || perl -MTime::HiRes=sleep -e 'sleep($ARGV[0] / 1000)' "$1"; }

# route_ask <tag> <secs> <args…>: msmix under a tag no other call uses
route_ask() {
  local tag="$1"
  shift
  ASKS=$((ASKS + 1))
  ASKED="$tag-$ASKS"
  msmix "$ASKED" "$@"
}

# route_said <keys…>: `key=value` for each key's first appearance in the last
# answer, anywhere in the object; then the whole object
route_said() {
  python3 -c 'import json, sys
try:
    o = json.load(open(sys.argv[1]))
except ValueError:
    o = None
def find(n, k):
    if isinstance(n, dict):
        if k in n:
            return n[k]
        n = list(n.values())
    if isinstance(n, list):
        for c in n:
            v = find(c, k)
            if v is not None:
                return v
out = ["%s=%s" % (k, json.dumps(find(o, k)).replace(" ", "_")) for k in sys.argv[2:]]
print(" " + " ".join(out), end="")' "$OUT/$ASKED.json" "$@"
  printf ' said=%s' "$(one_line "$OUT/$ASKED.json")"
}

# runner_get <path>: the runner's answer to a GET through the job's forward
runner_get() { curl -s -m 3 "http://127.0.0.1:$PORT$1"; }

# the package the display has resumed: the line `smix sim frontmost` reads;
# a dump with no such line, or one naming no package, is unread: it says
# nothing about what is in front
read_resumed() {
  local line
  # the dump is filtered here: the wrapper sends no pipe to the device's shell
  line="$(madb_read "$SERIAL" shell dumpsys activity activities 2>/dev/null | grep -m1 -E '^ *ResumedActivity:')"
  awk '{ for (i = 1; i <= NF; i++) if (index($i, "/")) { split($i, a, "/"); print a[1]; exit } }' <<<"$line" | grep . || echo unread
}

# up or down: an input-method window in the runner's /windows, the list
# its /hide-keyboard reads
read_ime() {
  runner_get /windows | python3 -c 'import json, sys
try:
    w = json.load(sys.stdin)["windows"]
except (ValueError, KeyError):
    print("unread"); sys.exit()
print("up" if any(x.get("type") == 2 for x in w) else "down")'
}

# node_of <id> <text|centre>: the node's text (<empty> for none) or the
# centre of its bounds, from the runner's /tree; unread or absent otherwise
node_of() {
  runner_get /tree | python3 -c 'import json, sys
def walk(n):
    if isinstance(n, dict):
        if n.get("identifier") == sys.argv[1]:
            return n
        n = list(n.values())
    if isinstance(n, list):
        for c in n:
            f = walk(c)
            if f is not None:
                return f
try:
    f = walk(json.load(sys.stdin))
except ValueError:
    print("unread"); sys.exit()
if f is None:
    print("absent")
elif sys.argv[2] == "text":
    print((f.get("text") or "<empty>").replace(" ", "_"))
else:
    b = f["bounds"]
    print("%d %d" % (b["x"] + b["w"] / 2, b["y"] + b["h"] / 2))' "$1" "$2"
}

# watch_after <tag> <span-ms> <every-ms> <asked|@first> <reader…>: the
# reader every <every-ms> for <span-ms> from now (@first: the value asked
# for is the first one read). TURN_BACK, when set, names a function run once
# right after the first read of the value asked for. The reads go to
# $OUT/<tag>.ticks at the ms from WATCH_START to the read's return (a stamp
# before the read would date the value early); WATCHED says when the value
# was first read as asked and when it first left it after that, and when the
# command answered (the clock msmix-commands uses) with how long after it
# the first read was back. Where the answer claimed the change (watch_claims)
# and the first read has another value, it was undone before the first read:
# left_ms=0, before_first_read=yes. Otherwise a read before the asked value
# arrived is not a leave: nothing has turned back yet. With @first and WAS,
# the value read before the command, a first read of WAS is such another value
watch_after() {
  local tag="$1" span="$2" every="$3" asked="$4" t v n=0 first="" seen="" left=never to=none turned="" unread=0
  local answered_at="$ENDED_MS" early="" took="-"
  shift 4
  : >"$OUT/$tag.ticks"
  madb_round "$SERIAL"
  WATCH_START="$(now_ms)"
  local start="$WATCH_START"
  while [ $(($(now_ms) - start)) -lt "$span" ]; do
    v="$("$@")"
    t="$(now_ms)"
    printf '%d %s\n' $((t - start)) "$v" >>"$OUT/$tag.ticks"
    n=$((n + 1))
    # a node not on the screen says nothing until it has been read there; gone after that is a leave
    if [ "$v" = unread ] || [ "${first:-none} $v" = "none absent" ]; then
      unread=$((unread + 1))
    else
      [ -n "$first" ] || first="$v"
      [ "$asked" != @first ] || [ "$v" = "${WAS:-}" ] || asked="$v"
      if [ "$v" = "$asked" ]; then
        [ -n "$seen" ] || seen=$((t - start))
        if [ -n "${TURN_BACK:-}" ] && [ -z "$turned" ]; then
          "$TURN_BACK"
          turned=$(($(now_ms) - start))
        fi
      elif [ -n "$seen" ] && [ "$left" = never ]; then
        left=$((t - start))
        to="$v"
      fi
    fi
    pause_ms $((start + n * every - $(now_ms)))
  done
  # what a control is judged on: the leave after the script's own turn back
  WATCH_LEFT="$left" WATCH_TURNED="$turned" WATCH_UNJUDGED=""
  [ "$n" = 0 ] || took=$((start - answered_at + $(head -1 "$OUT/$tag.ticks" | cut -d' ' -f1)))
  if watch_claims "$tag"; then
    if [ -z "$first" ]; then WATCH_UNJUDGED="$NO_VALUE_READ"; elif [ "$first" != "$asked" ]; then left=0 to="$first" early=yes; fi
  elif [ -z "$seen" ]; then
    WATCH_UNJUDGED="its answer claimed no change and no read had the value asked for"
  fi
  WATCHED="first=${first:-none} asked=$asked asked_ms=${seen:-never} left_ms=$left left_to=$to${early:+ before_first_read=yes} reads=$n unread=$unread${turned:+ turned_back_ms=$turned} answered_at_ms=$answered_at answer_to_first_read_ms=$took $(tick_intervals "$OUT/$tag.ticks")"
}

# watch_claims <tag>: the watched command said the change is there:
# `verified: true`, or, with CLAIM_BY=ok (a command that reads nothing back
# and repeats a runner route's answer), `ok: true`; either with exit 0
watch_claims() { [ "$ROUND_RC" = 0 ] && [ "$(jfield "$OUT/$1.json" "r.get('${CLAIM_BY:-verified}')")" = true ]; }

# control_seen: the last watch, a control's, recorded the script's own turn
# back and read the value leave after it
control_seen() { [ -n "$WATCH_TURNED" ] && [ "$WATCH_LEFT" != never ] && [ "$WATCH_LEFT" -gt "$WATCH_TURNED" ]; }

press_home() { madb_do "$SERIAL" shell input keyevent KEYCODE_HOME >/dev/null; }

# fixture_fresh <tag>: the fixture stopped and started cold on its first screen
fixture_fresh() {
  route_ask "$1-stop" 30 sim terminate --device "$SERIAL" --app "$FIXTURE_PKG"
  route_ask "$1-launch" 60 sim launch --device "$SERIAL" --app "$FIXTURE_PKG"
}

# arm_hand_over <tag>: the fixture's next cold start opens the system
# settings; ARMED is the exit of the tap that set the mark
arm_hand_over() {
  fixture_fresh "$1"
  route_ask "$1-mark" 30 tap id:fixture_hand_over_next_launch --device "$SERIAL" --runner-port "$PORT"
  ARMED="$RC"
  route_ask "$1-cold" 30 sim terminate --device "$SERIAL" --app "$FIXTURE_PKG"
}

# routes_up: the fixture installed and the runner up on a port of its own
routes_up() {
  route_ask install 240 sim install --device "$SERIAL" "$FIXTURE_APK"
  reading "routes install exit=$RC"
  PORT="$(free_port)"
  route_ask runner-up 600 runner up --device "$SERIAL" --platform android --app "$FIXTURE_PKG" --runner-port "$PORT"
  [ "$RC" = 0 ] || { unjudged "routes the runner did not come up on $PORT: exit $RC $(one_line "$OUT/$ASKED.json")"; return 1; }
  reading "routes runner port=$PORT"
}

routes_down() { route_ask runner-down 60 runner down --device "$SERIAL" --platform android --runner-port "$PORT"; }

# m3_launch <id> <armed|plain> <how>: one launch read after its answer, by
# `run` (a flow's launchApp that keeps the process: the runner's
# /foreground) or `sim` (sim launch with the runner up)
m3_launch() {
  local id="$1" n="$2" how="$3" flow="$OUT/foreground.yaml" every=50 CLAIM_BY=verified
  ARMED=none
  # the runs launch into the hand-over; the control launches plainly and the script turns it back
  if [ -z "$TURN_BACK" ]; then
    arm_hand_over "$id-$n"
  else
    fixture_fresh "$id-$n"
    route_ask "$id-$n-cold" 30 sim terminate --device "$SERIAL" --app "$FIXTURE_PKG"
  fi
  if [ "$how" = run ]; then
    CLAIM_BY=ok
    printf 'appId: %s\n---\n- launchApp:\n    appId: %s\n    stopApp: false\n' "$FIXTURE_PKG" "$FIXTURE_PKG" >"$flow"
    route_ask "$id-$n" 60 run "$flow" --device "$SERIAL" --runner-port "$PORT" --app "$FIXTURE_PKG"
  else
    every=100
    route_ask "$id-$n" 60 sim launch --device "$SERIAL" --app "$FIXTURE_PKG"
  fi
  local rc="$RC"
  ROUND_RC="$rc" ROUND_TAG="$ASKED"
  watch_after "$ASKED" 2000 "$every" "$FIXTURE_PKG" read_resumed
  reading "$id run=$n armed=$ARMED exit=$rc $WATCHED$(route_said ok verified)"
}

# on_rewriting <tag>: the fixture cold on the screen of rewriting fields
on_rewriting() {
  fixture_fresh "$1"
  route_ask "$1-open" 30 tap id:fixture_open_rewriting --device "$SERIAL" --runner-port "$PORT"
}

# m3_route <id> <one-run…>: the control, then ROUTE_RUNS runs; the control
# is one run whose value the script turns back with CONTROL. Each one-run
# function leaves ROUND_RC and ROUND_TAG naming the route it asked: a run
# counts when that route answered (tally_answered). One that did not start
# from the state it names (ROUND_SETUP), or whose answer claimed no change
# while no read had the value asked for, is unjudged
m3_route() {
  local id="$1" back="$2" t0 i
  shift 2
  TURN_BACK="$back"
  "$@" control
  TURN_BACK=""
  control_seen || { unjudged "$id the control did not read its own turn back and a leave after it: $WATCHED"; return; }
  control_judged
  t0="$(now_ms)"
  # each run is a reading of its own, kept whatever the watch read after an answer
  for i in $(seq 1 "$ROUTE_RUNS"); do
    measure_next "$id" "$i" "$ROUTE_RUNS"
    ROUND_RC="" ROUND_TAG="" ROUND_SETUP="" WATCH_UNJUDGED=""
    "$@" "$i"
    if [ -n "$ROUND_SETUP" ]; then
      unjudged "$id run=$i the round did not start as its variant says: $ROUND_SETUP"
      tally_round 2
    else
      tally_unless "${ROUND_RC:-unset}" "${ROUND_TAG:-unset}" "$id run=$i" "$WATCH_UNJUDGED"
    fi
  done
  ROUND_MS=$((ROUND_MS + $(now_ms) - t0))
}

m3_2() { m3_launch M3-2 "$1" run; }
m3_8() { m3_launch M3-8 "$1" sim; }

# shellcheck source=SCRIPTDIR/read-back-measure-routes-m2.sh
source "$ROUTES_LIB/read-back-measure-routes-m2.sh"
# shellcheck source=SCRIPTDIR/read-back-measure-routes-hide.sh
source "$ROUTES_LIB/read-back-measure-routes-hide.sh"

# measure_routes_a: M3 ② ③ ⑧ and the Android half of M2
measure_routes_a() {
  local t0 setup
  t0="$(now_ms)"
  routes_up || return
  setup=$(($(now_ms) - t0))
  ROUND_MS=0
  m3_route M3-2 press_home m3_2
  m3_route M3-8 press_home m3_8
  m3_hides
  local t2 m2
  t2="$(now_ms)"
  measure_m2_android
  m2=$(($(now_ms) - t2))
  routes_down
  # a round is one run of each route, the keyboard's two variants both; M2 is five rounds whatever the count
  reading "routes-a rounds=$ROUTE_RUNS round_secs=$((ROUND_MS / 1000 / ROUTE_RUNS)) m2_secs=$((m2 / 1000)) setup_secs=$((setup / 1000)) total_secs=$((($(now_ms) - t0) / 1000))"
}
