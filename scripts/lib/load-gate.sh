#!/usr/bin/env bash
# Whether a measurement taken between two load readings can be judged.
#
# Source this. A timing taken while the machine was busy with something
# else is not a regression and not a pass: it is no reading at all, so a
# load over the ceiling at either end makes the run exit 2, with both
# readings printed so the reason is in the log.

LOAD_CEILING="${LOAD_CEILING:-3}"

# load1 out of one line of `uptime` (macOS `load averages: 1.2 …`, Linux
# `load average: 1.2, …`); empty when the line has no load in it
load1_of() {
  printf '%s\n' "$1" | sed -n 's/.*load averages*: *\([0-9][0-9.]*\).*/\1/p'
}

# judge_load <start load1> <end load1> → 0 within the ceiling, 2 otherwise
judge_load() {
  local start="$1" end="$2"
  if [ -z "$start" ] || [ -z "$end" ]; then
    printf 'load: no reading (start %s, end %s) — cannot judge\n' "${start:-none}" "${end:-none}"
    return 2
  fi
  if awk -v s="$start" -v e="$end" -v c="$LOAD_CEILING" 'BEGIN { exit !(s > c || e > c) }'; then
    printf 'load1 %s at the start, %s at the end, over %s — the timings cannot be judged\n' \
      "$start" "$end" "$LOAD_CEILING"
    return 2
  fi
  printf 'load1 %s at the start, %s at the end (ceiling %s)\n' "$start" "$end" "$LOAD_CEILING"
  return 0
}

# settle_load <seconds>: wait until load1 is within the ceiling, at most
# that long, reading every 10 s; prints the last uptime line
settle_load() {
  local deadline=$(( $(date +%s) + $1 )) line
  while :; do
    line="$(uptime)"
    if awk -v l="$(load1_of "$line")" -v c="$LOAD_CEILING" 'BEGIN { exit !(l != "" && l <= c) }' \
      || [ "$(date +%s)" -ge "$deadline" ]; then
      printf '%s\n' "$line"
      return 0
    fi
    sleep 10
  done
}
