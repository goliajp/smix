#!/usr/bin/env bash
# One pass over the command line as 27 spells it, on a device of each
# platform: every command names its device with `--device`, its runner
# with `--runner-port`, an app with `--app`, a platform with `--platform`,
# a direction with `--direction`, a wait with `--timeout-ms`.
#
# A spelling that parses and reaches nothing would pass a help-text check,
# so each state-changing command is followed by a reading that does not
# come from it: simctl or adb for the device and the app, `/health` for
# the runner, the fixture's own label for a tap, a row's position for a
# swipe and for a flow's bare `scroll`, which prints how far its row went
# as one `scroll:` line per platform. `wait-for --timeout-ms 1500` on an
# element that is not there exits 1 after at least 1.5 s and under 5 s.
# On Android the three screen reads are asked once more by serial with
# `--platform android`, from a machine directory in which that serial was
# never registered.
#
# Only E2E_ANDROID and E2E_IOS are driven, both off on arrival and both
# off again at the end; the emulator goes first and is shut down before
# the simulator boots. Exit 0 judged and passed, 1 judged and failed,
# 2 could not judge.
set -uo pipefail

# a suite is a place nobody names a phone
unset SMIX_E2E_PHYSICAL_ANDROID SMIX_E2E_PHYSICAL_IOS

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
source "$ROOT/scripts/lib/e2e-binary.sh"
source "$ROOT/scripts/lib/gate-port.sh"
source "$ROOT/scripts/lib/deadline.sh"
# shellcheck source=../lib/e2e-devices.sh
source "$ROOT/scripts/lib/e2e-devices.sh"

AND="$E2E_ANDROID"
IOS="$E2E_IOS"
AND_PORT="$SMIX_RUNNER_PORT"
gate_free_port IOS_PORT
AND_APPID="dev.smix.fixture"
IOS_APPID="jp.golia.smix.fixture"
APK="$ROOT/test-fixtures/android-app/app/build/outputs/apk/debug/app-debug.apk"
APP="$ROOT/test-fixtures/demo-app/build/SmixFixture.app"
GONE="c10-never-there"

log()  { printf '[c10-spelling] %s\n' "$*" >&2; }
step() { log "--- $*"; }
fail() { printf '[c10-spelling] FAIL: %s\n' "$*" >&2; exit 1; }
cannot_judge() { printf '[c10-spelling] CANNOT JUDGE: %s\n' "$*" >&2; exit 2; }

WORK="$(mktemp -d)"
SERIAL="" UDID="" AND_UP=0 IOS_UP=0 AND_WE_BOOTED=0 IOS_WE_BOOTED=0 AND_INSTALLED=0 IOS_INSTALLED=0
# $1 what was not done, then the command; a teardown step that fails says so
or_warn() {
  local what="$1" said
  shift
  if ! said="$("$@" 2>&1)"; then printf 'warning: %s:\n%s\n' "$what" "$said" >&2; fi
}
cleanup() {
  if [ "$AND_UP" = 1 ]; then
    or_warn "the Android runner was not stopped" \
      "$SMIX" runner down --platform android --device "$SERIAL" --runner-port "$AND_PORT"
  fi
  if [ "$IOS_UP" = 1 ]; then
    or_warn "the iOS runner was not stopped" "$SMIX" runner down --device "$UDID" --runner-port "$IOS_PORT"
  fi
  if [ "$AND_INSTALLED" = 1 ]; then
    or_warn "$AND_APPID was not taken off $SERIAL" "$SMIX" sim uninstall --device "$SERIAL" --app "$AND_APPID"
  fi
  if [ "$IOS_INSTALLED" = 1 ]; then
    or_warn "$IOS_APPID was not taken off $UDID" "$SMIX" sim uninstall --device "$UDID" --app "$IOS_APPID"
  fi
  if [ "$AND_WE_BOOTED" = 1 ]; then
    or_warn "$AND was not shut down" "$SMIX" sim shutdown --device "$AND"
  fi
  if [ "$IOS_WE_BOOTED" = 1 ] && [ "$(simulator_state "$UDID")" = Booted ]; then
    or_warn "$UDID was not shut down" "$SMIX" sim shutdown --device "$UDID"
  fi
  rm -rf "${WORK:?}"
}
trap cleanup EXIT

# `smix …` under a deadline, output in $WORK/$1.out and .err; a command
# that ran out of time says nothing about the spelling. $1 name, $2 seconds.
ran() {
  local name="$1" secs="$2" rc
  shift 2
  with_deadline "$secs" "$SMIX" "$@" >"$WORK/$name.out" 2>"$WORK/$name.err" </dev/null
  rc=$?
  [ "$rc" != "$DEADLINE_STATUS" ] || cannot_judge "smix $* did not return in $secs s"
  return "$rc"
}
# the same, and anything but exit 0 is the spelling failing
must() {
  local name="$1" rc
  ran "$@"
  rc=$?
  shift 2
  [ "$rc" = 0 ] || fail "smix $* exited $rc:
$(cat "$WORK/$name.out" "$WORK/$name.err")"
}
# $1 seconds, then a command: again and again until it succeeds
until_ok() {
  local end=$((SECONDS + $1))
  shift
  while ! "$@"; do
    [ "$SECONDS" -lt "$end" ] || return 1
    sleep 0.5
  done
}
health_answers() { curl -s -m 3 -o /dev/null "http://127.0.0.1:$1/health"; }
health_silent() { ! health_answers "$1"; }

# $1 a tree's JSON, $2 an id → `<y> <height> <what it says>` for the first
# element carrying the id, nothing when there is none
element_in() {
  python3 -c '
import json, sys
def walk(n):
    if (n.get("identifier") or "").split("/")[-1] == sys.argv[2]:
        b = n["bounds"]
        said = n.get("label") or n.get("title") or n.get("text") or n.get("value") or ""
        print("%d %d %s" % (round(b["y"]), round(b["h"]), said))
        sys.exit(0)
    for c in n.get("children") or []:
        walk(c)
walk(json.load(open(sys.argv[1]))["root"])' "$1" "$2"
}
# $1 `describe --json` output, $2 an id, $3 what it must say; prints how
# many elements were listed, fails when the one asked for is not among them
described_as() {
  python3 -c '
import json, sys
elements = json.load(open(sys.argv[1]))["elements"]
hit = [e for e in elements if (e.get("id") or "").split("/")[-1] == sys.argv[2]]
if not hit:
    sys.exit("%d element(s), none with id %s" % (len(elements), sys.argv[2]))
if sys.argv[3] not in [v for v in hit[0].values() if isinstance(v, str)]:
    sys.exit("%s is described as %s, which does not say %r" % (sys.argv[2], json.dumps(hit[0]), sys.argv[3]))
print(len(elements))' "$1" "$2" "$3"
}

# $1 a tree's JSON → `<N> <y>` for the scroll_row_N drawn lowest while
# still whole on the screen, nothing when no row is
row_low_in() {
  python3 -c '
import json, sys
root = json.load(open(sys.argv[1]))["root"]
floor = root["bounds"]["y"] + root["bounds"]["h"]
rows = []
def walk(n):
    name = (n.get("identifier") or "").split("/")[-1]
    b = n.get("bounds")
    if name.startswith("scroll_row_") and name[11:].isdigit() and b and b["h"] > 0 and b["y"] + b["h"] <= floor:
        rows.append((round(b["y"]), int(name[11:])))
    for c in n.get("children") or []:
        walk(c)
walk(root)
if rows:
    y, n = max(rows)
    print("%d %d" % (n, y))' "$1"
}

# The screen half, the same on both platforms: the two fixtures carry the
# same scrolling screen (`scroll_row_N` under a `scroll_result` that says
# which row was tapped). $1 platform, $2 device, $3 runner port, $4 the
# selector that opens the scrolling screen, $5 an id on the first screen,
# $6 the app's id.
screen_walk() {
  local p="$1" dev="$2" port="$3" open="$4" first="$5" appid="$6" at y0 now took rc n row top y1
  # the tree of the screen as it is now, into $WORK/$p-tree.out
  look() { ran "$p-tree" 120 tree --json --device "$dev" --runner-port "$port"; }
  says() { look && [ "$(element_in "$WORK/$p-tree.out" scroll_result | cut -d' ' -f3-)" = "$1" ]; }
  row_drawn() { look && at="$(element_in "$WORK/$p-tree.out" scroll_row_0)" && [ -n "$at" ] && [ "$(echo "$at" | cut -d' ' -f2)" -gt 0 ]; }
  # the first row is higher than it was, or has left the tree by the top
  row_went_up() { look && now="$(element_in "$WORK/$p-tree.out" scroll_row_0 | cut -d' ' -f1)" && { [ -z "$now" ] || [ "$now" -lt "$y0" ]; }; }

  step "$p: find and tree --runner-port $port"
  must "$p-arrive" 60 wait-for "id:$first" --timeout-ms 30000 --device "$dev" --runner-port "$port"
  must "$p-find" 60 find "id:$first" --device "$dev" --runner-port "$port"
  grep -qx 'exists=true' "$WORK/$p-find.out" || fail "$p: find id:$first did not answer exists=true: $(cat "$WORK/$p-find.out")"
  must "$p-find-gone" 60 find "id:$GONE" --device "$dev" --runner-port "$port"
  grep -qx 'exists=false' "$WORK/$p-find-gone.out" || fail "$p: find id:$GONE did not answer exists=false: $(cat "$WORK/$p-find-gone.out")"
  look || fail "$p: tree --json exited $?: $(cat "$WORK/$p-tree.err")"
  [ -n "$(element_in "$WORK/$p-tree.out" "$first")" ] || fail "$p: the tree has no $first, which find just said exists"
  [ -z "$(element_in "$WORK/$p-tree.out" scroll_row_0)" ] || fail "$p: scroll_row_0 is on the first screen already; the tap below would show nothing"

  step "$p: tap $open, then tap id:scroll_row_0"
  must "$p-open" 60 tap "$open" --device "$dev" --runner-port "$port"
  must "$p-arrived" 60 wait-for id:scroll_row_0 --timeout-ms 20000 --device "$dev" --runner-port "$port"
  if [ "$p" = android ]; then
    until_ok 15 resumed_has ".ScrollActivity" || fail "android: tap $open exited 0 and the device resumed $(resumed_line)"
  fi
  until_ok 15 row_drawn || fail "$p: tap $open exited 0 and the tree has no drawn scroll_row_0"
  says "nothing tapped" || fail "$p: scroll_result does not say \"nothing tapped\" before any row was tapped: $(element_in "$WORK/$p-tree.out" scroll_result)"
  must "$p-tap" 60 tap id:scroll_row_0 --device "$dev" --runner-port "$port"
  until_ok 15 says "tapped 0" || fail "$p: tap id:scroll_row_0 exited 0 and the fixture says \"$(element_in "$WORK/$p-tree.out" scroll_result | cut -d' ' -f3-)\""

  step "$p: describe --platform $p and system-popups --platform $p"
  must "$p-describe" 120 describe --json --platform "$p" --device "$dev" --runner-port "$port"
  n="$(described_as "$WORK/$p-describe.out" scroll_result "tapped 0" 2>&1)" || fail "$p: describe --platform $p: $n"
  must "$p-popups" 60 system-popups --json --platform "$p" --device "$dev" --runner-port "$port"
  python3 -c 'import json, sys; sys.exit(not isinstance(json.load(open(sys.argv[1]))["popups"], list))' "$WORK/$p-popups.out" \
    || fail "$p: system-popups --json did not print its popups as a list: $(head -c 300 "$WORK/$p-popups.out")"
  log "$p: describe listed $n element(s) with scroll_result saying \"tapped 0\"; system-popups answered a list"

  # A flow's bare `scroll` looks down, so the content goes up. It is read
  # on the row lowest on the screen, which is still on it afterwards: the
  # line printed is a distance, the same on two builds that make the same
  # gesture. Then the list is put back at its top for the swipe below.
  step "$p: run a flow whose one step is a bare scroll"
  row_drawn || fail "$p: scroll_row_0 is not in the tree before the scroll"
  top="$(echo "$at" | cut -d' ' -f1)"
  at="$(row_low_in "$WORK/$p-tree.out")"
  [ -n "$at" ] || fail "$p: the tree has no scroll_row_N drawn whole on the screen"
  row="${at%% *}"
  y0="${at#* }"
  row_at() { look && element_in "$WORK/$p-tree.out" "scroll_row_$row" | cut -d' ' -f1; }
  row_rests() { y1="$(row_at)" && [ -n "$y1" ] && sleep 0.5 && [ "$(row_at)" = "$y1" ]; }
  row_scrolled_up() { row_rests && [ "$y1" -lt "$y0" ]; }
  back_at_top() { look && [ "$(element_in "$WORK/$p-tree.out" scroll_row_0 | cut -d' ' -f1)" = "$top" ]; }
  printf 'appId: %s\n---\n- scroll\n' "$appid" >"$WORK/$p-scroll.yaml"
  must "$p-scroll" 120 run --device "$dev" --runner-port "$port" --no-launch "$WORK/$p-scroll.yaml"
  until_ok 15 row_scrolled_up || fail "$p: a flow's bare scroll exited 0 and scroll_row_$row went from y=$y0 to y=${y1:-out of the tree}, which is not up"
  log "scroll: $p scroll_row_$row y $y0 -> $y1"
  n=0
  until until_ok 3 back_at_top; do
    [ "$n" -lt 4 ] || cannot_judge "$p: the list did not come back to its top (scroll_row_0 at y=$top) after the scroll"
    must "$p-back" 60 swipe --direction down --device "$dev" --runner-port "$port"
    n=$((n + 1))
  done

  # `--direction` is the way the finger moves. The list is at its top, so
  # only a finger travelling up moves it: the content follows the finger and
  # the first row ends higher or off the screen. `down` would pull at a list
  # that has nowhere to go

  step "$p: swipe --direction up"
  row_drawn || fail "$p: scroll_row_0 is not in the tree before the swipe"
  y0="$(echo "$at" | cut -d' ' -f1)"
  must "$p-swipe" 60 swipe --direction up --device "$dev" --runner-port "$port"
  until_ok 15 row_went_up || fail "$p: swipe --direction up exited 0 and scroll_row_0 went from y=$y0 to y=${now:-?}, which is not up"
  log "$p: swipe --direction up took scroll_row_0 from y=$y0 to ${now:+y=}${now:-out of the tree}"

  step "$p: wait-for --timeout-ms 1500 on $GONE"
  python3 -c '
import subprocess, sys, time
t = time.monotonic()
try:
    rc = subprocess.call(sys.argv[2:], stdin=subprocess.DEVNULL, timeout=60)
except subprocess.TimeoutExpired:
    rc = 142
open(sys.argv[1], "w").write("%.3f" % (time.monotonic() - t))
sys.exit(rc)' "$WORK/$p-wait.took" "$SMIX" wait-for "id:$GONE" --timeout-ms 1500 --device "$dev" --runner-port "$port" \
    >"$WORK/$p-wait.out" 2>"$WORK/$p-wait.err"
  rc=$?
  took="$(cat "$WORK/$p-wait.took")"
  [ "$rc" != "$DEADLINE_STATUS" ] || cannot_judge "$p: wait-for --timeout-ms 1500 did not return in 60 s"
  [ "$rc" = 1 ] || fail "$p: wait-for id:$GONE --timeout-ms 1500 exited $rc, not 1: $(cat "$WORK/$p-wait.err")"
  python3 -c 'import sys; sys.exit(not 1.5 <= float(sys.argv[1]) < 5)' "$took" \
    || fail "$p: wait-for --timeout-ms 1500 took $took s; a 1500 ms wait takes at least 1.5 s and under 5 s"
  log "$p: wait-for --timeout-ms 1500 exited 1 after $took s"
}

# ---- Android ---------------------------------------------------------------
adb_lists() { adb devices 2>/dev/null | awk -v s="$1" '$1 == s { f = 1 } END { exit !f }'; }
adb_gone() { ! adb_lists "$1"; }
resumed_line() { with_deadline 10 adb -s "$SERIAL" shell dumpsys activity activities 2>/dev/null | tr -d '\r' | grep -m1 'ResumedActivity:'; }
resumed_has() { case "$(resumed_line)" in *"$1"*) return 0 ;; *) return 1 ;; esac; }
and_installed() { case "$(adb -s "$SERIAL" shell pm path "$AND_APPID" 2>/dev/null)" in package:*) return 0 ;; *) return 1 ;; esac; }

android_leg() {
  local pre was n iso
  step "android: sim boot --device $AND"
  command -v adb >/dev/null 2>&1 || cannot_judge "no adb on PATH"
  [ -f "$APK" ] || cannot_judge "no fixture apk — run: bash scripts/dev/build-android-fixture.sh"
  # an AVD that is off resolves to nothing, and has no run to end
  pre="$("$SMIX" sim resolve --device "$AND" 2>/dev/null | tail -1)"
  case "$pre" in
    emulator-*) adb_gone "$pre" || cannot_judge "$AND ($pre) is running on arrival — this boots it from nothing" ;;
  esac
  AND_WE_BOOTED=1
  must and-boot 900 sim boot --device "$AND" --wait-ms 600000
  SERIAL="$(sed -n 's/^booted: \(emulator-[0-9]*\).*/\1/p' "$WORK/and-boot.out" | tail -1)"
  case "$SERIAL" in
    emulator-*) ;;
    *) fail "android: sim boot printed no \`booted: emulator-…\` line: $(cat "$WORK/and-boot.out")" ;;
  esac
  [ "$(adb -s "$SERIAL" get-state 2>/dev/null)" = device ] || fail "android: sim boot exited 0 and adb does not have $SERIAL as a device"
  e2e_yield_if_held "$SERIAL"
  was="$(e2e_android_screen_problem_of "$SERIAL")"
  [ -z "$was" ] || cannot_judge "$SERIAL cannot show an app: $was"

  step "android: sim install --device, sim launch --device --app"
  was=1; and_installed || was=0
  must and-install 180 sim install --device "$AND" "$APK"
  [ "$was" = 1 ] || AND_INSTALLED=1
  and_installed || fail "android: sim install exited 0 and pm has no path for $AND_APPID"
  [ "$was" = 0 ] || log "android: $AND_APPID was there on arrival, so pm answering says less; it is left installed"
  must and-launch 120 sim launch --device "$SERIAL" --app "$AND_APPID"
  until_ok 20 resumed_has " $AND_APPID/" || fail "android: sim launch exited 0 and the device resumed $(resumed_line)"

  step "android: runner up --device --app --runner-port $AND_PORT"
  must and-up 300 runner up --device "$AND" --platform android --app "$AND_APPID" --runner-port "$AND_PORT"
  AND_UP=1
  health_answers "$AND_PORT" || fail "android: runner up exited 0 and nothing answers /health on $AND_PORT"

  screen_walk android "$SERIAL" "$AND_PORT" label:open-scroll fixture_submit "$AND_APPID"

  step "android: the three screen reads by serial with --platform android, the serial never registered"
  iso="$WORK/unregistered"
  mkdir -p "$iso/machine" "$iso/cwd"
  unregistered() { (cd "$iso/cwd" && export SMIX_MACHINE_DIR="$iso/machine" && with_deadline 120 "$SMIX" "$@" </dev/null); }
  unregistered sim list --registered --json >"$WORK/and-rows.out" 2>"$WORK/and-rows.err" \
    || fail "android: sim list --registered in a new machine directory exited $?: $(cat "$WORK/and-rows.err")"
  n="$(python3 -c 'import json, sys; print(sum(1 for r in json.load(open(sys.argv[1]))["devices"] if r["udid"] == sys.argv[2]))' "$WORK/and-rows.out" "$SERIAL")" \
    || fail "android: sim list --registered --json did not print rows: $(head -c 300 "$WORK/and-rows.out")"
  [ "$n" = 0 ] || fail "android: $SERIAL is registered in a machine directory made a moment ago ($n row(s))"
  unregistered find id:scroll_result --device "$SERIAL" --platform android --runner-port "$AND_PORT" >"$WORK/and-u-find.out" 2>"$WORK/and-u-find.err" \
    || fail "android: find --platform android on an unregistered $SERIAL exited $?: $(cat "$WORK/and-u-find.err")"
  grep -qx 'exists=true' "$WORK/and-u-find.out" || fail "android: find --platform android did not answer exists=true: $(cat "$WORK/and-u-find.out")"
  unregistered tree --json --device "$SERIAL" --platform android --runner-port "$AND_PORT" >"$WORK/and-u-tree.out" 2>"$WORK/and-u-tree.err" \
    || fail "android: tree --platform android on an unregistered $SERIAL exited $?: $(cat "$WORK/and-u-tree.err")"
  [ -n "$(element_in "$WORK/and-u-tree.out" scroll_result)" ] || fail "android: tree --platform android has no scroll_result"
  unregistered describe --json --device "$SERIAL" --platform android --runner-port "$AND_PORT" >"$WORK/and-u-describe.out" 2>"$WORK/and-u-describe.err" \
    || fail "android: describe --platform android on an unregistered $SERIAL exited $?: $(cat "$WORK/and-u-describe.err")"
  n="$(described_as "$WORK/and-u-describe.out" scroll_result "tapped 0" 2>&1)" || fail "android: describe --platform android: $n"
  log "android: find, tree and describe answered for $SERIAL with no registration"

  step "android: runner cycle --device is refused by name, runner down --device, sim shutdown --device"
  if ran and-cycle 60 runner cycle --device "$SERIAL" --platform android; then
    fail "android: runner cycle exited 0, and the Android runner has nothing to cycle: $(cat "$WORK/and-cycle.out")"
  fi
  grep -qF "cannot do this: cycling restarts the xcodebuild test host" "$WORK/and-cycle.err" || fail "android: runner cycle did not say why it does nothing here: $(cat "$WORK/and-cycle.err")"
  health_answers "$AND_PORT" || fail "android: the refused runner cycle left nothing answering /health on $AND_PORT"
  must and-down 120 runner down --platform android --device "$SERIAL" --runner-port "$AND_PORT"
  AND_UP=0
  until_ok 15 health_silent "$AND_PORT" || fail "android: runner down exited 0 and /health still answers on $AND_PORT"
  if [ "$AND_INSTALLED" = 1 ]; then
    must and-uninstall 120 sim uninstall --device "$SERIAL" --app "$AND_APPID"
    AND_INSTALLED=0
    if and_installed; then fail "android: sim uninstall exited 0 and pm still has a path for $AND_APPID"; fi
  fi
  must and-shutdown 180 sim shutdown --device "$AND"
  AND_WE_BOOTED=0
  until_ok 60 adb_gone "$SERIAL" || fail "android: sim shutdown exited 0 and adb still lists $SERIAL"
  log "android: every command answered, and $AND is off again"
}

# ---- iOS -------------------------------------------------------------------
ios_installed() { xcrun simctl get_app_container "$UDID" "$IOS_APPID" app >/dev/null 2>&1; }
# launchd's whole answer first: a grep that stops at its first match ends the pipe under the listing
ios_running() {
  xcrun simctl spawn "$UDID" launchctl list >"$WORK/ios-launchd.out" 2>/dev/null || return 1
  grep -q "^[0-9][0-9]*[[:space:]].*UIKitApplication:$IOS_APPID\[" "$WORK/ios-launchd.out"
}

ios_leg() {
  local state was
  step "ios: sim boot --device $IOS"
  command -v xcrun >/dev/null 2>&1 || cannot_judge "no xcrun"
  [ -d "$APP" ] || cannot_judge "no iOS fixture — run: bash scripts/dev/build-fixture-app.sh"
  UDID="$("$SMIX" sim resolve --device "$IOS" 2>/dev/null | tail -1)" || cannot_judge "no iOS simulator registered as $IOS"
  [ -n "$UDID" ] || cannot_judge "$IOS resolves to nothing"
  e2e_yield_if_held "$UDID"
  state="$(simulator_state "$UDID")"
  [ "$state" = Shutdown ] || cannot_judge "$UDID is $state on arrival — this boots it from nothing"
  IOS_WE_BOOTED=1
  must ios-boot 900 sim boot --device "$UDID" --wait-ms 600000
  [ "$(simulator_state "$UDID")" = Booted ] || fail "ios: sim boot exited 0 and $UDID is $(simulator_state "$UDID")"

  step "ios: sim install --device, sim launch --device --app"
  was=1; ios_installed || was=0
  must ios-install 180 sim install --device "$UDID" "$APP"
  [ "$was" = 1 ] || IOS_INSTALLED=1
  ios_installed || fail "ios: sim install exited 0 and simctl has no container for $IOS_APPID"
  [ "$was" = 0 ] || log "ios: $IOS_APPID was there on arrival, so simctl answering says less; it is left installed"
  if ios_running; then fail "ios: $IOS_APPID runs before anything launched it"; fi
  must ios-launch 120 sim launch --device "$UDID" --app "$IOS_APPID"
  until_ok 20 ios_running || fail "ios: sim launch exited 0 and launchd on $UDID has no $IOS_APPID running"

  step "ios: runner up --device --app --runner-port $IOS_PORT"
  must ios-up 600 runner up --device "$UDID" --app "$IOS_APPID" --runner-port "$IOS_PORT"
  IOS_UP=1
  health_answers "$IOS_PORT" || fail "ios: runner up exited 0 and nothing answers /health on $IOS_PORT"

  screen_walk ios "$UDID" "$IOS_PORT" id:fixture-open-scroll fixture-submit "$IOS_APPID"

  step "ios: runner cycle --device, runner down --device, sim shutdown --device"
  must ios-cycle 300 runner cycle --device "$UDID"
  grep -qF "udid=$UDID port=$IOS_PORT" "$WORK/ios-cycle.out" || fail "ios: runner cycle --device $UDID did not cycle the runner on $IOS_PORT: $(cat "$WORK/ios-cycle.out")"
  until_ok 60 health_answers "$IOS_PORT" || fail "ios: runner cycle exited 0 and nothing answers /health on $IOS_PORT"
  until_ok 60 ran ios-cycled 120 tree --json --device "$UDID" --runner-port "$IOS_PORT" \
    || fail "ios: after runner cycle the runner serves no tree: $(cat "$WORK/ios-cycled.err")"
  must ios-down 120 runner down --device "$UDID" --runner-port "$IOS_PORT"
  IOS_UP=0
  until_ok 15 health_silent "$IOS_PORT" || fail "ios: runner down exited 0 and /health still answers on $IOS_PORT"
  if [ "$IOS_INSTALLED" = 1 ]; then
    must ios-uninstall 120 sim uninstall --device "$UDID" --app "$IOS_APPID"
    IOS_INSTALLED=0
    if ios_installed; then fail "ios: sim uninstall exited 0 and simctl still has a container for $IOS_APPID"; fi
  fi
  must ios-shutdown 180 sim shutdown --device "$UDID"
  IOS_WE_BOOTED=0
  [ "$(simulator_state "$UDID")" = Shutdown ] || fail "ios: sim shutdown exited 0 and $UDID is $(simulator_state "$UDID")"
  log "ios: every command answered, and $UDID is off again"
}

# the emulator goes before the simulator boots: a 24 GB host has room for one
android_leg
ios_leg

echo "C10-SPELLING-PASS"
