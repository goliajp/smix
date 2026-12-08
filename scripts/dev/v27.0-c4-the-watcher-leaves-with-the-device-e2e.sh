#!/usr/bin/env bash
# The watch that keeps a device declared ends when smix shuts the device
# down, not up to 30 seconds later.
#
# A machine that names SMIX_BOOT_LOCK and SMIX_DEVICE_HOLD gets, for every
# boot, a watch under the hold command that asks `smix sim list` every 30
# seconds whether the device still runs. Nothing remembered which process
# it was, so after `sim shutdown` it lived on until its next ask, and that
# ask wrote the device registry back into a machine directory a test had
# just removed (2026-12-04, 2 of 2 runs).
#
# On E2E_IOS, off at the start, in a machine directory of this run's own:
# boot, one `smix run` step, `runner down`, `sim shutdown`; then the
# watch's process group recorded under keepers/<udid> has no process
# within 2 s of the directory being removed, and 35 s later the directory
# has not come back. Exit 0 judged and passed, 1 judged and failed, 2
# could not judge (this machine names no hold, or the simulator is busy).
set -uo pipefail

unset SMIX_E2E_PHYSICAL_ANDROID SMIX_E2E_PHYSICAL_IOS

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
source "$ROOT/scripts/lib/e2e-binary.sh"
# shellcheck source=../lib/e2e-devices.sh
source "$ROOT/scripts/lib/e2e-devices.sh"
. "$ROOT/scripts/lib/gate-port.sh"

log()  { printf '[c4-watcher] %s\n' "$*" >&2; }
fail() { printf '[c4-watcher] FAIL: %s\n' "$*" >&2; exit 1; }
cannot_judge() { printf '[c4-watcher] CANNOT JUDGE: %s\n' "$*" >&2; exit 2; }

[ -n "${SMIX_DEVICE_HOLD:-}" ] || cannot_judge "SMIX_DEVICE_HOLD is not set, so no watch is started"
[ -n "${SMIX_BOOT_LOCK:-}" ] || cannot_judge "SMIX_BOOT_LOCK is not set, and only a boot under it starts the watch"
command -v xcrun >/dev/null 2>&1 || cannot_judge "no xcrun"

WORK="$(mktemp -d)"
SMIX_MACHINE_DIR="$(mktemp -d)"
export SMIX_MACHINE_DIR
UDID="" WE_BOOTED=0
cleanup() {
  if [ "$WE_BOOTED" = 1 ] && [ "$(simulator_state "$UDID")" = Booted ]; then
    if ! said="$("$SMIX" sim shutdown --device "$UDID" 2>&1)"; then
      printf 'warning: %s was not shut down:\n%s\n' "$UDID" "$said" >&2
    fi
  fi
  rm -rf "${WORK:?}" "${SMIX_MACHINE_DIR:?}"
}
trap cleanup EXIT

# processes in group $1, from the whole table
group_members() {
  ps -A -o pid=,pgid= | awk -v g="$1" '$2 == g { print $1 }'
}

UDID="$("$SMIX" sim resolve --device "$E2E_IOS" 2>/dev/null | tail -1)"
[ -n "$UDID" ] || cannot_judge "E2E_IOS ($E2E_IOS) does not resolve"
state="$(simulator_state "$UDID")"
[ "$state" = Shutdown ] || cannot_judge "$UDID is $state; this run boots it itself"

log "1. boot $UDID under the machine's lock"
WE_BOOTED=1
"$SMIX" sim boot --device "$UDID" >"$WORK/boot.log" 2>&1 || fail "boot: $(tail -3 "$WORK/boot.log")"
KEEPER="$SMIX_MACHINE_DIR/keepers/$UDID"
[ -f "$KEEPER" ] || fail "the boot recorded no watch at $KEEPER (one for this device may already run: $(ps -A -o pid=,command= | grep -F "smix keeps" | grep -v grep))"
PGID="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["pgid"])' "$KEEPER")" \
  || fail "the watch record is not readable: $(cat "$KEEPER")"
[ -n "$(group_members "$PGID")" ] || fail "the recorded watch group $PGID has no process right after the boot"
log "  watch group $PGID: $(group_members "$PGID" | tr '\n' ' ')"

log "2. runner up, one smix run step, then runner down"
"$SMIX" runner up --device "$UDID" --app com.apple.Preferences --runner-port "$SMIX_RUNNER_PORT" >"$WORK/up.log" 2>&1 \
  || fail "runner up: $(tail -3 "$WORK/up.log")"
printf 'appId: com.apple.Preferences\n---\n- launchApp\n' >"$WORK/flow.yaml"
"$SMIX_RUN" --device "$UDID" --runner-port "$SMIX_RUNNER_PORT" "$WORK/flow.yaml" >"$WORK/run.log" 2>&1 \
  || fail "the one-step flow failed: $(tail -5 "$WORK/run.log")"
"$SMIX" runner down --runner-port "$SMIX_RUNNER_PORT" >"$WORK/down.log" 2>&1 \
  || fail "runner down: $(tail -3 "$WORK/down.log")"

log "3. sim shutdown, then remove the machine directory"
"$SMIX" sim shutdown --device "$UDID" >"$WORK/shutdown.log" 2>&1 || fail "shutdown: $(tail -3 "$WORK/shutdown.log")"
WE_BOOTED=0
rm -rf "${SMIX_MACHINE_DIR:?}"
end=$((SECONDS + 2))
while [ -n "$(group_members "$PGID")" ] && [ "$SECONDS" -lt "$end" ]; do sleep 0.1; done
left="$(group_members "$PGID")"
[ -z "$left" ] || fail "2 s after the shutdown the watch group $PGID still has: $left"
log "  the watch group is empty"
sleep 35
[ ! -e "$SMIX_MACHINE_DIR" ] || fail "the machine directory came back: $(find "$SMIX_MACHINE_DIR" | head -5)"
log "  35 s later the machine directory is still gone"

log "V27.0-C4-THE-WATCHER-LEAVES-WITH-THE-DEVICE-PASS"
