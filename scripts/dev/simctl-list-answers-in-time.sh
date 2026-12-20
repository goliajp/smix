#!/usr/bin/env bash
# Waits until `xcrun simctl list devices -j` answers quickly twice in a
# row, so the commands after it are not the first to ask a CoreSimulator
# that is still slow after a boot. On a hosted macOS runner one read right
# after `bootstatus -b` took 49.7 s once and 81.5 s once, and smix itself
# refuses to address a simulator when the list does not answer within its
# bound. One answer within that bound does not say the next will be: on two
# runs the first read answered in 18.4 s and 16.0 s and smix's own, made
# right after it, took more than 60 s.
#
# Quickly is a sixth of smix's bound, which neither of those first reads
# would have passed.
#
# Exit 0 at the second quick answer in a row, 1 when MAX_READS reads within
# SIMCTL_LIST_LIMIT_S seconds (480) did not bring one, 2 when smix's bound
# cannot be read from its source.
#
# Usage:
#   scripts/dev/simctl-list-answers-in-time.sh
#   scripts/dev/simctl-list-answers-in-time.sh --bound   # print smix's bound, in seconds
#
# SIMCTL_LIST_QUICK_S replaces the time a quick answer has, and
# SIMCTL_LIST_LIMIT_S the time at which the reads end, the one running
# included, so the self-test does not wait as long as a runner does.

set -u

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SOURCE="crates/smix-simctl/src/devices.rs"
MAX_READS=12

smix_bound="$(sed -n 's/^const LIST_LIMIT: .*from_secs(\([0-9][0-9]*\)).*/\1/p' "$ROOT/$SOURCE")"
if [ -z "$smix_bound" ]; then
  echo "smix's bound on \`simctl list devices -j\` could not be read: no \`const LIST_LIMIT: ... from_secs(N)\` line in $SOURCE"
  exit 2
fi
if [ "${1:-}" = "--bound" ]; then
  echo "$smix_bound"
  exit 0
fi

. "$ROOT/scripts/lib/deadline.sh"

quick="${SIMCTL_LIST_QUICK_S:-$((smix_bound / 6))}"
limit="${SIMCTL_LIST_LIMIT_S:-480}"

# xcrun's own stderr goes to the step log, not into the timing file
exec 3>&2
timing="$(mktemp)"
trap 'rm -f "${timing:?}"' EXIT
TIMEFORMAT=%3R
took=""
n=0
in_a_row=0
SECONDS=0
while left=$((limit - SECONDS)) && [ "$n" -lt "$MAX_READS" ] && [ "$left" -gt 0 ]; do
  n=$((n + 1))
  echo "read $n: asking"
  { time with_deadline "$left" xcrun simctl list devices -j >/dev/null 2>&3; } 2>"$timing"
  rc=$?
  secs="$(tail -n 1 "$timing")"
  took="${took:+$took, }${secs} s"
  if [ "$rc" -eq "$DEADLINE_STATUS" ]; then
    in_a_row=0
    echo "read $n: had not answered after ${secs} s, at the ${limit} s the reads have together"
  elif [ "$rc" -ne 0 ]; then
    in_a_row=0
    echo "read $n: exited $rc after ${secs} s, not an answer"
  elif awk -v s="$secs" -v q="$quick" 'BEGIN { exit !(s + 0 < q + 0) }'; then
    in_a_row=$((in_a_row + 1))
    echo "read $n: answered in ${secs} s, quick (under ${quick} s)"
    if [ "$in_a_row" -eq 2 ]; then
      echo "xcrun simctl list devices -j answered in under ${quick} s twice in a row, the second on read $n (reads took ${took})"
      exit 0
    fi
  else
    in_a_row=0
    echo "read $n: answered in ${secs} s, not quick (${quick} s or more)"
  fi
done
echo "xcrun simctl list devices -j did not answer in under ${quick} s twice in a row in $n reads over ${SECONDS} s (at most $MAX_READS reads, ${limit} s together; reads took ${took}): the simulator service of this machine did not settle, and smix, which waits ${smix_bound} s for that list, could be refused by it"
exit 1
