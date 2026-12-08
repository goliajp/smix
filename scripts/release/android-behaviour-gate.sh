#!/usr/bin/env bash
#
# Prove on a device that three Android fixes still work.
#
# All three shipped broken and nothing failed. A driver setter that
# accepted a value and dropped it, so --force-key-events was a switch
# wired to nothing. A second one just like it, so the runner never
# learned which app it was driving. And a README placeholder sitting in
# the view-id candidate list as though it were a real package, which
# meant every real app quietly took the slow path instead.
#
# What they had in common is not the bug, it is that no assertion
# anywhere would have gone red. This gate is three assertions that do.
#
# READ A2 AND A3 TOGETHER. A3 sends the App-Bundle-Id header by hand, so
# on its own it proves only that the runner, once told the package,
# builds a spelling that matches the app under test. That the driver
# actually sends that header is A2's job. Neither is a complete proof
# alone, and dropping either leaves the other looking sufficient.
#
# THE SECOND RUN IS PART OF THE PASS. The flow is written so that the
# --force-key-events flag alone decides the outcome: it types into a
# field id that is deliberately absent from the tree, which the flag
# makes irrelevant and its absence makes fatal. So the gate runs it
# twice and REQUIRES the second, flag-less run to fail. A smoke test
# that cannot fail when the fix is reverted is the thing this whole
# segment exists to get rid of.
#
# Env:
#   SMIX_ANDROID_SERIAL         — device; else one smix booted (pick-dev-emulator.sh)
#   SMIX_ANDROID_GATE_TIMEOUT_S — wall clock limit (default 600)
#   SMIX_BIN                    — smix binary (default: this tree's target/debug/smix,
#                                 resolved by scripts/lib/e2e-binary.sh)

set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
TIMEOUT_S="${SMIX_ANDROID_GATE_TIMEOUT_S:-600}"
# This tree's binary unless SMIX_BIN names another. It used to be the
# PATH's, which on a development machine is the last release installed,
# so a hand run judged a binary the tree had moved past. The helper also
# brings "$SMIX_RUN": a flow is judged by the code smix reports, handing
# a verdict about the screen back and ending the gate on anything else.
. "$REPO_ROOT/scripts/lib/e2e-binary.sh"

APP="com.android.settings"
# The app the FLOW binds to, which is not always the one we launch.
#
# Tapping Settings' search bar hands the screen to the
# settings-intelligence app, so the flow declares that as its
# appId and every driving request carries it. A2 asserts the header is
# present on each one, and comparing against $APP made it fail on a
# correct run — the launcher and the flow's subject are two different
# facts. Read from the flow rather than restated here: one of them
# changing without the other is exactly what happened.
FLOW_APP="$(grep -m1 '^appId:' "$SCRIPT_DIR/android-behaviour/force-key-events.yaml" | awk '{print $2}')"
# The second subject. Settings is a system app — preinstalled, stable
# ids, windows owned by the system — so A1–A3 prove things about the
# platform's own app and nothing about anybody else's. A4 drives an
# ordinary one, which is the shape a consumer actually has. Added
# alongside rather than instead: the Settings assertions cover the
# system window layer, which the fixture cannot.
FIXTURE_APP_ID="dev.smix.fixture"
FLOW="$SCRIPT_DIR/android-behaviour/force-key-events.yaml"
# Both are *host* ports. An adb forward claims one for one device, and a
# second emulator on the same machine then finds it answering and refuses
# -- with a message about the app in front, which is not what went wrong.
# That was measured once with an emulator-5556 nobody in this session
# started, and the answer then was to make the port overridable. Nothing
# set the override, so the next bystander holding 28080 killed a ship the
# same way. Ask the OS instead: a port nobody else can be holding is the
# only kind that is one's own.
# shellcheck source=/dev/null
. "$REPO_ROOT/scripts/lib/gate-port.sh"
RUNNER_PORT="${SMIX_GATE_RUNNER_PORT:-$SMIX_RUNNER_PORT}"
PROXY_PORT="${SMIX_GATE_PROXY_PORT:-$(python3 -c 'import socket
s = socket.socket()
s.bind(("127.0.0.1", 0))
print(s.getsockname()[1])
s.close()')}"

# From `uiautomator dump` on sim-smix-android-01 (android-33): the only
# clickable node whose short id mentions search. Re-derive it if the
# image changes — the command is in the failure message below.
PROBE_ID="search_action_bar"

WORK="${TMPDIR:-/tmp}/smix-android-behaviour"
WIRE="$WORK/wire.jsonl"
mkdir -p "$WORK"
rm -f "$WORK/runner-log.txt"

PROXY_PID=""
cleanup() {
  [[ -n "$PROXY_PID" ]] && kill "$PROXY_PID" 2>/dev/null
  [[ -n "${SERIAL:-}" ]] && SMIX_RUNNER_PORT="$RUNNER_PORT" "$SMIX_BIN" runner down --platform android --device "$SERIAL" \
    >/dev/null 2>&1
  return 0
}
trap cleanup EXIT

# shellcheck source=/dev/null
. "$REPO_ROOT/scripts/lib/android-runner-log.sh"
RUNNER_LOG_SINCE=""

die() {
  echo "android behaviour gate: $1" >&2
  # What the runner logged while this gate drove it: each route, its
  # answer and where its time went. Only once a device was chosen.
  if [[ -n "$RUNNER_LOG_SINCE" ]]; then
    local n
    n="$(collect_android_runner_log "$SERIAL" "$RUNNER_LOG_SINCE" "$WORK/runner-log.txt")"
    echo "android behaviour gate: the runner's log ($n route line(s)): $WORK/runner-log.txt" >&2
  fi
  exit 1
}

[[ -f "$FLOW" ]] || die "flow missing: $FLOW"

# --- device selection, before anything touches a device ------------------
#
# Same rule adb-guard enforces, restated here because the hook cannot
# see inside a script: it judges the text of the command it approves,
# and everything below is invisible to it once this file is invoked as
# `bash scripts/...`. Hiding the decision in here would be a bypass
# unless the decision comes with it. Emulator serials are allowlisted
# rather than known phones denylisted, so a newly attached device is
# safe by default.

SERIAL="${SMIX_ANDROID_SERIAL:-}"
if [[ -z "$SERIAL" ]]; then
  # Not the first emulator adb lists — that handed this gate somebody
  # else's device once. pick-dev-emulator asks the ledger whether smix
  # booted a device, and refuses rather than guesses.
  SERIAL="$(bash "$REPO_ROOT/scripts/dev/pick-dev-emulator.sh" 2>&1)" || {
    # The picker already prints how to fix this, in full, to stderr —
    # `$SERIAL` holds that text. Restating it here is what let the two
    # gates drift: the instrumentation gate learned about `lease claim`
    # in 7.0 and this one kept telling people to set an environment
    # variable that records nothing. One place says it now.
    die "no emulator this gate may drive:
$SERIAL"
  }
fi

if [[ ! "$SERIAL" =~ ^emulator-[0-9]+$ ]]; then
  die "refusing to drive '$SERIAL': not an emulator serial (emulator-NNNN).
  A physical device is often attached to a developer machine, and one has been
  wiped that way before. Pin an emulator via SMIX_ANDROID_SERIAL."
fi

echo "android behaviour gate: $APP on $SERIAL (timeout ${TIMEOUT_S}s)"
RUNNER_LOG_SINCE="$(android_device_now "$SERIAL")"
[[ -n "$RUNNER_LOG_SINCE" ]] || die "could not read $SERIAL's clock, which the runner's log is read by"

# --- bring up ------------------------------------------------------------
#
# `am start` rather than the flow's launchApp: foregroundCommand builds
# `-n <pkg>/.MainActivity`, and an AOSP app's launcher activity is not
# called that. Recorded as a product gap; not this gate's business.

# A search page left on top of Settings (see settings_home below) would
# keep Settings from being the resumed activity.
adb -s "$SERIAL" shell am force-stop "$FLOW_APP" >/dev/null 2>&1
adb -s "$SERIAL" shell am start -W -a android.settings.SETTINGS >/dev/null 2>&1 \
  || die "could not foreground $APP on $SERIAL"

# `am start` returns when the intent is dispatched, not when the window
# exists, and `runner up` asks `getWindows()` for a readable application
# window before it will call itself up. Straight after the
# instrumentation gate -- which has just been tearing its own package
# down on this device -- that gap is wide enough to lose: measured
# 2026-08-30, `runner up` refused with "the runner answers /health but
# its automation is not usable", which reads as a crashed
# instrumentation and was a window that had not arrived. Running the
# same gate alone a minute later: 14/14.
#
# So wait for the window rather than for a number of seconds. A fixed
# sleep here would be the same bet with a different face.
for _ in $(seq 1 30); do
  adb -s "$SERIAL" shell dumpsys activity activities 2>/dev/null \
    | grep -q "topResumedActivity.*$APP" && break
  sleep 1
done
adb -s "$SERIAL" shell dumpsys activity activities 2>/dev/null \
  | grep -q "topResumedActivity.*$APP" \
  || die "$APP never became the resumed activity on $SERIAL within 30s.
  This is about the app arriving, not about the runner. Current:
    $(adb -s "$SERIAL" shell dumpsys activity activities 2>/dev/null | grep -m1 topResumedActivity)"

# --runner-port stated, not inherited: this gate's proxy forwards a
# port it chose, and a SMIX_RUNNER_PORT exported for the iOS gates
# (22087 was once occupied by another session's runner) silently moved
# the Android runner while the proxy kept waiting on 28080 — a 180s
# timeout that read as "the runner is broken".
"$SMIX_BIN" runner up --device "$SERIAL" --platform android --runner-port "$RUNNER_PORT" > "$WORK/runner-up.log" 2>&1 \
  || die "runner up failed. Log: $WORK/runner-up.log"

: > "$WIRE"
python3 "$REPO_ROOT/scripts/dev/android-wire-record.py" \
  --listen "$PROXY_PORT" --forward "$RUNNER_PORT" --out "$WIRE" \
  > "$WORK/proxy.log" 2>&1 &
PROXY_PID=$!
# Detach from job control so the shell does not print "Terminated" over
# the gate's own verdict when cleanup kills it. Still killable by pid.
disown "$PROXY_PID" 2>/dev/null || true
sleep 2
kill -0 "$PROXY_PID" 2>/dev/null || die "wire recorder died. Log: $WORK/proxy.log"

# --- run, with a deadline ------------------------------------------------
#
# A release gate may fail; it may not hang. There is no timeout binary
# on macOS, so the deadline is a backgrounded child plus a poll.

run_flow() {
  local label="$1"; shift
  local logfile="$WORK/$label.log"
  ( "$SMIX_RUN" --platform android --device "$SERIAL" --no-launch \
      --runner-port "$PROXY_PORT" "$@" "$FLOW" ) > "$logfile" 2>&1 &
  local pid=$!
  local waited=0
  while kill -0 "$pid" 2>/dev/null; do
    if (( waited >= TIMEOUT_S )); then
      kill "$pid" 2>/dev/null; sleep 2; kill -9 "$pid" 2>/dev/null
      die "flow '$label' did not finish within ${TIMEOUT_S}s. Log: $logfile"
    fi
    sleep 2
    waited=$(( waited + 2 ))
  done
  wait "$pid"
  return $?
}

# Wait until a node is in the tree, rather than guessing how long a screen
# takes. Five steps here started an activity, slept a fixed three seconds
# and acted; when a screen was slower than the guess the step failed about
# whatever it was testing -- a spelling, a read-back -- and never about the
# screen. Both shapes killed a ship at random before this existed.
await_node() {
  local step="$1" app="$2" node="$3" what="$4" i
  for i in $(seq 1 30); do
    if curl -sS --max-time 5 "http://localhost:$RUNNER_PORT/tree" \
         -H "App-Bundle-Id: $app" 2>/dev/null | grep -q "\"$node\""; then
      return 0
    fi
    sleep 1
  done
  die "$step: $node never appeared in the tree of $app within 30s. This is
  about $what, not about what $step asks. Current activity:
    $(adb -s "$SERIAL" shell dumpsys activity activities 2>/dev/null | grep -m1 topResumedActivity)"
}

. "$SCRIPT_DIR/android-behaviour/cases.sh"
