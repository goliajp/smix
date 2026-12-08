#!/usr/bin/env bash
# v6.2-C5: the human `tree` prints text in its own position.
#
# On Android the human-readable tree showed only id + label, so `SUBMIT`
# (which Android carries in `text`, with label empty) was invisible —
# present in --json, gone from the human view (the consumer's ⑤). iOS
# carries its semantics in label/value/title and leaves text empty, so
# the old id+label output was enough there and blind on Android. The fix
# prints text when non-empty; this pins it on a real device.
#
# By `gate/absence-needs-presence` the gate is
# two-sided: a node whose text has a value must show it in the text
# position (SIDE A), and a node with no text must not grow a `text=`
# ghost (SIDE B) — anchored on a node that is provably in the tree.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source=../lib/e2e-binary.sh
source "$ROOT/scripts/lib/e2e-binary.sh"
# shellcheck source=../lib/e2e-devices.sh
source "$ROOT/scripts/lib/e2e-devices.sh"
# Our own emulator, and a port of this script's own. It defaulted to the
# alias `smix-android` — on this machine a consumer's emulator — and
# waited for somebody to have a runner up on 22088, reporting a skip when
# nobody had (2026-09-25). A check that cannot set itself up is red.
ALIAS="${SMIX_C5_ANDROID:-$E2E_ANDROID}"
# shellcheck source=../lib/gate-port.sh
source "$ROOT/scripts/lib/gate-port.sh"
PORT="$SMIX_RUNNER_PORT"
APPID="dev.smix.fixture"
APK="$ROOT/test-fixtures/android-app/app/build/outputs/apk/debug/app-debug.apk"
WORK="$(mktemp -d)"

log()  { printf '[c5] %s\n' "$*" >&2; }
step() { printf '[c5] --- %s\n' "$*" >&2; }
fail() { printf '[c5] FAIL: %s\n' "$*" >&2; exit 1; }

SERIAL="" WE_BOOTED=0 WE_UPPED=0
cleanup() {
  if [ "$WE_UPPED" = 1 ]; then
    "$SMIX" runner down --platform android --device "$SERIAL" --runner-port "$PORT" \
      >/dev/null 2>&1 || printf '[c5] warning: the runner was not stopped\n' >&2
  fi
  if [ "$WE_BOOTED" = 1 ]; then "$SMIX" sim shutdown --device "$SERIAL" >/dev/null 2>&1 || true; fi
  rm -rf "$WORK"
}
trap cleanup EXIT

[ -x "$SMIX" ] || fail "no smix binary at $SMIX (cargo build -p smix-cli)"
command -v adb >/dev/null 2>&1 || fail "no adb — this needs the Android SDK"

SERIAL="$("$SMIX" sim resolve --device "$ALIAS" 2>/dev/null | tail -1)" || true
[ -n "$SERIAL" ] || fail "no device registered as $ALIAS"
case "$SERIAL" in
  emulator-*) : ;;
  *) fail "$ALIAS resolves to $SERIAL, which is not an emulator — refusing" ;;
esac
[ -f "$APK" ] || fail "no Android fixture apk (scripts/dev/build-android-fixture.sh)"
# And the one THESE sources build: the path existing says a build
# happened, not which sources it happened over (open-items O1).
python3 "$ROOT/scripts/dev/fixture-apk-stamp.py" --check >&2 \
  || fail "the fixture apk on disk is not the one this tree builds"
if ! adb -s "$SERIAL" shell getprop sys.boot_completed 2>/dev/null | grep -q 1; then
  log "booting $SERIAL"
  WE_BOOTED=1
  "$SMIX" sim boot --device "$ALIAS" >/dev/null 2>&1 || fail "could not boot $ALIAS"
  adb -s "$SERIAL" wait-for-device
fi
"$SMIX" runner up --device "$ALIAS" --platform android --runner-port "$PORT" >"$WORK/up.log" 2>&1 \
  || fail "the runner would not start on $SERIAL:$PORT: $(tail -3 "$WORK/up.log")"
WE_UPPED=1
log "device $SERIAL, runner $PORT"

adb -s "$SERIAL" install -r "$APK" >"$WORK/install.log" 2>&1 || fail "fixture install failed: $(tail -2 "$WORK/install.log")"

launch_fresh() {
  adb -s "$SERIAL" shell am force-stop "$APPID" >/dev/null 2>&1 || true
  printf 'appId: %s\n---\n- launchApp\n' "$APPID" >"$WORK/launch.yaml"
  SMIX_RUNNER_PORT="$PORT" "$SMIX_RUN" --device "$SERIAL" "$WORK/launch.yaml" >/dev/null 2>&1 \
    || fail "could not launch $APPID"
  # launchApp returns before the view hierarchy is laid out; wait for the
  # fixture's own node to appear rather than reading an empty early tree.
  for _ in $(seq 1 15); do
    [ "$(json_count fixture_submit)" -ge 1 ] && return 0
    sleep 1
  done
  fail "fixture_submit never appeared after launch — the app did not come up"
}

human_tree() {
  SMIX_RUNNER_PORT="$PORT" "$SMIX" tree --device "$SERIAL" 2>/dev/null
}
json_count() { # $1 = identifier string; prints count of occurrences in --json
  SMIX_RUNNER_PORT="$PORT" "$SMIX" tree --json --device "$SERIAL" 2>/dev/null \
 | grep -c "\"$1\"" || true
}
human_line() { # $1 = id; prints the human line carrying id="<id>"
  human_tree | grep -F "id=\"$1\"" || true
}

# SIDE B's anchor is the app window's `content` frame: every activity has
# one and it carries no text. It was `statusBarBackground`, which API 36
# no longer puts in the app's window — apps are drawn under the status bar.
step "presence: fixture_submit and content must be in the --json tree"
launch_fresh
[ "$(json_count fixture_submit)" -ge 1 ] || fail "fixture_submit not in tree — the gate would be reading air"
[ "$(json_count content)" -ge 1 ] || fail "content not in tree — SIDE B anchor missing, its absence check would be vacuous"

step "SIDE A: text with a value shows in the text position, not folded into id"
SUBMIT_LINE="$(human_line fixture_submit)"
[ -n "$SUBMIT_LINE" ] || fail "fixture_submit has no human line"
printf '%s\n' "$SUBMIT_LINE" | grep -q 'text="SUBMIT"' || fail "human line missing text=\"SUBMIT\": $SUBMIT_LINE"
printf '%s\n' "$SUBMIT_LINE" | grep -q 'id="fixture_submit"' || fail "human line missing id=\"fixture_submit\": $SUBMIT_LINE"
printf '%s\n' "$SUBMIT_LINE" | grep -q 'id="SUBMIT"' && fail "text bled into the id position: $SUBMIT_LINE"
# text surfaces even where id and label are both empty (not scraped from them)
human_tree | grep -q 'text="smix fixture"' || fail "an id-less TextView's text (smix fixture) did not surface in the human tree"
log "SIDE A OK: $SUBMIT_LINE"

step "SIDE B: a node with no text must not grow a text= field"
BAR_LINE="$(human_line content)"
[ -n "$BAR_LINE" ] || fail "content has no human line"
printf '%s\n' "$BAR_LINE" | grep -q 'text=' && fail "empty text produced a ghost text= field: $BAR_LINE"
log "SIDE B OK: $BAR_LINE"

log "v6.2-C5 PASS: human tree prints text in its own position; empty text prints nothing"
