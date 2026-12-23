# shellcheck shell=bash
# M1-c: the runner ended in the middle of a request. Sourced by
# read-back-measure-android.sh, whose helpers (msmix, reading, unjudged,
# madb_*, stop_runner, runner_up_on, FIXTURE_PKG) it uses.
#
# The fixture's count of Submit presses is read from two places. The
# verdict reads the log: the fixture writes `submits <n>` under its own tag
# each time the count changes, and the count taken is the last one written
# by the fixture process alive at that moment. The screen, read through
# `uiautomator dump`, is printed beside it as a second reading; it needs
# UiAutomation, which a runner just stopped may not have let go of yet.
# shellcheck disable=SC2153  # SERIAL and OUT are the job's

SUBMITS_TAG=smix-fixture-submits

# submits_now dump|no-dump: prints `<count> <pid> <dump-count> <file>`.
# count is the last `submits <n>` the live fixture process logged, `gone`
# when no fixture process is alive, `unread` when the live one logged none;
# pid is that process, ids joined by commas (`-` when gone); dump-count is the count on screen
# (`not-asked` with no-dump, used while a runner is up and holds
# UiAutomation). Everything read is kept in <file> under $OUT
submits_now() {
  local k f pids logged count dump_out dump_rc=- dump=not-asked act=-
  k=$(($(find "$OUT" -maxdepth 1 -name 'submits-read-*.txt' | wc -l) + 1))
  f="submits-read-$k.txt"
  madb_round "$SERIAL"
  pids="$(madb_read "$SERIAL" shell pidof "$FIXTURE_PKG" | tr -d '\r' | xargs | tr ' ' ',')"
  logged="$(madb_read "$SERIAL" logcat -d | tr -d '\r' | grep " $SUBMITS_TAG: submits ")"
  count="$(python3 -c 'import re, sys
pids = [p for p in sys.argv[1].split(",") if p]
got = [m[2] for m in re.finditer(r"^\S+\s+\S+\s+(\d+)\s+\d+\s+\w\s+\S+: submits (\d+)$", sys.argv[2], re.M) if m[1] in pids]
print("gone" if not pids else got[-1] if got else "unread")' "$pids" "$logged")"
  if [ "$1" = dump ]; then
    dump_out="$(madb_read "$SERIAL" shell uiautomator dump /dev/tty 2>&1)"
    dump_rc=$?
    dump="$(printf '%s' "$dump_out" | grep -o 'text="submits [0-9]*"' | head -1 | grep -o '[0-9][0-9]*' || echo unread)"
    act="$(madb_read "$SERIAL" shell dumpsys activity activities | tr -d '\r' | grep 'ResumedActivity')"
  fi
  {
    printf '== pidof %s\n%s\n' "$FIXTURE_PKG" "$pids"
    printf '== log lines tagged %s\n%s\n' "$SUBMITS_TAG" "$logged"
    printf '== uiautomator dump /dev/tty exit=%s (stdout and stderr)\n%s\n' "$dump_rc" "${dump_out:-}"
    printf '== resumed activity\n%s\n' "$act"
  } >"$OUT/$f"
  echo "$count ${pids:--} $dump $f"
}

# m1_c_round <port> <offset-ms|alive|none>: one tap through the forward;
# the runner force-stopped <offset> ms after it was sent, left alive until
# the answer (alive), or never up (none). Prints the exit and the count
# before the runner came up, before the tap and after it, each with the
# process that logged it, the screen's count beside two of them, and the
# files the reads are kept in
m1_c_round() {
  local port="$1" how="$2" pid u b a
  # read while no runner is up: the round before stopped its runner
  read -r -a u <<<"$(submits_now dump)"
  b=("${u[@]}")
  if [ "$how" != none ]; then
    runner_up_on "$port" || { echo "runner-up-failed"; return; }
    # runner up with --app starts the fixture again; the start of the count
    # is read from the log of the process alive now, never assumed
    read -r -a b <<<"$(submits_now no-dump)"
  fi
  with_deadline 15 "$SMIX" tap id:fixture_submit --device "$SERIAL" --runner-port "$port" --json >"$OUT/M1-c-$how.json" 2>&1 &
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
  [ "$RC" != 142 ] || RC="timeout"
  [ "$how" != alive ] || stop_runner
  read -r -a a <<<"$(submits_now dump)"
  echo "exit=$RC before=${b[0]} before_pid=${b[1]} after=${a[0]} after_pid=${a[1]} after_dump=${a[2]}" \
    "before_up=${u[0]} before_up_pid=${u[1]} before_up_dump=${u[2]}" \
    "read_before_up=${u[3]} read_before=${b[3]} read_after=${a[3]} said=$(one_line "$OUT/M1-c-$how.json")"
}

# m1_c_cell <reading>: what one round says happened to the count. A fixture
# process that ended, or was replaced, between the two reads is `gone`, its
# own outcome and never `not-counted`: the count lives in the process, so
# with the process gone nothing says whether the tap reached it, and a
# count of the next process starts again at 0
m1_c_cell() {
  python3 -c 'import re, sys
f = dict(re.findall(r"(\w+)=(\S+)", sys.argv[1].split(" said=")[0]))
b, a = f.get("before", "-"), f.get("after", "-")
if b == "gone":
    print("gone")
elif not b.isdigit():
    print("unread")
elif a == "gone" or f.get("after_pid") != f.get("before_pid"):
    print("gone")
elif not a.isdigit():
    print("unread")
else:
    print("counted" if int(a) > int(b) else "not-counted")' "$1"
}

# measure_m1_c: the runner ended in the middle of a request, 12 offsets,
# with the two controls first: alive must read exit 0 and the count up by
# one, none exit 6 and the count unchanged, each in one live process
measure_m1_c() {
  local port off r r1 cell why alive none ca cn cells=""
  port="$(free_port)"
  alive="$(m1_c_round "$port" alive)"
  none="$(m1_c_round "$port" none)"
  reading "M1-c control=alive $alive"
  reading "M1-c control=none $none"
  ca="$(m1_c_cell "$alive")"
  cn="$(m1_c_cell "$none")"
  if [ "${alive%% *}" != exit=0 ] || [ "$ca" != counted ] || [ "${none%% *}" != exit=6 ] || [ "$cn" != not-counted ]; then
    unjudged "M1-c the controls did not read both outcomes: alive=$ca [$alive] none=$cn [$none]"
    return
  fi
  control_judged
  for off in 0 50 100 150 200 250 300 350 400 450 500 550; do
    round_started
    r="$(m1_c_round "$port" "$off")"
    reading "M1-c offset=${off}ms $r"
    # the round's command is its tap: the exit it read and the object it printed
    r1="${r%% *}"
    cell="$(m1_c_cell "$r")"
    why=""
    [ "$cell" != unread ] || why="the fixture's count was not read around the tap"
    tally_unless "${r1#exit=}" "M1-c-$off" "M1-c offset=${off}ms" "$why"
    cells="$cells
$r1,$cell"
  done
  python3 -c 'import collections, sys
c = collections.Counter(l for l in sys.argv[1].splitlines() if l)
print("MEASURE M1-c cells " + " ".join("%s:%d" % (k, v) for k, v in sorted(c.items())))' "$cells"
}
