#!/usr/bin/env bash
# Self-test of simctl-list-answers-in-time.sh against a stand-in `xcrun`
# first on PATH: no simulator, no CoreSimulator. Each case scripts how
# long each read takes and what it exits with, and reads back the exit
# code, the lines printed and how many times the stand-in was asked.

set -u

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SUBJECT="$ROOT/scripts/dev/simctl-list-answers-in-time.sh"

st_fail=0
st_red() { printf 'RED: %s\n' "$*"; st_fail=1; }

st_dir="$(mktemp -d)"
trap 'rm -rf "${st_dir:?}"' EXIT
mkdir "$st_dir/bin"
# read n takes the n-th line of plan ("<seconds> <exit code>"); every call is logged with its arguments
cat >"$st_dir/bin/xcrun" <<'EOF'
#!/usr/bin/env bash
echo "$*" >>"$ST_DIR/calls"
n="$(wc -l <"$ST_DIR/calls" | tr -d ' ')"
set -- $(sed -n "${n}p" "$ST_DIR/plan")
sleep "$1"
echo '{"devices":{}}'
exit "$2"
EOF
chmod +x "$st_dir/bin/xcrun"

# st_run <bound or empty> <plan lines...>: runs the subject, leaving rc, out and calls
st_run() {
  local bound="$1"
  shift
  rm -f "$st_dir/calls"
  printf '%s\n' "$@" >"$st_dir/plan"
  if [ -n "$bound" ]; then
    out="$(PATH="$st_dir/bin:$PATH" ST_DIR="$st_dir" SIMCTL_LIST_BOUND_S="$bound" bash "$SUBJECT")"
  else
    out="$(PATH="$st_dir/bin:$PATH" ST_DIR="$st_dir" bash -c 'unset SIMCTL_LIST_BOUND_S; bash "$0"' "$SUBJECT")"
  fi
  rc=$?
  calls="$(cat "$st_dir/calls" 2>/dev/null)"
}
st_count() { printf '%s\n' "$1" | grep -c "$2"; }

# the bound read a second way, so a derivation that drifts from the source shows
src_bound="$(python3 -c 'import re,sys; print(re.search(r"LIST_LIMIT\b[^;]*?from_secs\((\d+)\)", open(sys.argv[1]).read()).group(1))' \
  "$ROOT/crates/smix-simctl/src/devices.rs")"
got_bound="$(bash "$SUBJECT" --bound)"
[ -n "$src_bound" ] && [ "$src_bound" -gt 0 ] \
  || st_red "LIST_LIMIT in devices.rs read as '${src_bound}', want a positive number of seconds"
[ "$got_bound" = "$src_bound" ] \
  || st_red "the script's bound is '${got_bound}' and devices.rs says LIST_LIMIT is ${src_bound} s; they must be the same number"

st_run 0.4 "0.8 0" "0.8 0" "0 0"
[ "$rc" = 0 ] || st_red "slow, slow, then in time: want exit 0, got $rc: $out"
[ "$(st_count "$out" '^read [0-9]*: answered in [0-9.]* s')" = 3 ] \
  || st_red "slow, slow, then in time: want three times printed, got: $out"
[ "$(st_count "$out" 'past a 0.4 s bound')" = 2 ] \
  || st_red "slow, slow, then in time: want the first two reads said to be past the bound, got: $out"
printf '%s\n' "$out" | grep -q "^xcrun simctl list devices -j answered within a 0.4 s bound (smix's is ${src_bound} s) on read 3 of at most 5 (reads took [0-9.]* s, [0-9.]* s, [0-9.]* s)$" \
  || st_red "slow, slow, then in time: want the closing sentence to name read 3 and all three times, got: $out"
[ "$calls" = "$(printf 'simctl list devices -j\nsimctl list devices -j\nsimctl list devices -j')" ] \
  || st_red "slow, slow, then in time: want exactly three calls of 'simctl list devices -j', the stand-in saw: $calls"

st_run 0.4 "0.8 0" "0.8 0" "0.8 0" "0.8 0" "0.8 0" "0 0"
[ "$rc" = 1 ] || st_red "five slow: want exit 1, got $rc: $out"
[ "$(st_count "$out" '^read [0-9]*: answered in [0-9.]* s, past')" = 5 ] \
  || st_red "five slow: want five reads said to be past the bound, got: $out"
printf '%s\n' "$out" | grep -q "^xcrun simctl list devices -j did not answer within a 0.4 s bound (smix's is ${src_bound} s) in 5 reads (reads took [0-9.]* s, [0-9.]* s, [0-9.]* s, [0-9.]* s, [0-9.]* s); smix would refuse to address the simulator$" \
  || st_red "five slow: want the sentence that no read was in time, with five times, got: $out"
[ "$(st_count "$calls" '^simctl list devices -j$')" = 5 ] \
  || st_red "five slow: want exactly five reads and no sixth, the stand-in saw: $calls"

st_run 0.4 "0 1" "0 1" "0 1" "0 1" "0 1"
[ "$rc" = 1 ] || st_red "five quick non-zero exits: an exit that is not 0 is not an answer, want exit 1, got $rc: $out"
[ "$(st_count "$out" '^read [0-9]*: exited 1 after')" = 5 ] \
  || st_red "five quick non-zero exits: want each read said to have exited 1, got: $out"

st_run "" "0 0"
[ "$rc" = 0 ] || st_red "no bound given, one quick answer: want exit 0, got $rc: $out"
printf '%s\n' "$out" | grep -q "within smix's ${src_bound} s bound on read 1 of at most 5" \
  || st_red "no bound given: want the bound used to be smix's ${src_bound} s, got: $out"

if [ "$st_fail" = 0 ]; then
  echo "simctl-list-answers-in-time selftest: clean"
fi
exit "$st_fail"
