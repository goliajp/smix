#!/usr/bin/env bash
# A selector's `selected`, `checked` and `enabled` keep only the elements
# in that state, on both platforms, read from the screens each fixture
# has for it (Android `StateActivity`, iOS `-state`).
#
#   Android, through smix-probe (the fixture carries it):
#     1. Compose tabs: Info is selected and Logs is not; a tap on Logs
#        moves the selection, and both answers follow it
#     2. a Compose switch reads unchecked, then checked after a tap; a
#        disabled Compose button reads enabled: false; a Compose
#        selectable that is not a tab reads checked, as accessibility
#        announces it
#     3. hosted Views: a CheckBox that starts checked reads checked, and
#        unchecked after a tap; a TextView marked selected reads selected
#   iOS:
#     4. a segmented picker's Info segment is selected and Logs is not; a
#        tap on Logs moves it
#     5. a switch that is off reads checked: false, one that is on reads
#        checked: true; a disabled button reads enabled: false
#   Both:
#     6. a state the element is not in fails the step, so the passes above
#        are not a filter that keeps everything
#   Android, through the accessibility reader (what an app without the
#   probe is read with):
#     7. the CheckBox reads checked, the TextView selected, the Compose
#        switch unchecked, the Info tab selected and the non-tab selectable
#        checked: what the probe said, from the other reader
#
# Exit: 0 judged and passed, 1 judged and failed, 2 could not judge.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
source "$ROOT/scripts/lib/e2e-binary.sh"
source "$ROOT/scripts/lib/gate-port.sh"
source "$ROOT/scripts/lib/deadline.sh"
source "$ROOT/scripts/lib/e2e-devices.sh"
source "$ROOT/scripts/lib/judged-run.sh"
APK="$ROOT/test-fixtures/android-app/app/build/outputs/apk/debug/app-debug.apk"
FIXTURE="$ROOT/test-fixtures/demo-app/build/SmixFixture.app"
PROJECT="${SMIX_C3G_RUNNER_PROJECT:-$ROOT/swift-bridge/SmixRunner.xcodeproj}"
WORK="$(mktemp -d)"
PORT="" IOS_PORT=""
gate_free_port PORT
gate_free_port IOS_PORT

log()  { printf '[c3-g] %s\n' "$*" >&2; }
fail() { printf '[c3-g] FAIL: %s\n' "$*" >&2; exit 1; }
cannot_judge() { printf '[c3-g] CANNOT JUDGE: %s\n' "$*" >&2; exit 2; }

SERIAL="" UP=0 WE_BOOTED=0 UDID="" IOS_UP=0 WE_BOOTED_IOS=0
cleanup() {
  if [ "$UP" = 1 ]; then
    "$SMIX" runner down --platform android --device "$SERIAL" --runner-port "$PORT" >/dev/null 2>&1 || true
  fi
  if [ "$WE_BOOTED" = 1 ]; then "$SMIX" sim shutdown --device "$E2E_ANDROID" >/dev/null 2>&1 || true; fi
  if [ "$IOS_UP" = 1 ]; then "$SMIX" runner down --device "$UDID" --runner-port "$IOS_PORT" >/dev/null 2>&1 || true; fi
  if [ "$WE_BOOTED_IOS" = 1 ]; then "$SMIX" sim shutdown --device "$UDID" >/dev/null 2>&1 || true; fi
  rm -rf "${WORK:?}"
}
trap cleanup EXIT

# $1 a name, $2 the flow, then the command that runs a flow file: passes
passes() {
  local name="$1" flow="$2"
  shift 2
  printf '%s\n' "$flow" > "$WORK/$name.yaml"
  "$@" "$WORK/$name.yaml" >"$WORK/$name.log" 2>&1 \
    || fail "$name: $(grep -m4 -E 'error|FAIL|code|reason' "$WORK/$name.log")"
}

# the same, for a flow whose last step must fail on the state it asks for
refused() {
  local name="$1" flow="$2"
  shift 2
  printf '%s\n' "$flow" > "$WORK/$name.yaml"
  if "$@" "$WORK/$name.yaml" >"$WORK/$name.log" 2>&1; then
    fail "$name: a state the element is not in was taken as found"
  fi
  grep -qE 'ELEMENT_NOT_FOUND|not visible|NOT_VISIBLE' "$WORK/$name.log" \
    || fail "$name: failed, but not for want of the element: $(grep -m1 -E 'error|FAIL' "$WORK/$name.log")"
}

PLATFORMS="${SMIX_C3G_PLATFORMS:-both}"
case "$PLATFORMS" in android | ios | both) : ;; *) fail "SMIX_C3G_PLATFORMS is '$PLATFORMS' — it takes 'both', 'android' or 'ios'" ;; esac

# ---- Android ----------------------------------------------------------
if [ "$PLATFORMS" != ios ]; then
[ -f "$APK" ] || cannot_judge "no fixture apk — run: bash scripts/dev/build-android-fixture.sh"
if ! SERIAL="$("$SMIX" sim resolve --device "$E2E_ANDROID" 2>/dev/null | tail -1)" || [ -z "$SERIAL" ]; then
  WE_BOOTED=1
  with_deadline 2000 "$SMIX" sim boot --device "$E2E_ANDROID" --wait-ms 1800000 >/dev/null 2>&1 || cannot_judge "sim boot --device $E2E_ANDROID"
  SERIAL="$("$SMIX" sim resolve --device "$E2E_ANDROID" 2>/dev/null | tail -1)"
fi
case "$SERIAL" in emulator-*) : ;; *) cannot_judge "$E2E_ANDROID is '$SERIAL', not an emulator" ;; esac
with_deadline 180 "$SMIX" sim install --device "$E2E_ANDROID" "$APK" >/dev/null 2>&1 || fail "sim install"
with_deadline 300 "$SMIX" runner up --device "$E2E_ANDROID" --platform android --runner-port "$PORT" >"$WORK/up.log" 2>&1 \
  || fail "runner up: $(tail -3 "$WORK/up.log")"
UP=1
run_android() {
  with_deadline 60 "${ANDROID_HOME:-$HOME/Library/Android/sdk}/platform-tools/adb" -s "$SERIAL" shell am start -S -W -n dev.smix.fixture/.StateActivity >/dev/null 2>&1 \
    || cannot_judge "could not open the fixture's state screen"
  SMIX_RUNNER_PORT="$PORT" with_deadline 120 "$SMIX_RUN" --device "$SERIAL" --platform android --no-launch "$1"
}
HEAD="appId: dev.smix.fixture
---"
passes android-tabs "$HEAD
- assertVisible: { id: state_tab_info, selected: true }
- assertVisible: { id: state_tab_logs, selected: false }
- tapOn: { id: state_tab_logs }
- assertVisible: { id: state_tab_logs, selected: true }
- assertVisible: { id: state_tab_info, selected: false }" run_android
log "1: Compose tabs: the selection reads, and follows a tap"
passes android-compose "$HEAD
- assertVisible: { id: state_cswitch, checked: false }
- tapOn: { id: state_cswitch }
- assertVisible: { id: state_cswitch, checked: true }
- assertVisible: { id: state_cdisabled, enabled: false }
- assertVisible: { id: state_cradio, checked: true, selected: false }" run_android
log "2: a Compose switch reads off then on; a disabled button reads enabled: false"
passes android-views "$HEAD
- assertVisible: { id: state_vcheck, checked: true }
- tapOn: { id: state_vcheck }
- assertVisible: { id: state_vcheck, checked: false }
- assertVisible: { id: state_vselected, selected: true }" run_android
log "3: a hosted CheckBox reads checked then not; a hosted TextView reads selected"
refused android-refused "$HEAD
- assertVisible: { id: state_tab_logs, selected: true }" run_android
log "6 (Android): Logs asked as selected before it is: the step fails"
with_deadline 60 "${ANDROID_HOME:-$HOME/Library/Android/sdk}/platform-tools/adb" -s "$SERIAL" shell am start -S -W -n dev.smix.fixture/.StateActivity >/dev/null 2>&1 \
  || cannot_judge "could not open the fixture's state screen"
# a restarted app's nodes reach the accessibility tree a moment after the
# launch returns: read until this screen is in it, for at most 10 s
for _ in $(seq 20); do
  SMIX_RUNNER_PORT="$PORT" with_deadline 60 "$SMIX" tree --device "$SERIAL" --platform android --reader a11y --json >"$WORK/a11y.json" 2>"$WORK/a11y.err" \
    || fail "7: the accessibility reader gave no tree: $(tail -2 "$WORK/a11y.err")"
  grep -q '"state_vcheck"' "$WORK/a11y.json" && break
  sleep 0.5
done
python3 - "$WORK/a11y.json" <<'PY' || fail "7: the accessibility reader does not carry the states"
import json, sys
def walk(n):
    yield n
    for c in n.get("children", []):
        yield from walk(c)
nodes = {n.get("identifier"): n for n in walk(json.load(open(sys.argv[1]))["root"]) if n.get("identifier")}
want = {
    "state_vcheck": ("checked", True),
    "state_vselected": ("selected", True),
    "state_cswitch": ("checked", False),
    "state_tab_info": ("selected", True),
    "state_cradio": ("checked", True),
}
bad = [f"{i}: {k} is {nodes.get(i, {}).get(k)!r}, not {v!r}" for i, (k, v) in want.items()
       if nodes.get(i, {}).get(k) != v]
if bad:
    seen = sorted(i for i in nodes if "state" in i)
    bad.append(f"ids with 'state' in the tree: {seen}")
    print("\n".join(bad), file=sys.stderr)
sys.exit(1 if bad else 0)
PY
log "7: the accessibility reader says checked and selected too, for Views and Compose"
fi
[ "$PLATFORMS" = android ] && { log "C3-G-PASS (Android only, as SMIX_C3G_PLATFORMS asked)"; exit 0; }

# ---- iOS --------------------------------------------------------------
command -v xcrun >/dev/null 2>&1 || cannot_judge "no xcrun"
[ -d "$FIXTURE" ] || cannot_judge "no iOS fixture at $FIXTURE (bash scripts/dev/build-fixture-app.sh)"
UDID="$("$SMIX" sim resolve --device "$E2E_IOS" 2>/dev/null | tr -d '[:space:]')" || true
[ -n "$UDID" ] || cannot_judge "no simulator resolves '$E2E_IOS'"
if [ "$(simulator_state "$UDID")" != Booted ]; then
  WE_BOOTED_IOS=1
  with_deadline 2000 "$SMIX" sim boot --device "$UDID" --wait-ms 1800000 >"$WORK/ios-boot.log" 2>&1 \
    || cannot_judge "boot: $(tail -3 "$WORK/ios-boot.log")"
fi
with_deadline 180 "$SMIX" sim install --device "$UDID" "$FIXTURE" >/dev/null 2>&1 || fail "install the iOS fixture"
SMIX_RUNNER_PORT="$IOS_PORT" with_deadline 600 "$SMIX" runner up --device "$UDID" --app jp.golia.smix.fixture --runner-port "$IOS_PORT" \
  --runner-project "$PROJECT" >"$WORK/ios-up.log" 2>&1 || fail "iOS runner up: $(tail -5 "$WORK/ios-up.log")"
IOS_UP=1
run_ios() { SMIX_RUNNER_PORT="$IOS_PORT" with_deadline 120 "$SMIX_RUN" --device "$UDID" "$1"; }
IHEAD="appId: jp.golia.smix.fixture
---
- launchApp:
    arguments: [\"-state\"]"
passes ios-segments "$IHEAD
- assertVisible: { text: info, selected: true }
- assertVisible: { text: logs, selected: false }
- tapOn: { text: logs }
- assertVisible: { text: logs, selected: true }
- assertVisible: { text: info, selected: false }" run_ios
log "4: segments: the selection reads, and follows a tap"
passes ios-switches "$IHEAD
- assertVisible: { id: state-switch-off, checked: false }
- assertVisible: { id: state-switch-on, checked: true }
- assertVisible: { id: state-disabled, enabled: false }" run_ios
log "5: a switch that is off and one that is on read so; a disabled button reads enabled: false"
refused ios-refused "$IHEAD
- assertVisible: { id: state-switch-off, checked: true }" run_ios
log "6 (iOS): the off switch asked as checked: the step fails"

if [ "$PLATFORMS" = ios ]; then
  log "C3-G-PASS (iOS only, as SMIX_C3G_PLATFORMS asked)"
else
  log "C3-G-PASS (a selector takes a state on both platforms)"
fi
