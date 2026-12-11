# shellcheck shell=bash
# What every measurement file prints and how it asks smix, sourced by
# read-back-measure-android.sh and the iOS measurement files.
#
# `MEASURE <id> <field>=<value> ...` is one reading;
# `MEASURE-UNJUDGED <id> <why>` says a control did not read the other
# outcome, so the readings of that measurement are not counted.
#
# Needs SMIX (the binary) and OUT (the job's output directory).
# SMIX and OUT are the job's; RC and TOOK are read by the files that source this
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
# TOOK; a command still running at the bound is RC=timeout. `--json` goes
# before a `--`, whose words after it are the app's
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
  with_deadline "$secs" "$SMIX" "${argv[@]}" >"$OUT/$tag.json" 2>"$OUT/$tag.err" </dev/null || RC=$?
  TOOK=$(($(now_ms) - t0))
  # perl's alarm ends the command with SIGALRM
  [ "$RC" != 142 ] || RC="timeout"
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
