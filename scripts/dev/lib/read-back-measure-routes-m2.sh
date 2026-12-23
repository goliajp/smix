# shellcheck shell=bash
# M2's Android half, sourced by read-back-measure-routes.sh, whose
# route_ask, runner_get, node_of and on_rewriting it uses: the button the
# keyboard covers tapped with the keyboard up, then again after
# hide-keyboard. Each round is judged on its own control, the tap after
# hide-keyboard, which must add one to the button's count; a round whose
# control did not prints MEASURE-UNJUDGED for that round alone.
# shellcheck disable=SC2153  # SERIAL and PORT are the job's and the routes'

# m2_count <text>: the count at the end of the button's label, or nothing
m2_count() { [[ "$1" =~ ([0-9]+)$ ]] && echo "${BASH_REMATCH[1]}"; }

# m2_round <n>: the covered button tapped with the keyboard up, then after
# hide-keyboard; each with the /windows of that moment and the button's count
m2_round() {
  local before after state rc up_before="" up_after="" b a under=unread
  route_ask "M2-$1-raise" 30 tap id:fixture_rw_upper --device "$SERIAL" --runner-port "$PORT"
  for state in keyboard hidden; do
    [ "$state" = keyboard ] || route_ask "M2-$1-hide" 30 hide-keyboard --device "$SERIAL" --runner-port "$PORT"
    runner_get /windows >"$OUT/M2-$1-$state.windows.json"
    before="$(node_of fixture_rw_covered_taps text)"
    route_ask "M2-$1-$state" 30 tap id:fixture_rw_covered --device "$SERIAL" --runner-port "$PORT"
    rc="$RC"
    after="$(node_of fixture_rw_covered_taps text)"
    reading "M2 round=$1 state=$state exit=$rc count_before=$before count_after=$after windows=M2-$1-$state.windows.json$(route_said verified code)"
    [ "$state" = hidden ] || { up_before="$before" up_after="$after"; }
  done
  b="$(m2_count "$before")" a="$(m2_count "$after")"
  if [ -n "$b" ] && [ -n "$a" ] && [ "$a" = $((b + 1)) ]; then
    b="$(m2_count "$up_before")" a="$(m2_count "$up_after")"
    [ -z "$b" ] || [ -z "$a" ] || under="$([ "$a" -gt "$b" ] && echo yes || echo no)"
    reading "M2 round=$1 control=counted judged=yes counted-under-keyboard=$under"
    control_judged
    [ "$under" != unread ] || { unjudged "M2 round=$1 the count was not read around the tap under the keyboard: $up_before -> $up_after"; tally_round 2; return; }
    tally_round 0
  else
    unjudged "M2 round=$1 the tap after hide-keyboard did not add one to the covered button's count: $before -> $after"
    tally_round 2
  fi
}

# measure_m2_android: five rounds, fewer when MEASURE_ROUNDS is smaller
measure_m2_android() {
  local i n=5
  [ "$ROUTE_RUNS" -ge 5 ] || n="$ROUTE_RUNS"
  on_rewriting M2
  for i in $(seq 1 "$n"); do measure_next M2 "$i" "$n"; m2_round "$i"; done
}
