#!/usr/bin/env bash
# Android `/probe/tree` says why it has no tree, and `smix tree --reader
# probe` carries the reason.
#
# The route used to answer 200 with an empty list for every reason it had
# no tree — no app named, an app without a probe, a probe that failed — so
# a host could not tell an empty screen from a tree it never got. This
# brings a runner up on one of smix's own emulators with the fixture app
# installed and asks the route three times: about the fixture (200 and
# roots that are there, the half that shows the route was read at all),
# about Settings (404 naming the missing probe), and through `smix tree
# --reader probe` with Settings in front (non-zero, the reason on stderr).
#
# Only E2E_ANDROID is driven, on a port asked of the OS, in an isolated
# machine directory. Exit 0 judged and passed, 1 judged and failed, 2 could
# not judge.
set -uo pipefail

# a suite is a place nobody names a phone
unset SMIX_E2E_PHYSICAL_ANDROID SMIX_E2E_PHYSICAL_IOS

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
source "$ROOT/scripts/lib/e2e-binary.sh"
source "$ROOT/scripts/lib/gate-port.sh"
source "$ROOT/scripts/lib/deadline.sh"
# shellcheck source=../lib/e2e-devices.sh
source "$ROOT/scripts/lib/e2e-devices.sh"

AND_ALIAS="${SMIX_C2B_ANDROID:-$E2E_ANDROID}"
APPID="dev.smix.fixture"
OTHER="com.android.settings"
APK="$ROOT/test-fixtures/android-app/app/build/outputs/apk/debug/app-debug.apk"
gate_free_port PORT

log()  { printf '[c2b-probe-tree] %s\n' "$*" >&2; }
step() { log "--- $*"; }
fail() { printf '[c2b-probe-tree] FAIL: %s\n' "$*" >&2; exit 1; }
cannot_judge() { printf '[c2b-probe-tree] CANNOT JUDGE: %s\n' "$*" >&2; exit 2; }

WORK="$(mktemp -d)"
REAL_MACHINE="${SMIX_MACHINE_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/smix}"
WE_BOOTED=0 UPPED=0 SERIAL=""
cleanup() {
  if [ "$UPPED" = 1 ]; then
    if ! said="$("$SMIX" runner down --platform android --device "$SERIAL" 2>&1)"; then
      printf 'warning: the Android runner was not stopped:\n%s\n' "$said" >&2
    fi
  fi
  if [ "$WE_BOOTED" = 1 ]; then
    if ! said="$("$SMIX" sim shutdown --device "$AND_ALIAS" 2>&1)"; then
      printf 'warning: %s was not shut down:\n%s\n' "$AND_ALIAS" "$said" >&2
    fi
  fi
  rm -rf "${WORK:?}"
}
trap cleanup EXIT

# `/probe/tree?app=$1`: the status on stdout, the body in $WORK/body
probe_tree() {
  curl -s -m 15 -o "$WORK/body" -w '%{http_code}' "http://127.0.0.1:$PORT/probe/tree?app=$1"
}

step "$AND_ALIAS, the fixture app and a runner on port $PORT, in an isolated machine directory"
command -v adb >/dev/null 2>&1 || cannot_judge "no adb on PATH"
[ -d "$HOME/.android/avd/$AND_ALIAS.avd" ] || cannot_judge "the AVD $AND_ALIAS does not exist on this machine"
[ -f "$APK" ] || cannot_judge "no fixture apk — run: bash scripts/dev/build-android-fixture.sh"
python3 "$ROOT/scripts/dev/fixture-apk-stamp.py" --check >&2 \
  || cannot_judge "the fixture apk on disk is not the one this tree builds"
if pgrep -f "qemu-system.* -avd $AND_ALIAS( |$)" >/dev/null 2>&1; then
  cannot_judge "$AND_ALIAS is already running — this boots it from nothing"
fi
# the registrations come along as a copy: which port the AVD is registered
# on is how smix boots it
export SMIX_MACHINE_DIR="$WORK/machine"
mkdir -p "$SMIX_MACHINE_DIR"
cp -R "$REAL_MACHINE/devices" "$SMIX_MACHINE_DIR/devices" \
  || cannot_judge "could not copy the registrations from $REAL_MACHINE/devices"
# it was not running on arrival, so whatever this boot starts is ours to stop
WE_BOOTED=1
out="$(with_deadline 900 "$SMIX" sim boot --device "$AND_ALIAS" --wait-ms 600000 2>"$WORK/boot.err")"
rc=$?
[ "$rc" = "$DEADLINE_STATUS" ] && cannot_judge "sim boot --device $AND_ALIAS did not return in 900 s"
[ "$rc" = 0 ] || fail "sim boot --device $AND_ALIAS failed (exit $rc):
$out
$(cat "$WORK/boot.err")"
SERIAL="$(printf '%s\n' "$out" | sed -n 's/^booted: \(emulator-[0-9]*\).*/\1/p' | tail -1)"
case "$SERIAL" in
  emulator-*) ;;
  *) fail "sim boot printed no \`booted: emulator-…\` line:
$out" ;;
esac
out="$(adb -s "$SERIAL" install -r -g "$APK" 2>&1)" || cannot_judge "could not install the fixture on $SERIAL:
$out"
out="$(with_deadline 300 "$SMIX" runner up --device "$AND_ALIAS" --platform android --runner-port "$PORT" 2>&1)"
rc=$?
[ "$rc" = 0 ] || fail "runner up on $SERIAL failed (exit $rc):
$out"
UPPED=1

step "the fixture's probe answers 200 with roots"
out="$(with_deadline 120 "$SMIX" sim launch --device "$SERIAL" --app "$APPID" 2>&1)"
rc=$?
[ "$rc" = 0 ] || fail "sim launch --app $APPID exited $rc:
$out"
# the activity is resumed before Compose has composed: wait for a tree
# with something in it rather than guess at how long that takes
roots=0
for _ in $(seq 1 40); do
  code="$(probe_tree "$APPID")" || cannot_judge "curl could not reach /probe/tree on $PORT"
  if [ "$code" = 200 ]; then
    roots="$(python3 -c 'import json,sys; print(len(json.load(open(sys.argv[1]))["roots"]))' "$WORK/body")" \
      || fail "/probe/tree answered 200 with a body that is not a tree:
$(cat "$WORK/body")"
    [ "$roots" -gt 0 ] && break
  fi
  sleep 0.5
done
[ "$code" = 200 ] || fail "/probe/tree?app=$APPID answered $code:
$(cat "$WORK/body")"
[ "$roots" -gt 0 ] || fail "/probe/tree?app=$APPID answered 200 with no roots after 20 s"
log "the fixture's tree: 200, $roots root(s)"

step "an app without a probe is 404 and says so"
code="$(probe_tree "$OTHER")" || cannot_judge "curl could not reach /probe/tree on $PORT"
[ "$code" = 404 ] || fail "/probe/tree?app=$OTHER answered $code, not 404:
$(cat "$WORK/body")"
why="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["why"])' "$WORK/body")" \
  || fail "the 404 carries no \`why\`:
$(cat "$WORK/body")"
case "$why" in
  *"no smix probe"*) ;;
  *) fail "the 404's why does not name the missing probe: $why" ;;
esac
log "Settings: 404, $why"

step "smix tree --reader probe with Settings in front fails and says why"
out="$(with_deadline 120 "$SMIX" sim launch --device "$SERIAL" --app "$OTHER" 2>&1)"
rc=$?
[ "$rc" = 0 ] || fail "sim launch --app $OTHER exited $rc:
$out"
with_deadline 120 "$SMIX" tree --device "$SERIAL" --runner-port "$PORT" --reader probe >"$WORK/tree.out" 2>"$WORK/tree.err"
rc=$?
[ "$rc" = "$DEADLINE_STATUS" ] && cannot_judge "smix tree did not return in 120 s"
[ "$rc" != 0 ] || fail "smix tree --reader probe exited 0 with $OTHER in front:
$(cat "$WORK/tree.out")"
grep -q "no smix probe" "$WORK/tree.err" || fail "smix tree exited $rc and its stderr does not say the probe is missing:
$(cat "$WORK/tree.err")"
grep -q "$OTHER" "$WORK/tree.err" || fail "smix tree's stderr does not name $OTHER:
$(cat "$WORK/tree.err")"
log "smix tree: exit $rc, $(grep -m1 "no smix probe" "$WORK/tree.err")"

step "runner down and shut $AND_ALIAS down"
out="$(with_deadline 120 "$SMIX" runner down --platform android --device "$SERIAL" 2>&1)"
rc=$?
[ "$rc" = 0 ] || fail "runner down exited $rc:
$out"
UPPED=0
out="$(with_deadline 120 "$SMIX" sim shutdown --device "$AND_ALIAS" 2>&1)"
rc=$?
[ "$rc" = 0 ] || fail "sim shutdown --device $AND_ALIAS exited $rc:
$out"
WE_BOOTED=0

log "C2B-PROBE-TREE-E2E-PASS (the fixture's tree came back, an app without a probe was refused with the reason, and smix tree carried it)"
