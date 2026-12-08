#!/usr/bin/env bash
# An iOS control taller than the scroll view it sits in takes a tap: the
# fixture's `-chips` screen has chips 44 high in a horizontal scroll view
# 36 high, as a consumer's filter row has. The host cuts the chip to the
# scroll view when it reads the tree; the runner, checking just before the
# touch, reads the chip's whole frame. The two used to be compared, and
# every tap on such a chip was refused as "kept moving".
#
#   1. the premise: the tree has chip-offline 44 high in a scroll view 36
#      high, so the chip is cut by 4 points at the top and the bottom
#   2. a tap by text on "Offline" goes in and is counted
#   3. a tap by id on chip-offline goes in and is counted
#   4. the row runs past the screen's right edge under a fade: a tap by id
#      on `chip-dwell time`, whose frame's middle is off the screen and of
#      which only the left part shows, goes in and is counted
#
# Exit: 0 judged and passed, 1 judged and failed, 2 could not judge.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
source "$ROOT/scripts/lib/e2e-binary.sh"
source "$ROOT/scripts/lib/gate-port.sh"
source "$ROOT/scripts/lib/deadline.sh"
source "$ROOT/scripts/lib/e2e-devices.sh"
source "$ROOT/scripts/lib/judged-run.sh"
FIXTURE="$ROOT/test-fixtures/demo-app/build/SmixFixture.app"
PROJECT="${SMIX_C3H_RUNNER_PROJECT:-$ROOT/swift-bridge/SmixRunner.xcodeproj}"
WORK="$(mktemp -d)"
PORT=""
gate_free_port PORT

log()  { printf '[c3-h] %s\n' "$*" >&2; }
fail() { printf '[c3-h] FAIL: %s\n' "$*" >&2; exit 1; }
cannot_judge() { printf '[c3-h] CANNOT JUDGE: %s\n' "$*" >&2; exit 2; }

UDID="" UP=0 WE_BOOTED=0
cleanup() {
  if [ "$UP" = 1 ]; then "$SMIX" runner down --device "$UDID" --runner-port "$PORT" >/dev/null 2>&1 || true; fi
  if [ "$WE_BOOTED" = 1 ]; then "$SMIX" sim shutdown --device "$UDID" >/dev/null 2>&1 || true; fi
  rm -rf "${WORK:?}"
}
trap cleanup EXIT

passes() {
  local name="$1" flow="$2"
  printf '%s\n' "$flow" > "$WORK/$name.yaml"
  SMIX_RUNNER_PORT="$PORT" with_deadline 120 "$SMIX_RUN" --device "$UDID" "$WORK/$name.yaml" >"$WORK/$name.log" 2>&1 \
    || fail "$name: $(grep -m4 -E 'error|FAIL|code|reason' "$WORK/$name.log")"
}

command -v xcrun >/dev/null 2>&1 || cannot_judge "no xcrun"
[ -d "$FIXTURE" ] || cannot_judge "no iOS fixture at $FIXTURE (bash scripts/dev/build-fixture-app.sh)"
UDID="$("$SMIX" sim resolve --device "$E2E_IOS" 2>/dev/null | tr -d '[:space:]')" || true
[ -n "$UDID" ] || cannot_judge "no simulator resolves '$E2E_IOS'"
if [ "$(simulator_state "$UDID")" != Booted ]; then
  WE_BOOTED=1
  with_deadline 2000 "$SMIX" sim boot --device "$UDID" --wait-ms 1800000 >"$WORK/boot.log" 2>&1 \
    || cannot_judge "boot: $(tail -3 "$WORK/boot.log")"
fi
with_deadline 180 "$SMIX" sim install --device "$UDID" "$FIXTURE" >/dev/null 2>&1 || fail "install the iOS fixture"
SMIX_RUNNER_PORT="$PORT" with_deadline 600 "$SMIX" runner up --device "$UDID" --app jp.golia.smix.fixture --runner-port "$PORT" \
  --runner-project "$PROJECT" >"$WORK/up.log" 2>&1 || fail "runner up: $(tail -5 "$WORK/up.log")"
UP=1
HEAD="appId: jp.golia.smix.fixture
---
- launchApp:
    arguments: [\"-chips\"]"

passes open "$HEAD
- assertVisible: { id: chip-offline }"
SMIX_RUNNER_PORT="$PORT" with_deadline 60 "$SMIX" tree --device "$UDID" --json >"$WORK/tree.json" 2>"$WORK/tree.err" \
  || fail "1: no tree: $(tail -2 "$WORK/tree.err")"
python3 - "$WORK/tree.json" <<'PY' || fail "1: the screen is not the one this check is about"
import json, sys
def walk(n, scroller=None):
    yield n, scroller
    inner = n if n.get("rawType") == "scrollView" else scroller
    for c in n.get("children", []):
        yield from walk(c, inner)
found = [(n, s) for n, s in walk(json.load(open(sys.argv[1]))["root"]) if n.get("identifier") == "chip-offline"]
if len(found) != 1:
    sys.exit(f"chip-offline found {len(found)} times")
chip, scroller = found[0]
if scroller is None:
    sys.exit("chip-offline is not inside a scroll view")
ch, sh = chip["bounds"]["h"], scroller["bounds"]["h"]
if not (ch > sh + 1):
    sys.exit(f"chip-offline is {ch} high in a scroll view {sh} high: not taller than it")
print(f"chip-offline {ch} high in a scroll view {sh} high", file=sys.stderr)
PY
log "1: chip-offline stands taller than the scroll view it is in"

passes by-text "$HEAD
- tapOn: Offline
- assertVisible: \"offline taps: 1\""
log "2: a tap by text on Offline went in and was counted"
passes by-id "$HEAD
- tapOn: { id: chip-offline }
- assertVisible: \"offline taps: 1\""
log "3: a tap by id on chip-offline went in and was counted"
passes cut-by-the-edge "$HEAD
- tapOn: { id: chip-dwell time }
- assertVisible: \"dwell taps: 1\""
log "4: a tap by id on a chip cut by the screen's edge went in and was counted"
log "C3-H-PASS (a chip taller than its scroll view takes a tap)"
