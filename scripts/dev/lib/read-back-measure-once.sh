#!/usr/bin/env bash
# Measurements of what a command that reads its change back once leaves
# behind: whether the state it read comes back undone, and how long after
# its answer. Sourced by the device job, which calls one function per kind:
#
#   measure_once_android_a   M10, M11 and M12 on the emulator
#   measure_once_android_b   M13 and M14 on the emulator
#   measure_once_ios_popup   M10 on the simulator
#   measure_once_ios         M11, M13 and M14 on the simulator
#
# Every look after an answer prints
# `MEASURE <id> round=<n> t=<ms> <as-asked|back|unread> <what was read>`,
# t counted from the moment the command answered to the moment the look
# returned; every round ends on
# `MEASURE <id> round=<n> back=<yes|no> back_ms=<ms|->`. A measurement ends
# on `MEASURE <id> summary ...` with what the decision needs: the rounds
# counted, how many came back, the longest time to coming back, one and a
# half times that, and whether that fits in 500 ms. A control that did not
# read the other outcome prints MEASURE-UNJUDGED and no summary; a command
# that never answered `verified: true` prints `MEASURE <id> unreadable`. A
# round none of whose looks read the state is unjudged, and not one that
# never came back.
#
# The job sets SMIX, OUT, and SERIAL (the emulator smix booted, from its
# own answer) or UDID (the simulator), with the fixture installed and no
# runner up; each kind brings its runner up and takes it down again. The
# windows and round counts below are the measurement's; a test of the
# scripts sets them smaller.
# shellcheck disable=SC2153  # SERIAL, UDID, SMIX and OUT are the job's

ONCE_LIB="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# reading, unjudged, msmix, free_port, runner_up_on and the guarded calls to the debug bridge
# shellcheck source=SCRIPTDIR/read-back-measure-android.sh
source "$ONCE_LIB/read-back-measure-android.sh"
# popup_listed, until_ok, look and node, over $WORK, $DEV and $PORT
# shellcheck source=SCRIPTDIR/read-back-checks.sh
source "$ONCE_LIB/read-back-checks.sh"

# the decision's bound: a change that comes back within this, times 1.5,
# is held for this long before it is answered
HOLD_BOUND_MS=500

now_ms() { perl -MTime::HiRes=time -e 'printf "%d\n", time() * 1000'; }
# wait_until <ms>: sleep until the clock reads <ms>; at once when it already has
wait_until() { perl -MTime::HiRes=time,sleep -e 'my $d = $ARGV[0] / 1000 - time(); sleep($d) if $d > 0' "$1"; }

# answer <tag>: what the command printed, read whole as one object (smix
# prints one, indented over many lines) and put on one line; anything else
# is the raw text, quoted, after `no-object:`
answer() {
  python3 -c 'import json, sys
text = open(sys.argv[1]).read()
try:
    o = json.loads(text)
except ValueError:
    o = None
print(json.dumps(o, separators=(",", ":")) if isinstance(o, dict) else "no-object:" + json.dumps(text))' "$OUT/$1.json"
}

# answered <tag>: the command exited 0 with ok and verified true
answered() {
  [ "$RC" = 0 ] && answer "$1" | python3 -c 'import json, sys
try:
    o = json.loads(sys.stdin.read())
except ValueError:
    sys.exit(1)
sys.exit(0 if o.get("ok") is True and o.get("verified") is True else 1)'
}

# field_of <tag> <python expression over the object o>: what it reads, or `-`
field_of() {
  answer "$1" | python3 -c 'import json, sys
try:
    o = json.loads(sys.stdin.read())
    v = eval(sys.argv[1], {"o": o})
except (ValueError, KeyError, TypeError, AttributeError):
    v = None
print("-" if v is None else json.dumps(v))' "$2"
}

# look_after, once_act and judge_look
# shellcheck source=SCRIPTDIR/read-back-measure-once-look.sh
source "$ONCE_LIB/read-back-measure-once-look.sh"

# lock_series <id> <what is locked> <one-round…>: M13_ROUNDS rounds of a
# lock, each <one-round…> with its number, and their summary. A round whose
# first look read it as asked counts, and is the control: the look can read
# a lock. One whose first look read it open was undone before that look,
# BACK_MS 0 (or, after looks that read nothing, the time it was read open).
# That counts as well once any round of the series, before it or after it,
# has read a lock; with none, nothing tells an undone lock from a look that
# cannot read one, and it stays unjudged
lock_series() {
  local id="$1" what="$2" r rc asked="" undone=0 backs=()
  shift 2
  for r in $(seq 1 "$M13_ROUNDS"); do
    measure_next "$id" "$r" "$M13_ROUNDS"
    rc=0
    "$@" "$r" || rc=$?
    if [ "$rc" = 0 ] && [ "${FIRST_SAID#back}" != "$FIRST_SAID" ]; then
      if [ "$UNREAD_FIRST" = 0 ]; then
        BACK_MS=0
        reading "$id round=$r left_ms=0 left_to=\"${FIRST_SAID#back }\" before_first_read=yes"
      fi
      [ -n "$asked" ] || { undone=$((undone + 1)) rc=2; }
      backs+=("$BACK_MS")
    elif [ "$rc" = 0 ]; then
      [ -n "$asked" ] || tally_recount "$undone"
      asked=yes
      control_judged
      backs+=("${BACK_MS:--}")
    fi
    tally_round "$rc" || true
  done
  if [ -z "$asked" ]; then
    unjudged "$id no round read the $what open before sim lock and locked after it"
    return
  fi
  summary "$id" decides "${backs[@]}"
}

# summary <id> <how> <back_ms of each counted round, `-` for none…>: the
# numbers the decision is made from. <how> is `decides` or `recorded`
# (a reading nobody acts on)
summary() {
  local id="$1" how="$2" n=0 k=0 longest=0 ms row
  shift 2
  for ms in "$@"; do
    n=$((n + 1))
    [ "$ms" != - ] || continue
    k=$((k + 1))
    [ "$ms" -le "$longest" ] || longest="$ms"
  done
  if [ "$n" = 0 ]; then
    reading "$id unreadable no round was answered with verified: true and then read"
    return
  fi
  if [ "$k" = 0 ]; then
    row="none-came-back"
  elif [ $((longest * 3)) -le $((HOLD_BOUND_MS * 2)) ]; then
    row=hold-${HOLD_BOUND_MS}ms
  else
    row="read-once-came-back-later"
  fi
  [ "$how" = decides ] || row="recorded-only:$row"
  if [ "$k" = 0 ]; then
    reading "$id summary rounds=$n back=0 longest_back_ms=- hold_needed_ms=- row=$row"
  else
    reading "$id summary rounds=$n back=$k longest_back_ms=$longest hold_needed_ms=$(((longest * 3 + 1) / 2)) row=$row"
  fi
}

# the system's popups as the runner lists them; asked: none with the
# answered popup's title (ONCE_TITLE)
popup_probe() {
  local rc=0
  with_deadline 30 "$SMIX" system-popups --json --device "$DEV" --runner-port "$PORT" \
    >"$OUT/once-popups.json" 2>/dev/null </dev/null || rc=$?
  [ "$rc" = 0 ] || { echo "unread system-popups-exit=$rc"; return; }
  python3 -c 'import json, sys
try:
    titles = [p.get("title") or "" for p in json.load(open(sys.argv[1]))["popups"]]
except (ValueError, KeyError, TypeError):
    print("unread no-list"); sys.exit()
print(("back" if sys.argv[2] in titles else "as-asked") + " listed=" + json.dumps(titles, ensure_ascii=False))' \
    "$OUT/once-popups.json" "$ONCE_TITLE"
}

# the first popup's title, from what popup_listed read
popup_title() { python3 -c 'import json, sys; print(json.load(open(sys.argv[1]))["popups"][0].get("title") or "")' "$WORK/popups.json"; }

# shellcheck source=SCRIPTDIR/read-back-measure-once-android.sh
source "$ONCE_LIB/read-back-measure-once-android.sh"
# shellcheck source=SCRIPTDIR/read-back-measure-once-android-b.sh
source "$ONCE_LIB/read-back-measure-once-android-b.sh"
# shellcheck source=SCRIPTDIR/read-back-measure-once-ios.sh
source "$ONCE_LIB/read-back-measure-once-ios.sh"

# once_android_up: the runner on a free port of this machine, and the app
# allowed to post a notification, which the pushes here are there to make
once_android_up() {
  WORK="$OUT" DEV="$SERIAL" PORT="$(free_port)"
  printf '%s' '{"notification":{"title":"Read once","body":"a push after a read-back"}}' >"$OUT/fcm.json"
  msmix once-notifications 90 sim permission --device "$SERIAL" --app "$FIXTURE_PKG" notifications grant
  reading "once-android notifications-grant exit=$RC said=$(answer once-notifications)"
  runner_up_on "$PORT"
}

once_android_down() {
  msmix once-runner-down 120 runner down --device "$SERIAL" --runner-port "$PORT"
  reading "once-android runner-down exit=$RC"
}

measure_once_android_a() {
  once_android_up || { unjudged "once-android-a the runner did not come up on $PORT (exit $RC)"; return; }
  m10_android
  m11_android
  m12
  once_android_down
}

measure_once_android_b() {
  once_android_up || { unjudged "once-android-b the runner did not come up on $PORT (exit $RC)"; return; }
  m13_android
  m13_wake
  m14_android
  once_android_down
}

# the simulator's runner comes up inside M10's first round: the permission
# it resets is refused while one is up. Every bring-up and take-down names
# the job's simulator and the port this job chose
measure_once_ios_popup() {
  WORK="$OUT" DEV="$UDID" PORT="$(free_port)"
  m10_ios
  msmix once-runner-down 120 runner down --device "$UDID" --runner-port "$PORT"
  reading "once-ios-popup runner-down exit=$RC"
}

measure_once_ios() {
  WORK="$OUT" DEV="$UDID" PORT="$(free_port)"
  printf '%s' '{"aps":{"alert":{"title":"Read once","body":"a push after a read-back"}}}' >"$OUT/apns.json"
  msmix once-ios-up 900 runner up --device "$UDID" --app "$IOS_APPID" --runner-port "$PORT"
  reading "once-ios runner-up exit=$RC"
  m11_ios
  m13_ios
  m14_ios
  msmix once-runner-down 120 runner down --device "$UDID" --runner-port "$PORT"
  reading "once-ios runner-down exit=$RC"
}
