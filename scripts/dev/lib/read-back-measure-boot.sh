#!/usr/bin/env bash
# Measurements of the emulator's own life, sourced by the device job: the
# system services right after `sim boot` returns (M6), and what three
# commands say while the guest reboots under them (M7), each `sim launch`
# with the package queries it reads its launcher from kept raw beside it.
#
# Readings are `MEASURE <id> …` lines; a control that did not read the
# other outcome prints `MEASURE-UNJUDGED <id> <why>`. Raw adb goes only
# through read-back-measure-adb.sh, and only while adb has the serial as
# a device: whether it has it at all is asked of the serial alone with
# `get-state` (read-back-adb-state.sh), and "not there" is a reading.
#
# The job sets SMIX, OUT, SMIX_E2E_ANDROID (the AVD) and, for the kinds
# that boot before they call in here, SERIAL from smix's own answer. For
# the reboots it also sets MEASURE_REBOOT_WINDOW, a file that exists only
# while a guest reboot is under way, next to which the emulator process
# read at each boot is kept (`.pid`): the wrapper the job runs smix
# through lets `sim launch` reach an emulator adb does not list only then.
# shellcheck disable=SC2153  # SERIAL, SMIX, OUT are the job's

BOOT_LIB="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=SCRIPTDIR/read-back-measure-android.sh
source "$BOOT_LIB/read-back-measure-android.sh"
# shellcheck source=SCRIPTDIR/read-back-adb-state.sh
source "$BOOT_LIB/read-back-adb-state.sh"
# shellcheck source=SCRIPTDIR/read-back-measure-launch-queries.sh
source "$BOOT_LIB/read-back-measure-launch-queries.sh"

# after `sim boot` returned: how long the services are polled, how often, when the control asks
BOOT_WATCH_MS=10000
BOOT_POLL_S=0.2
BOOT_CONTROL_MS=30000
# how long a round watches for the guest to come back (one reboot was offline 150 s)
REBOOT_WATCH_S=240
# how long a reboot job's end waits for its emulator to go, after the shutdown and the kill
REBOOT_OFF_S=30
# shellcheck disable=SC2034  # set by m7_off, cleared before each boot; read by the job's exit path
M7_OFF_DONE=""

now_ms() { perl -MTime::HiRes=time -e 'printf "%d\n", time * 1000'; }
# mfield <tag> <python expression over r>: a value of the object msmix kept, or nothing
mfield() {
  python3 -c 'import json, sys
try:
    r = json.load(open(sys.argv[1])); v = eval(sys.argv[2]); print("" if v is None else v)
except Exception:
    pass' "$OUT/$1.json" "$2"
}
# adb_state: what get-state says of SERIAL, `device` only when adb has it as one
adb_state() {
  if adb_lists "$SERIAL"; then echo "${SAW##* says }"; else printf 'absent:%s\n' "${SAW##* says }" | tr ' ' '_'; fi
}
# named_round: the AVD name read again when the last read is 9 s old, so
# every read in a command substitution after it is inside a 10 s round
named_round() {
  if [ -z "$MADB_NAMED_AT" ] || [ $((SECONDS - MADB_NAMED_AT)) -ge 9 ]; then madb_round "$SERIAL"; fi
}
# answers <service>: the service's dump has its own header (it answered)
answers() {
  MADB_DEADLINE=3 madb_read "$SERIAL" shell dumpsys "$1" 2>/dev/null | head -3 \
    | grep -qi "$1 manager\|dumpsys $1" && echo answered || echo silent
}
boot_id() { MADB_DEADLINE=3 madb_read "$SERIAL" shell cat /proc/sys/kernel/random/boot_id 2>/dev/null | tr -d '\r\n'; }
# avd_pids: every process whose command line has `-avd <the AVD>` as a
# whole word (another AVD whose name starts with this one's is not it):
# the `emulator` launcher, which stays up as the parent, and its qemu
avd_pids() {
  # the flag is spelt in two pieces so that awk's own command line never matches
  ps -axo pid=,command= | awk -v n="$SMIX_E2E_ANDROID" 'index($0 " ", " -a" "vd " n " ") {print $1}'
}
# emu_pids: of those, the qemu-system process, the emulator itself (the
# launcher passes signals on to it and exits when it does)
emu_pids() {
  ps -axo pid=,command= | awk -v n="$SMIX_E2E_ANDROID" 'index($0 " ", " -a" "vd " n " ") && index($0, "qemu-" "system") {print $1}'
}
emu_pid() { emu_pids | head -1; }

# measure_boot_services_once <label>: called the moment `sim boot` returned;
# every 200 ms for 10 s, adb's state of SERIAL, the boot id, and whether
# `dumpsys power` and `dumpsys window` answer. Rows in $OUT/M6-<label>.tsv
measure_boot_services_once() {
  local label="$1" t0 t state id power window first_p=none first_w=none n=0
  t0="$(now_ms)"
  echo "$t0" >"$OUT/M6-$label.t0"
  : >"$OUT/M6-$label.tsv"
  while t=$(($(now_ms) - t0)) && [ "$t" -lt "$BOOT_WATCH_MS" ]; do
    n=$((n + 1))
    state="$(adb_state)" id=unread power=unasked window=unasked
    if [ "$state" = device ]; then
      named_round
      id="$(boot_id)"
      power="$(answers power)"
      window="$(answers window)"
      [ "$first_p" != none ] || [ "$power" != answered ] || first_p=$t
      [ "$first_w" != none ] || [ "$window" != answered ] || first_w=$t
    fi
    printf '%s\t%s\t%s\t%s\t%s\n' "$t" "$state" "${id:-unread}" "$power" "$window" >>"$OUT/M6-$label.tsv"
    sleep "$BOOT_POLL_S"
  done
  reading "M6 boot=$label polls=$n power_first_ms=$first_p window_first_ms=$first_w states=$(cut -f2 "$OUT/M6-$label.tsv" | sort -u | tr '\n' ',') boot_ids_read=$(cut -f3 "$OUT/M6-$label.tsv" | grep -vc unread) boot_ids_distinct=$(cut -f3 "$OUT/M6-$label.tsv" | grep -v unread | sort -u | grep -c .) $(tick_intervals "$OUT/M6-$label.tsv") raw=$OUT/M6-$label.tsv"
}

# measure_boot_services_control <label>: 30 s after that boot returned, both
# services must answer, or the readings of that boot are not judged
measure_boot_services_control() {
  local label="$1" t0 wait_ms state power=unasked window=unasked
  t0="$(cat "$OUT/M6-$label.t0")"
  wait_ms=$((t0 + BOOT_CONTROL_MS - $(now_ms)))
  [ "$wait_ms" -le 0 ] || sleep "$(printf '%d.%03d' $((wait_ms / 1000)) $((wait_ms % 1000)))"
  state="$(adb_state)"
  if [ "$state" = device ]; then
    named_round
    power="$(answers power)" window="$(answers window)"
  fi
  # M6_JUDGED: whether this boot's readings are judged, for the tally
  M6_JUDGED=0
  if [ "$power" = answered ] && [ "$window" = answered ]; then
    reading "M6-control boot=$label at_ms=$(($(now_ms) - t0)) state=$state power=$power window=$window"
    control_judged
  else
    unjudged "M6 boot=$label the control 30 s after the boot did not read both services answering: state=$state power=$power window=$window"
    M6_JUDGED=2
  fi
}

# m6_boot <label>: `sim boot` of the AVD; SERIAL from its answer
m6_boot() {
  msmix "boot-$1" 900 sim boot --device "$SMIX_E2E_ANDROID" --wait-ms 600000
  SERIAL="$(mfield "boot-$1" 'r["device"]["id"]')"
  MADB_NAMED_AT=""
  [ "$RC" = 0 ] && [ -n "$SERIAL" ]
}

# m6_off <label>: `sim shutdown`, then until get-state no longer finds the serial (60 s)
m6_off() {
  local end=$((SECONDS + 60))
  msmix "shutdown-$1" 240 sim shutdown --device "$SMIX_E2E_ANDROID"
  until adb_gone "$SERIAL" || [ "$SECONDS" -ge "$end" ]; do sleep 1; done
  reading "M6-off boot=$1 shutdown_exit=$RC $SAW emulator_pid=$(emu_pid)"
}

# measure_boot: six boots in a row of the same AVD, the services read after each
measure_boot() {
  local k
  for k in 1 2 3 4 5 6; do
    round_started
    if ! m6_boot "m6-$k"; then
      unjudged "M6 boot=m6-$k sim boot exit $RC named '${SERIAL}': $(one_line "$OUT/boot-m6-$k.json")"
      tally_round 2
      m6_off "m6-$k"
      continue
    fi
    measure_boot_services_once "m6-$k"
    measure_boot_services_control "m6-$k"
    tally_round "$M6_JUDGED" || true
    m6_off "m6-$k"
  done
}

# user_state: RUNNING_LOCKED / RUNNING_UNLOCKED of user 0, as dumpsys user says
user_state() {
  MADB_DEADLINE=3 madb_read "$SERIAL" shell dumpsys user 2>/dev/null | grep -o 'RUNNING_[A-Z_]*' | head -1 | tr -d '\r\n'
}

# m7_three <round> <when>: `sim launch`, `sim lock` and (in the window
# only) `sim shutdown`, each with the emulator process and adb's state
# at the moment it returned. M7_UNANSWERED counts the commands of this call
# that did not answer (command_answered), a refused one among them
m7_three() {
  local r="$1" when="$2" c
  M7_UNANSWERED=0
  for c in launch lock shutdown; do
    [ "$c" != shutdown ] || [ "$when" = absent ] || continue
    case "$c" in
      launch) msmix "M7-$r-$when-$c" 60 sim launch --device "$SMIX_E2E_ANDROID" --app "$FIXTURE_PKG"
        launch_queries "M7-$r-$when-$c" ;;
      lock) msmix "M7-$r-$when-$c" 60 sim lock --device "$SMIX_E2E_ANDROID" ;;
      shutdown) msmix "M7-$r-$when-$c" 120 sim shutdown --device "$SMIX_E2E_ANDROID" ;;
    esac
    # a command the job's wrapper refused never reached smix: not a reading
    if grep -q '\[c10-wrapper\] refused' "$OUT/M7-$r-$when-$c.err" 2>/dev/null; then
      unjudged "M7 round=$r when=$when command=$c refused by the job's wrapper, not smix's answer: $(grep -m1 'refused' "$OUT/M7-$r-$when-$c.err")"
      M7_UNANSWERED=$((M7_UNANSWERED + 1))
      continue
    fi
    command_answered "$RC" "M7-$r-$when-$c" || M7_UNANSWERED=$((M7_UNANSWERED + 1))
    reading "M7 round=$r when=$when command=$c exit=$RC emulator_pid=$(emu_pid) adb=$(adb_state) said=$(one_line "$OUT/M7-$r-$when-$c.json")"
  done
}

# boot_pid <label>: the emulator process of the boot just made, kept for the wrapper
# (none when more than one process names the AVD: which one is ours is not known)
boot_pid() {
  local pids
  pids="$(emu_pids)"
  if [ "$(printf '%s' "$pids" | grep -c .)" = 1 ]; then
    echo "$pids" >"${MEASURE_REBOOT_WINDOW:?}.pid"
  else
    : >"${MEASURE_REBOOT_WINDOW:?}.pid"
    unjudged "M7 boot=$1 not one emulator process names the AVD: $(echo "$pids" | tr '\n' ' '); no pid kept"
  fi
  reading "M7 boot=$1 emulator_pid_at_boot=$(cat "$MEASURE_REBOOT_WINDOW.pid")"
}

# m7_round <round>: one guest reboot under the three commands, read once a
# second; the window is open from right before the reboot until adb lists
# the serial as a device again, or the round ends. M7_ROUND_STATUS is the
# round's tally: unjudged (2) when the control before the reboot did not
# answer ok, counted (0) when the commands were sent in the window and every
# one answered, not counted (1) otherwise
m7_round() {
  local r="$1" id0 id t0 state user sent=0 away=0 end rb absent=0 control=0
  named_round
  id0="$(boot_id)"
  m7_three "$r" before
  if [ "$(mfield "M7-$r-before-launch" 'r["ok"]')" != True ]; then
    unjudged "M7 round=$r the control: sim launch before the reboot did not answer ok: $(one_line "$OUT/M7-$r-before-launch.json")"
    control=2
  else
    control_judged
  fi
  : >"${MEASURE_REBOOT_WINDOW:?}"
  MADB_DEADLINE=30 madb_do "$SERIAL" reboot
  rb=$? M7_BACK=0
  t0=$SECONDS end=$((SECONDS + REBOOT_WATCH_S))
  : >"$OUT/M7-$r.tsv"
  while [ "$SECONDS" -lt "$end" ]; do
    state="$(adb_state)" id=unread user=unread
    [ "$state" = device ] || away=1
    [ "$state" != device ] || [ "$away" = 0 ] || rm -f "${MEASURE_REBOOT_WINDOW:?}"
    if [ "$state" = device ]; then
      named_round
      id="$(boot_id)" user="$(user_state)"
    elif [ "$sent" = 0 ] && [ -n "$(emu_pid)" ]; then
      sent=1
      m7_three "$r" absent
      absent="$M7_UNANSWERED"
    fi
    printf '%s\t%s\t%s\t%s\t%s\n' $((SECONDS - t0)) "$state" "${id:-unread}" "${user:-unread}" "$(emu_pid)" >>"$OUT/M7-$r.tsv"
    [ -n "$(emu_pid)" ] || break
    [ "$state" != device ] || [ -z "$id" ] || [ "$id" = "$id0" ] || [ "$user" != RUNNING_UNLOCKED ] || { M7_BACK=1; break; }
    sleep 1
  done
  rm -f "${MEASURE_REBOOT_WINDOW:?}"
  M7_ROUND_STATUS=1
  [ "$sent" = 0 ] || [ "$absent" != 0 ] || M7_ROUND_STATUS=0
  [ "$control" = 0 ] || M7_ROUND_STATUS=2
  reading "M7 round=$r boot_id_before=$id0 reboot_exit=$rb back=$M7_BACK seconds=$((SECONDS - t0)) window_seen=$sent emulator_pid=$(emu_pid) last=$(tail -1 "$OUT/M7-$r.tsv" | tr '\t' ',') raw=$OUT/M7-$r.tsv"
}

# m7_off: the emulator this job booted off. `sim shutdown`; when the
# process is still there after REBOOT_OFF_S (a guest that never came back
# leaves the serial offline and the shutdown runs out its time), the
# process read at its boot is ended by that pid, TERM then KILL. Read back:
# no emulator process of the AVD and get-state no longer finds the serial;
# returns 1 when either is not so. M7_OFF_DONE=1 says it ran since the
# last boot, so a job's exit path does not run it a second time
m7_off() {
  local pid end
  M7_OFF_DONE=1
  pid="$(cat "${MEASURE_REBOOT_WINDOW:?}.pid" 2>/dev/null)"
  [ -z "$(emu_pid)" ] || m6_off m7-end
  end=$((SECONDS + REBOOT_OFF_S))
  until [ -z "$(emu_pid)" ] || [ "$SECONDS" -ge "$end" ]; do sleep 1; done
  if [ -n "$(emu_pid)" ] && [ -n "$pid" ] && [ "$(emu_pid)" = "$pid" ]; then
    reading "M7 end the emulator is still up after sim shutdown: ending pid $pid recorded at its boot"
    kill -TERM "$pid" 2>/dev/null
    end=$((SECONDS + REBOOT_OFF_S))
    until [ -z "$(emu_pid)" ] || [ "$SECONDS" -ge "$end" ]; do sleep 1; done
    if [ "$(emu_pid)" = "$pid" ]; then
      reading "M7 end pid $pid is still the emulator after TERM and ${REBOOT_OFF_S} s: KILL"
      kill -KILL "$pid" 2>/dev/null
    fi
    end=$((SECONDS + REBOOT_OFF_S))
    until [ -z "$(emu_pid)" ] || [ "$SECONDS" -ge "$end" ]; do sleep 1; done
  fi
  end=$((SECONDS + REBOOT_OFF_S))
  until adb_gone "$SERIAL" || [ "$SECONDS" -ge "$end" ]; do sleep 1; done
  # the launcher exits after its qemu; it is read, never ended by pattern
  end=$((SECONDS + REBOOT_OFF_S))
  until [ -z "$(avd_pids)" ] || [ "$SECONDS" -ge "$end" ]; do sleep 1; done
  reading "M7 end emulator_pid=$(emu_pid) avd_processes=$(avd_pids | tr '\n' ',') $(adb_state)"
  [ -z "$(avd_pids)" ] && adb_gone "$SERIAL"
}

# measure_reboot <from> <to>: guest reboots <from> to <to> of the five
# (measure-reboot-a 1-2, -b 3-4, -c 5) of the AVD the job booted (SERIAL);
# a round whose `sim shutdown` in the window turned it off boots it again
# for the next, a round whose guest did not come back is turned off first
# (no reboot is sent to an offline guest), and the job leaves it off;
# returns 1 when a boot between rounds failed or the end is not read off
measure_reboot() {
  local r
  boot_pid job
  M7_BACK=1 M7_OFF_DONE=""
  for r in $(seq "$1" "$2"); do
    round_started
    if [ "$M7_BACK" = 0 ] && [ -n "$(emu_pid)" ]; then
      reading "M7 round=$r the guest did not come back in the round before: turned off and booted again first"
      m7_off || { unjudged "M7 round=$r the emulator left from the round before is not read off"; tally_round 2; return 1; }
    fi
    if [ -z "$(emu_pid)" ]; then
      # cleared before the boot: a boot that fails may still leave an emulator up
      # shellcheck disable=SC2034  # read by the job's exit path
      M7_OFF_DONE=""
      m6_boot "m7-$r" || { unjudged "M7 round=$r sim boot before the round exit $RC: $(one_line "$OUT/boot-m7-$r.json")"; tally_round 2; return 1; }
      boot_pid "m7-$r"
    fi
    m7_round "$r"
    tally_round "$M7_ROUND_STATUS" || true
  done
  m7_off
}
