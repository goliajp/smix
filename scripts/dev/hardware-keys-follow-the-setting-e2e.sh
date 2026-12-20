#!/usr/bin/env bash
# A hardware keyboard on an iPad simulator: connected is a setting, and keys
# follow it.
#
# An iPad app that follows the focus system is walked with Tab and the
# arrows and acted on with Return and Escape — keys that exist only while a
# keyboard is attached. The fixture's screen has three focusable views each
# in its own focus group, a row of three in one group, a text field, a
# Return key command and a layer Escape closes, and writes down what it
# received; every verdict below is read from those labels, next to what
# smix itself said.
#
# Off: tab is refused and names the setting, Return in an editing field is
# the software keyboard's key. On: Tab and Shift-Tab move focus between
# groups, arrows inside one, Return and Escape fire their key commands, and
# in an editing field Tab leaves it without typing anything. Off again: the
# software keyboard is back.
#
# The device is named by the caller (SMIX_HARDWARE_KEYS_IPAD): the focus system
# follows a keyboard on an iPad, and no default device of this suite is one.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source=../lib/e2e-binary.sh
source "$ROOT/scripts/lib/e2e-binary.sh"
source "$ROOT/scripts/lib/e2e-devices.sh"
# shellcheck source=../lib/gate-port.sh
source "$ROOT/scripts/lib/gate-port.sh"
gate_free_port IOS_PORT
APPID="jp.golia.smix.fixture"
FIXTURE="$ROOT/test-fixtures/demo-app/build/SmixFixture.app"
PROJECT="$ROOT/swift-bridge/SmixRunner.xcodeproj"
WORK="$(mktemp -d)"

log()  { printf '[hardware-keys] %s\n' "$*" >&2; }
fail() { printf '[hardware-keys] FAIL: %s\n' "$*" >&2; exit 1; }
cannot_judge() { printf '[hardware-keys] SKIP: %s\n' "$*" >&2; exit 2; }

UDID="" WE_BOOTED=0 WE_UPPED=0 WE_SET=0 WAS=off
cleanup() {
  if [ "$WE_SET" = 1 ]; then "$SMIX" sim settings --device "$UDID" "hardware-keyboard=$WAS" >/dev/null 2>&1 || true; fi
  if [ "$WE_UPPED" = 1 ]; then
    down="$("$SMIX" runner down --device "$UDID" --runner-port "$IOS_PORT" 2>&1)" \
      || printf '[hardware-keys] warning: the runner was not stopped: %s\n' "$down" >&2
  fi
  if [ "$WE_BOOTED" = 1 ]; then "$SMIX" sim shutdown --device "$UDID" >/dev/null 2>&1 || true; fi
  rm -rf "${WORK:?}"
}
trap cleanup EXIT

command -v xcrun >/dev/null 2>&1 || cannot_judge "no xcrun"
[ -n "${SMIX_HARDWARE_KEYS_IPAD:-}" ] || cannot_judge "name an iPad simulator in SMIX_HARDWARE_KEYS_IPAD"
UDID="$("$SMIX" sim resolve --device "$SMIX_HARDWARE_KEYS_IPAD" 2>/dev/null | tr -d '[:space:]')" || true
[ -n "$UDID" ] || cannot_judge "no simulator resolves '$SMIX_HARDWARE_KEYS_IPAD'"
[ -d "$FIXTURE" ] || fail "no iOS fixture at $FIXTURE (bash scripts/dev/build-fixture-app.sh)"

if [ "$(simulator_state "$UDID")" != Booted ]; then
  WE_BOOTED=1
  "$SMIX" sim boot --device "$UDID" >"$WORK/boot.log" 2>&1 || fail "boot: $(tail -3 "$WORK/boot.log")"
fi
case "$(xcrun simctl getenv "$UDID" SIMULATOR_MODEL_IDENTIFIER 2>/dev/null)" in
  iPad*) : ;;
  *) cannot_judge "$UDID is not an iPad simulator" ;;
esac
"$SMIX" sim install --device "$UDID" "$FIXTURE" >"$WORK/install.log" 2>&1 || fail "install: $(tail -3 "$WORK/install.log")"
xcrun simctl terminate "$UDID" "$APPID" >/dev/null 2>&1 || true
xcrun simctl launch "$UDID" "$APPID" -hardware-keys >"$WORK/launch.log" 2>&1 || fail "launch: $(tail -3 "$WORK/launch.log")"
"$SMIX" runner up --device "$UDID" --app "$APPID" --no-launch --runner-port "$IOS_PORT" \
  --runner-project "$PROJECT" >"$WORK/up.log" 2>&1 || fail "runner up: $(tail -5 "$WORK/up.log")"
WE_UPPED=1
on() { "$SMIX" "$@" --device "$UDID" --runner-port "$IOS_PORT"; }
relaunch() {
  xcrun simctl launch --terminate-running-process "$UDID" "$APPID" -hardware-keys >"$WORK/launch.log" 2>&1 \
    || fail "launch: $(tail -3 "$WORK/launch.log")"
  says hk_focus "focus none" "a fresh launch"
}

# label <identifier>: what the app wrote in that label, read from the tree
label() {
  on tree --json 2>/dev/null | python3 -c '
import json, sys
want = sys.argv[1]
def walk(n):
    if n.get("identifier") == want:
        print(n.get("label") or "")
        return True
    return any(walk(c) for c in n.get("children", []))
walk(json.load(sys.stdin)["root"]) or print("no " + want + " on screen")' "$1"
}
# says <identifier> <text>: the label reads <text> within five seconds
says() {
  local got="" n=0
  while [ "$n" -lt 10 ]; do
    got="$(label "$1")"
    [ "$got" = "$2" ] && return 0
    sleep 0.5; n=$((n + 1))
  done
  fail "$3: the app's $1 reads '$got', not '$2'"
}
# has <identifier> <text>: the label contains <text> within five seconds
has() {
  local got="" n=0
  while [ "$n" -lt 10 ]; do
    got="$(label "$1")"
    case "$got" in *"$2"*) return 0 ;; esac
    sleep 0.5; n=$((n + 1))
  done
  fail "$3: the app's $1 reads '$got', which has no '$2'"
}
# field <jq-like python expr over r> <file>: one value of a result object
field() { python3 -c 'import json, sys; r = json.load(open(sys.argv[2])); print(eval(sys.argv[1]))' "$1" "$2"; }
# setting <on|off>: set it and hold the result to what was asked
setting() {
  "$SMIX" sim settings --device "$UDID" "hardware-keyboard=$1" --json >"$WORK/set.json" 2>"$WORK/set.err" \
    || fail "hardware-keyboard=$1: $(tail -3 "$WORK/set.err")"
  WE_SET=1
  [ "$(field 'r["verified"]' "$WORK/set.json")" = True ] \
    || fail "hardware-keyboard=$1 was not read back: $(cat "$WORK/set.json")"
  local want=False; [ "$1" = off ] || want=True
  [ "$(field 'r["after"]["settings"]["hardware-keyboard"]' "$WORK/set.json")" = "$want" ] \
    || fail "hardware-keyboard=$1 reads otherwise: $(cat "$WORK/set.json")"
}
# press <key> <identifier the focus must be on afterwards>
press() {
  on press-key "$1" --json >"$WORK/key.json" 2>"$WORK/key.err" || fail "press-key $1: $(tail -3 "$WORK/key.err")"
  [ "$(field 'r["after"]["sentAs"]' "$WORK/key.json")" = "hardware key" ] \
    || fail "press-key $1 was not sent as a hardware key: $(cat "$WORK/key.json")"
  [ "$(field '(r["after"]["focused"] or {}).get("identifier")' "$WORK/key.json")" = "$2" ] \
    || fail "press-key $1 says the focus is not on $2: $(cat "$WORK/key.json")"
  says hk_focus "focus $2" "press-key $1"
}
refused() {
  local rc=0
  on press-key "$1" >"$WORK/refused.log" 2>&1 || rc=$?
  [ "$rc" -ne 0 ] || fail "press-key $1 with no keyboard connected was reported as pressed"
  grep -q "hardware-keyboard=on" "$WORK/refused.log" \
    || fail "the refusal of $1 does not name the setting: $(cat "$WORK/refused.log")"
}

# what the device had before this script set anything, to say and to put back
was="$("$SMIX" sim settings --device "$UDID" --json 2>/dev/null | python3 -c '
import json, sys
v = json.load(sys.stdin).get("settings", {}).get("hardware-keyboard")
print("unread" if v is None else ("on" if v else "off"))' 2>/dev/null || echo unread)"
log "before anything was set, the hardware keyboard reads: $was"
[ "$was" != on ] || WAS=on

log "off: tab and a combination are refused, Return in a field is the software keyboard's"
setting off
refused tab
refused shift+tab
on tap id:hk_field >/dev/null 2>&1 || fail "tap hk_field"
on fill id:hk_field --text ab >"$WORK/fill.log" 2>&1 || fail "fill: $(tail -3 "$WORK/fill.log")"
says hk_keyboard "keyboard shown" "with no hardware keyboard, an editing field"
on press-key return --json >"$WORK/key.json" 2>"$WORK/key.err" || fail "press-key return: $(tail -3 "$WORK/key.err")"
[ "$(field 'r["after"]["sentAs"]' "$WORK/key.json")" = "software keyboard" ] \
  || fail "press-key return with no keyboard connected was not the software keyboard's key: $(cat "$WORK/key.json")"
has hk_counts "submit 1" "Return in the editing field"
has hk_field_echo "field 2 [61 62]" "Return in the editing field typed something"
on tap id:hk_reset >/dev/null 2>&1 || fail "tap hk_reset"

log "on: Tab and Shift-Tab between groups, arrows inside one"
setting on
relaunch
press tab hk_one
[ "$(field 'r["verified"]' "$WORK/key.json")" = True ] || fail "a Tab that moved the focus is not verified: $(cat "$WORK/key.json")"
press tab hk_two
[ "$(field 'r["before"]["focused"]["identifier"]' "$WORK/key.json")" = hk_one ] \
  || fail "the second Tab does not say where the focus was: $(cat "$WORK/key.json")"
press shift+tab hk_one
press tab hk_two
press tab hk_three
press tab hk_row_a
press arrowRight hk_row_b
press arrowRight hk_row_c
press arrowLeft hk_row_b

log "on: Return and Escape reach their key commands"
has hk_counts "return 0 escape 0" "before Return"
on press-key return --json >"$WORK/key.json" 2>"$WORK/key.err" || fail "press-key return: $(tail -3 "$WORK/key.err")"
has hk_counts "return 1 escape 0" "Return with the focus on a view"
[ "$(field '(r["ok"], r["verified"], r["readOutcome"])' "$WORK/key.json")" = "(True, False, 'unread')" ] \
  || fail "a Return that moved no focus is not ok, unverified and unread: $(cat "$WORK/key.json")"
on tap id:hk_open >/dev/null 2>&1 || fail "tap hk_open"
has hk_counts "layer open" "the layer"
on press-key escape >/dev/null 2>"$WORK/key.err" || fail "press-key escape: $(tail -3 "$WORK/key.err")"
has hk_counts "return 1 escape 1" "Escape over the layer"
has hk_counts "layer closed" "Escape over the layer"

log "on: in an editing field a key types, Tab leaves, and the software keyboard stays away"
on tap id:hk_reset >/dev/null 2>&1 || fail "tap hk_reset"
on tap id:hk_field >/dev/null 2>&1 || fail "tap hk_field"
has hk_field_echo "editing true" "the tapped field"
says hk_keyboard "keyboard hidden" "with a hardware keyboard, an editing field"
on press-key space >/dev/null 2>"$WORK/key.err" || fail "press-key space: $(tail -3 "$WORK/key.err")"
has hk_field_echo "field 1 [20]" "Space in the editing field"
on press-key tab --json >"$WORK/key.json" 2>"$WORK/key.err" || fail "press-key tab: $(tail -3 "$WORK/key.err")"
has hk_field_echo "field 1 [20] editing false" "Tab out of the editing field"
[ "$(field '(r["after"]["focused"] or {}).get("identifier")' "$WORK/key.json")" != hk_field ] \
  || fail "Tab out of the field says the focus is still on it: $(cat "$WORK/key.json")"

log "off again: the software keyboard is back, and tab is refused"
setting off
on tap id:hk_reset >/dev/null 2>&1 || fail "tap hk_reset"
on tap id:hk_field >/dev/null 2>&1 || fail "tap hk_field"
says hk_keyboard "keyboard shown" "with the hardware keyboard off again, an editing field"
refused tab
[ "$WAS" = off ] || setting on
WE_SET=0

log "HARDWARE-KEYS-E2E-PASS on $UDID"
