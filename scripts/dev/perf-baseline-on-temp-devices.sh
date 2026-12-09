#!/usr/bin/env bash
# Device timings for `smix tap`, `smix tree` and a five-step flow, taken on
# devices this run makes for itself and deletes when it ends.
#
# The numbers are a baseline to compare a later build against, so they
# are taken on the benchmark machine, under `bench-lock bench`, and no
# device of anybody else's is touched: an iOS simulator from
# `smix sim create --ios`, an AVD from `smix sim create --android` made
# from the newest installed `default` or `google_apis` arm64 image, both registered in
# a machine directory of this run's own. One device is on at a time: iOS
# is measured and shut down before the emulator boots. Each platform gets
# one discarded warm-up pass (it builds the runner), then `perf-actions.sh`
# sets the device up, waits for the CPUs to go idle and measures; CPU idle
# is sampled before, during and after the measured commands, and a sample
# under its floor, or a missing one, means no verdict. The during floor is
# one per platform: an emulator uses far more CPU of its own than a
# simulator, and a floor low enough for it would pass a disturbed iOS round.
#
#   perf-baseline-on-temp-devices.sh [--reps N] [--out FILE] [--samples JSON]
#   perf-baseline-on-temp-devices.sh --selftest
#
# Exit: 0 measured; 1 a command failed or the instrument disagreed;
# 2 cannot judge (no iOS runtime, no image, a fixture that cannot be built,
# not at nice 0, the CPUs not idle around the measurement).
set -uo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source=../lib/idle-gate.sh
source "$ROOT/scripts/lib/idle-gate.sh"

# pick_image: image names on stdin, as sdkmanager lists them or as directories
# under the SDK → the default or google_apis arm64-v8a image with the highest
# API level, named the way `sim create --image` takes it, or nothing
pick_image() {
  python3 -c '
import re, sys
best = None
for line in sys.stdin:
    pkg = line.split("|")[0].strip().replace("/", ";")
    m = re.fullmatch(r"system-images;android-(\d+)(?:\.(\d+))?;(?:default|google_apis);arm64-v8a", pkg)
    if m:
        key = (int(m[1]), int(m[2] or 0))
        if best is None or key > best[0]:
            best = (key, pkg)
if best:
    print(best[1])
'
}

# each is the lowest during sample of an undisturbed round of that platform on the perf runner (83.89 of 86 samples, 43.9 of 13), rounded down, less five
IDLE_FLOOR_DURING_IOS="${IDLE_FLOOR_DURING_IOS:-78}"
IDLE_FLOOR_DURING_ANDROID="${IDLE_FLOOR_DURING_ANDROID:-38}"

# judge_round <ios|android> <file>: judge_idle with that platform's during floor
judge_round() {
  case "$1" in
    ios) IDLE_FLOOR_DURING="$IDLE_FLOOR_DURING_IOS" judge_idle "$2" ;;
    android) IDLE_FLOOR_DURING="$IDLE_FLOOR_DURING_ANDROID" judge_idle "$2" ;;
    *) printf 'judge_round: %s is no platform with a during floor, the round cannot be judged\n' "$1"; return 2 ;;
  esac
}

# save_samples: both measured rounds and what they were taken on, as JSON at $SAMPLES
save_samples() {
  python3 "$ROOT/scripts/dev/perf-device-samples.py" "$WORK" "$SAMPLES" "$SMIX" "$REPS" \
    "$UDID" "$IOS_RUNTIME" "emulator-$port" "$IMAGE" "$IDLE_FLOOR" "$IDLE_FLOOR_DURING_IOS" "$IDLE_FLOOR_DURING_ANDROID"
}

if [ "${1:-}" = "--selftest" ]; then
  # shellcheck source=perf-baseline-on-temp-devices.selftest.sh
  . "$ROOT/scripts/dev/perf-baseline-on-temp-devices.selftest.sh"
  exit $?
fi

REPS=5 SAMPLES="" OUT="$ROOT/target/perf-baseline/device-baseline.md"
while [ $# -gt 0 ]; do
  case "$1" in
    --reps) REPS="$2"; shift 2 ;;
    --samples) SAMPLES="$2"; shift 2 ;;
    --out) OUT="$2"; shift 2 ;;
    *) printf 'perf-baseline: unknown argument %s\n' "$1" >&2; exit 2 ;;
  esac
done

log()  { printf '[perf-baseline] %s\n' "$*" >&2; }
fail() { printf '[perf-baseline] FAIL: %s\n' "$*" >&2; exit 1; }
cannot_judge() { printf '[perf-baseline] CANNOT JUDGE: %s\n' "$*" >&2; exit 2; }

unset SMIX_E2E_PHYSICAL_ANDROID SMIX_E2E_PHYSICAL_IOS
export SMIX_EMULATOR_NO_WINDOW=1
SDK="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
WORK="$(mktemp -d)"
SMIX_MACHINE_DIR="$(mktemp -d)"
export SMIX_MACHINE_DIR
# the runner's state and traces go to a workspace of this run's own, not
# to whatever `.smix/` the checkout happens to have
export SMIX_WORKSPACE="$WORK/workspace"
mkdir -p "$SMIX_WORKSPACE/.smix"
# the baseline is of this tree's release build, whatever the caller exported
export SMIX_BIN="$ROOT/target/release/smix"
SMIX="$SMIX_BIN"
IOS_ALIAS="perf-ios-$$" AND_ALIAS="perf-android-$$" AVD="smix-perf-$$"
UDID="" IOS_ON=0 AVD_MADE=0 AND_ON=0
# the first adb command starts a server that outlives the run; stop it at
# the end unless one was already serving when the run began
ADB_WAS_UP=0
lsof -nP -iTCP:5037 -sTCP:LISTEN >/dev/null 2>&1 && ADB_WAS_UP=1

cleanup() {
  if [ "$IOS_ON" = 1 ]; then
    "$SMIX" sim shutdown --device "$UDID" >"$WORK/down.log" 2>&1 || log "warning: $UDID was not shut down: $(tail -2 "$WORK/down.log")"
  fi
  if [ -n "$UDID" ]; then
    "$SMIX" sim delete --device "$UDID" >"$WORK/del.log" 2>&1 || log "warning: $UDID was not deleted: $(tail -2 "$WORK/del.log")"
  fi
  if [ "$AND_ON" = 1 ]; then
    "$SMIX" sim shutdown --device "$AND_ALIAS" >"$WORK/down.log" 2>&1 || log "warning: $AND_ALIAS was not shut down: $(tail -2 "$WORK/down.log")"
  fi
  if [ "$AVD_MADE" = 1 ]; then
    "$SMIX" sim delete --device "$AVD" >"$WORK/del.log" 2>&1 || log "warning: AVD $AVD was not deleted: $(tail -2 "$WORK/del.log")"
  fi
  if [ "$ADB_WAS_UP" = 0 ] && [ -x "$SDK/platform-tools/adb" ]; then
    "$SDK/platform-tools/adb" kill-server >/dev/null 2>&1 || log "warning: the adb server this run started was not stopped"
  fi
  rm -rf "${WORK:?}" "${SMIX_MACHINE_DIR:?}"
}
trap cleanup EXIT

nice_now="$(ps -o nice= -p $$ | tr -d ' ')"
[ "$nice_now" = 0 ] || cannot_judge "running at nice $nice_now, not 0 — timings would not compare"

# everything this needs, checked before anything is made; every missing
# piece is named at once, so one run says all a machine lacks
missing=()
if ! xcrun --find simctl >/dev/null 2>&1; then
  missing+=("simctl: the active developer directory is $(xcode-select -p 2>/dev/null || echo none); Xcode apps here: $(ls -d /Applications/Xcode*.app 2>/dev/null | tr '\n' ' ' || true)")
elif ! xcrun simctl list runtimes -j | python3 -c '
import json, sys
sys.exit(0 if any(r.get("isAvailable") and r.get("platform") == "iOS" for r in json.load(sys.stdin)["runtimes"]) else 1)'; then
  missing+=("an available iOS simulator runtime (xcrun simctl list runtimes)")
fi
xcrun --sdk iphonesimulator --show-sdk-path >/dev/null 2>&1 \
  || missing+=("the iphonesimulator SDK the iOS fixture builds against")
# the images are read from the SDK's own directories: sdkmanager's listing
# changed its format once already (`;` became `/`)
IMAGE="$(cd "$SDK" 2>/dev/null && ls -d system-images/*/*/* 2>/dev/null | pick_image)"
[ -n "$IMAGE" ] || missing+=("a system-images/android-*/{default,google_apis}/arm64-v8a image in $SDK")
ls "$SDK"/cmdline-tools/*/bin/avdmanager >/dev/null 2>&1 \
  || missing+=("avdmanager under $SDK/cmdline-tools, which sim create --android uses")
[ -x "$SDK/emulator/emulator" ] || missing+=("the Android emulator at $SDK/emulator/emulator")
[ -x "$SDK/platform-tools/adb" ] || missing+=("adb at $SDK/platform-tools/adb")
/usr/libexec/java_home >/dev/null 2>&1 || [ -n "${JAVA_HOME:-}" ] \
  || missing+=("a JDK (java_home finds none, JAVA_HOME unset): the Android fixture and runner build with gradle")
if [ "${#missing[@]}" -gt 0 ]; then
  printf '[perf-baseline] this machine lacks:\n' >&2
  printf '[perf-baseline]   - %s\n' "${missing[@]}" >&2
  cannot_judge "${#missing[@]} prerequisite(s) missing on $(hostname -s); nothing was made"
fi

log "release build of smix"
cargo build --release -p smix-cli >"$WORK/build.log" 2>&1 || { tail -20 "$WORK/build.log" >&2; fail "cargo build --release -p smix-cli"; }
# shellcheck source=../lib/e2e-binary.sh
source "$ROOT/scripts/lib/e2e-binary.sh"
source "$ROOT/scripts/lib/read-back.sh"
log "fixtures"
bash "$ROOT/scripts/dev/build-fixture-app.sh" >"$WORK/fx-ios.log" 2>&1 \
  || cannot_judge "the iOS fixture does not build here: $(tail -3 "$WORK/fx-ios.log" | tr '\n' ' ')"
bash "$ROOT/scripts/dev/build-android-fixture.sh" >"$WORK/fx-and.log" 2>&1 \
  || cannot_judge "the Android fixture does not build here: $(tail -3 "$WORK/fx-and.log" | tr '\n' ' ')"

IDLES=""
# why <log>: a failed pass's verdict lines, which come before its timing table, then its end
why() { grep -A6 -E 'FAIL|RED|CANNOT|error' "$1" | head -30 >&2; tail -5 "$1" >&2; }
# measure_platform <ios|android> <alias>: warm up, measure, judge the idle samples of the measured pass
measure_platform() {
  local plat="$1" alias="$2" rc=0 irc=0
  export SMIX_PERF_IOS="$IOS_ALIAS" SMIX_PERF_ANDROID="$AND_ALIAS"
  log "$plat: warm-up pass (discarded)"
  bash "$ROOT/scripts/dev/perf-actions.sh" --platform "$plat" --reps 1 >"$WORK/$plat-warm.log" 2>&1 || rc=$?
  [ "$rc" = 0 ] || { why "$WORK/$plat-warm.log"; log "$plat warm-up exited $rc"; return "$rc"; }
  bash "$ROOT/scripts/dev/perf-actions.sh" --platform "$plat" --reps "$REPS" --out "$WORK/$plat.md" \
    --samples "$WORK/$plat.jsonl" --idle "$WORK/$plat.idle" >"$WORK/$plat.log" 2>&1 || rc=$?
  if [ "$rc" != 0 ]; then
    why "$WORK/$plat.log"
    # a round that failed under load says so only here: the verdict below is never reached
    [ ! -f "$WORK/$plat.idle" ] || cat "$WORK/$plat.idle" >&2
    log "$plat measurement exited $rc"
    return "$rc"
  fi
  judge_round "$plat" "$WORK/$plat.idle" >"$WORK/$plat.verdict" || irc=$?
  cat "$WORK/$plat.verdict" >&2
  IDLES="$IDLES- $plat: $(cat "$WORK/$plat.verdict")"$'\n'
  return "$irc"
}

log "iOS: a simulator of this run's own"
"$SMIX" sim create --ios --profile "iPhone 16" --name "smix-perf-$$" >"$WORK/create.log" 2>"$WORK/create.err" \
  || cannot_judge "sim create --ios: $(tail -3 "$WORK/create.err" | tr '\n' ' ')"
UDID="$(tail -1 "$WORK/create.log")"
[ -n "$UDID" ] || fail "sim create --ios printed no UDID"
source "$ROOT/scripts/lib/e2e-devices.sh"
# Read the runtime of the device actually created; other installed runtimes
# need not be the one simctl selected for this device type.
IOS_RUNTIME="$(simulator_runtime "$UDID")" || cannot_judge "could not read the runtime of $UDID"
"$SMIX" sim register "$IOS_ALIAS" --device "$UDID" >"$WORK/reg.log" 2>&1 || fail "sim register $IOS_ALIAS: $(tail -2 "$WORK/reg.log")"
IOS_ON=1
"$SMIX" sim boot --device "$IOS_ALIAS" >"$WORK/boot.log" 2>&1 || fail "sim boot --device $IOS_ALIAS: $(tail -3 "$WORK/boot.log")"
ios_rc=0
measure_platform ios "$IOS_ALIAS" || ios_rc=$?
"$SMIX" sim shutdown --device "$UDID" >"$WORK/down.log" 2>&1 || fail "sim shutdown --device $UDID: $(tail -2 "$WORK/down.log")"
IOS_ON=0
[ "$ios_rc" = 0 ] || exit "$ios_rc"

log "Android: an AVD of this run's own from $IMAGE"
"$SMIX" sim create --android --image "$IMAGE" --profile pixel_8 --name "$AVD" >"$WORK/avd.log" 2>&1 \
  || cannot_judge "sim create --android: $(tail -3 "$WORK/avd.log" | tr '\n' ' ')"
AVD_MADE=1
port=""
for p in $(seq 5600 2 5680); do
  if ! "$SDK/platform-tools/adb" devices | grep -q "^emulator-$p[[:space:]]" && ! nc -z 127.0.0.1 "$p" 2>/dev/null; then
    port="$p"; break
  fi
done
[ -n "$port" ] || cannot_judge "no free emulator port between 5600 and 5680"
"$SMIX" sim register "$AND_ALIAS" --device "emulator-$port" --kind emulator --avd "$AVD" >"$WORK/reg.log" 2>&1 \
  || fail "sim register $AND_ALIAS: $(tail -2 "$WORK/reg.log")"
AND_ON=1
"$SMIX" sim boot --device "$AND_ALIAS" >"$WORK/boot.log" 2>&1 || fail "sim boot --device $AND_ALIAS: $(tail -3 "$WORK/boot.log")"
# the wait for an idle machine sits between the launch and the first measured tap, and may outlast the screen timeout
read_back "$WORK/awake.json" sim stay-awake --device "$AND_ALIAS" on \
  || fail "sim stay-awake --device $AND_ALIAS failed or was not read back: $(cat "$WORK/awake.json" "$WORK/awake.json.err")"
and_rc=0
measure_platform android "$AND_ALIAS" || and_rc=$?
"$SMIX" sim shutdown --device "$AND_ALIAS" >"$WORK/down.log" 2>&1 || fail "sim shutdown --device $AND_ALIAS: $(tail -2 "$WORK/down.log")"
AND_ON=0
[ "$and_rc" = 0 ] || exit "$and_rc"

mkdir -p "$(dirname "$OUT")"
{
  printf '# device baseline — %s\n\n' "$(date '+%Y-%m-%d %H:%M %Z')"
  printf -- '- machine: %s, %s, macOS %s\n' "$(hostname -s)" "$(sysctl -n machdep.cpu.brand_string)" "$(sw_vers -productVersion)"
  printf -- '- devices: iOS simulator `iPhone 16` (%s), AVD `pixel_8` from `%s`, both made for this run and deleted\n' \
    "$IOS_RUNTIME" "$IMAGE"
  printf -- '- %s runs each, medians\n%s\n' "$REPS" "$IDLES"
  printf '## iOS\n\n'; sed '1,2d' "$WORK/ios.md"
  printf '\n## Android\n\n'; sed '1,2d' "$WORK/android.md"
} >"$OUT"
log "wrote $OUT"


if [ -n "$SAMPLES" ]; then
  save_samples || fail "could not save device samples"
fi
