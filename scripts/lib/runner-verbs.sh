#!/usr/bin/env bash
# Source this after e2e-binary.sh, deadline.sh and e2e-devices.sh, with $WORK
# a directory of the script's own: the steps of a run, written down one JSON
# line each into $WORK/steps.jsonl, for scripts/dev/runner-verbs-judge.py.

# say <step> <exit> <json>: write one step down; anything that is no JSON
# object is written as null, which the judge reads as no answer
say() {
  python3 -c '
import json, sys
try:
    said = json.loads(sys.argv[3])
except ValueError:
    said = None
print(json.dumps({"step": sys.argv[1], "exit": int(sys.argv[2]), "said": said}))' "$1" "$2" "$3" >>"$WORK/steps.jsonl"
}

# said <step> <seconds> <smix arguments…>: run `smix … --json` under a
# deadline and write its result down as that step. A command that ran out of
# time answered nothing, so nothing is judged by it
said() {
  local step="$1" secs="$2" rc=0
  shift 2
  with_group_deadline "$secs" "$SMIX" "$@" --json >"$WORK/$step.out" 2>"$WORK/$step.err" || rc=$?
  [ "$rc" != "$DEADLINE_STATUS" ] || cannot_judge "$step did not end within $secs s: $(tail -5 "$WORK/$step.err")"
  say "$step" "$rc" "$(cat "$WORK/$step.out")"
  [ "$rc" = 0 ] || tail -5 "$WORK/$step.err" >&2
  return "$rc"
}

# in_time <what> <file> <seconds> <smix arguments…>: run `smix …`, which has to
# work before anything can be judged, with its output in the file
in_time() {
  local what="$1" out="$2" secs="$3" rc=0
  shift 3
  with_group_deadline "$secs" "$SMIX" "$@" >"$out" 2>&1 || rc=$?
  [ "$rc" != "$DEADLINE_STATUS" ] || cannot_judge "$what did not end within $secs s: $(cat "$out")"
  [ "$rc" = 0 ] || fail "$what: $(cat "$out")"
}

# start_on <port>: the start of its service that a runner's /health says, or
# nothing when the port gives no answer
start_on() {
  curl -s -m 3 "http://127.0.0.1:$1/health" 2>/dev/null | python3 -c '
import json, sys
try:
    print(json.load(sys.stdin).get("startedAtMs") or "")
except ValueError:
    pass'
}

# stopped_early <session>: the verdict when a step failed that the later ones
# need, which are then named as steps without an answer
stopped_early() {
  judged "$1" "" >&2
  fail "the judge passed a run that stopped early"
}

# judged <session> <pass line>: the verdict on what was written down
judged() {
  local rc=0
  python3 "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/../dev/runner-verbs-judge.py" "$1" "$WORK/steps.jsonl" || rc=$?
  [ "$rc" = 0 ] || exit "$rc"
  [ -z "$2" ] || echo "$2"
}
