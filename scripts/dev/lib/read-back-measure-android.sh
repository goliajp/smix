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
# shellcheck source=SCRIPTDIR/../../lib/deadline.sh
source "$MEASURE_LIB/../../lib/deadline.sh"

# the port the runner listens on inside the emulator
# (smix_runner_wire::DEFAULT_ANDROID_RUNNER_PORT)
RUNNER_DEVICE_PORT=28080
FIXTURE_PKG=dev.smix.fixture

mlog() { printf '[measure] %s\n' "$*" >&2; }
reading() { printf 'MEASURE %s\n' "$*"; }
unjudged() { printf 'MEASURE-UNJUDGED %s\n' "$*"; }

# free_port: a port of this machine nothing listens on, taken by binding 0
free_port() {
  python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])'
}

# msmix <tag> <secs> <args…>: smix with --json, its object kept as $OUT/<tag>.json
# and its exit code in RC; a command still running at the bound is RC=timeout
msmix() {
  local tag="$1" secs="$2"
  shift 2
  RC=0
  with_deadline "$secs" "$SMIX" "$@" --json >"$OUT/$tag.json" 2>"$OUT/$tag.err" || RC=$?
  # perl's alarm ends the command with SIGALRM
  [ "$RC" != 142 ] || RC="timeout"
}

# one_line <file>: the object a command printed, on one line
one_line() { python3 -c 'import json, sys
try:
    print(json.dumps(json.load(open(sys.argv[1])), separators=(",", ":")))
except ValueError:
    print("no-object:" + open(sys.argv[1]).read()[:300].replace("\n", " "))' "$1"; }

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

# submits_now: the fixture's own count of Submit presses, read from the
# screen with uiautomator (no test process holds UiAutomation then)
submits_now() {
  madb_round "$SERIAL"
  madb_read "$SERIAL" shell uiautomator dump /dev/tty 2>/dev/null \
    | grep -o 'text="submits [0-9]*"' | head -1 | grep -o '[0-9][0-9]*' || echo unread
}

# measure_m1_a_b: a real port forward to the runner's device port with no
# runner behind it; ten bare connections, then the 26 command lines
measure_m1_a_b() {
  local port i line n=0 r
  port="$(free_port)"
  madb_do "$SERIAL" forward "tcp:$port" "tcp:$RUNNER_DEVICE_PORT"
  for i in $(seq 1 10); do
    reading "M1-a round=$i port=$port connect=$(connect_once "$port")"
  done
  for line in "${NO_HEALTH_LINES[@]}"; do
    n=$((n + 1))
    line="${line//@AVD@/$SERIAL}"
    line="${line//@OUT@/$OUT}"
    [ -s "$OUT/baseline.json" ] || printf '%s' '{"rawType":"application","enabled":true,"selected":false,"hasFocus":false,"visible":true,"bounds":{"x":0.0,"y":0.0,"w":1080.0,"h":2400.0},"children":[]}' >"$OUT/baseline.json"
    # shellcheck disable=SC2086  # each line is words, split on purpose
    SMIX_DEVICE="$SERIAL" msmix "M1-b-$n" 15 $line --runner-port "$port"
    r="$(one_line "$OUT/M1-b-$n.json")"
    reading "M1-b line=$n exit=$RC command=\"$line\" said=$r"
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

# runner_up_on <port>: smix brings the runner up on the emulator
runner_up_on() {
  msmix "runner-up-$1-$RANDOM" 600 runner up --device "$SERIAL" --platform android --app "$FIXTURE_PKG" --runner-port "$1"
  [ "$RC" = 0 ]
}

# m1_c_round <port> <offset-ms|alive|none>: one tap through the forward;
# the runner force-stopped <offset> ms after it was sent, left alive until
# the answer (alive), or never up (none); prints exit and whether the
# fixture's count went up
m1_c_round() {
  local port="$1" how="$2" before after pid
  if [ "$how" != none ]; then runner_up_on "$port" || { echo "runner-up-failed"; return; }; fi
  before="$(submits_now)"
  "$SMIX" tap id:fixture_submit --device "$SERIAL" --runner-port "$port" --json >"$OUT/M1-c-$how.json" 2>&1 &
  pid=$!
  case "$how" in
    alive | none) ;;
    *)
      python3 -c 'import sys, time; time.sleep(int(sys.argv[1]) / 1000)' "$how"
      stop_runner
      ;;
  esac
  RC=0
  wait "$pid" || RC=$?
  [ "$how" != alive ] || stop_runner
  after="$(submits_now)"
  echo "exit=$RC before=$before after=$after said=$(one_line "$OUT/M1-c-$how.json")"
}

# measure_m1_c: the runner ended in the middle of a request, 12 offsets,
# with the two controls first
measure_m1_c() {
  local port off r alive none cells=""
  port="$(free_port)"
  alive="$(m1_c_round "$port" alive)"
  none="$(m1_c_round "$port" none)"
  reading "M1-c control=alive $alive"
  reading "M1-c control=none $none"
  if ! python3 -c 'import re, sys
a, n = sys.argv[1], sys.argv[2]
def f(s, k): return (re.search(k + r"=(\S+)", s) or [None, None])[1]
ok = f(a, "exit") == "0" and f(a, "after").isdigit() and f(a, "before").isdigit() and int(f(a, "after")) == int(f(a, "before")) + 1
ok = ok and f(n, "exit") == "6" and f(n, "after") == f(n, "before") and f(n, "after").isdigit()
sys.exit(0 if ok else 1)' "$alive" "$none"; then
    unjudged "M1-c the controls did not read both outcomes: alive [$alive] none [$none]"
    return
  fi
  for off in 0 50 100 150 200 250 300 350 400 450 500 550; do
    r="$(m1_c_round "$port" "$off")"
    reading "M1-c offset=${off}ms $r"
    cells="$cells
$r"
  done
  python3 -c 'import collections, re, sys
c = collections.Counter()
for l in sys.argv[1].splitlines():
    m = re.search(r"exit=(\S+) before=(\S+) after=(\S+)", l)
    if m:
        up = m[2].isdigit() and m[3].isdigit() and int(m[3]) > int(m[2])
        c[(m[1], "counted" if up else "not-counted")] += 1
print("MEASURE M1-c cells " + " ".join("exit=%s,%s:%d" % (k[0], k[1], v) for k, v in sorted(c.items())))' "$cells"
}
