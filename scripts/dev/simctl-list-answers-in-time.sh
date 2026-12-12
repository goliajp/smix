#!/usr/bin/env bash
# Waits until `xcrun simctl list devices -j` answers within smix's own
# bound on that call, so the commands after it are not the first to ask
# a CoreSimulator that is still slow after a boot. On a hosted macOS
# runner one read right after `bootstatus -b` took 49.7 s once and
# 81.5 s once; one read before going on is not enough, and smix itself
# refuses to address a simulator when the list does not answer in time.
#
# Exit 0 when one of at most MAX_READS reads answered in time, 1 when
# none did, 2 when smix's bound cannot be read from its source.
#
# Usage:
#   scripts/dev/simctl-list-answers-in-time.sh
#   scripts/dev/simctl-list-answers-in-time.sh --bound   # print smix's bound, in seconds
#
# SIMCTL_LIST_BOUND_S replaces the bound, so the self-test does not wait
# a minute per read.

set -u

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SOURCE="crates/smix-simctl/src/devices.rs"
MAX_READS=5

smix_bound="$(sed -n 's/^const LIST_LIMIT: .*from_secs(\([0-9][0-9]*\)).*/\1/p' "$ROOT/$SOURCE")"
if [ -z "$smix_bound" ]; then
  echo "smix's bound on \`simctl list devices -j\` could not be read: no \`const LIST_LIMIT: ... from_secs(N)\` line in $SOURCE"
  exit 2
fi
if [ "${1:-}" = "--bound" ]; then
  echo "$smix_bound"
  exit 0
fi

bound="${SIMCTL_LIST_BOUND_S:-$smix_bound}"
if [ "$bound" = "$smix_bound" ]; then
  said="smix's ${bound} s bound"
else
  said="a ${bound} s bound (smix's is ${smix_bound} s)"
fi

# xcrun's own stderr goes to the step log, not into the timing file
exec 3>&2
timing="$(mktemp)"
trap 'rm -f "${timing:?}"' EXIT
TIMEFORMAT=%3R
took=""
n=0
while [ "$n" -lt "$MAX_READS" ]; do
  n=$((n + 1))
  echo "read $n: asking"
  { time xcrun simctl list devices -j >/dev/null 2>&3; } 2>"$timing"
  rc=$?
  secs="$(tail -n 1 "$timing")"
  took="${took:+$took, }${secs} s"
  if [ "$rc" -ne 0 ]; then
    echo "read $n: exited $rc after ${secs} s, not an answer"
  elif awk -v s="$secs" -v b="$bound" 'BEGIN { exit !(s + 0 < b + 0) }'; then
    echo "read $n: answered in ${secs} s, within ${said}"
    echo "xcrun simctl list devices -j answered within ${said} on read $n of at most $MAX_READS (reads took ${took})"
    exit 0
  else
    echo "read $n: answered in ${secs} s, past ${said}"
  fi
done
echo "xcrun simctl list devices -j did not answer within ${said} in $MAX_READS reads (reads took ${took}); smix would refuse to address the simulator"
exit 1
