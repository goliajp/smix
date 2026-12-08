#!/usr/bin/env bash
# Whether a measurement can be judged, from how idle the CPUs were around it.
#
# Source this. A timing taken while the machine was busy with something
# else is not a regression and not a pass: it is no reading at all. A
# round is sampled once before it, repeatedly while it runs and once
# after it; a sample under its floor, or one that is missing, makes the
# run exit 2 with every reading printed so the reason is in the log.
# There are two floors: before and after the machine should be quiet,
# while a during sample also counts the CPU the measured work itself uses.
# A caller whose rounds differ in that use sets IDLE_FLOOR_DURING for each:
# perf-baseline-on-temp-devices.sh has one for iOS and one for Android.
# load1 is written beside each sample as a reading and decides nothing:
# on Apple silicon it sits between 2 and 3 on a machine that is 92% idle.
#
# The samples of one round go to a file, a line each:
#   before|during|after <idle %> <load1>   `-` for a reading that failed
#   round <seconds it ran> <seconds from one during sample to the next>
#
# macOS only: the reading is `top`'s.

# the lowest sample of an undisturbed run on the perf runner, rounded down, less five points: 94.72 before and
# after; 59.11 during, from device rounds of both platforms together, which now have a floor each
# before and after samples, and the wait for a quiet machine
IDLE_FLOOR="${IDLE_FLOOR:-89}"
# during samples
IDLE_FLOOR_DURING="${IDLE_FLOOR_DURING:-54}"
# seconds the sampler sleeps between two during samples
IDLE_PERIOD="${IDLE_PERIOD:-10}"
IDLE_SAMPLER_PID="" IDLE_ROUND_START=""

# load1 out of one line of `uptime` (macOS `load averages: 1.2 …`, Linux
# `load average: 1.2, …`); empty when the line has no load in it
load1_of() {
  printf '%s\n' "$1" | sed -n 's/.*load averages*: *\([0-9][0-9.]*\).*/\1/p'
}

# idle percent out of `top -l 2 -s 2 -n 0` on stdin: the second sample,
# the first being the average since boot; empty unless there are two
idle_of() {
  awk '/^CPU usage:/ { n++; v = ""; for (i = 2; i <= NF; i++) if ($i == "idle") v = $(i - 1) }
       END { if (n == 2) { sub(/%/, "", v); print v } }'
}

idle_now() { LC_ALL=C top -l 2 -s 2 -n 0 2>/dev/null | idle_of; }

# idle_sample <phase> <file>: one reading, appended
idle_sample() {
  local idle load
  idle="$(idle_now)" || idle=""
  load="$(load1_of "$(uptime)")"
  printf '%s %s %s\n' "$1" "${idle:--}" "${load:--}" >>"$2"
}

# idle_line <phase> <file>: that phase's readings as a sentence for the log
idle_line() {
  awk -v p="$1" '$1 == p { printf "idle %s%%, load average: %s\n", $2, $3 }' "$2"
}

# settle_idle <file> <need> <cap>: read until <need> samples in a row are
# at or above the floor, at most <cap> samples of 2 s each; the last one
# read is the round's before sample
settle_idle() {
  local file="$1" need="$2" cap="$3" run=0 n=0 idle load
  while :; do
    idle="$(idle_now)" || idle=""
    n=$(( n + 1 ))
    if awk -v i="$idle" -v f="$IDLE_FLOOR" 'BEGIN { exit !(i != "" && i + 0 >= f + 0) }'; then
      run=$(( run + 1 ))
    else
      run=0
    fi
    if [ "$run" -ge "$need" ] || [ "$n" -ge "$cap" ]; then
      break
    fi
  done
  load="$(load1_of "$(uptime)")"
  printf 'before %s %s\n' "${idle:--}" "${load:--}" >>"$file"
}

# idle_sampler_start <file>: a during sample now and one every IDLE_PERIOD
# seconds after it finishes, until idle_sampler_stop or the end of this shell
idle_sampler_start() {
  local file="$1"
  IDLE_ROUND_START="$(date +%s)"
  (
    while kill -0 $$ 2>/dev/null; do
      idle_sample during "$file"
      sleep "$IDLE_PERIOD"
    done
  ) >/dev/null 2>&1 &
  IDLE_SAMPLER_PID=$!
}

# idle_sampler_stop <file>: stop the sampler and write how long the round
# ran; a sampler found dead leaves no round line, which cannot be judged
idle_sampler_stop() {
  if kill "$IDLE_SAMPLER_PID" 2>/dev/null; then
    printf 'round %s %s\n' "$(( $(date +%s) - IDLE_ROUND_START ))" "$(( IDLE_PERIOD + 2 ))" >>"$1"
  fi
  # 143 for the signal just sent, which `set -e` in a caller would take as a failure
  wait "$IDLE_SAMPLER_PID" 2>/dev/null || :
  IDLE_SAMPLER_PID=""
}

# judge_idle <file> → 0 every sample at or above its floor, 2 otherwise;
# every reading is printed either way
judge_idle() {
  awk -v floor="$IDLE_FLOOR" -v during="$IDLE_FLOOR_DURING" '
    function percent(x) { return x ~ /^[0-9]+(\.[0-9]+)?$/ && x + 0 <= 100 }
    $1 == "round" { timed = 1; secs = $2; period = $3; next }
    {
      seen[$1]++
      idles = idles sprintf(" %s %s", $1, $2)
      loads = loads " " $3
      if (!percent($2)) unread[$1]++
      else if ($2 + 0 < ($1 == "during" ? during : floor) + 0) low[$1]++
    }
    END {
      why = ""
      if (!seen["before"] || unread["before"]) why = "no before sample"
      else if (!seen["after"] || unread["after"]) why = "no after sample"
      else if (unread["during"]) why = "a sample during the round has no reading"
      else if (!timed) why = "the sampler was not running when the round ended"
      else if (!seen["during"] && secs + 0 > period + 0)
        why = sprintf("no sample during a round of %s s, one is due every %s s", secs, period)
      else if (low["before"]) why = "the before sample is under the floor"
      else if (low["after"]) why = "the after sample is under the floor"
      else if (low["during"]) why = low["during"] " sample(s) during the round under the during floor"
      printf "idle %%:%s; load1:%s; round %s s; floor %s, during %s", idles, loads, (timed ? secs : "?"), floor, during
      if (why != "") {
        printf " — %s, the timings cannot be judged\n", why
        exit 2
      }
      printf "\n"
    }' "$1"
}
