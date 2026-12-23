#!/usr/bin/env bash
# The runner's commands on an Android emulator: `runner up`, `runner cycle`,
# a tap through the runner that came back, `runner supervise` while the
# runner's process is ended on the device, `runner down`.
#
# The runner's process is ended with `am force-stop` of the package its
# instrumentation runs in, asked of the one emulator this script booted. The
# supervisor probes the port every 10 s and restarts after three failures, so
# the runner is back within 90 s: 30 to notice, the rest to come up.
#
# Exit 0 judged and passed, 1 judged and failed, 2 could not judge.
set -uo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
source "$ROOT/scripts/lib/e2e-binary.sh"
source "$ROOT/scripts/lib/gate-port.sh"
source "$ROOT/scripts/lib/deadline.sh"
# shellcheck source=../lib/e2e-devices.sh
source "$ROOT/scripts/lib/e2e-devices.sh"
# shellcheck source=../lib/runner-verbs.sh
source "$ROOT/scripts/lib/runner-verbs.sh"
export SMIX_EMULATOR_NO_WINDOW=1

PORT="$SMIX_RUNNER_PORT"
APPID=dev.smix.fixture
RUNNER_PACKAGE=dev.smix.runner.test
APK="$ROOT/test-fixtures/android-app/app/build/outputs/apk/debug/app-debug.apk"

log() { printf '[runner-android] %s\n' "$*" >&2; }
cannot_judge() { printf '[runner-android] CANNOT JUDGE: %s\n' "$*" >&2; exit 2; }
fail() { printf '[runner-android] FAIL: %s\n' "$*" >&2; exit 1; }

WORK="$(mktemp -d)"
serial="" SUPERVISOR="" UP=0 WE_BOOTED=0 INSTALLED=0
or_warn() {
  local what="$1" words
  shift
  words="$("$@" 2>&1)" || printf 'warning: %s:\n%s\n' "$what" "$words" >&2
}
end_supervisor() {
  [ -n "$SUPERVISOR" ] || return 0
  kill -TERM "$SUPERVISOR" 2>/dev/null
  wait "$SUPERVISOR" 2>/dev/null
  SUPERVISOR=""
}
cleanup() {
  end_group_deadlines
  end_supervisor
  [ "$UP" = 0 ] || or_warn "the runner was not stopped" "$SMIX" runner down --device "$serial" --runner-port "$PORT"
  [ "$INSTALLED" = 0 ] || or_warn "$APPID was not taken off $serial" "$SMIX" sim uninstall --device "$serial" --app "$APPID"
  [ "$WE_BOOTED" = 0 ] || or_warn "$E2E_ANDROID was not shut down" "$SMIX" sim shutdown --device "$E2E_ANDROID"
  rm -rf "${WORK:?}"
}
trap cleanup EXIT
trap 'exit 143' TERM INT HUP

command -v adb >/dev/null 2>&1 || cannot_judge "no adb on PATH"
[ -f "$APK" ] || cannot_judge "no fixture apk — run: bash scripts/dev/build-android-fixture.sh"
[ -d "$HOME/.android/avd/$E2E_ANDROID.avd" ] || cannot_judge "the AVD $E2E_ANDROID does not exist on this machine"
# asked of the processes: adb can stop listing an emulator that runs
if pgrep -f "qemu-system.* -avd $E2E_ANDROID( |$)" >/dev/null 2>&1; then
  cannot_judge "$E2E_ANDROID is running on arrival — this boots it itself"
fi
WE_BOOTED=1
in_time "sim boot" "$WORK/boot.out" 900 sim boot --device "$E2E_ANDROID" --wait-ms 600000
serial="$(sed -n 's/^booted: \(emulator-[0-9]*\).*/\1/p' "$WORK/boot.out" | tail -1)"
case "$serial" in
  emulator-*) ;;
  *) fail "sim boot named no emulator: $(cat "$WORK/boot.out")" ;;
esac
e2e_yield_if_held "$serial"
why="$(e2e_android_screen_problem_of "$serial")"
[ -z "$why" ] || cannot_judge "$serial cannot show an app: $why"
packages="$(adb -s "$serial" shell pm list packages 2>&1)" || cannot_judge "$serial did not list its packages: $packages"
grep -q '^package:' <<<"$packages" || cannot_judge "$serial listed no package: $packages"
grep -qx "package:$APPID" <<<"$(tr -d '\r' <<<"$packages")" || INSTALLED=1
in_time "sim install" "$WORK/install.out" 180 sim install --device "$serial" "$APK"

log "runner up, runner cycle and a tap on $serial, port $PORT"
UP=1
said up 300 runner up --device "$serial" --app "$APPID" --runner-port "$PORT" || stopped_early android-family
said cycle 300 runner cycle --device "$serial"
said tap 60 tap id:fixture_submit --device "$serial" --runner-port "$PORT"

# the runner's process, or nothing when it has none; fails when the device did
# not say, which `pidof` alone does not tell from no process
pid_there() {
  local answer
  answer="$(adb -s "$serial" shell "pidof $RUNNER_PACKAGE; echo asked" 2>/dev/null | tr -d '\r')"
  [ "${answer##*$'\n'}" = asked ] || return 1
  [ "$answer" = asked ] || printf '%s' "${answer%%$'\n'*}"
}
quoted() { [ -n "$1" ] && printf '"%s"' "$1" || printf null; }

"$SMIX" runner supervise --device "$serial" >"$WORK/supervise.out" 2>&1 </dev/null &
SUPERVISOR=$!
end=$((SECONDS + 15))
until grep -q attached "$WORK/supervise.out"; do
  [ "$SECONDS" -lt "$end" ] || fail "runner supervise did not attach: $(cat "$WORK/supervise.out")"
  sleep 0.5
done
was="$(pid_there)" || cannot_judge "$serial did not say whether the runner's process is there"
rc=0
adb -s "$serial" shell am force-stop "$RUNNER_PACKAGE" || rc=$?
now="$(pid_there)" || cannot_judge "$serial did not say whether the runner's process is gone"
say ended "$rc" "{\"pidBefore\": $(quoted "$was"), \"pidAfter\": $(quoted "$now")}"

log "the runner's process $was was ended; waiting for the supervisor"
began=$SECONDS
start=""
while [ -z "$start" ] && [ $((SECONDS - began)) -lt 90 ]; do
  sleep 1
  start="$(start_on "$PORT")"
done
took=$((SECONDS - began))
say back 0 "{\"answers\": $([ -n "$start" ] && echo true || echo false), \"startedAtMs\": ${start:-null}, \"afterS\": $took}"
log "/health answered after $took s"
# its own look at the new runner comes at most 10 s later
sleep 11
end_supervisor
say supervisor 0 "{\"cycles\": $(grep -c RunnerCycled "$WORK/supervise.out")}"

said down 120 runner down --device "$serial" --runner-port "$PORT" && UP=0
judged android-family RUNNER-FAMILY-ANDROID-E2E-PASS
