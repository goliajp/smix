#!/usr/bin/env bash
# The most ordinary path, on both platforms: boot by alias, bring a runner
# up, run a one-step flow, bring it down, shut down what this booted.
#
# Why this exists: every checkpoint drives its own subject, and none of
# them drove this. One change gave the device ledger a new kind of row, a
# `matches!` with a default arm filed it as "not a service", and on
# Android `sim boot` → `runner up` → `run` stopped working — `run` was
# refused, naming a recording that was not there. Two later checkpoints
# were committed on top before a third happened to walk the path. A check
# of the path itself is the one that would have said so the same day.
#
# Deliberately through smix only (`sim boot`, `runner up`, `run`,
# `runner down`, `sim shutdown`): the thing under test is that chain, so
# no step of it is done by hand.
#
# What each link answered under `--json` stays after the run, one file a
# link, <platform>-<nn>-<verb>.out in a directory the last lines name; a
# link is judged by its exit code, and its readOutcome is printed beside it.
#
# Exit: 0 judged and passed, 1 judged and failed, 2 could not judge.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
source "$ROOT/scripts/lib/e2e-binary.sh"
source "$ROOT/scripts/lib/gate-port.sh"
source "$ROOT/scripts/lib/deadline.sh"
AND_PORT="$SMIX_RUNNER_PORT"
gate_free_port IOS_PORT
source "$(cd "$(dirname "${BASH_SOURCE[0]}")/../lib" && pwd)/e2e-devices.sh"
AND_ALIAS="${SMIX_SMOKE_ANDROID:-$E2E_ANDROID}"
IOS_ALIAS="${SMIX_SMOKE_IOS:-$E2E_IOS}"
AND_APPID="dev.smix.fixture"
IOS_APPID="jp.golia.smix.fixture"
APK="$ROOT/test-fixtures/android-app/app/build/outputs/apk/debug/app-debug.apk"
APP="$ROOT/test-fixtures/demo-app/build/SmixFixture.app"
WORK="$(mktemp -d)"
RESULTS="$WORK/results"
mkdir -p "$RESULTS"

log()  { printf '[smoke-chain] %s\n' "$*" >&2; }
fail() { printf '[smoke-chain] FAIL: %s\n' "$*" >&2; exit 1; }
cannot_judge() { printf '[smoke-chain] CANNOT JUDGE: %s\n' "$*" >&2; exit 2; }

SERIAL="" UDID="" AND_UPPED=0 IOS_UPPED=0 WE_BOOTED=0 IOS_WE_BOOTED=0
cleanup() {
  if [ "$AND_UPPED" = 1 ]; then
    "$SMIX" runner down --platform android --device "$SERIAL" --runner-port "$AND_PORT" >/dev/null 2>&1 || true
  fi
  if [ "$IOS_UPPED" = 1 ]; then
    "$SMIX" runner down --device "$UDID" --runner-port "$IOS_PORT" >/dev/null 2>&1 || true
  fi
  if [ "$WE_BOOTED" = 1 ]; then "$SMIX" sim shutdown --device "$AND_ALIAS" >/dev/null 2>&1 || true; fi
  if [ "$IOS_WE_BOOTED" = 1 ]; then "$SMIX" sim shutdown --device "$UDID" >/dev/null 2>&1 || true; fi
  rm -f "${WORK:?}/a.yaml" "${WORK:?}/i.yaml"
  links_said
}
# links_said: each link's file and the readOutcome in it, and where they are
links_said() {
  local f outcome
  for f in "$RESULTS"/*.out; do
    [ -e "$f" ] || { rm -rf "${WORK:?}"; return 0; }
    outcome="$(sed -n 's/^ *"readOutcome": "\([a-z]*\)".*/\1/p' "$f")"
    log "$(basename "$f"): readOutcome ${outcome:-not said}"
  done
  log "what each link answered: $RESULTS"
}
trap cleanup EXIT

[ -f "$APK" ] || cannot_judge "no fixture apk — run: bash scripts/dev/build-android-fixture.sh"
[ -d "$APP" ] || cannot_judge "no iOS fixture — run: bash scripts/dev/build-fixture-app.sh"

# link <platform> <verb> <seconds, 0 for no deadline> <command…>: one link
# of the chain, its stdout and stderr in a file of its own. Each link is
# judged by its own exit code, and a failure names the link rather than the
# chain.
LINKS=0
link() {
  local platform="$1" verb="$2" secs="$3" out
  shift 3
  LINKS=$((LINKS + 1))
  out="$RESULTS/$platform-$(printf '%02d' "$LINKS")-${verb// /-}.out"
  with_deadline "$secs" "$@" --json >"$out" 2>&1 || link_failed "$platform" "$verb" "$(cat "$out")"
}
# $1 label, $2 what failed, $3 its output
link_failed() { printf '[smoke-chain] FAIL: %s: %s — %s\n' "$1" "$2" "$(printf '%s' "$3" | tail -3 | tr '\n' ' ')" >&2; exit 1; }

# ---- Android ----------------------------------------------------------
if ! SERIAL="$("$SMIX" sim resolve --device "$AND_ALIAS" 2>/dev/null | tail -1)" || [ -z "$SERIAL" ]; then
  WE_BOOTED=1
  link android "sim boot" 300 "$SMIX" sim boot --device "$AND_ALIAS"
  SERIAL="$("$SMIX" sim resolve --device "$AND_ALIAS" 2>/dev/null | tail -1)" \
    || link_failed android "sim resolve --device $AND_ALIAS after boot" ""
fi
case "$SERIAL" in
  emulator-*) : ;;
  *) cannot_judge "$AND_ALIAS resolves to '$SERIAL', which is not an emulator — refusing" ;;
esac
link android "sim install" 180 "$SMIX" sim install --device "$AND_ALIAS" "$APK"
link android "runner up" 300 "$SMIX" runner up --device "$AND_ALIAS" --platform android --runner-port "$AND_PORT"
AND_UPPED=1
printf 'appId: %s\n---\n- launchApp\n- assertVisible:\n    id: fixture_submit\n' "$AND_APPID" > "$WORK/a.yaml"
SMIX_RUNNER_PORT="$AND_PORT" link android "run" 180 "$SMIX_RUN" --device "$SERIAL" "$WORK/a.yaml"
link android "runner down" 0 "$SMIX" runner down --platform android --device "$SERIAL" --runner-port "$AND_PORT"
AND_UPPED=0
# the emulator goes before the simulator boots: a 24 GB host's device budget holds one of them, not both
if [ "$WE_BOOTED" = 1 ]; then
  link android "sim shutdown" 0 "$SMIX" sim shutdown --device "$AND_ALIAS"
  WE_BOOTED=0
fi
log "android: sim boot → runner up → run → runner down, each answered"

# ---- iOS --------------------------------------------------------------
LINKS=0
UDID="$("$SMIX" sim resolve --device "$IOS_ALIAS" 2>/dev/null | tail -1)" \
  || cannot_judge "no iOS simulator registered as $IOS_ALIAS"
if [ "$(simulator_state "$UDID")" != Booted ]; then
  IOS_WE_BOOTED=1
  link ios "sim boot" 300 "$SMIX" sim boot --device "$IOS_ALIAS"
fi
link ios "sim install" 180 "$SMIX" sim install --device "$UDID" "$APP"
link ios "runner up" 600 "$SMIX" runner up --device "$UDID" --app "$IOS_APPID" --runner-port "$IOS_PORT"
IOS_UPPED=1
printf 'appId: %s\n---\n- launchApp\n- assertVisible:\n    id: fixture-submit\n' "$IOS_APPID" > "$WORK/i.yaml"
SMIX_RUNNER_PORT="$IOS_PORT" link ios "run" 180 "$SMIX_RUN" --device "$UDID" "$WORK/i.yaml"
link ios "runner down" 0 "$SMIX" runner down --device "$UDID" --runner-port "$IOS_PORT"
IOS_UPPED=0
if [ "$IOS_WE_BOOTED" = 1 ]; then
  link ios "sim shutdown" 0 "$SMIX" sim shutdown --device "$UDID"
  IOS_WE_BOOTED=0
fi
log "ios: sim boot → runner up → run → runner down, each answered"

log "SMOKE-CHAIN-PASS (the ordinary path answered on both platforms)"
