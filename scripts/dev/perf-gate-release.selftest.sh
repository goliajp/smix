#!/usr/bin/env bash
# Sourced by `perf-gate-release.sh --selftest`. Three recorded `cargo test`
# outputs built from the tests this tree really has, each judged: all ran
# and passed, one never ran, one failed. Plus an empty list of expected
# tests, which must not read as a clean run, and the idle gate: what it
# makes of a round's samples, how it waits and how its sampler ends.

st_dir="$(mktemp -d)"
trap 'rm -rf "${st_dir:?}"' EXIT
st_fail=0
st_red() { printf 'RED: %s\n' "$*"; st_fail=1; }

expected_tests "$ROOT" >"$st_dir/expected.tsv"
st_n="$(wc -l <"$st_dir/expected.tsv" | tr -d ' ')"
if [ "$st_n" -lt 2 ]; then
  st_red "only $st_n perf_gate test(s) found in this tree — the self-test has nothing to judge"
fi
# the count is read, not written down: it must match a second reader
st_grep="$(cat "$ROOT"/crates/*/tests/it/*perf_gate.rs | grep -c '#\[test\]')"
[ "$st_n" = "$st_grep" ] || st_red "expected_tests found $st_n tests, grep counts $st_grep #[test] lines"

# st_output <file> <which test fails or ""> <how many to drop from the end>
st_output() {
  local out="$1" failing="$2" drop="$3" crate name n=0 keep
  keep=$(( st_n - drop ))
  : >"$out"
  while IFS=$'\t' read -r crate name; do
    n=$(( n + 1 ))
    [ "$n" -le "$keep" ] || continue
    printf '     Running tests/it/main.rs (target/release/deps/it-%s)\n\nrunning 1 test\n' "$crate" >>"$out"
    if [ "$name" = "$failing" ]; then
      printf 'test perf_gate::%s ... FAILED\n' "$name" >>"$out"
    else
      printf 'test perf_gate::%s ... ok\n' "$name" >>"$out"
    fi
  done <"$st_dir/expected.tsv"
}

st_case() { # <label> <want rc> <want text> <output> <cargo rc>
  local said rc=0
  said="$(judge "$st_dir/expected.tsv" "$4" "$5" 2>&1)" || rc=$?
  [ "$rc" = "$2" ] || st_red "$1: judge exited $rc, want $2 — it said: $said"
  case "$said" in *"$3"*) ;; *) st_red "$1: judge did not say '$3' — it said: $said" ;; esac
}

st_output "$st_dir/all.log" "" 0
st_case "all ran" 0 "ran $st_n of $st_n, 0 failed" "$st_dir/all.log" 0

st_output "$st_dir/short.log" "" 1
st_missing="$(tail -1 "$st_dir/expected.tsv" | cut -f2)"
st_case "one never ran" 1 "ran $(( st_n - 1 )) of $st_n" "$st_dir/short.log" 0
st_case "one never ran, named" 1 "$st_missing" "$st_dir/short.log" 0

st_failing="$(head -1 "$st_dir/expected.tsv" | cut -f2)"
st_output "$st_dir/failed.log" "$st_failing" 0
st_case "one failed" 1 "FAILED: $st_failing" "$st_dir/failed.log" 101

: >"$st_dir/none.tsv"
st_rc=0
st_said="$(judge "$st_dir/none.tsv" "$st_dir/all.log" 0 2>&1)" || st_rc=$?
[ "$st_rc" = 1 ] || st_red "no expected tests: judge exited $st_rc, want 1 — it said: $st_said"
case "$st_said" in *"reading air"*) ;; *) st_red "no expected tests: judge did not say 'reading air' — it said: $st_said" ;; esac

IDLE_FLOOR=90 IDLE_FLOOR_DURING=70
# st_idle <label> <want rc> <want text> <the round's sample lines>
st_idle() {
  local said rc=0
  printf '%s\n' "$4" >"$st_dir/idle"
  said="$(judge_idle "$st_dir/idle")" || rc=$?
  [ "$rc" = "$2" ] || st_red "$1: judge_idle exited $rc, want $2 — it said: $said"
  case "$said" in *"$3"*) ;; *) st_red "$1: judge_idle did not say '$3' — it said: $said" ;; esac
}
# st_round <sed script>: an idle round of 24 s, changed by the script
st_round() {
  printf 'before 95.1 2.10\nduring 93.0 2.30\nduring 96.4 2.20\nround 24 12\nafter 97.2 1.90\n' | sed "$1"
}
st_idle "an idle round" 0 "idle %: before 95.1 during 93.0 during 96.4 after 97.2; load1: 2.10 2.30 2.20 1.90; round 24 s; floor 90, during 70" "$(st_round '')"
st_idle "a before sample exactly at the floor" 0 "before 90.0" "$(st_round 's/^before 95.1/before 90.0/')"
st_idle "a during sample exactly at the during floor" 0 "during 70.0" "$(st_round 's/^during 96.4/during 70.0/')"
st_idle "a during sample between the two floors" 0 "during 71.5 after 97.2" "$(st_round 's/^during 96.4/during 71.5/')"
st_idle "load1 decides nothing" 0 "load1: 55.00" "$(st_round 's/2.10$/55.00/')"
st_idle "busy before" 2 "before 89.9 during 93.0 during 96.4 after 97.2; load1: 2.10 2.30 2.20 1.90; round 24 s; floor 90, during 70 — the before sample is under the floor" "$(st_round 's/^before 95.1/before 89.9/')"
st_idle "busy during" 2 "during 69.9 after 97.2; load1: 2.10 2.30 2.20 1.90; round 24 s; floor 90, during 70 — 1 sample(s) during the round under the during floor" "$(st_round 's/^during 96.4/during 69.9/')"
st_idle "busy after" 2 "after 12.0; load1: 2.10 2.30 2.20 1.90; round 24 s; floor 90, during 70 — the after sample is under the floor" "$(st_round 's/^after 97.2/after 12.0/')"
st_idle "a before sample between the two floors" 2 "the before sample is under the floor" "$(st_round 's/^before 95.1/before 80.0/')"
st_idle "an after sample between the two floors" 2 "the after sample is under the floor" "$(st_round 's/^after 97.2/after 80.0/')"
st_idle "no after sample" 2 "no after sample" "$(st_round '/^after/d')"
st_idle "an after sample that could not be read" 2 "no after sample" "$(st_round 's/^after 97.2/after -/')"
st_idle "no before sample" 2 "no before sample" "$(st_round '/^before/d')"
st_idle "a before sample that could not be read" 2 "no before sample" "$(st_round 's/^before 95.1/before -/')"
st_idle "a during sample that could not be read" 2 "a sample during the round has no reading" "$(st_round 's/^during 96.4/during -/')"
st_idle "a during sample that is no percentage" 2 "a sample during the round has no reading" "$(st_round 's/^during 96.4/during 140/')"
st_idle "nothing during a round of 24 s" 2 "no sample during a round of 24 s, one is due every 12 s" "$(st_round '/^during/d')"
st_idle "nothing during a round of 2 s" 0 "round 2 s" "$(st_round '/^during/d; s/^round 24/round 2/')"
st_idle "a sampler that was gone at the end" 2 "the sampler was not running when the round ended" "$(st_round '/^round/d')"

st_top='CPU usage: 6.82% user, 9.26% sys, 83.90% idle
PhysMem: 56G used (5461M wired, 10G compressor), 6890M unused.

Processes: 1157 total, 4 running, 1153 sleeping, 6450 threads
Load Avg: 5.71, 7.08, 6.86
CPU usage: 7.82% user, 7.94% sys, 84.23% idle
PhysMem: 56G used (5459M wired, 10G compressor), 6922M unused.'
[ "$(printf '%s\n' "$st_top" | idle_of)" = 84.23 ] || st_red "idle_of does not take the second sample of top: $(printf '%s\n' "$st_top" | idle_of)"
[ -z "$(printf '%s\n' "$st_top" | head -2 | idle_of)" ] || st_red "idle_of answered from one sample, which is the average since boot"
[ "$(load1_of 'up 3 days, 2 users, load averages: 1.52 1.40 1.33')" = 1.52 ] || st_red "load1_of misreads the macOS uptime line"
[ "$(load1_of 'up 3 days,  load average: 0.31, 0.20, 0.10')" = 0.31 ] || st_red "load1_of misreads the Linux uptime line"

# from here the readings are fed, not taken: nothing below runs top
idle_now() {
  local n
  n=$(( $(cat "$st_dir/taken") + 1 ))
  printf '%s\n' "$n" >"$st_dir/taken"
  # no case here reads this many: a settle_idle that ignores its cap would otherwise never return
  [ "$n" -le 200 ] || { printf 'RED: settle_idle read 200 samples, past the cap of every case\n' >&2; kill $$; }
  sed -n "${n}p" "$st_dir/feed"
}
# st_settle <label> <need> <cap> <want before> <want samples taken> <readings...>
st_settle() {
  local label="$1" need="$2" cap="$3" want="$4" taken="$5"
  shift 5
  printf '%s\n' "$@" >"$st_dir/feed"
  printf '0\n' >"$st_dir/taken"
  : >"$st_dir/settled"
  settle_idle "$st_dir/settled" "$need" "$cap"
  [ "$(cut -d' ' -f1,2 "$st_dir/settled")" = "before $want" ] \
    || st_red "$label: settle_idle wrote '$(cat "$st_dir/settled")', want 'before $want'"
  [ "$(cat "$st_dir/taken")" = "$taken" ] || st_red "$label: settle_idle took $(cat "$st_dir/taken") samples, want $taken"
}
st_settle "three idle in a row" 3 150 97.0 5 50.0 89.9 95.0 96.0 97.0 99.0
st_settle "a busy sample starts the count again" 3 150 92.0 6 95.0 96.0 50.0 95.0 91.0 92.0 93.0 99.0
st_settle "never idle, so it stops at the cap" 3 4 60.0 4 95.0 96.0 50.0 60.0 99.0
st_settle "no reading, so it stops at the cap" 3 4 - 4

idle_now() { printf '95.0\n'; }
# st_sampling: wait until the sampler has written its first sample. Before
# that it can still be a copy of this script, and bash 3.2 answers a signal
# there by running this script's EXIT trap, which removes st_dir
st_sampling() {
  local waited=0
  until grep -q '^during' "$st_dir/round"; do
    [ "$waited" -lt 100 ] || { st_red "the sampler wrote no sample in 10 s"; return; }
    sleep 0.1
    waited=$(( waited + 1 ))
  done
}
IDLE_PERIOD=1
: >"$st_dir/round"
idle_sampler_start "$st_dir/round"
st_pid="$IDLE_SAMPLER_PID"
st_sampling
idle_sampler_stop "$st_dir/round"
kill -0 "$st_pid" 2>/dev/null && st_red "the sampler ($st_pid) is still running after idle_sampler_stop"
grep -q '^during 95.0 ' "$st_dir/round" || st_red "the sampler wrote no during sample: $(cat "$st_dir/round")"
grep -q '^round [0-9][0-9]* 3$' "$st_dir/round" || st_red "idle_sampler_stop wrote no round line with the 3 s period: $(cat "$st_dir/round")"

: >"$st_dir/round"
idle_sampler_start "$st_dir/round"
st_sampling
kill "$IDLE_SAMPLER_PID"
wait "$IDLE_SAMPLER_PID" 2>/dev/null
idle_sampler_stop "$st_dir/round"
grep -q '^round' "$st_dir/round" && st_red "a sampler that had died still got a round line: $(cat "$st_dir/round")"

# a sampler whose shell is gone ends by itself
st_pid="$(bash -c 'source "$1"; idle_now() { printf "95.0\n"; }; IDLE_PERIOD=1; idle_sampler_start "$2"; printf "%s\n" "$IDLE_SAMPLER_PID"' \
  _ "$ROOT/scripts/lib/idle-gate.sh" "$st_dir/orphan")"
st_waited=0
while kill -0 "$st_pid" 2>/dev/null && [ "$st_waited" -lt 5 ]; do
  sleep 1
  st_waited=$(( st_waited + 1 ))
done
if kill -0 "$st_pid" 2>/dev/null; then
  st_red "the sampler ($st_pid) outlived the shell that started it"
  kill "$st_pid"
fi

rm -rf "${st_dir:?}"
if [ "$st_fail" = 0 ]; then
  printf 'perf-gate-release selftest: ok (%s tests from the tree, 3 outputs, idle samples, settle, sampler)\n' "$st_n"
fi
return "$st_fail"
