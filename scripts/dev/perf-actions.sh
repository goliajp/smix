#!/usr/bin/env bash
# How long the commands an agent runs most take, end to end, on a device:
# `smix tap`, `smix tree --json` and a five-step flow, on an Android
# emulator and an iOS simulator, each repeated and reported by median.
#
# With a binary that reports `SMIX_TIMING`, each command's time is split by
# span (device resolution, ledger reads, host tools, runner requests, step
# phases), and the script checks its own instrument: the wall time it
# measured outside the process and the total the process reported must
# agree within 15% (40 ms for a short command), or the run is red — a span list that misses the
# process start or exit would otherwise read as a fast command.
#
#   perf-actions.sh [--reps N] [--platform ios|android|both] [--out FILE] [--samples JSONL]
#                   [--idle FILE]
#
# `--idle FILE` (one platform at a time) writes how idle the CPUs were
# around the measured commands, for `judge_idle` to read: the device is
# set up first, then the script waits for the machine to go idle, samples
# while the commands run and once after. It judges nothing itself.
#
# SMIX_BIN picks the binary (a release build, for numbers worth keeping).
# Exit: 0 measured, 1 the instrument disagreed or a command failed,
# 2 could not judge (no fixture, no device).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
source "$ROOT/scripts/lib/e2e-binary.sh"
source "$ROOT/scripts/lib/gate-port.sh"
source "$ROOT/scripts/lib/deadline.sh"
source "$ROOT/scripts/lib/e2e-devices.sh"
source "$ROOT/scripts/lib/judged-run.sh"
source "$ROOT/scripts/lib/idle-gate.sh"

REPS=5 PLATFORM=both OUT="" SAMPLES="" IDLE=""
while [ $# -gt 0 ]; do
  case "$1" in
    --reps) REPS="$2"; shift 2 ;;
    --platform) PLATFORM="$2"; shift 2 ;;
    --samples) SAMPLES="$2"; shift 2 ;;
    --idle) IDLE="$2"; shift 2 ;;
    --out|--baseline) OUT="$2"; shift 2 ;;
    *) printf 'perf-actions: unknown argument %s\n' "$1" >&2; exit 2 ;;
  esac
done
if [ -n "$IDLE" ]; then
  [ "$PLATFORM" != both ] || { printf 'perf-actions: --idle takes one platform, not both\n' >&2; exit 2; }
  : >"$IDLE"
fi

AND_ALIAS="${SMIX_PERF_ANDROID:-$E2E_ANDROID}"
IOS_ALIAS="${SMIX_PERF_IOS:-$E2E_IOS}"
AND_APPID="dev.smix.fixture"
IOS_APPID="jp.golia.smix.fixture"
APK="$ROOT/test-fixtures/android-app/app/build/outputs/apk/debug/app-debug.apk"
APP="$ROOT/test-fixtures/demo-app/build/SmixFixture.app"
WORK="$(mktemp -d)"
AND_PORT="" IOS_PORT=""
gate_free_port AND_PORT
gate_free_port IOS_PORT

log()  { printf '[perf-actions] %s\n' "$*" >&2; }
fail() { printf '[perf-actions] FAIL: %s\n' "$*" >&2; exit 1; }
cannot_judge() { printf '[perf-actions] CANNOT JUDGE: %s\n' "$*" >&2; exit 2; }

SERIAL="" UDID="" AND_UPPED=0 IOS_UPPED=0 AND_BOOTED=0 IOS_BOOTED=0
cleanup() {
  if [ "$AND_UPPED" = 1 ]; then
    "$SMIX" runner down --platform android --device "$SERIAL" --runner-port "$AND_PORT" >/dev/null 2>&1 || true
  fi
  if [ "$IOS_UPPED" = 1 ]; then
    "$SMIX" runner down --device "$UDID" --runner-port "$IOS_PORT" >/dev/null 2>&1 || true
  fi
  if [ "$AND_BOOTED" = 1 ]; then "$SMIX" sim shutdown --device "$AND_ALIAS" >/dev/null 2>&1 || true; fi
  if [ "$IOS_BOOTED" = 1 ]; then "$SMIX" sim shutdown --device "$UDID" >/dev/null 2>&1 || true; fi
  rm -rf "${WORK:?}"
}
trap cleanup EXIT

[ -f "$APK" ] || cannot_judge "no fixture apk — run: bash scripts/dev/build-android-fixture.sh"
[ -d "$APP" ] || cannot_judge "no iOS fixture — run: bash scripts/dev/build-fixture-app.sh"

# captured first: `| grep -q` stops reading at the first match, smix dies
# of SIGPIPE, and under pipefail the binary reads as one with no timing
probe="$(SMIX_TIMING=1 "$SMIX" sim resolve --device "$AND_ALIAS" 2>&1 >/dev/null || true)"
if printf '%s\n' "$probe" | grep -q '^timing: total'; then
  TIMED=1
else
  TIMED=0
  log "$SMIX does not report SMIX_TIMING; measuring wall time only"
fi

# timed_with_deadline <secs> <out> <cmd...>: run cmd under a deadline and write
# "start end" (epoch seconds) to <out>, both read by the process that forks
# and reaps it; reading them from two other processes put their start-up in
# the wall time, about 20 ms, and that is the whole budget of a short command
timed_with_deadline() {
  perl -MTime::HiRes=time -e '
    my ($secs, $out) = splice(@ARGV, 0, 2);
    my $t0 = time;
    my $pid = fork() // die "fork: $!\n";
    if (!$pid) { exec @ARGV or die "cannot run $ARGV[0]: $!\n"; }
    local $SIG{ALRM} = sub { kill "ALRM", $pid };
    alarm $secs;
    waitpid($pid, 0);
    my $st = $?;
    alarm 0;
    my $t1 = time;
    open(my $f, ">", $out) or die "$out: $!\n";
    printf $f "%.6f %.6f\n", $t0, $t1;
    close $f;
    exit(($st & 127) ? 128 + ($st & 127) : $st >> 8);
  ' "$@"
}

# $1 label $2.. command; appends one JSON line per run to $WORK/runs.jsonl
measure() {
  local label="$1"; shift
  local i err start end rc
  for i in $(seq 1 "$REPS"); do
    err="$WORK/err.$label.$i"
    rc=0
    SMIX_TIMING=1 timed_with_deadline 120 "$err.wall" "$@" >/dev/null 2>"$err" || rc=$?
    read -r start end <"$err.wall"
    [ "$rc" = 0 ] || fail "$label run $i exited $rc: $(tail -3 "$err" | tr '\n' ' ')"
    python3 - "$label" "$start" "$end" "$err" "$i" >> "$WORK/runs.jsonl" <<'PY'
import json, re, sys
label, start, end, err = sys.argv[1], float(sys.argv[2]), float(sys.argv[3]), sys.argv[4]
spans, total, untracked = {}, None, None
for line in open(err, encoding="utf-8", errors="replace"):
    m = re.match(r"timing: total (\d+) ms, untracked (\d+) ms", line)
    if m:
        total, untracked = int(m[1]), int(m[2])
        continue
    m = re.match(r"timing:\s+\d+ ms\s+(\d+) ms  (.*)", line)
    if m:
        # numbers in a span name (pids, ports) would split one kind of
        # span into many rows
        name = re.sub(r"\b\d+\b", "N", m[2].strip())
        spans[name] = spans.get(name, 0) + int(m[1])
print(json.dumps({"label": label, "iteration": int(sys.argv[5]), "wall": round((end - start) * 1000),
                  "total": total, "untracked": untracked, "spans": spans}))
PY
  done
}

# said <name>: the last lines a setup command wrote, for the failure message
said() { tail -8 "$WORK/$1.log" | tr '\n' ' '; }

up_android() {
  # resolving an emulator alias fails while the AVD is not running
  if ! SERIAL="$("$SMIX" sim resolve --device "$AND_ALIAS" 2>/dev/null | tail -1)" || [ -z "$SERIAL" ]; then
    AND_BOOTED=1
    with_deadline 300 "$SMIX" sim boot --device "$AND_ALIAS" >"$WORK/and-boot.log" 2>&1 || cannot_judge "sim boot --device $AND_ALIAS: $(said and-boot)"
    SERIAL="$("$SMIX" sim resolve --device "$AND_ALIAS" 2>/dev/null | tail -1)"
  fi
  case "$SERIAL" in emulator-*) : ;; *) cannot_judge "$AND_ALIAS is '$SERIAL', not an emulator" ;; esac
  with_deadline 180 "$SMIX" sim install --device "$AND_ALIAS" "$APK" >"$WORK/and-install.log" 2>&1 || fail "android sim install: $(said and-install)"
  with_deadline 300 "$SMIX" runner up --device "$AND_ALIAS" --platform android --runner-port "$AND_PORT" >"$WORK/and-up.log" 2>&1 \
    || fail "android runner up: $(said and-up)"
  AND_UPPED=1
}

up_ios() {
  UDID="$("$SMIX" sim resolve --device "$IOS_ALIAS" 2>/dev/null | tail -1)" || cannot_judge "no simulator registered as $IOS_ALIAS"
  if [ "$(simulator_state "$UDID")" != Booted ]; then
    IOS_BOOTED=1
    with_deadline 300 "$SMIX" sim boot --device "$IOS_ALIAS" >"$WORK/ios-boot.log" 2>&1 || cannot_judge "sim boot --device $IOS_ALIAS: $(said ios-boot)"
  fi
  with_deadline 180 "$SMIX" sim install --device "$UDID" "$APP" >"$WORK/ios-install.log" 2>&1 || fail "ios sim install: $(said ios-install)"
  with_deadline 600 "$SMIX" runner up --device "$UDID" --app "$IOS_APPID" --runner-port "$IOS_PORT" >"$WORK/ios-up.log" 2>&1 \
    || fail "ios runner up: $(said ios-up)"
  IOS_UPPED=1
}

# $1 platform tag $2 device $3 port $4 app id $5 submit id $6 input id
run_platform() {
  local tag="$1" dev="$2" port="$3" app="$4" submit="$5" input="$6" plat
  plat=ios; [ "$tag" = android ] && plat=android
  printf 'appId: %s\n---\n- launchApp\n- assertVisible:\n    id: %s\n' "$app" "$submit" > "$WORK/$tag-launch.yaml"
  SMIX_RUNNER_PORT="$port" with_deadline 180 "$SMIX_RUN" --device "$dev" "$WORK/$tag-launch.yaml" >/dev/null 2>&1 \
    || fail "$tag launch flow"
  printf 'appId: %s\n---\n- assertVisible:\n    id: %s\n- tapOn:\n    id: %s\n- assertVisible:\n    id: %s\n- tapOn:\n    id: %s\n- assertVisible:\n    id: %s\n' \
    "$app" "$submit" "$submit" "$input" "$submit" "$submit" > "$WORK/$tag-five.yaml"
  if [ -n "$IDLE" ]; then
    settle_idle "$IDLE" 3 150
    log "$tag before: $(idle_line before "$IDLE")"
    idle_sampler_start "$IDLE"
  fi
  measure "$tag.tap" "$SMIX" tap --device "$dev" --runner-port "$port" --platform "$plat" "id:$submit"
  measure "$tag.tree" "$SMIX" tree --device "$dev" --runner-port "$port" --platform "$plat" --json
  # raw run: the binary itself is what is timed, and a wrapper would sit inside the wall time; measure fails on any non-zero exit
  measure "$tag.flow5" env SMIX_RUNNER_PORT="$port" "$SMIX" run --device "$dev" "$WORK/$tag-five.yaml"
  if [ -n "$IDLE" ]; then
    idle_sampler_stop "$IDLE"
    idle_sample after "$IDLE"
    log "$tag after:  $(idle_line after "$IDLE")"
  fi
}

case "$PLATFORM" in both|android) up_android; run_platform android "$SERIAL" "$AND_PORT" "$AND_APPID" fixture_submit fixture_input ;; esac
case "$PLATFORM" in both|ios) up_ios; run_platform ios "$UDID" "$IOS_PORT" "$IOS_APPID" fixture-submit fixture-input ;; esac

python3 - "$WORK/runs.jsonl" "$TIMED" "$SMIX" "$REPS" "${OUT:-}" <<'PY'
import json, statistics, subprocess, sys, datetime, os
path, timed, binary, reps, out = sys.argv[1], sys.argv[2] == "1", sys.argv[3], sys.argv[4], sys.argv[5]
runs = [json.loads(l) for l in open(path)]
labels = list(dict.fromkeys(r["label"] for r in runs))
med = lambda xs: round(statistics.median(xs)) if xs else None
version = subprocess.run([binary, "--version"], capture_output=True, text=True).stdout.strip()
load = os.getloadavg()[0]
lines = [f"# perf-actions — {datetime.datetime.now():%Y-%m-%d %H:%M}",
         "", f"binary: `{version}` ({binary}); {reps} runs each, medians; load1 at the end {load:.1f}", "",
         "| command | wall ms | total ms | untracked ms |", "|---|---:|---:|---:|"]
red = []
for lab in labels:
    rs = [r for r in runs if r["label"] == lab]
    wall = med([r["wall"] for r in rs])
    total = med([r["total"] for r in rs if r["total"] is not None])
    untracked = med([r["untracked"] for r in rs if r["untracked"] is not None])
    lines.append(f"| {lab} | {wall} | {total if total is not None else '—'} | {untracked if untracked is not None else '—'} |")
    if timed:
        if total is None:
            red.append(f"{lab}: no `timing: total` line")
        # loading the binary and starting the runtime come before the
        # first span can start, about 20-25 ms on a Mac: a fixed part
        elif abs(wall - total) > max(0.15 * wall, 40):
            red.append(f"{lab}: wall {wall} ms vs reported total {total} ms")
if timed:
    for lab in labels:
        rs = [r for r in runs if r["label"] == lab]
        names = sorted({n for r in rs for n in r["spans"]})
        rows = sorted(((med([r["spans"].get(n, 0) for r in rs]), n) for n in names), reverse=True)
        lines += ["", f"## {lab}", "", "| span | median ms |", "|---|---:|"]
        lines += [f"| `{n}` | {m} |" for m, n in rows if m]
text = "\n".join(lines) + "\n"
sys.stdout.write(text)
if out:
    open(out, "w").write(text)
if red:
    sys.stderr.write("[perf-actions] FAIL: the instrument disagrees with the wall clock:\n  " + "\n  ".join(red) + "\n")
    sys.exit(1)
PY


if [ -n "$SAMPLES" ]; then
  cp "$WORK/runs.jsonl" "$SAMPLES"
fi
