# shellcheck shell=bash
# M4's iOS half and M3 ⑦ on the simulator, sourced by the device job:
# what `fill` says of a field that rewrites its input, and what launchd
# lists after the MCP server's `smix_launch_app` answered.
#
# The fixture's `-rewriting` screen (test-fixtures/demo-app/RewritingFields.swift)
# has `rw-upper`, which turns its text into capitals at once, and
# `rw-delayed`, which applies each change d ms late (`-rewriting-delay-ms
# <d>`) and starts holding `zq-held`, or nothing with `-rewriting-empty`.
#
# After every fill the runner's /tree (the route `smix tree` reads) is read
# at once and then every 100 ms for a second: what the field holds right
# after the keys were sent is what the iOS runner's own `ok` can rest on.
#
# Needs read-back-measure-ios.sh, and SMIX_MCP (the smix-mcp binary) for M3 ⑦.

# shellcheck source=SCRIPTDIR/read-back-measure-ios.sh
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/read-back-measure-ios.sh"

M4_DELAYS="0 50 100 200 400 800" M4_ROUNDS=5 M4_POLL_MS=1000 M3_7_ROUNDS=20 M3_7_READ_MS=2000

# m4_values <poll file>: the values the reads saw, in order, each once
m4_values() {
  python3 -c '
import sys
seen = []
for line in open(sys.argv[1]):
    if line.startswith("read "):
        v = line.rstrip("\n").split("said=", 1)[1]
        if not seen or seen[-1] != v:
            seen.append(v)
print("|".join(seen).replace(" ", "_"))' "$1"
}

# m4_fill <tag> <field> <text> <what>: one fill, then the reads after it
m4_fill() {
  local tag="$1" field="$2" text="$3" first typed later=no
  on "$tag" 120 fill "id:$field" --text "$text"
  M4_RC="$RC"
  python3 "$MIOS_POLL" route "$PORT" "$MIOS_APP_ID" /tree "value:$field" 100 "$M4_POLL_MS" >"$OUT/$tag.poll" 2>&1
  typed="$(python3 -c 'import json, sys; print(json.dumps(sys.argv[1], ensure_ascii=False))' "$text")"
  first="$(poll_first "$OUT/$tag.poll")"
  ! grep -Fq "said=$typed" "$OUT/$tag.poll" || later=yes
  M4_LAST_VERIFIED="$(jfield "$OUT/$tag.json" 'r["verified"]')"
  reading "M4 $4 exit=$RC ok=$(jfield "$OUT/$tag.json" 'r["ok"]') verified=$M4_LAST_VERIFIED" \
    "why=\"$(jfield "$OUT/$tag.json" 'r.get("why") or r.get("error", {}).get("message")' | tr ' ' '_' | cut -c1-200)\"" \
    "took=$TOOK first-read=$(printf '%s' "$first" | tr ' ' '_') first-is-typed=$([ "$first" = "$typed" ] && echo yes || echo no)" \
    "typed-read-later=$later values=$(m4_values "$OUT/$tag.poll") $(tail -1 "$OUT/$tag.poll")" \
    "source=runner-tree"
}

# m4_text_size: a text size past the largest the simulator has, recorded;
# the size it had is put back if the command did change it
m4_text_size() {
  local was now
  msmix M4-text-size-was 90 sim settings --device "$UDID"
  was="$(jfield "$OUT/M4-text-size-was.json" 'r["settings"]["text-size"]')"
  msmix M4-text-size 120 sim settings --device "$UDID" text-size=accessibility-extra-extra-extra-extra-large
  reading "M4 text-size=past-the-largest was=$was exit=$RC said=$(one_line "$OUT/M4-text-size.json")"
  msmix M4-text-size-now 90 sim settings --device "$UDID"
  now="$(jfield "$OUT/M4-text-size-now.json" 'r["settings"]["text-size"]')"
  [ "$now" = "$was" ] || [ "$was" = - ] || msmix M4-text-size-back 120 sim settings --device "$UDID" "text-size=$was"
  reading "M4 text-size now=$now put-back=$([ "$now" = "$was" ] && echo not-needed || echo "exit=$RC")"
}

# m4_fills: the control first (d=0, nothing held: the fill must read
# back), then the capitals field and each delay, five fills each
m4_fills() {
  local d i
  mios_launch M4-control -- -rewriting -rewriting-empty
  mios_says M4-control-up rw-delay "delay 0 ms" 30 || { unjudged "M4 the -rewriting screen did not come up: $SAW"; return 0; }
  m4_fill M4-control rw-delayed "typed m4 control" "field=delayed d=0 held=empty round=control"
  if [ "$M4_LAST_VERIFIED" = true ]; then
    reading "M4 control=verified-on-a-field-that-keeps-its-text judged=yes"
    control_judged
  else
    unjudged "M4 the control fill (d=0, nothing held) did not answer verified: true"
    return 0
  fi
  # the app is launched again before every round: a round starts from the
  # screen as it comes up, not from the text the round before left. A round
  # counts when its fill answered and a read after it said a value (tally_read)
  for i in $(seq 1 "$M4_ROUNDS"); do
    round_started
    mios_launch "M4-upper-r$i" -- -rewriting
    mios_says "M4-upper-r$i-up" rw-delay "delay 0 ms" 30 || { unjudged "M4 upper round=$i the -rewriting screen did not come up: $SAW"; tally_round 2; continue; }
    m4_fill "M4-upper-r$i" rw-upper "m4 lower r$i" "field=upper round=$i"
    tally_read "$M4_RC" "M4-upper-r$i" "M4 field=upper round=$i"
  done
  for d in $M4_DELAYS; do
    for i in $(seq 1 "$M4_ROUNDS"); do
      round_started
      mios_launch "M4-d$d-r$i" -- -rewriting -rewriting-delay-ms "$d"
      mios_says "M4-d$d-r$i-up" rw-delay "delay $d ms" 30 || { unjudged "M4 d=$d round=$i the screen did not come up: $SAW"; tally_round 2; continue; }
      m4_fill "M4-d$d-r$i" rw-delayed "typed m4 r$i" "field=delayed d=$d held=not-empty round=$i"
      tally_read "$M4_RC" "M4-d$d-r$i" "M4 field=delayed d=$d round=$i"
    done
  done
}

# measure_fill_ios: M4's iOS half and M3 ⑦
measure_fill_ios() {
  mios_up M4 || return 0
  m4_fills
  m4_text_size
  if [ -x "${SMIX_MCP:-}" ]; then
    python3 "$MIOS_LIB/read-back-measure-mcp.py" "$SMIX_MCP" "$SMIX" "$UDID" "$PORT" "$MIOS_APP_ID" "$M3_7_ROUNDS" "$M3_7_READ_MS" "$OUT"
  else
    unjudged "M3-7 SMIX_MCP names no smix-mcp binary (${SMIX_MCP:-unset})"
  fi
  mios_down M4
}
