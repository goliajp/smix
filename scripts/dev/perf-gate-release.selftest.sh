#!/usr/bin/env bash
# Sourced by `perf-gate-release.sh --selftest`. Three recorded `cargo test`
# outputs built from the tests this tree really has, each judged: all ran
# and passed, one never ran, one failed. Plus the load ceiling, and an
# empty list of expected tests, which must not read as a clean run.

st_dir="$(mktemp -d)"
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

st_rc=0
st_said="$(judge_load 1.2 3.4)" || st_rc=$?
[ "$st_rc" = 2 ] || st_red "load 3.4 at the end: judge_load exited $st_rc, want 2"
case "$st_said" in *"1.2"*"3.4"*) ;; *) st_red "load over the ceiling: both readings not printed — it said: $st_said" ;; esac
st_rc=0
judge_load 0.8 2.9 >/dev/null || st_rc=$?
[ "$st_rc" = 0 ] || st_red "load 0.8 / 2.9: judge_load exited $st_rc, want 0"
[ "$(load1_of 'up 3 days, 2 users, load averages: 1.52 1.40 1.33')" = 1.52 ] || st_red "load1_of misreads the macOS uptime line"
[ "$(load1_of 'up 3 days,  load average: 0.31, 0.20, 0.10')" = 0.31 ] || st_red "load1_of misreads the Linux uptime line"

rm -rf "${st_dir:?}"
if [ "$st_fail" = 0 ]; then
  printf 'perf-gate-release selftest: ok (%s tests from the tree, 3 outputs, load ceiling)\n' "$st_n"
fi
return "$st_fail"
