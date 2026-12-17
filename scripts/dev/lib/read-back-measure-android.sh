#!/usr/bin/env bash
# Measurements on the emulator taken before a read-back changes, sourced by
# the device job. Every raw call to the debug bridge goes through read-back-measure-adb.sh,
# so it names the job's serial and first reads that serial's AVD name.
#
# Each measurement prints `MEASURE <id> <field>=<value> ...` lines, one a
# reading, and carries a control that proves the instrument can read the
# other outcome; a control that did not read it prints
# `MEASURE-UNJUDGED <id> <why>` and the readings are not counted.
#
# The job sets SMIX (the binary), OUT (its output directory) and SERIAL,
# the serial smix answered when it booted the emulator, never one read
# from a listing.
# shellcheck disable=SC2153  # SERIAL, SMIX and OUT are the job's

# the command lines that send their first request to the runner without
# asking /health first: the same commands the CLI tests walk on a port with
# no runner behind it (a test reads this list and holds it to theirs).
# @AVD@ is the emulator (its serial), @OUT@ the job's output directory; every line gets
# `--runner-port <port> --json` added
# no-health-lines: begin
NO_HEALTH_LINES=(
  'tap id:fixture_submit --device @AVD@'
  'fill id:fixture_input --text typed --device @AVD@'
  'clear id:fixture_input --device @AVD@'
  'press-key enter --device @AVD@'
  'scroll id:fixture_submit --direction down --device @AVD@'
  'pinch point:50%,50% --from 1 --to 2 --device @AVD@'
  'rotate-crown 1 --device @AVD@'
  'long-press id:fixture_submit --device @AVD@'
  'drag point:20%,50% point:80%,50% --device @AVD@'
  'hover --away --device @AVD@'
  'window-size 800x600 --device @AVD@'
  'swipe --direction up --device @AVD@'
  'hide-keyboard --device @AVD@'
  'find id:fixture_submit --device @AVD@'
  'wait-for id:fixture_submit --timeout-ms 300 --device @AVD@'
  'tree --device @AVD@'
  'describe --device @AVD@'
  'system-popups --device @AVD@'
  'system-popup-action popup-1 button-1 --device @AVD@'
  'sim screenshot --device @AVD@ @OUT@/shot.png'
  'authoring suggest Submit'
  'authoring capture-tree @OUT@/capture-tree.json'
  'authoring capture-taps --output @OUT@/capture-taps.json'
  'authoring diff-tree @OUT@/baseline.json'
  'authoring sample-tree @OUT@/sample-tree.json --duration-ms 300'
  'sim orientation landscape --device @AVD@'
  'sim notification tap --device @AVD@ --app dev.smix.fixture --title Order'
)
# no-health-lines: end

MEASURE_LIB="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=SCRIPTDIR/read-back-measure-adb.sh
source "$MEASURE_LIB/read-back-measure-adb.sh"
# shellcheck source=SCRIPTDIR/read-back-measure-common.sh
source "$MEASURE_LIB/read-back-measure-common.sh"

# the port the runner listens on inside the emulator, never a host port: the
# host side of the forward is asked of the OS (free_port); a test holds this
# number to the runner wire constant
# (smix_runner_wire::DEFAULT_ANDROID_RUNNER_PORT)
RUNNER_LISTENS_IN_DEVICE_ON=28080
FIXTURE_PKG=dev.smix.fixture

# connect_once <port>: refused, closed-after-<ms>, or open-5s, for a client
# that connects and sends nothing
connect_once() {
  python3 - "$1" <<'PY'
import socket, sys, time
s = socket.socket()
s.settimeout(5)
try:
    s.connect(("127.0.0.1", int(sys.argv[1])))
except ConnectionRefusedError:
    print("refused"); sys.exit()
t = time.monotonic()
try:
    got = s.recv(1)
    print("closed-after-%dms" % ((time.monotonic() - t) * 1000) if got == b"" else "sent-bytes")
except socket.timeout:
    print("open-5s")
except ConnectionResetError:
    print("reset-after-%dms" % ((time.monotonic() - t) * 1000))
PY
}

# route_of <line>: ` route=not-runner` for the two lines whose command on
# an emulator does not go to the runner first: `sim screenshot` takes the
# picture with the device's own screencap and never asks the runner, and
# `sim orientation` turns the emulator itself before it sends the runner its
# turn. They stay in the 27, read apart (these measurement files name no raw
# bridge call, not even in a comment: a text check counts the word)
route_of() {
  case "$1" in "sim screenshot "* | "sim orientation "*) printf ' route=not-runner' ;; esac
}

# measure_m1_a_b: a real port forward to the runner's device port with no
# runner behind it; ten bare connections, then the 27 command lines
measure_m1_a_b() {
  local port i line n=0 r c
  port="$(free_port)"
  madb_do "$SERIAL" forward "tcp:$port" "tcp:$RUNNER_LISTENS_IN_DEVICE_ON"
  for i in $(seq 1 10); do
    round_started
    c="$(connect_once "$port")"
    reading "M1-a round=$i port=$port connect=$c"
    # the round's answer is what the bare connection read, one of its words
    case "$c" in refused | closed-after-*ms | open-5s | sent-bytes | reset-after-*ms) tally_round 0 ;; *) tally_round 1 ;; esac
  done
  for line in "${NO_HEALTH_LINES[@]}"; do
    n=$((n + 1))
    round_started
    line="${line//@AVD@/$SERIAL}"
    line="${line//@OUT@/$OUT}"
    [ -s "$OUT/baseline.json" ] || printf '%s' '{"rawType":"application","enabled":true,"selected":false,"hasFocus":false,"visible":true,"bounds":{"x":0.0,"y":0.0,"w":1080.0,"h":2400.0},"children":[]}' >"$OUT/baseline.json"
    # shellcheck disable=SC2086  # each line is words, split on purpose
    SMIX_DEVICE="$SERIAL" msmix "M1-b-$n" 15 $line --runner-port "$port"
    r="$(one_line "$OUT/M1-b-$n.json")"
    reading "M1-b line=$n exit=$RC$(route_of "$line") command=\"$line\" said=$r"
    tally_answered "$RC" "M1-b-$n"
  done
  reading "M1-b lines=$n"
  madb_do "$SERIAL" forward --remove "tcp:$port"
}

# stop_runner: both of the runner's packages force-stopped, the test
# package that holds the server first
stop_runner() {
  madb_do "$SERIAL" shell am force-stop dev.smix.runner.test
  madb_do "$SERIAL" shell am force-stop dev.smix.runner
}

# runner_up_on <port>: smix brings the runner up on the emulator; UP_TAG
# names its output
runner_up_on() {
  UP_TAG="runner-up-$1-$RANDOM"
  msmix "$UP_TAG" 600 runner up --device "$SERIAL" --platform android --app "$FIXTURE_PKG" --runner-port "$1"
  [ "$RC" = 0 ]
}

# shellcheck source=SCRIPTDIR/read-back-measure-m1c.sh
source "$MEASURE_LIB/read-back-measure-m1c.sh"
