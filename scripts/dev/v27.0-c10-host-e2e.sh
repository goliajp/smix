#!/usr/bin/env bash
# `--host`, from the machine a command is typed on: the files it writes
# come back, the files it reads go ahead, a flow that reaches outside its
# directory never leaves, and another version over there is said.
#
# Two machines. This one (the caller) has a smix and no simulator; the
# host is a Mac with one booted simulator that whoever started this
# script's counterpart there answers for. Nothing here boots, shuts down,
# erases or registers a device on the host.
#
#   v27.0-c10-host-e2e.sh --host <ssh name> --device <UDID> [--app <.app here>]
#
# The `.app` is the iOS fixture (test-fixtures/demo-app/build/SmixFixture.app
# on a Mac that built it), copied to this machine: a Linux caller cannot
# build it. `SMIX_C10_HOST_APP` names it as well. `SMIX_HOST_SMIX`, when
# the caller's environment sets it, is the smix the host runs.
#
# Four judgements, each read back by something other than the command:
#   a. `sim screenshot --host` leaves a PNG at the path given here, and
#      no file of that name in the host's staging directory
#   b. `sim install --host` of an `.app` here: the app is on the device
#   c. `run --host` of a flow naming `../…`: refused here, exit 2, the
#      reference named, and no staging directory made over there
#   d. a remote smix answering `--version` as 0.0.0: a note on stderr,
#      and the command does its work all the same
#
# Exit 0 judged and passed, 1 judged and failed, 2 could not judge (no
# host or device named, no `.app` given, the device held by somebody).
set -uo pipefail

# a suite is a place nobody names a phone
unset SMIX_E2E_PHYSICAL_ANDROID SMIX_E2E_PHYSICAL_IOS
# every call below names its host; one inherited would send the others
unset SMIX_HOST
# a port exported here travels with `--host`, and there it is somebody's
unset SMIX_RUNNER_PORT

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
source "$ROOT/scripts/lib/e2e-binary.sh"
source "$ROOT/scripts/lib/deadline.sh"
# shellcheck source=../lib/e2e-devices.sh
source "$ROOT/scripts/lib/e2e-devices.sh"

log()  { printf '[c10-host] %s\n' "$*" >&2; }
step() { log "--- $*"; }
fail() { printf '[c10-host] FAIL: %s\n' "$*" >&2; exit 1; }
cannot_judge() { printf '[c10-host] CANNOT JUDGE: %s\n' "$*" >&2; exit 2; }

HOST="" UDID="" APP="${SMIX_C10_HOST_APP:-}"
while [ $# -gt 0 ]; do
  case "$1" in
    --host) HOST="${2:-}"; shift 2 || cannot_judge "--host takes a name" ;;
    --device) UDID="${2:-}"; shift 2 || cannot_judge "--device takes a UDID" ;;
    --app) APP="${2:-}"; shift 2 || cannot_judge "--app takes a path" ;;
    *) cannot_judge "unknown argument $1 (usage: --host <ssh name> --device <UDID> [--app <.app>])" ;;
  esac
done
[ -n "$HOST" ] || cannot_judge "no --host named: this needs a second machine holding a booted simulator"
[ -n "$UDID" ] || cannot_judge "no --device named: the simulator on $HOST is its caller's to name"
[ -n "$APP" ] || cannot_judge "no .app given (--app or SMIX_C10_HOST_APP): copy test-fixtures/demo-app/build/SmixFixture.app here from a Mac that built it"
APP="${APP%/}"
[ -f "$APP/Info.plist" ] || cannot_judge "$APP is not an .app bundle (no Info.plist in it)"
command -v rsync >/dev/null 2>&1 || cannot_judge "no rsync here, and --host sends files with it"

# the remote smix as the caller named it; the stubs below stand in front of it
REAL_REMOTE="${SMIX_HOST_SMIX:-smix}"
case "$REAL_REMOTE" in
  *[[:space:]\']*) cannot_judge "SMIX_HOST_SMIX ($REAL_REMOTE) has a space or a quote in it" ;;
esac

hssh() { ssh -n -o BatchMode=yes "$HOST" "$@"; }

WORK="$(mktemp -d)"
HOST_WORK="" INSTALLED_BY_US=0 BUNDLE="" REMOTE_AS="" CALLER_PID=""

# The caller's smix under a deadline, as one process: perl sets the alarm
# and becomes smix, so `$!` is smix's own pid — the one `--host` names its
# staging directory after. $1 seconds, $2 stdout, $3 stderr, then smix's
# arguments; the status is smix's, or 142 past the deadline.
caller_smix() {
  local secs="$1" out="$2" err="$3"
  shift 3
  env ${REMOTE_AS:+"SMIX_HOST_SMIX=$REMOTE_AS"} \
    perl -e 'alarm shift @ARGV; exec @ARGV or die "cannot run $ARGV[0]: $!\n"' \
    "$secs" "$SMIX" "$@" >"$out" 2>"$err" </dev/null &
  CALLER_PID=$!
  wait "$CALLER_PID"
}

cleanup() {
  if [ "$INSTALLED_BY_US" = 1 ]; then
    REMOTE_AS=""
    if ! caller_smix 300 "$WORK/teardown.out" "$WORK/teardown.err" \
      sim uninstall --host "$HOST" --device "$UDID" --app "$BUNDLE"; then
      printf 'warning: %s was not taken off %s on %s:\n%s\n' "$BUNDLE" "$UDID" "$HOST" "$(cat "$WORK/teardown.err")" >&2
    fi
  fi
  if [ -n "$HOST_WORK" ]; then
    if ! said="$(hssh "rm -rf \"${HOST_WORK:?}\"" 2>&1)"; then
      printf 'warning: %s on %s was not removed: %s\n' "$HOST_WORK" "$HOST" "$said" >&2
    fi
  fi
  rm -rf "${WORK:?}"
}
trap cleanup EXIT

# $1 what ran, $2 its status, $3 its stderr file: a deadline or a dead ssh
# says nothing about the product
answered() {
  [ "$2" != "$DEADLINE_STATUS" ] || cannot_judge "$1 did not return in time"
  [ "$2" != 255 ] || cannot_judge "$1 could not reach $HOST over ssh: $(tail -3 "$3" | tr '\n' ' ')"
}

# $1 a file: prints "WIDTHxHEIGHT BYTES" when it is a PNG of some size
png_facts() {
  python3 -c '
import struct, sys
data = open(sys.argv[1], "rb").read()
if data[:8] != b"\x89PNG\r\n\x1a\n" or data[12:16] != b"IHDR":
    sys.exit("not a PNG: starts %r" % data[:16])
w, h = struct.unpack(">II", data[16:24])
if len(data) < 10000 or w < 100 or h < 100:
    sys.exit("a PNG of %dx%d in %d bytes is not a screen" % (w, h, len(data)))
print("%dx%d %d" % (w, h, len(data)))' "$1"
}

# the staging directories on the host, one name a line, after a line
# saying whether their root is there at all
staging_listing() {
  hssh 'd="$HOME/.cache/smix-host"; if [ -d "$d" ]; then echo "staging-root present"; ls -1 "$d"; else echo "staging-root absent"; fi'
}

# is $BUNDLE on the device: 0 yes, 1 no; asked through --host, of simctl
installed_on_host() {
  local rc
  caller_smix 300 "$WORK/installed.out" "$WORK/installed.err" \
    sim exec --host "$HOST" --device "$UDID" get_app_container "$BUNDLE" app
  rc=$?
  answered "sim exec get_app_container" "$rc" "$WORK/installed.err"
  [ "$rc" = 0 ] && grep -q '\.app$' "$WORK/installed.out"
}

step "the host $HOST, its simulator $UDID, and the two smix"
HOST_NAME="$(hssh hostname -s)" || cannot_judge "could not reach $HOST over ssh"
[ -n "$HOST_NAME" ] || cannot_judge "$HOST did not say its name"
OURS="$("$SMIX" --version | awk 'NR == 1 { print $2 }')"
[ -n "$OURS" ] || fail "the caller's smix ($SMIX) printed no version"
state="$(simulator_state "$UDID" hssh)" || cannot_judge "could not ask $HOST for its simulators"
[ "$state" = Booted ] || cannot_judge "$UDID is $state on $HOST: this drives a simulator somebody there already booted"
e2e_yield_if_held "$UDID" hssh "$REAL_REMOTE"
BUNDLE="$(python3 -c '
import plistlib, sys
print(plistlib.load(open(sys.argv[1], "rb"))["CFBundleIdentifier"])' "$APP/Info.plist")" \
  || cannot_judge "could not read the bundle id from $APP/Info.plist"
HOST_WORK="$(hssh 'mktemp -d "${TMPDIR:-/tmp}/smix-c10-host.XXXXXX"')" || cannot_judge "could not make a work directory on $HOST"
case "$HOST_WORK" in
  /*/smix-c10-host.*) ;;
  *) w="$HOST_WORK"; HOST_WORK=""; cannot_judge "$HOST answered '$w' for a work directory" ;;
esac
case "$HOST_WORK" in
  *[[:space:]]*) cannot_judge "the work directory on $HOST ($HOST_WORK) has a space in it, and a remote smix is named without quotes" ;;
esac
log "caller smix $OURS; $HOST calls itself $HOST_NAME; app $BUNDLE; work directory $HOST:$HOST_WORK"

# ---- a. a screenshot comes back ------------------------------------------
step "a. sim screenshot --host: the PNG is here, and not left over there"
SHOT_NAME="c10-host-shot-$$.png"
SHOT="$WORK/shots/$SHOT_NAME"
caller_smix 600 "$WORK/a.out" "$WORK/a.err" sim screenshot --host "$HOST" --device "$UDID" "$SHOT"
rc=$?
answered "sim screenshot --host" "$rc" "$WORK/a.err"
[ "$rc" = 0 ] || fail "a: sim screenshot --host $HOST exited $rc:
$(cat "$WORK/a.err")"
[ -f "$SHOT" ] || fail "a: sim screenshot --host exited 0 and nothing is at $SHOT:
$(cat "$WORK/a.out" "$WORK/a.err")"
facts="$(png_facts "$SHOT" 2>&1)" || fail "a: what came back to $SHOT is $facts"
listing="$(staging_listing)" || cannot_judge "a: could not list the staging directories on $HOST"
case "$listing" in
  "staging-root present"*) ;;
  *) fail "a: a screenshot came back and $HOST has no ~/.cache/smix-host — the staging directory is somewhere this does not look" ;;
esac
left="$(hssh "find \"\$HOME/.cache/smix-host\" -name '$SHOT_NAME'")" || cannot_judge "a: could not search the staging directories on $HOST"
[ -z "$left" ] || fail "a: the screenshot is still on $HOST after it came back: $left"
if printf '%s\n' "$listing" | grep -q "^$CALLER_PID-"; then
  fail "a: the staging directory of this command (pid $CALLER_PID) is still on $HOST:
$listing"
fi
if grep -q '^note: .* runs ' "$WORK/a.err"; then
  cannot_judge "$HOST's smix is not the caller's version, so the two halves are not one build: $(grep '^note: ' "$WORK/a.err")"
fi
log "a: $SHOT is a PNG ($facts bytes), nothing named $SHOT_NAME on $HOST"

# ---- b. an .app goes ahead -------------------------------------------------
step "b. sim install --host: $BUNDLE is on the device afterwards"
if installed_on_host; then
  log "b: $BUNDLE is on $UDID already; taking it off so the install is what puts it there"
  INSTALLED_BY_US=1
  caller_smix 300 "$WORK/b-off.out" "$WORK/b-off.err" sim uninstall --host "$HOST" --device "$UDID" --app "$BUNDLE"
  rc=$?
  answered "sim uninstall --host" "$rc" "$WORK/b-off.err"
  [ "$rc" = 0 ] || cannot_judge "b: could not take $BUNDLE off $UDID first (exit $rc): $(tail -3 "$WORK/b-off.err" | tr '\n' ' ')"
  if installed_on_host; then cannot_judge "b: $BUNDLE is still on $UDID after sim uninstall"; fi
fi
INSTALLED_BY_US=1
caller_smix 600 "$WORK/b.out" "$WORK/b.err" sim install --host "$HOST" --device "$UDID" "$APP"
rc=$?
answered "sim install --host" "$rc" "$WORK/b.err"
[ "$rc" = 0 ] || fail "b: sim install --host $HOST exited $rc:
$(cat "$WORK/b.err")"
installed_on_host || fail "b: sim install --host exited 0 and simctl on $HOST has no container for $BUNDLE on $UDID:
$(cat "$WORK/installed.err")"
log "b: simctl on $HOST answers $(cat "$WORK/installed.out")"

# ---- c. a flow that reaches outside its directory stays here ---------------
step "c. run --host of a flow naming ../shared/login.yaml: refused here, nothing made on $HOST"
mkdir -p "$WORK/flows/suite" "$WORK/flows/shared"
printf 'appId: %s\n---\n- launchApp\n' "$BUNDLE" >"$WORK/flows/shared/login.yaml"
OUTSIDE='- runFlow: ../shared/login.yaml'
printf 'appId: %s\n---\n%s\n' "$BUNDLE" "$OUTSIDE" >"$WORK/flows/suite/outside.yaml"
printf 'appId: %s\n---\n- runFlow: inner.yaml\n' "$BUNDLE" >"$WORK/flows/suite/inside.yaml"
printf 'appId: %s\n---\n- launchApp\n' "$BUNDLE" >"$WORK/flows/suite/inner.yaml"
before="$(staging_listing)" || cannot_judge "c: could not list the staging directories on $HOST"
# smix itself and not the judged wrapper: exit 2 before any step is the subject
caller_smix 120 "$WORK/c.out" "$WORK/c.err" run --host "$HOST" --device "$UDID" "$WORK/flows/suite/outside.yaml"
rc=$?
REFUSED_PID="$CALLER_PID"
[ "$rc" != "$DEADLINE_STATUS" ] || cannot_judge "c: run --host did not return in 120 s"
[ "$rc" = 2 ] || fail "c: run --host of a flow naming ../shared/login.yaml exited $rc, not 2:
$(cat "$WORK/c.out" "$WORK/c.err")"
grep -qF "error: --host:" "$WORK/c.err" || fail "c: the refusal is not said as \`error: --host:\`:
$(cat "$WORK/c.err")"
grep -qF -- "($OUTSIDE)" "$WORK/c.err" || fail "c: the refusal does not name the reference ($OUTSIDE):
$(cat "$WORK/c.err")"
after="$(staging_listing)" || cannot_judge "c: could not list the staging directories on $HOST"
case "$after" in
  "staging-root present"*) ;;
  *) fail "c: $HOST has no ~/.cache/smix-host although (a) and (b) staged there" ;;
esac
if printf '%s\n' "$after" | grep -q "^$REFUSED_PID-"; then
  fail "c: the refused command (pid $REFUSED_PID) made a staging directory on $HOST:
$after"
fi
new="$(comm -13 <(printf '%s\n' "$before" | sort) <(printf '%s\n' "$after" | sort))"
[ -z "$new" ] || log "c: staging directories that appeared meanwhile, none of them this command's: $(printf '%s' "$new" | tr '\n' ' ')"
# the other half: the same flow without the reference is staged, under the
# pid of the command that sent it — seen from the host while it is there
cat >"$WORK/smix-lists-staging" <<STUB
#!/bin/sh
[ "\${1:-}" = "--version" ] && exit 0
{ printf 'args: %s\n' "\$*"; ls -1 "\$HOME/.cache/smix-host"; } >'$HOST_WORK/staging-seen'
STUB
chmod +x "$WORK/smix-lists-staging"
rsync -a -e "ssh -o BatchMode=yes" "$WORK/smix-lists-staging" "$HOST:$HOST_WORK/" \
  || cannot_judge "c: could not put a stub in $HOST:$HOST_WORK"
REMOTE_AS="$HOST_WORK/smix-lists-staging"
caller_smix 600 "$WORK/c2.out" "$WORK/c2.err" run --host "$HOST" --device "$UDID" "$WORK/flows/suite/inside.yaml"
rc=$?
REMOTE_AS=""
answered "run --host of a flow inside its directory" "$rc" "$WORK/c2.err"
[ "$rc" = 0 ] || fail "c: run --host of a flow that stays inside its directory exited $rc before reaching $HOST:
$(cat "$WORK/c2.err")"
seen="$(hssh "cat '$HOST_WORK/staging-seen'")" || fail "c: the flow inside its directory never reached the smix on $HOST:
$(cat "$WORK/c2.err")"
printf '%s\n' "$seen" | grep -q "^$CALLER_PID-" \
  || fail "c: while the staged flow ran, $HOST listed no staging directory for pid $CALLER_PID — the listing cannot see what (c) says is absent:
$seen"
printf '%s\n' "$seen" | grep -q "^args: .*\.cache/smix-host/$CALLER_PID-[0-9]*/0/inside\.yaml" \
  || fail "c: the flow inside its directory was not handed to $HOST from its staging directory:
$seen"
log "c: exit 2 naming ($OUTSIDE); no $REFUSED_PID-* on $HOST, and $CALLER_PID-* was there for the flow that stays inside"

# ---- d. another version over there is said, and the work is done -----------
step "d. a remote smix answering --version as 0.0.0: a note, and the screenshot all the same"
cat >"$WORK/smix-other-version" <<STUB
#!/bin/sh
if [ "\${1:-}" = "--version" ]; then echo "smix 0.0.0 (stub)"; exit 0; fi
exec '$REAL_REMOTE' "\$@"
STUB
chmod +x "$WORK/smix-other-version"
rsync -a -e "ssh -o BatchMode=yes" "$WORK/smix-other-version" "$HOST:$HOST_WORK/" \
  || cannot_judge "d: could not put a stub in $HOST:$HOST_WORK"
SHOT_D="$WORK/shots/c10-host-shot-d-$$.png"
REMOTE_AS="$HOST_WORK/smix-other-version"
caller_smix 600 "$WORK/d.out" "$WORK/d.err" sim screenshot --host "$HOST" --device "$UDID" "$SHOT_D"
rc=$?
REMOTE_AS=""
answered "sim screenshot --host with another version over there" "$rc" "$WORK/d.err"
NOTE="note: $HOST_NAME runs smix 0.0.0 (stub), this is smix $OURS"
grep -qxF "$NOTE" "$WORK/d.err" || fail "d: stderr has no line \"$NOTE\":
$(cat "$WORK/d.err")"
[ "$rc" = 0 ] || fail "d: the command said the note and then exited $rc:
$(cat "$WORK/d.err")"
facts="$(png_facts "$SHOT_D" 2>&1)" || fail "d: the note was said and what came back to $SHOT_D is $facts"
log "d: \"$NOTE\", and $SHOT_D is a PNG ($facts bytes)"

# ---- the device is as it was found ------------------------------------------
step "take $BUNDLE off again, and $UDID is still up"
caller_smix 300 "$WORK/off.out" "$WORK/off.err" sim uninstall --host "$HOST" --device "$UDID" --app "$BUNDLE"
rc=$?
answered "sim uninstall --host" "$rc" "$WORK/off.err"
[ "$rc" = 0 ] || fail "sim uninstall --host exited $rc:
$(cat "$WORK/off.err")"
if installed_on_host; then fail "sim uninstall --host exited 0 and $BUNDLE is still on $UDID"; fi
INSTALLED_BY_US=0
state="$(simulator_state "$UDID" hssh)" || cannot_judge "could not ask $HOST for its simulators"
[ "$state" = Booted ] || fail "$UDID was Booted on arrival and is $state now"

echo "C10-HOST-PASS 4/4"
