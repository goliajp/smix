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

# st_run <quick or empty> <limit> <plan lines...>: runs the subject, leaving rc, out and calls
st_run() {
  local quick="$1" limit="$2"
  shift 2
  rm -f "${st_dir:?}/calls"
  printf '%s\n' "$@" >"$st_dir/plan"
  if [ -n "$quick" ]; then
    out="$(PATH="$st_dir/bin:$PATH" ST_DIR="$st_dir" SIMCTL_LIST_QUICK_S="$quick" SIMCTL_LIST_LIMIT_S="$limit" bash "$SUBJECT")"
  else
    out="$(PATH="$st_dir/bin:$PATH" ST_DIR="$st_dir" bash -c 'unset SIMCTL_LIST_QUICK_S SIMCTL_LIST_LIMIT_S; bash "$0"' "$SUBJECT")"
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

# the case this is here for: one quick answer, then a slow one
st_run 0.4 60 "0 0" "0.8 0" "0 0" "0 0" "0 0"
[ "$rc" = 0 ] || st_red "quick, slow, quick, quick: want exit 0, got $rc: $out"
[ "$(st_count "$calls" '^simctl list devices -j$')" = 4 ] \
  || st_red "quick, slow, quick, quick: a slow read between two quick ones starts the count again, want exactly four reads, the stand-in saw: $calls"
[ "$(st_count "$out" ', quick (under 0.4 s)$')" = 3 ] \
  || st_red "quick, slow, quick, quick: want three reads said to be quick, got: $out"
[ "$(st_count "$out" ', not quick (0.4 s or more)$')" = 1 ] \
  || st_red "quick, slow, quick, quick: want one read said not to be quick, got: $out"
printf '%s\n' "$out" | grep -q "^xcrun simctl list devices -j answered in under 0.4 s twice in a row, the second on read 4 (reads took [0-9.]* s, [0-9.]* s, [0-9.]* s, [0-9.]* s)$" \
  || st_red "quick, slow, quick, quick: want the closing sentence to name read 4 and all four times, got: $out"

st_run 0.4 60 "0 0" "0 1" "0 0" "0 0"
[ "$rc" = 0 ] || st_red "quick, failed, quick, quick: want exit 0, got $rc: $out"
[ "$(st_count "$calls" '^simctl list devices -j$')" = 4 ] \
  || st_red "quick, failed, quick, quick: an exit that is not 0 starts the count again, want exactly four reads, the stand-in saw: $calls"
[ "$(st_count "$out" '^read 2: exited 1 after')" = 1 ] \
  || st_red "quick, failed, quick, quick: want read 2 said to have exited 1, got: $out"

# never two in a row: the most reads there are, and not one more
st_run 0.4 60 "0 0" "0 1" "0 0" "0 1" "0 0" "0 1" "0 0" "0 1" "0 0" "0 1" "0 0" "0 1" "0 0" "0 0"
[ "$rc" = 1 ] || st_red "every other read failing: want exit 1, got $rc: $out"
[ "$(st_count "$calls" '^simctl list devices -j$')" = 12 ] \
  || st_red "every other read failing: want exactly twelve reads, the stand-in saw: $calls"
printf '%s\n' "$out" | grep -q "^xcrun simctl list devices -j did not answer in under 0.4 s twice in a row in 12 reads over [0-9]* s (at most 12 reads, 60 s together; reads took [0-9.]* s, .*): the simulator service of this machine did not settle, and smix, which waits ${src_bound} s for that list, could be refused by it$" \
  || st_red "every other read failing: want the sentence that it did not settle, got: $out"

# a read that never answers is ended at the limit, and no read follows it
began=$(date +%s)
st_run 0.4 4 "1.5 0" "30 0" "0 0" "0 0"
took_s=$(($(date +%s) - began))
[ "$rc" = 1 ] || st_red "a read that does not answer: want exit 1, got $rc: $out"
[ "$(st_count "$calls" '^simctl list devices -j$')" = 2 ] \
  || st_red "a read that does not answer: want no third read, the stand-in saw: $calls"
[ "$(st_count "$out" '^read 2: had not answered after .* at the 4 s the reads have together$')" = 1 ] \
  || st_red "a read that does not answer: want read 2 said to have been ended, got: $out"
[ "$(st_count "$out" 'did not settle')" = 1 ] \
  || st_red "a read that does not answer: want the sentence that it did not settle, got: $out"
[ "$took_s" -lt 20 ] || st_red "a read that does not answer: the wait took $took_s s past a limit of 4 s"

st_run "" "" "0 0" "0 0"
[ "$rc" = 0 ] || st_red "nothing replaced, two quick answers: want exit 0, got $rc: $out"
printf '%s\n' "$out" | grep -q "^xcrun simctl list devices -j answered in under $((src_bound / 6)) s twice in a row, the second on read 2 " \
  || st_red "nothing replaced: want quick to be a sixth of smix's ${src_bound} s, got: $out"

if [ "$st_fail" = 0 ]; then
  echo "simctl-list-answers-in-time selftest: clean"
fi
exit "$st_fail"
