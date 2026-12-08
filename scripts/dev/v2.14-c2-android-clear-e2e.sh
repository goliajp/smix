#!/usr/bin/env bash
# v2.14-C2: the Android runner empties a field in one request, exactly.
#
# `fill` clears the field first now, and on Android that used to mean
# fifty `/press-key DELETE` posts from the host — fifty sequential round
# trips over the adb forward, on every fill. Worse than slow: fifty
# deletes do not empty a field holding more than fifty characters, so
# the new text landed after the remainder while the caller was told its
# value had been replaced.
#
# So `/clear-text` does it device-side. Two paths, and the difference
# matters enough that the response says which ran:
#   - `set-text`: the focused node's ACTION_SET_TEXT, exact at any length
#   - `key-events`: the fallback when no focused editable node answers,
#     which deletes a bounded number of characters and can leave a
#     longer field partly filled
#
# The length case is the one worth a device: it is what the old path got
# wrong, and no unit test can tell you whether a real EditText emptied.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source=../lib/e2e-binary.sh
source "$ROOT/scripts/lib/e2e-binary.sh"
# A serial from the caller, or the ledger's answer — never a port
# somebody else's emulator may be sitting on.
# shellcheck source=../lib/e2e-devices.sh
source "$ROOT/scripts/lib/e2e-devices.sh"
SERIAL="${SMIX_ANDROID_SERIAL:-}"
WE_BOOTED=0
if [ -z "$SERIAL" ]; then
  # none of ours running: start this checkout's own by its name
  if ! SERIAL="$(bash "$ROOT/scripts/dev/pick-dev-emulator.sh" 2>/dev/null)"; then
    WE_BOOTED=1
    "$SMIX" sim boot --device "$E2E_ANDROID" >/dev/null 2>&1 \
      || { printf '[c2-clear] SKIP: no emulator of ours running, and %s does not start\n' "$E2E_ANDROID" >&2; exit 2; }
    SERIAL="$("$SMIX" sim resolve --device "$E2E_ANDROID" 2>/dev/null | tail -1)"
  fi
fi
# A port of this gate's own, so a bystander runner cannot turn it red.
. "$ROOT/scripts/lib/gate-port.sh"
PORT="${SMIX_ANDROID_CLEAR_PORT:-$SMIX_RUNNER_PORT}"
R="http://127.0.0.1:$PORT"
WORK="$(mktemp -d)"

log()  { printf '[c2-clear] %s\n' "$*" >&2; }
step() { printf '[c2-clear] --- %s\n' "$*" >&2; }
fail() { printf '[c2-clear] FAIL: %s\n' "$*" >&2; exit 1; }
cannot_judge() { printf '[c2-clear] SKIP: %s\n' "$*" >&2; exit 2; }

started=0
cleanup() {
  if [ "$started" = 1 ]; then
    if ! "$SMIX" runner down --platform android --device "$SERIAL" \
         --runner-port "$PORT" >"$WORK/down.log" 2>&1; then
      printf '[c2-clear] the runner was not stopped:\n' >&2
      tail -3 "$WORK/down.log" >&2
    fi
  fi
  if [ "$WE_BOOTED" = 1 ]; then "$SMIX" sim shutdown --device "$E2E_ANDROID" >/dev/null 2>&1 || true; fi
  rm -rf "$WORK"
}
trap cleanup EXIT

[ -x "$SMIX" ] || fail "no smix binary at $SMIX (cargo build -p smix-cli)"
command -v adb >/dev/null 2>&1 || cannot_judge "no adb — this needs an Android emulator"
adb devices | grep -q "^${SERIAL}[[:space:]]*device$" \
  || cannot_judge "no emulator at $SERIAL — start one (emulator -avd sim-smix-android-01), or set SMIX_ANDROID_SERIAL"
# the screens this drives are the fixture's: put this tree's build on it
APK="$ROOT/test-fixtures/android-app/app/build/outputs/apk/debug/app-debug.apk"
[ -f "$APK" ] || cannot_judge "no fixture apk — run: bash scripts/dev/build-android-fixture.sh"
"$SMIX" sim install --device "$SERIAL" "$APK" >"$WORK/install.log" 2>&1 || fail "install the fixture: $(tail -2 "$WORK/install.log")"

# The field this drives. Settings' search box is on every image and is a
# plain EditText, which is what makes it a fair stand-in for an app's
# own field; the recorder e2e drives the same one.
# The fixture's field, not the system Settings search box.
#
# `search_src_text` is a resource id belonging to whatever version of
# Settings the emulator happens to run, and on this one it does not
# exist — so the tap missed, nothing took focus, and this gate reported
# a typing failure that was not one. A gate that names a system app's
# internals has taken that app's version as a contract; the same reason
# the iOS corpus grew a portable tier at C4a.
FIELD_ID="fixture_input"
# One field, so focusing and typing are the same element.
FOCUS_ID="${FOCUS_ID:-fixture_input}"

field_text() {
  # A whole-tree read has taken over 10 s on a loaded emulator; a timeout
  # here read as an empty answer and ended the script in a traceback.
  curl -s --max-time 30 "$R/tree" | python3 -c '
import json, sys
def walk(n):
    if "'"$FIELD_ID"'" in (n.get("identifier") or ""):
        print(n.get("text") or "")
        raise SystemExit
    for c in n.get("children", []):
        walk(c)
walk(json.load(sys.stdin))
'
}

step "1. runner up"
"$SMIX" runner up --device "$SERIAL" --platform android --runner-port "$PORT" \
  > "$WORK/up.log" 2>&1 || { tail -20 "$WORK/up.log"; fail "runner did not come up"; }
started=1
log "runner answering on $PORT"

step "2. no focused field — the fallback path, and it says so"
adb -s "$SERIAL" shell input keyevent KEYCODE_HOME >/dev/null 2>&1
sleep 1
# The runner's own bound here is FOCUS_SETTLE_MS (6 s, the wait for a
# field that may be about to take focus) + the deletes + TEXT_LAND_MS
# (2 s): about 8.2 s measured on 2026-09-25. This gave it 10, set before
# the settle grew from 2 s to 6; with the settle nested inside the second
# wait it took 12, and curl ended the script without a word (exit 28).
# The answer is read either way: `|| true` so a timeout reaches `fail`.
OUT="$(curl -s --max-time 20 -X POST -H 'content-type: application/json' -d '{}' "$R/clear-text" || true)"
echo "$OUT" | grep -q '"method":"key-events"' \
  || fail "with nothing focused this must fall back and name the path: $OUT"
echo "$OUT" | grep -q '"status":"no_focused_field"' \
  || fail "with nothing focused the answer must say no field was found, not that one held text: $OUT"
log "key-events, named"

step "3. a focused field, longer than the old fifty-delete bound"
adb -s "$SERIAL" shell am force-stop dev.smix.fixture >/dev/null 2>&1 || true
# Waited for, not slept on: a cold start after the force-stop took longer
# than a flat 3 s under a release run's load, and the tap then found no
# field on a screen that had not been drawn yet.
adb -s "$SERIAL" shell am start -W -n dev.smix.fixture/.MainActivity >/dev/null 2>&1 \
  || fail "could not open the fixture's main screen"
drawn=0 seen=""
for _ in $(seq 1 20); do
  seen="$(curl -s --max-time 30 "$R/tree" || true)"
  if printf '%s' "$seen" | grep -q "\"$FIELD_ID"; then drawn=1; break; fi
  sleep 1
done
[ "$drawn" = 1 ] || fail "the fixture's main screen never showed $FIELD_ID in the tree; the last tree: $(printf '%s' "$seen" | python3 -c '
import json, sys
try:
    root = json.load(sys.stdin)
except ValueError:
    print("not JSON"); raise SystemExit
ids, n, stack = [], 0, [root]
while stack:
    x = stack.pop(); n += 1
    if x.get("identifier"): ids.append(x["identifier"])
    stack.extend(x.get("children") or [])
print(f"{n} nodes, ids: {ids[:30]}")')"
# A tap that found nothing fails here, naming the id.
#
# Both of these discarded their result with `|| true`. The second one
# missed — `search_src_text` does not exist in this Android version's
# Settings — so nothing took focus, 120 characters went nowhere, and the
# failure surfaced three steps later as "the field holds 0 characters".
# That message sent the investigation at the typing path, which was
# working. `saw_node` in the reply is what separated "the tap failed"
# from "the tap landed and did nothing".
tap_id() {
  local out
  out="$(curl -s --max-time 10 -X POST "$R/tap-by-id" \
    -H 'Content-Type: application/json' --data "{\"id\":\"$1\"}" || true)"
  # `ok`, not `saw_node`.
  #
  # `saw_node` answers "did the a11y path resolve it", and `/tap-by-id`
  # has two paths: a `touch` reply is `ok:true` with `saw_node:false`
  # and the tap landed. Asserting on `saw_node` failed a tap that
  # worked — the first draft of this check read a path marker as a hit
  # marker. `ok` is the field that answers whether it was tapped.
  case "$out" in
    *'"ok":true'*) ;;
    *) fail "no node with id $1 on screen — the subject does not have it: $out" ;;
  esac
}
tap_id "$FOCUS_ID"
sleep 2
tap_id "$FIELD_ID"
sleep 2

LONG="$(python3 -c 'print("x" * 120)')"
# The runner's answer, not curl's exit: since 11.0 a refused `/input-text`
# says which field it found, what it held before and after, and why. `-f`
# threw that away, and a red read "could not type" and nothing else
# (2026-09-26, once in a full tier, not reproduced alone).
# This check's own budget, sent as `budgetMs`: the runner stops typing
# once it is spent and says so. curl waits the budget and 15 s more, the
# time one `input text` already under way can take to finish, so a red
# here is the runner's answer rather than curl giving up on a runner
# still typing — which is how this read "the runner said: 000".
BUDGET_MS=45000
typed="$(curl -s --max-time $((BUDGET_MS / 1000 + 15)) -w '\n%{http_code}' -X POST "$R/input-text" \
  -H 'Content-Type: application/json' --data "{\"text\":\"$LONG\",\"budgetMs\":$BUDGET_MS}" || true)"
case "$typed" in
  *$'\n'200) ;;
  *) fail "could not type into $FIELD_ID — the runner said: $typed" ;;
esac
sleep 2
BEFORE="$(field_text)"
[ "${#BEFORE}" -ge 100 ] \
  || fail "expected a field holding ~120 characters, got ${#BEFORE} — the typing did not land, so this proves nothing"
log "field holds ${#BEFORE} characters"

step "4. one request empties it"
OUT="$(curl -s --max-time 20 -X POST -H 'content-type: application/json' -d '{}' "$R/clear-text" || true)"
echo "$OUT" | grep -q '"method":"set-text"' \
  || fail "a focused editable field must take the exact path: $OUT"
sleep 1
AFTER="$(field_text)"
# Emptied means the app shows its hint again, not the typed text. Assert
# on the absence of what was typed rather than on the hint's wording,
# which is a locale away from being a different string.
case "$AFTER" in
  *xxxxx*) fail "the field still holds typed text after clear: ${AFTER:0:40}…" ;;
esac
log "emptied at 120 characters, in one request"

printf 'v2.14-C2 ANDROID-CLEAR-E2E-PASS\n'
