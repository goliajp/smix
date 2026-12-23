# shellcheck shell=bash
# The Android `/hide-keyboard` half of measure-routes-a, sourced by
# read-back-measure-routes.sh, whose route_ask, read_ime, watch_after and
# m3_route it uses.
#
# Whether the keyboard comes back depends on how long it had been up, so
# every round starts with it read down and says so (`start=`), reads it
# again between the raise and the hide (`raised=`), and says how long after
# the raise the hide was asked (`raise_to_hide_ms=`). Two variants, each
# with a control and ROUTE_RUNS rounds: `at-once`, hidden as soon as the
# raising tap has answered, and `up-1s`, hidden once it has been read up
# for a second. `back_key=` is whether the runner pressed the key at all.
# SERIAL and PORT are the job's and the routes'; ROUND_RC and ROUND_TAG are read by m3_route
# shellcheck disable=SC2153,SC2034

# ime_stays <up|down> <for-ms> <within-ms>: the keyboard read so at every
# look for <for-ms>; IME is the last read
ime_stays() {
  local want="$1" span="$2" since="" t end
  end=$(($(now_ms) + $3))
  while :; do
    IME="$(read_ime)"
    t="$(now_ms)"
    if [ "$IME" = "$want" ]; then
      [ -n "$since" ] || since="$t"
      [ $((t - since)) -lt "$span" ] || return 0
    else
      since=""
    fi
    [ "$t" -lt "$end" ] || return 1
    pause_ms 50
  done
}

# ime_down: the keyboard put away with the script's own back key, only
# while it is read up (with none up, back leaves the screen), until it has
# stayed down for a second
ime_down() {
  for _ in 1 2 3; do
    [ "$(read_ime)" != up ] || madb_do "$SERIAL" shell input keyevent KEYCODE_BACK >/dev/null
    ! ime_stays down 1000 2500 || return 0
  done
  return 1
}

# hide_key: BACK_KEY is whether the runner's last /hide-keyboard pressed the
# back key, from its line in the device log: the wait after the key is the
# stage keyboard-gone, and a route that pressed none has no stage. A key
# that used the route's limit up leaves the wait not begun, named as the
# stage stopped before. The line the last round read is not this round's
hide_key() {
  local line
  line="$(madb_read "$SERIAL" logcat -d 2>/dev/null | tr -d '\r' | grep ' smix-route: route=/hide-keyboard ' | tail -1)"
  case "$line" in
    "" | "${HIDE_LINE:-}") BACK_KEY=unread ;;
    *keyboard-gone=* | *stoppedBefore=keyboard-gone*) BACK_KEY=pressed ;;
    *) BACK_KEY=not-pressed ;;
  esac
  HIDE_LINE="$line"
}

# m3_hide <at-once|up-1s> <n>: the keyboard raised on the field that asks for
# the focus back whenever it loses it, then /hide-keyboard, then the
# input-method window. ROUND_SETUP says what the round did not start from
m3_hide() {
  local variant="$1" n="$2" start raised raised_at rc wait_ms
  ROUND_SETUP=""
  ime_down || ROUND_SETUP=start
  start="$IME"
  route_ask "M3-3-$variant-$n-raise" 30 tap id:fixture_rw_refocus --device "$SERIAL" --runner-port "$PORT"
  raised_at="$ENDED_MS"
  if [ "$variant" = up-1s ]; then
    ime_stays up 1000 6000 || ROUND_SETUP=raise
    raised="$IME"
  else
    raised="$(read_ime)"
  fi
  route_ask "M3-3-$variant-$n" 30 hide-keyboard --device "$SERIAL" --runner-port "$PORT"
  rc="$RC" wait_ms=$((ENDED_MS - TOOK - raised_at))
  ROUND_RC="$rc" ROUND_TAG="$ASKED"
  watch_after "$ASKED" 2000 50 down read_ime
  hide_key
  reading "M3-3 run=$n variant=$variant start=$start raised=$raised raise_to_hide_ms=$wait_ms exit=$rc back_key=$BACK_KEY $WATCHED$(route_said ok verified)"
  [ -z "$ROUND_SETUP" ] || ROUND_SETUP="start=$start raised=$raised"
}

tap_refocus() { madb_do "$SERIAL" shell input tap "${REFOCUS_AT% *}" "${REFOCUS_AT#* }" >/dev/null; }

# m3_hides: M3 ③, both variants
m3_hides() {
  local variant
  on_rewriting M3-3
  REFOCUS_AT="$(node_of fixture_rw_refocus centre)"
  reading "M3-3 refocus_at=${REFOCUS_AT// /,}"
  for variant in at-once up-1s; do m3_route "M3-3-$variant" tap_refocus m3_hide "$variant"; done
}
