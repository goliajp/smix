#!/usr/bin/env bash
# measure-routes-b: what the emulator does after `/clear-text`, `/input-text`
# and `/window-size` answer, and `fill` on the fixture's fields that rewrite
# their input (one turns it into capitals, one applies each change d ms
# late). Shares the watch and its controls with read-back-measure-routes.sh.
# shellcheck disable=SC2153  # SERIAL, SMIX and OUT are the job's

ROUTES_B_LIB="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=SCRIPTDIR/read-back-measure-routes.sh
source "$ROUTES_B_LIB/read-back-measure-routes.sh"

# tap_at <id>: the script's own tap on a node, by its centre in the tree
tap_at() {
  local at
  at="$(node_of "$1" centre)"
  madb_do "$SERIAL" shell input tap "${at% *}" "${at#* }" >/dev/null
}

hold_now() { tap_at fixture_rw_hold; }
type_q() { madb_do "$SERIAL" shell input text q >/dev/null; }
resize_back() { route_ask M3-6-back 30 window-size 900x700 --device "$SERIAL" --runner-port "$PORT"; }

# set_delay <ms>: the late field's delay stepped until its label names it
set_delay() {
  local i
  for i in 1 2 3 4 5 6; do
    [ "$(node_of fixture_rw_delay text)" != "delay_$1_ms" ] || return 0
    route_ask "delay-$1-$i" 30 tap id:fixture_rw_delay_next --device "$SERIAL" --runner-port "$PORT"
  done
  [ "$(node_of fixture_rw_delay text)" = "delay_$1_ms" ]
}

# the fixture's task bounds in `am stack list`, the list /window-size reads
# back; a list with no such line, or none, says nothing of the size
read_bounds() {
  madb_read "$SERIAL" shell am stack list 2>/dev/null | grep -m1 -F "$FIXTURE_PKG/" \
    | grep -o 'bounds=\[[0-9,-]*\]\[[0-9,-]*\]' | head -1 | grep . || echo unread
}

# m3_clear <n>: the late field (200 ms) holding text, emptied by `fill`,
# whose first request is /clear-text; its text every 50 ms for 1 s
m3_clear() {
  route_ask "M3-4-$1-hold" 30 tap id:fixture_rw_hold --device "$SERIAL" --runner-port "$PORT"
  route_ask "M3-4-$1" 30 fill id:fixture_rw_delayed --text "" --device "$SERIAL" --runner-port "$PORT"
  local rc="$RC"
  ROUND_RC="$rc" ROUND_TAG="$ASKED"
  # the value asked for is the empty field: a first read still holding the
  # text is the clear not yet applied, and the clear arriving is not a leave
  watch_after "$ASKED" 1000 50 "<empty>" node_of fixture_rw_delayed text
  reading "M3-4 run=$1 exit=$rc $WATCHED$(route_said ok verified why)"
}

# m3_input <n>: lower-case text typed into the field that turns it into
# capitals; its text every 50 ms for 1 s
m3_input() {
  local WAS
  WAS="$(node_of fixture_rw_upper text)"
  route_ask "M3-5-$1" 30 fill id:fixture_rw_upper --text "abc$1" --device "$SERIAL" --runner-port "$PORT"
  local rc="$RC"
  ROUND_RC="$rc" ROUND_TAG="$ASKED"
  watch_after "$ASKED" 1000 50 @first node_of fixture_rw_upper text
  reading "M3-5 run=$1 exit=$rc $WATCHED$(route_said ok verified why)"
}

# m3_size <n>: the fixture's window resized; its task bounds every 100 ms for
# 2 s. Three sizes in turn, so that a window put back to the size before is
# not at the size the next run asks for, and WAS is another value
m3_size() {
  local size=800x600 span=2000 WAS
  WAS="$(read_bounds)"
  case "$1" in
    # the control's own resize takes about as long as the window it is watched in
    control) span=4000 ;;
    *) case $(($1 % 3)) in 1) size=700x500 ;; 2) size=750x550 ;; esac ;;
  esac
  route_ask "M3-6-$1" 30 window-size "$size" --device "$SERIAL" --runner-port "$PORT"
  local rc="$RC" tag="$ASKED"
  ROUND_RC="$rc" ROUND_TAG="$ASKED"
  watch_after "$ASKED" "$span" 100 @first read_bounds
  # the control's own resize is an route_ask of its own
  ASKED="$tag"
  reading "M3-6 run=$1 size=$size exit=$rc $WATCHED$(route_said ok verified why)"
}

# m4_fill <tag> <field> <text>: fill timed, then the field's text every
# 100 ms for 1.5 s; FILLED says when the text first read as typed, and
# ASKED stays the fill's. ms (the answer) and arrived_ms (the first read
# back holding the text) count from the moment the fill was asked, the
# origin the field's delay runs from, so arrived_ms > ms is text that came
# after the answer
m4_fill() {
  local t0 ms tick arrived=never rc
  t0="$(now_ms)"
  route_ask "$1" 30 fill "id:$2" --text "$3" --device "$SERIAL" --runner-port "$PORT"
  ms=$(($(now_ms) - t0))
  rc="$RC"
  ROUND_RC="$rc" ROUND_TAG="$ASKED"
  watch_after "$ASKED" 1500 100 @first node_of "$2" text
  tick="$(awk -v t="$3" '$2 == t { print $1; exit }' "$OUT/$ASKED.ticks")"
  [ -z "$tick" ] || arrived=$((WATCH_START + tick - t0))
  FILLED="exit=$rc ms=$ms arrived_ms=$arrived $WATCHED"
}

# measure_m4_android: capitals five times; the late field at each delay
# with text already in it five times; text-size out of range once. The
# control is d=0 into an empty field, which must answer verified: true
measure_m4_android() {
  local n=5 d i
  [ "$ROUTE_RUNS" -ge 5 ] || n="$ROUTE_RUNS"
  on_rewriting M4
  set_delay 0 || { unjudged "M4 the late field's delay does not read 0: $(node_of fixture_rw_delay text)"; return; }
  route_ask M4-empty 30 tap id:fixture_rw_empty --device "$SERIAL" --runner-port "$PORT"
  m4_fill M4-control fixture_rw_delayed typed
  reading "M4 control d=0 empty $FILLED$(route_said verified why)"
  [[ "$FILLED" == "exit=0 "* ]] && [[ "$(route_said verified)" == " verified=true "* ]] \
    || { unjudged "M4 d=0 into an empty field did not answer verified: true"; return; }
  control_judged
  # a run counts when its fill answered and a read after it found the field's text (WATCH_UNJUDGED)
  for i in $(seq 1 "$n"); do
    measure_next M4-capitals "$i" "$n"
    m4_fill "M4-upper-$i" fixture_rw_upper "lower$i"
    reading "M4 field=capitals run=$i $FILLED$(route_said verified why)"
    tally_unless "$ROUND_RC" "$ROUND_TAG" "M4 field=capitals run=$i" "$WATCH_UNJUDGED"
  done
  for d in 0 50 100 200 400 800; do
    if ! set_delay "$d"; then
      # the d's runs are not run: each is a round started and not counted
      reading "M4 field=late d=$d delay-not-set label=$(node_of fixture_rw_delay text)"
      for i in $(seq 1 "$n"); do round_started; tally_round 1; done
      continue
    fi
    for i in $(seq 1 "$n"); do
      measure_next "M4-late-$d" "$i" "$n"
      route_ask "M4-late-$d-$i-hold" 30 tap id:fixture_rw_hold --device "$SERIAL" --runner-port "$PORT"
      m4_fill "M4-late-$d-$i" fixture_rw_delayed "late$i"
      reading "M4 field=late d=$d run=$i $FILLED$(route_said verified why)"
      tally_unless "$ROUND_RC" "$ROUND_TAG" "M4 field=late d=$d run=$i" "$WATCH_UNJUDGED"
    done
  done
  route_ask M4-text-size 60 sim settings --device "$SERIAL" text-size=3
  reading "M4 text-size=3 exit=$RC$(route_said ok verified why)"
}

# measure_routes_b: M3 ④ ⑤ ⑥ and the Android half of M4
measure_routes_b() {
  local t0 setup t2 m4
  t0="$(now_ms)"
  routes_up || return
  setup=$(($(now_ms) - t0))
  ROUND_MS=0
  on_rewriting M3-4
  if set_delay 200; then
    m3_route M3-4 hold_now m3_clear
  else
    unjudged "M3-4 the late field's delay does not read 200: $(node_of fixture_rw_delay text)"
  fi
  m3_route M3-5 type_q m3_input
  fixture_fresh M3-6
  route_ask M3-6-first 30 window-size 900x700 --device "$SERIAL" --runner-port "$PORT"
  if [ "$RC" = 0 ]; then
    m3_route M3-6 resize_back m3_size
  else
    # a window that fills the display has no size to set: there is no answer to read after
    reading "M3-6 first exit=$RC$(route_said ok code)"
    unjudged "M3-6 window-size did not answer success on this device, so nothing follows an answer: exit $RC"
  fi
  t2="$(now_ms)"
  measure_m4_android
  m4=$(($(now_ms) - t2))
  routes_down
  reading "routes-b rounds=$ROUTE_RUNS round_secs=$((ROUND_MS / 1000 / ROUTE_RUNS)) m4_secs=$((m4 / 1000)) setup_secs=$((setup / 1000)) total_secs=$((($(now_ms) - t0) / 1000))"
}
