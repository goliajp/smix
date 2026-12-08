#!/usr/bin/env bash
# v2.14-C1: `fill` replaces a named field, on a real simulator.
#
# The guides have said "Fill (replaces focused field content)" since the
# verb existed. The runner typed on the end of whatever was there, so
# filling a field twice left both values concatenated. In a password
# field that is invisible — the dots look right — and it surfaces as a
# login rejecting a correct password, which is what it cost the
# consumer who reported it.
#
# Unit tests pin the wire (`clearFirst` is asked once, with the whole text),
# but the thing that was wrong was what appears in the field, and only
# a device can say that. The fixture app is the instrument: its result
# label stays empty until Submit is pressed, so asserting on it
# distinguishes "the field holds this" from "I typed this" — a `/tree`
# read of the field's own value would be measuring the same runner path
# under test.
#
# The two halves of the rule are both checked here, because the rule is
# what changed and half of it is the part nobody would think to verify:
#   - a named field is replaced
#   - typing into whatever holds focus still appends
#
# It runs on a simulator it makes for itself, in a machine directory of
# its own, and deletes both when it ends; SMIX_FILL_E2E_UDID names a
# simulator to use instead, which is used and not deleted.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source=../lib/e2e-binary.sh
source "$ROOT/scripts/lib/e2e-binary.sh"
UDID="${SMIX_FILL_E2E_UDID:-}"
# A port of this gate's own, so a bystander runner cannot turn it red.
. "$ROOT/scripts/lib/gate-port.sh"
PORT="${SMIX_FILL_E2E_PORT:-$SMIX_RUNNER_PORT}"
# Read from the build script rather than repeated here: a bundle id
# that drifts makes the runner fail to attach, and the failure it
# produces ("has not loaded accessibility") does not name the cause.
BUNDLE="$(grep -m1 '^BUNDLE_ID=' "$ROOT/scripts/dev/build-fixture-app.sh" | cut -d'"' -f2)"
WORK="$(mktemp -d)"
# this run's own machine: what it boots, records and deletes stays here
SMIX_MACHINE_DIR="$(mktemp -d)"
export SMIX_MACHINE_DIR

log()  { printf '[c1-fill] %s\n' "$*" >&2; }
step() { printf '[c1-fill] --- %s\n' "$*" >&2; }
fail() { printf '[c1-fill] FAIL: %s\n' "$*" >&2; exit 1; }
cannot_judge() { printf '[c1-fill] SKIP: %s\n' "$*" >&2; exit 2; }

started_runner=0 WE_BOOTED=0
cleanup() {
  if [ "$started_runner" = 1 ]; then
    # Not `|| true` on its own: a teardown that cannot fail is a
    # teardown nobody notices failing, and this one did — the first
    # version passed `--runner-port` to a `down` that had no such flag,
    # the parse failed, and the runner outlived every green run.
    if ! "$SMIX" runner down --runner-port "$PORT" >"$WORK/down.log" 2>&1; then
      printf '[c1-fill] the runner on %s was not stopped:\n' "$PORT" >&2
      tail -3 "$WORK/down.log" >&2
    fi
    if pgrep -f "id=$UDID" >/dev/null 2>&1; then
      printf '[c1-fill] a runner process for %s is still alive\n' "$UDID" >&2
    fi
  fi
  if [ "$WE_BOOTED" = 1 ]; then
    "$SMIX" sim shutdown --device "$UDID" >"$WORK/shutdown.log" 2>&1 \
      || { printf '[c1-fill] %s was not shut down:\n' "$UDID" >&2; tail -3 "$WORK/shutdown.log" >&2; }
    "$SMIX" sim delete --device "$UDID" >"$WORK/delete.log" 2>&1 \
      || { printf '[c1-fill] %s was not deleted:\n' "$UDID" >&2; tail -3 "$WORK/delete.log" >&2; }
  fi
  rm -rf "${WORK:?}" "${SMIX_MACHINE_DIR:?}"
}
trap cleanup EXIT

# The binary's own status, not `|| true`: every call below is followed by
# `|| fail`, and with `|| true` in here none of those could ever fire —
# boot, install, runner up, both fills and the submit all read as done
# whatever smix said (found 2026-09-24).
smix() { "$SMIX" "$@" 2>&1; }

[ -x "$SMIX" ] || fail "no smix binary at $SMIX (cargo build -p smix-cli)"
command -v xcrun >/dev/null 2>&1 || cannot_judge "no xcrun — this needs a simulator; run it on a Mac with Xcode"

if [ -z "$UDID" ]; then
  # A simulator of this run's own, never whichever one is booted:
  # somebody else's device is somebody else's work.
  "$SMIX" sim create --ios --profile "iPhone 16" --name "smix-e2e-fill-$$" \
    >"$WORK/create.log" 2>"$WORK/create.err" \
    || { tail -5 "$WORK/create.err" >&2; fail "could not make a simulator to run on"; }
  UDID="$(tail -1 "$WORK/create.log")"
  WE_BOOTED=1
fi
[ -n "$UDID" ] || fail "sim create printed no UDID"
log "device $UDID, runner port $PORT"

step "0. the wire rule, which needs no device"
( cd "$ROOT" && cargo test -p smix-driver --test it driver::clear_first_is_asked_once_for_the_whole_text ) > "$WORK/unit.log" 2>&1 \
  || { tail -20 "$WORK/unit.log"; fail "the clearFirst rule's test failed"; }
grep -qE "test result: ok\. [1-9]" "$WORK/unit.log" || fail "the clearFirst test did not run"
log "clearFirst is asked once, with the whole text"

step "1. build and install the fixture app"
bash "$ROOT/scripts/dev/build-fixture-app.sh" > "$WORK/build.log" 2>&1 \
  || { tail -20 "$WORK/build.log"; fail "the fixture app did not build"; }
APP="$ROOT/test-fixtures/demo-app/build/SmixFixture.app"
[ -d "$APP" ] || fail "no fixture app at $APP after a successful build"
smix sim boot --device "$UDID" >/dev/null || fail "could not boot $UDID"
smix sim install --device "$UDID" "$APP" >/dev/null || fail "could not install the fixture"

step "2. runner up"
smix runner up --device "$UDID" --app "$BUNDLE" --runner-port "$PORT" > "$WORK/up.log" 2>&1 \
  || { tail -20 "$WORK/up.log"; fail "runner did not come up"; }
started_runner=1
log "runner answering on $PORT"

step "3. fill a named field twice"
smix fill "id:fixture-input" --text "first" --runner-port "$PORT" >/dev/null \
  || fail "the first fill failed"
smix fill "id:fixture-input" --text "second" --runner-port "$PORT" >/dev/null \
  || fail "the second fill failed"
smix tap "id:fixture-submit" --runner-port "$PORT" >/dev/null || fail "submit did not tap"

# Read the label, not the field: the label is written by the app from
# what it actually received.
# Not the `smix` helper: it folds stderr into stdout, and one stray
# diagnostic line would make this JSON unparseable in a way that reads
# like a broken tree.
"$SMIX" tree --runner-port "$PORT" --json 2>"$WORK/tree.err" > "$WORK/tree.json" || true
head -c 1 "$WORK/tree.json" | grep -q '{' \
  || { head -5 "$WORK/tree.err"; fail "the runner did not return a tree — see above"; }
RESULT="$(python3 -c '
import json,sys
def walk(n):
    if n.get("identifier") == "fixture-result":
        print(n.get("label") or n.get("value") or n.get("text") or "")
        raise SystemExit
    for c in n.get("children", []): walk(c)
# `tree --json` carries the reader beside the tree: {"source", "root"}.
# Walking the envelope finds nothing, and read as an empty result.
doc = json.load(open(sys.argv[1]))
walk(doc["root"])
' "$WORK/tree.json")"
log "submitted value: ${RESULT:-<empty>}"
[ "$RESULT" = "second" ] || fail "a named field must be replaced — the app received ${RESULT:-<empty>}, wanted 'second'"
log "replaced, not concatenated"

step "4. typing into the focused field still appends"
# The scalar `inputText:` verb, which is maestro's shape: no field is
# named, so there is nothing to replace, and a flow that types twice
# means the second to continue the first. Step 3 left "second" in the
# field, so appending is "secondabcd" — this expected "abcd" for as long
# as the `|| fail` below could not fire (smix() ended in `|| true`).
cat > "$WORK/append.yaml" <<YAML
appId: $BUNDLE
---
- tapOn:
    id: "fixture-input"
- inputText: "ab"
- inputText: "cd"
- tapOn:
    id: "fixture-submit"
- assertVisible:
    id: "fixture-result"
    text: "secondabcd"
YAML
"$SMIX_RUN" --device "$UDID" --runner-port "$PORT" --no-launch "$WORK/append.yaml" > "$WORK/append.log" 2>&1 \
  || { tail -25 "$WORK/append.log"; fail "typing into the focused field must append — it did not produce 'secondabcd'"; }
log "appended, because nothing was named"

printf 'v2.14-C1 FILL-E2E-PASS\n'
