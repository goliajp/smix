# shellcheck shell=bash
# What every measurement file prints and how it asks smix, sourced by
# read-back-measure-android.sh and the iOS measurement files.
#
# `MEASURE <id> <field>=<value> ...` is one reading;
# `MEASURE-UNJUDGED <id> <why>` says a control did not read the other
# outcome, so the readings of that measurement are not counted.
#
# Needs SMIX (the binary) and OUT (the job's output directory).
# SMIX and OUT are the job's; RC, TOOK and ENDED_MS are read by the files that source this
# shellcheck disable=SC2153,SC2034

# shellcheck source=SCRIPTDIR/../../lib/deadline.sh
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/../../lib/deadline.sh"

mlog() { printf '[measure] %s\n' "$*" >&2; }
reading() { printf 'MEASURE %s\n' "$*"; }
unjudged() { printf 'MEASURE-UNJUDGED %s\n' "$*"; }

# now_ms: wall-clock milliseconds (the job's bash may be 3.2, which has no
# EPOCHREALTIME)
now_ms() { python3 -c 'import time; print(int(time.time() * 1000))'; }

# free_port: a port of this machine nothing listens on, taken by binding 0
free_port() {
  python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])'
}

# msmix <tag> <secs> <args…>: smix with --json, its object kept as
# $OUT/<tag>.json, its exit code in RC and the milliseconds it took in
# TOOK, and the moment it ended in ENDED_MS; a command still running at the bound is RC=timeout, and the adb
# calls it started end with it. Each call adds a line to
# $OUT/msmix-commands with its start and how long it took: a job log that
# has only the end of each command cannot say which one was slow. `--json`
# goes before a `--`, whose words after it are the app's
msmix() {
  local tag="$1" secs="$2" argv=() put=0 a t0
  shift 2
  for a in "$@"; do
    if [ "$a" = "--" ] && [ "$put" = 0 ]; then argv+=(--json); put=1; fi
    argv+=("$a")
  done
  [ "$put" = 1 ] || argv+=(--json)
  RC=0
  t0="$(now_ms)"
  with_group_deadline "$secs" "$SMIX" "${argv[@]}" >"$OUT/$tag.json" 2>"$OUT/$tag.err" </dev/null || RC=$?
  ENDED_MS="$(now_ms)"
  TOOK=$((ENDED_MS - t0))
  [ "$RC" != "$DEADLINE_STATUS" ] || RC="timeout"
  printf 'start=%s start_ms=%s took_ms=%s rc=%s tag=%s smix %s\n' "$(perl -e '@t = localtime(shift); printf "%02d:%02d:%02d", @t[2, 1, 0]' $((t0 / 1000)))" \
    "$t0" "$TOOK" "$RC" "$tag" "$*" >>"$OUT/msmix-commands"
}

# load1 at or above this stops a series between two rounds
MEASURE_LOAD_STOP=16

# measure_room <rounds done> <of> <longest round ms>: 0 when another
# round fits; otherwise one `MEASURE-STOP reason=load|time …` line and 1.
# The job's end point is MEASURE_END_AT (epoch seconds), less
# MEASURE_TEARDOWN_RESERVE_S for the job's own teardown; a job that names
# no end point is stopped by load only (left_s=-)
measure_room() {
  local load left=- why=""
  load="$(sysctl -n vm.loadavg | awk '{print $2}')"
  if [ -n "${MEASURE_END_AT:-}" ]; then
    left=$((MEASURE_END_AT - $(date +%s) - ${MEASURE_TEARDOWN_RESERVE_S:?the job names its teardown reserve with its end point}))
    [ $((left * 1000)) -ge "$3" ] || why="time"
  fi
  ! awk -v l="$load" -v m="$MEASURE_LOAD_STOP" 'BEGIN {exit !(l >= m)}' || why="load"
  [ -n "$why" ] || return 0
  printf 'MEASURE-STOP reason=%s rounds_done=%s of=%s load1=%s left_s=%s\n' "$why" "$1" "$2" "$load" "$left"
  return 1
}

# one_line <file>: the object a command printed, on one line
one_line() { python3 -c 'import json, sys
try:
    print(json.dumps(json.load(open(sys.argv[1])), separators=(",", ":")))
except ValueError:
    print("no-object:" + open(sys.argv[1]).read()[:300].replace("\n", " "))' "$1"; }

# jfield <file> <python expression over r>: a field of the object a
# command printed, `-` when it has none
jfield() { python3 -c 'import json, sys
try:
    r = json.load(open(sys.argv[1]))
    v = eval(sys.argv[2])
    print("-" if v is None else v if isinstance(v, str) else json.dumps(v, separators=(",", ":")))
except (ValueError, KeyError, IndexError, TypeError):
    print("-")' "$1" "$2"; }

# tick_intervals <file>: the median and the longest gap between the
# millisecond stamps in the file's first column, the interval a poll
# actually kept, which a slow read can stretch past the one it asked for
tick_intervals() { python3 -c 'import sys
t = [int(l.split()[0]) for l in open(sys.argv[1]) if l.strip()]
d = sorted(b - a for a, b in zip(t, t[1:]))
print("interval_ms_median=%s interval_ms_max=%s" % ((d[len(d) // 2], d[-1]) if d else ("-", "-")))' "$1"; }

# measure_next <id> <round> <of> [control]: the first line of each round of
# a loop. From round 2 on, the round before is timed (since the last call)
# and the next must fit by the longest round so far (measure_room); one that
# does not leaves `MEASURE <id> rounds=1-<done> of=<of> partial=yes` and ends
# the job's shell with 75, the readings so far already printed. A round that
# fits is started (round_started); a control's loop, whose turns are not
# rounds of the measurement and are never tallied, says so with `control`
MEASURE_ROUND_AT=0
MEASURE_LONGEST_MS=0
measure_next() {
  local now
  now="$(now_ms)"
  if [ "$2" = 1 ]; then
    MEASURE_LONGEST_MS=0
  else
    [ $((now - MEASURE_ROUND_AT)) -le "$MEASURE_LONGEST_MS" ] || MEASURE_LONGEST_MS=$((now - MEASURE_ROUND_AT))
    if ! measure_room $(($2 - 1)) "$3" "$MEASURE_LONGEST_MS"; then
      reading "$1 rounds=1-$(($2 - 1)) of=$3 partial=yes"
      exit 75
    fi
  fi
  MEASURE_ROUND_AT=$now
  [ "${4:-}" = control ] || round_started
}

# round_started: one `round` line in $OUT/tally, written when a round of a
# measurement begins and apart from its class: measure_tally holds the
# rounds started to the rounds tallied, so a round that ends without a class
# is seen
round_started() { printf 'round\n' >>"$OUT/tally"; }

# control_judged: one `control` line in $OUT/tally, written when a
# measurement's control read the other outcome. A job ended from outside
# (MEASURE-RECLAIMED) is partly counted only when a control was judged
# before it ended
control_judged() { printf 'control\n' >>"$OUT/tally"; }

# command_answered <rc> <tag>: 0 when the command msmix ran as <tag> answered: it
# ended inside its bound (<rc> is not `timeout`) and what it printed is one
# JSON object
command_answered() {
  [ "$1" != timeout ] && python3 -c 'import json, sys
try:
    sys.exit(0 if isinstance(json.load(open(sys.argv[1])), dict) else 1)
except (OSError, ValueError):
    sys.exit(1)' "$OUT/$2.json"
}

# tally_answered <rc> <tag>: a round whose command is its reading, tallied
# counted when that command answered (command_answered) and not counted otherwise
tally_answered() {
  if command_answered "$1" "$2"; then tally_round 0; else tally_round 1; fi
}

# why a round is unjudged when nothing after its answer was read
NO_VALUE_READ="no read after its answer said a value"

# tally_unless <rc> <tag> <round> <why>: tally_answered, and unjudged when the
# command answered and <why> says what its reads could not tell
tally_unless() {
  if [ -n "$4" ] && command_answered "$1" "$2"; then
    unjudged "$3 $4"
    tally_round 2
  else
    tally_answered "$1" "$2"
  fi
}

# poll_first <poll file>: the first read of read-back-measure-poll.py that said
# a value; nothing when every read was unanswered, refused or found nothing
# to say it of. With no such read a round says nothing, whatever its answer claimed
poll_first() {
  sed -n 's/^read t=.* said=//p' "$1" | grep -Evm1 '^(unanswered:.*|http-[0-9]+|exit-[-0-9]+|focus-unread|absent)$'
}

# tally_read <rc> <tag> <round>: tally_unless, over the reads in $OUT/<tag>.poll
tally_read() {
  local why=""
  [ -n "$(poll_first "$OUT/$2.poll")" ] || why="$NO_VALUE_READ"
  tally_unless "$1" "$2" "$3" "$why"
}

# judged_why <line of read-back-measure-poll.py judge>: why the round it
# judged says nothing, for tally_unless; nothing when it was judged
judged_why() {
  case "$1" in
    *" judged=yes") ;;
    *" judged=no-after") echo "$NO_VALUE_READ" ;;
    *" judged=no-start") echo "no read that ended before its command began said a value" ;;
    *) echo "its reads were not judged: $1" ;;
  esac
}

# tally_round <status of one round>: the round written to $OUT/tally as
# counted (0), unjudged (2) or not counted (any other); 0 only for a round
# that counts. measure_tally adds them up against the rounds started
tally_round() {
  case "$1" in
    0)
      printf 'counted\n' >>"$OUT/tally"
      return 0
      ;;
    2) printf 'unjudged\n' >>"$OUT/tally" ;;
    *) printf 'not_counted\n' >>"$OUT/tally" ;;
  esac
  return 1
}

# tally_recount <n>: <n> rounds tallied unjudged that a later round gave a
# control to are counted. They were tallied when they ended, so a job ended
# in between has every round it finished in one class
tally_recount() {
  [ "$1" = 0 ] || {
    awk -v n="$1" '$0 == "unjudged" && n > 0 { n--; $0 = "counted" } { print }' "$OUT/tally" >"$OUT/tally.recount" &&
      mv "$OUT/tally.recount" "$OUT/tally"
  }
}

# a job whose rounds were all dropped is not a measurement: its exit, apart
# from 0 (counted) and 75 (stopped between rounds, run again)
MEASURE_NOT_COUNTED_RC=77
# a tally whose rounds started are not the counted, not counted and unjudged
# rounds added up: a round went unclassified, the job's readings are not read
MEASURE_TALLY_WRONG_RC=78
# a job ended from outside in the middle (TERM): its finished rounds are
# kept, the round under way is unjudged, and the job is partly counted when a
# control was judged before the end and some round counted (79), otherwise
# not counted (80)
MEASURE_RECLAIMED_PARTLY_RC=79
MEASURE_RECLAIMED_NONE_RC=80

# tally_count <line>: how many lines of $OUT/tally are that word; 0 when no
# round or control has written the file yet
tally_count() {
  [ -e "$OUT/tally" ] || { echo 0; return; }
  grep -cx "$1" "$OUT/tally" || true
}

# measure_tally <kind>: `MEASURE-TALLY kind=<kind> started=<n> counted=<a>
# not_counted=<b> unjudged=<c>`; MEASURE_TALLY_WRONG_RC when n is not
# a+b+c, MEASURE_NOT_COUNTED_RC when rounds were started and none counted
measure_tally() {
  local n a b c
  n="$(tally_count round)" a="$(tally_count counted)" b="$(tally_count not_counted)" c="$(tally_count unjudged)"
  printf 'MEASURE-TALLY kind=%s started=%s counted=%s not_counted=%s unjudged=%s\n' "$1" "${n:-0}" "${a:-0}" "${b:-0}" "${c:-0}"
  [ "${n:-0}" = $((${a:-0} + ${b:-0} + ${c:-0})) ] || return "$MEASURE_TALLY_WRONG_RC"
  [ "${n:-0}" = 0 ] || [ "${a:-0}" != 0 ] || return "$MEASURE_NOT_COUNTED_RC"
}

# measure_reclaimed <kind>: the tally of a job ended from outside. The
# round started and not yet tallied (the one under way when the job was
# ended; one at most) is tallied unjudged, then `MEASURE-RECLAIMED
# kind=<kind> in_flight=<n> control=<yes|no> class=<partly-counted|not-counted>`
# and the MEASURE-TALLY line; the status is MEASURE_RECLAIMED_PARTLY_RC or
# MEASURE_RECLAIMED_NONE_RC. More than one round untallied, or more rounds
# tallied than started, is a tally that does not add up: nothing is tallied
# for it, the class is tally-wrong and the status MEASURE_TALLY_WRONG_RC
measure_reclaimed() {
  local n a b c left ctl=no class=not-counted rc="$MEASURE_RECLAIMED_NONE_RC"
  n="$(tally_count round)" a="$(tally_count counted)" b="$(tally_count not_counted)" c="$(tally_count unjudged)"
  left=$((${n:-0} - ${a:-0} - ${b:-0} - ${c:-0}))
  printf 'MEASURE-RECLAIMED kind=%s in_flight=%s' "$1" "$left"
  [ "$(tally_count control)" = 0 ] || ctl=yes
  if [ "$left" != 0 ] && [ "$left" != 1 ]; then
    printf ' control=%s class=tally-wrong\n' "$ctl"
    measure_tally "$1" || true
    return "$MEASURE_TALLY_WRONG_RC"
  fi
  [ "$left" = 0 ] || tally_round 2 || true
  if [ "$ctl" = yes ] && [ "${a:-0}" != 0 ]; then class=partly-counted rc="$MEASURE_RECLAIMED_PARTLY_RC"; fi
  printf ' control=%s class=%s\n' "$ctl" "$class"
  measure_tally "$1" || true
  return "$rc"
}
