#!/usr/bin/env bash
# v2.13-C3 standalone loop e2e: everything smix does for someone on their
# own, with no Claude Code anywhere in it.
#
# Install an app → register a device → bring the runner up → drive → turn
# that session into a flow → run the flow → tear down. Each step is judged
# by an exit code or a parsed field, and the working directory is a fresh
# temp dir, not this repo, so nothing already in `.smix` can carry a step.
#
# The app under test is the repo's own fixture, built by
# build-fixture-app.sh. Pointing this at Apple's Settings instead would
# skip `sim install` entirely, and installing an app is the first thing
# anyone does.
#
# Honest boundary: on iOS the authoring step is `smix authoring sample-tree`,
# which samples the tree and writes a flow of assertions. Recording the
# actions themselves (`authoring capture-taps`) is Android today — the iOS
# live-capture-to-generate leg is deferred, and this script does not
# pretend otherwise.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source=../lib/e2e-binary.sh
source "$ROOT/scripts/lib/e2e-binary.sh"
# shellcheck source=../lib/e2e-devices.sh
source "$ROOT/scripts/lib/e2e-devices.sh"
# A port of its own: 22087 is every smix's default on this machine.
# shellcheck source=/dev/null
. "$ROOT/scripts/lib/gate-port.sh"
APP="$ROOT/test-fixtures/demo-app/build/SmixFixture.app"
BUNDLE="jp.golia.smix.fixture"
ALIAS="dev"

log()  { printf '[c3-standalone] %s\n' "$*"; }
step() { printf '[c3-standalone] --- %s\n' "$*"; }
fail() { printf '[c3-standalone] FAIL: %s\n' "$*" >&2; exit 1; }

# A precondition this script detects and cannot satisfy is a SKIP with
# what to do about it — not a FAIL. Yielding to somebody else's batch, or
# an unset target, says nothing about whether smix works, and FAIL says it
# does not to whoever reads the suite next.
cannot_judge() { printf '[c3-standalone] %s\n' "$*" >&2; printf '%s\n' "C3-STANDALONE-LOOP-SKIP"; exit 2; }


[ -x "$SMIX" ] || fail "smix binary missing: $SMIX (cargo build -p smix-cli --release)"


UDID="${SMIX_C3_SIM:-}"
if [ -z "$UDID" ]; then
  UDID="$(bash "$ROOT/scripts/dev/pick-dev-sim.sh")" || cannot_judge "set SMIX_C3_SIM to a UDID"
fi
log "device: $UDID"
e2e_yield_if_held "$UDID"
# Whether the device was on before this script touched it. `smix down`
# settles what smix booted, and a device that was already running was not
# booted by anything here — shutting it down takes it from whoever had it
# (2026-09-27: it was the release's own simulator, and the next check
# started its runner on a device still coming up).
sim_is_booted() { xcrun simctl list devices | grep -F "($UDID)" | grep -q '(Booted)'; }
WAS_BOOTED=0
sim_is_booted && WAS_BOOTED=1

WORK="$(mktemp -d)"
# Its own ledger: the teardown below is `smix down`, which settles every
# device the ledger says smix booted, and the machine's ledger holds every
# other smix session's rows.
e2e_isolate_machine "$WORK"
if [ "$WAS_BOOTED" = 1 ]; then
  e2e_answer_for "$UDID" "running on arrival, driven from this script's ledger" \
    || fail "could not take $UDID on in this script's ledger"
fi
cleanup() {
  step "teardown"
  ( cd "$WORK" && "$SMIX" down >/dev/null 2>&1 ) || true
  "$SMIX" runner down --runner-port "$SMIX_RUNNER_PORT" >/dev/null 2>&1 || true
  rm -rf "$WORK"
}
trap cleanup EXIT

# --- 0. the app to drive ------------------------------------------------

step "build the fixture app"
bash "$ROOT/scripts/dev/build-fixture-app.sh" >"$WORK/fixture.log" 2>&1 \
  || { tail -5 "$WORK/fixture.log" >&2; fail "fixture build failed"; }
[ -d "$APP" ] || fail "fixture app not produced at $APP"

# Everything from here runs in an empty directory: a new user's project,
# not this repo.
cd "$WORK"

# --- 1. register a device -----------------------------------------------

# What someone arrives with is a device and an app: register the device,
# boot it, install. A freshly registered device is shut down, and
# `simctl install` refuses that with a CoreSimulator error code and no
# mention of booting, so the boot comes first.
step "smix sim register, boot, install"
"$SMIX" sim register "$ALIAS" --device "$UDID" >"$WORK/register.log" 2>&1 \
  || { cat "$WORK/register.log" >&2; fail "sim register failed"; }
# the workspace every later command walks up to find
[ -d "$WORK/.smix" ] || fail "sim register did not create .smix in the working directory"
# the commands in steps 4 and 5 name no device: they drive this one
grep -qF "$ALIAS is this project's default device" "$WORK/register.log" \
  || { cat "$WORK/register.log" >&2; fail "sim register did not record $ALIAS as this directory's default device"; }
"$SMIX" sim boot --device "$ALIAS" >"$WORK/boot.log" 2>&1 \
  || { cat "$WORK/boot.log" >&2; fail "sim boot failed"; }
"$SMIX" sim install --device "$ALIAS" "$APP" >"$WORK/install.log" 2>&1 \
  || { cat "$WORK/install.log" >&2; fail "sim install failed"; }
grep -qF "installed: $APP on " "$WORK/install.log" \
  || { cat "$WORK/install.log" >&2; fail "sim install did not say what it installed"; }
# asked of the device, not read from what smix printed
xcrun simctl get_app_container "$UDID" "$BUNDLE" >/dev/null 2>&1 \
  || fail "sim install exited 0 and $BUNDLE is not on $UDID"
log "device registered, app installed"

# --- 2. where doctor says to go next ------------------------------------

# doctor is the thread between steps: after the install it should be pointing at
# capsule up, which is what a person reads to know where they are.
NEXT="$("$SMIX" doctor --json 2>/dev/null | python3 -c 'import json,sys
d = json.load(sys.stdin)
print((d.get("next") or {}).get("command", ""))')"
case "$NEXT" in
  "smix capsule up --device $ALIAS"*) log "doctor points at: $NEXT" ;;
  *) fail "doctor should point at capsule up after the install; said: ${NEXT:-<ready>}" ;;
esac

# --- 3. bring the runner up, by running what doctor said ----------------

# Not a command written here that happens to resemble it. doctor's promise
# is that its `next` is the thing to run, and the only way to hold it to
# that is to run it — a hand-written equivalent would keep passing on a
# machine where the suggestion had gone wrong.
step "run doctor's next command verbatim"
RUN_NEXT="${NEXT/<your.bundle.id>/$BUNDLE}"
RUN_NEXT="${RUN_NEXT/#smix/$SMIX}"
log "\$ $RUN_NEXT"
eval "$RUN_NEXT --soft" >"$WORK/capsule.log" 2>&1 \
  || { tail -15 "$WORK/capsule.log" >&2; fail "doctor's next command failed: $RUN_NEXT"; }

READY="$("$SMIX" doctor --json 2>/dev/null | python3 -c 'import json,sys
print(json.load(sys.stdin)["ready"])')"
[ "$READY" = "True" ] || fail "doctor still not ready after capsule up"
log "doctor: ready"

# --- 4. drive it --------------------------------------------------------

step "drive the app"
for id in fixture-input fixture-submit fixture-result; do
  OUT="$("$SMIX" find "id:$id" 2>/dev/null | tail -1)"
  [ "$OUT" = "exists=true" ] || fail "selector id:$id not found (got: $OUT)"
done

"$SMIX" fill "id:fixture-input" --text "hello smix" >/dev/null 2>&1 \
  || fail "fill failed"
"$SMIX" tap "id:fixture-submit" >/dev/null 2>&1 \
  || fail "tap failed"

# The result label only carries the typed text once Submit was pressed, so
# this distinguishes a tap that landed from one that merely happened.
OUT="$("$SMIX" find "text:hello smix" 2>/dev/null | tail -1)"
[ "$OUT" = "exists=true" ] || fail "the app did not react to the tap (got: $OUT)"
log "fill + tap confirmed by the app's own state"

# --- 5. turn the session into a flow ------------------------------------

# Put the screen in the state worth recording. Typing raised the
# keyboard, and a recording taken with it up marks the keyboard's own
# identifiers as stable — they are, for as long as it is showing, and
# they are gone by the time the flow is replayed from a fresh launch.
"$SMIX" hide-keyboard >/dev/null 2>&1 || fail "hide-keyboard failed"

step "smix authoring sample-tree"
"$SMIX" authoring sample-tree "$WORK/recorded.yaml" --duration-ms 3000 --interval-ms 500 \
  --app "$BUNDLE" \
  >"$WORK/record.log" 2>&1 \
  || { tail -10 "$WORK/record.log" >&2; fail "authoring sample-tree failed"; }
[ -s "$WORK/recorded.yaml" ] || fail "recording produced an empty flow"
grep -q "fixture-" "$WORK/recorded.yaml" \
  || fail "the recorded flow names none of the app's identifiers"
log "recorded $(grep -c 'assertVisible' "$WORK/recorded.yaml") assertions"

# --- 6. run what was recorded -------------------------------------------

step "smix run the recorded flow"
"$SMIX_RUN" "$WORK/recorded.yaml" --device "$ALIAS" >"$WORK/run.log" 2>&1 \
  || { tail -15 "$WORK/run.log" >&2; fail "the recorded flow did not run"; }
log "recorded flow ran green"

# --- 7. tear down -------------------------------------------------------

step "smix down"
"$SMIX" down >"$WORK/down.log" 2>&1 || { tail -10 "$WORK/down.log" >&2; fail "down failed"; }
# This device's runner only: another project's runner on its own simulator is
# not residue of this script (2026-09-26).
pgrep -f "xcodebuild.*SmixRunner.*id=$UDID" >/dev/null && fail "a runner on $UDID survived teardown"
if [ "$WAS_BOOTED" = 1 ]; then
  sim_is_booted || fail "smix down shut down $UDID, which was running before this script began"
  log "a device that was already running is still running"
else
  ! sim_is_booted || fail "smix down left $UDID running, and it was off before this script began"
  log "a device this script turned on is off again"
fi

log "C3-STANDALONE-PASS"
