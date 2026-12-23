#!/usr/bin/env bash
# The perf_gate tests, in a release build, every one of them accounted for.
#
# Each `crates/*/tests/it/*perf_gate.rs` opens with
# `#![cfg(not(debug_assertions))]`: the budgets mean nothing unoptimised,
# so a debug `cargo test` compiles them out. CI and the Linux gate both
# test debug, which means these tests had never run anywhere. This runs
# them on a machine kept for measuring, and judges two things: that every
# `#[test]` in those files ran, and that none failed. The list of what
# should run is read from the files, so a test added or removed there is
# expected here the same day.
#
#   perf-gate-release.sh                 build, run, judge
#   perf-gate-release.sh --compile-only  build only, so CI sees a test
#                                        that no longer compiles
#   perf-gate-release.sh --selftest      judge recorded outputs, no build
#
# Run it under `bench-lock bench` on the benchmark machine, at nice 0.
# Exit: 0 all ran and passed; 1 one is missing or failed; 2 cannot judge
# (not at nice 0, or the CPUs were not idle before, during and after: an
# idle sample under its floor, or one missing).
set -uo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source=../lib/idle-gate.sh
source "$ROOT/scripts/lib/idle-gate.sh"

# expected_tests <root>: one `crate<TAB>test` line per #[test] in the
# release-only perf gates
expected_tests() {
  python3 - "$1" <<'PY'
import glob, os, re, sys
root = sys.argv[1]
for path in sorted(glob.glob(os.path.join(root, "crates/*/tests/it/*perf_gate.rs"))):
    crate = path.split(os.sep)[-4]
    text = open(path, encoding="utf-8").read()
    for name in re.findall(r"#\[test\]\s*(?:#\[[^\]]*\]\s*)*fn\s+(\w+)", text):
        print(f"{crate}\t{name}")
PY
}

# judge <expected file> <cargo output file> <cargo exit code>
judge() {
  python3 - "$1" "$2" "$3" <<'PY'
import collections, re, sys
expected_path, output_path, cargo_rc = sys.argv[1], sys.argv[2], int(sys.argv[3])
expected = collections.Counter(l.split("\t")[1].strip() for l in open(expected_path) if l.strip())
if not expected:
    print("perf-gate-release: no expected test — this judgement is reading air")
    sys.exit(1)
ran, failed = collections.Counter(), []
for line in open(output_path, encoding="utf-8", errors="replace"):
    m = re.match(r"^test (\S+) \.\.\. (ok|FAILED)\s*$", line)
    if not m:
        continue
    name = m[1].rsplit("::", 1)[-1]
    ran[name] += 1
    if m[2] == "FAILED":
        failed.append(name)
total, want = sum(ran.values()), sum(expected.values())
print(f"perf-gate-release: ran {total} of {want}, {len(failed)} failed")
red = False
for name in sorted((expected - ran).elements()):
    print(f"  NOT RUN: {name}")
    red = True
for name in sorted((ran - expected).elements()):
    print(f"  RAN, NOT EXPECTED: {name}")
    red = True
for name in failed:
    print(f"  FAILED: {name}")
    red = True
if cargo_rc != 0 and not failed:
    print(f"  cargo test exited {cargo_rc} with no test failing")
    red = True
sys.exit(1 if red else 0)
PY
}

if [ "${1:-}" = "--selftest" ]; then
  # shellcheck source=perf-gate-release.selftest.sh
  . "$ROOT/scripts/dev/perf-gate-release.selftest.sh"
  exit $?
fi

WORK="$ROOT/target/perf-gate-release"
mkdir -p "$WORK"
expected_tests "$ROOT" >"$WORK/expected.tsv"
crates="$(cut -f1 "$WORK/expected.tsv" | sort -u)"
if [ -z "$crates" ]; then
  printf 'perf-gate-release: no #[test] in crates/*/tests/it/*perf_gate.rs — this gate is reading air\n' >&2
  exit 1
fi

compile_only=0
[ "${1:-}" = "--compile-only" ] && compile_only=1

nice_now="$(ps -o nice= -p $$ | tr -d ' ')"
if [ "$compile_only" = 0 ] && [ "$nice_now" != 0 ]; then
  printf 'perf-gate-release: running at nice %s, not 0 — timings would not compare; cannot judge\n' "$nice_now" >&2
  exit 2
fi

pkgs=()
for c in $crates; do pkgs+=(-p "$c"); done

printf 'perf-gate-release: building %s crates, %s tests expected\n' \
  "$(printf '%s\n' "$crates" | wc -l | tr -d ' ')" "$(wc -l <"$WORK/expected.tsv" | tr -d ' ')"
build_rc=0
cargo test --release "${pkgs[@]}" --test it --no-run >"$WORK/build.log" 2>&1 || build_rc=$?
if [ "$build_rc" != 0 ]; then
  tail -20 "$WORK/build.log" >&2
  printf 'perf-gate-release: the release build failed (cargo exit %s)\n' "$build_rc" >&2
  exit 1
fi
if [ "$compile_only" = 1 ]; then
  printf 'perf-gate-release: the release build of the perf gates compiles\n'
  exit 0
fi

# the build itself loads the machine; wait for three idle samples in a
# row, at most 150 of them, about five minutes
IDLE="$WORK/idle.samples"
: >"$IDLE"
settle_idle "$IDLE" 3 150
printf 'before: %s\n' "$(idle_line before "$IDLE")"
idle_sampler_start "$IDLE"
test_rc=0
# the hardware keyboard tests are absent from a release build: their stand-in for CoreSimulator exists in debug builds only, and the debug `cargo test` counts them (the_debug_only_tests_run_in_a_debug_build)
cargo test --release "${pkgs[@]}" --test it perf_gate -- --test-threads=1 >"$WORK/test.log" 2>&1 || test_rc=$?
idle_sampler_stop "$IDLE"
idle_sample after "$IDLE"
printf 'after:  %s\n' "$(idle_line after "$IDLE")"

verdict_rc=0
judge "$WORK/expected.tsv" "$WORK/test.log" "$test_rc" || verdict_rc=$?
idle_rc=0
judge_idle "$IDLE" || idle_rc=$?
if [ "$idle_rc" != 0 ]; then
  exit 2
fi
exit "$verdict_rc"
