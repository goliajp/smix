#!/usr/bin/env bash
# The only place the measurement scripts send a raw adb call from.
#
# Every call names the serial the job recorded when smix booted the
# emulator, and is sent only after `adb -s <serial> emu avd name` says that
# serial is smix's own AVD (MADB_AVD). Anything else prints
# `MEASURE-ADB-REFUSED <why>` on stderr and exits 3 having sent nothing: a serial is
# a slot, and a slot can be somebody else's emulator or a phone.
#
#   madb_do <serial> <args…>    a call that changes the device: forward
#                               tcp:<n> tcp:<m>, forward --remove tcp:<n>,
#                               am force-stop of the runner, reboot (only in
#                               measure-reboot-a and -b, at most 2 each, and
#                               measure-reboot-c, at most 1: 5 in all),
#                               input, pm
#   madb_read <serial> <args…>  a call that only reads; the AVD name is read
#                               again once a round, a round at most 10 s.
#                               Only these forms: shell dumpsys <service>,
#                               shell dumpsys activity activities, shell
#                               dumpsys window displays|windows, shell getprop
#                               [<name>], shell pidof <name>, shell cat
#                               /proc/<path>, shell settings get <ns> <key>,
#                               shell uiautomator dump /dev/tty, shell wm
#                               size, shell am stack list, exec-out screencap
#                               -p, forward --list, logcat -d [-t <n>],
#                               shell su 0 id -u, shell dumpsys package <pkg>,
#                               shell cmd package resolve-activity --brief -c
#                               android.intent.category.LAUNCHER <pkg>,
#                               shell pm list packages
#   madb_round <serial>         reads the AVD name in the job's own shell at
#                               the start of a polling round, so the reads in
#                               command substitutions after it are covered
#
# Each word of a call is its own argument: an argument holding a space, a
# newline, `;`, `&`, `|`, `<`, `>`, a backtick or `$(` is refused, since
# `adb shell` joins its arguments into one line the device's shell runs.
#
# Whether the serial is there at all is not read here: madb_ours would
# refuse a serial that is gone before anything is read. Absence is read
# only through read-back-adb-state.sh (adb_lists / adb_gone), which asks
# `get-state` of that one serial, a pure read whose non-zero exit means
# the serial is not there.
#
# A refusal inside a command substitution also ends the job's own shell:
# the subshell's exit alone would let the job go on. The subshell leaves
# $OUT/MEASURE-ADB-REFUSED and sends TERM to the job's shell, whose TERM
# trap (set when this file is sourced) then exits 3 as well, not 143.
#
# MADB_DEADLINE=<secs>, set for one call, sends it under with_deadline
# (scripts/lib/deadline.sh): a device mid-boot or mid-reboot can hold a
# call that never answers.
#
# The name itself is read under MADB_NAME_BOUND_S: a console that does not
# answer `emu avd name` held a job for 21 minutes once. Past the bound the
# adb call is ended and the look is recorded unread, a reading and not a
# refusal: one `MEASURE madb-unread …` line (on the job's own stdout, also
# from inside a command substitution or a redirected call) with what else
# answered at that moment: `get-state` of the serial, the state of the
# emulator process whose pid the job wrote into MADB_EMULATOR_PID_FILE, and
# the runner's /health on MADB_RUNNER_PORT. The call that asked is not
# sent (status 4), and the reads after it within the same bound are not
# sent either, without asking the name again. A pid whose command line no
# longer names `-avd <MADB_AVD>` is said to be no longer the emulator, its
# state not read: a pid can be reused.
#
# Every name read is timed (avd-name-read.sh): one `AVD-NAME-READ ms=…`
# line each, into the file AVD_NAME_READS_LOG names.

# shellcheck source=SCRIPTDIR/../../lib/deadline.sh
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/../../lib/deadline.sh"
# shellcheck source=SCRIPTDIR/../../lib/avd-name-read.sh
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/../../lib/avd-name-read.sh"

MADB_AVD=sim-smix-mini2-android
MADB_NAME_BOUND_S=10
# what answers besides the console, read when the name did not come
MADB_PEER_BOUND_S=5
MADB_UNREAD_AT=""
# fd 8 is the stdout of the shell that sourced this file
exec 8>&1
# the runner's two packages: the only ones force-stop may name
MADB_RUNNER_PKGS="dev.smix.runner dev.smix.runner.test"
MADB_REBOOTS=0
MADB_NAMED_AT=""

madb_refuse() {
  printf 'MEASURE-ADB-REFUSED %s\n' "$*" >&2
  if [ "$BASH_SUBSHELL" != 0 ]; then
    printf '%s\n' "$*" >"${OUT:?the job names its output directory}/MEASURE-ADB-REFUSED"
    kill -TERM "$$"
  fi
  exit 3
}

# a TERM with the refusal's mark is a refusal; any other TERM ends the job
# as TERM would have
madb_on_term() {
  if [ -n "${OUT:-}" ] && [ -e "$OUT/MEASURE-ADB-REFUSED" ]; then exit 3; fi
  exit 143
}
trap madb_on_term TERM

# madb_unanswered <serial>: the reading of a look whose name did not come
madb_unanswered() {
  local state pid=unrecorded stat=- health=no-port
  state="$(with_deadline "$MADB_PEER_BOUND_S" "${ADB:-adb}" -s "$1" get-state 2>&1 | tr -d '\r' | head -1 | tr ' ' '_')"
  if [ -s "${MADB_EMULATOR_PID_FILE:-}" ]; then
    pid="$(head -1 "$MADB_EMULATOR_PID_FILE")"
    stat="$(ps -o stat= -p "$pid" | tr -d ' ')"
    if [ -z "$stat" ]; then
      stat=gone
    elif ! printf '%s \n' "$(ps -o command= -p "$pid")" | grep -qF -- " -avd $MADB_AVD "; then
      stat='"pid no longer the emulator"'
    fi
  fi
  if [ -n "${MADB_RUNNER_PORT:-}" ]; then
    health="$(with_deadline "$MADB_PEER_BOUND_S" curl -s -o /dev/null -w '%{http_code}' "http://127.0.0.1:$MADB_RUNNER_PORT/health")"
    [ "${health:-000}" != 000 ] || health="no answer"
  fi
  printf 'MEASURE madb-unread serial=%s console did not answer emu avd name within %s s; get_state=%s emulator_pid=%s emulator_stat=%s runner_health=%s\n' \
    "$1" "$MADB_NAME_BOUND_S" "${state:-none}" "$pid" "$stat" "$health" >&8
}

# madb_ours <serial>: the serial is our AVD, read now; 4 when the console
# did not answer within the bound
madb_ours() {
  local name rc=0
  [ -n "$1" ] || madb_refuse "no serial"
  name="$(avd_name_timed "$1" /dev/null with_deadline "$MADB_NAME_BOUND_S" "${ADB:-adb}" -s "$1" emu avd name)" || rc=$?
  if [ "$rc" = "$DEADLINE_STATUS" ]; then
    MADB_NAMED_AT="" MADB_UNREAD_AT=$SECONDS
    madb_unanswered "$1"
    return 4
  fi
  [ "$name" = "$MADB_AVD" ] || madb_refuse "$1 is not $MADB_AVD: emu avd name says '${name}'"
  MADB_NAMED_AT=$SECONDS MADB_UNREAD_AT=""
}

# madb_named <serial>: the name read when the last read is 10 s old,
# unless a look within the bound already went unanswered; 4 when not read
madb_named() {
  [ -z "$MADB_NAMED_AT" ] || [ $((SECONDS - MADB_NAMED_AT)) -ge 10 ] || return 0
  if [ -n "$MADB_UNREAD_AT" ] && [ $((SECONDS - MADB_UNREAD_AT)) -lt "$MADB_NAME_BOUND_S" ]; then return 4; fi
  madb_ours "$1"
}

madb_round() { madb_ours "$1"; }

# madb_words <args…>: each argument one word with nothing the device's shell acts on
madb_words() {
  local a
  for a in "$@"; do
    case "$a" in
      *[[:space:]\;\&\|\`\<\>]* | *\$\(*) madb_refuse "an argument with a space or a shell character: '$a'" ;;
    esac
  done
}

madb_port() { case "$1" in tcp: | tcp:*[!0-9]*) return 1 ;; tcp:*) return 0 ;; *) return 1 ;; esac; }

madb_do() {
  local serial="$1"
  shift
  madb_words "$@"
  case "$*" in
    "forward tcp:"*)
      if [ $# != 3 ] || ! madb_port "$2" || ! madb_port "$3"; then
        madb_refuse "forward is only forward tcp:<port> tcp:<port>: $*"
      fi
      ;;
    "forward --remove tcp:"*)
      if [ $# != 3 ] || ! madb_port "$3"; then madb_refuse "forward --remove names one tcp:<port>: $*"; fi
      ;;
    "shell am force-stop "*)
      case " $MADB_RUNNER_PKGS " in *" $4 "*) ;; *) madb_refuse "force-stop of $4: only the runner's packages" ;; esac
      [ $# = 4 ] || madb_refuse "force-stop of more than one package: $*"
      ;;
    reboot)
      local most
      case "${MEASURE_KIND:-}" in
        measure-reboot-a | measure-reboot-b) most=2 ;;
        measure-reboot-c) most=1 ;;
        *) madb_refuse "reboot outside measure-reboot-a/-b/-c (${MEASURE_KIND:-no kind})" ;;
      esac
      [ "$MADB_REBOOTS" -lt "$most" ] || madb_refuse "a reboot past the $most this job may send"
      # MADB_REBOOT_LEDGER: one line per reboot any job sent, kept outside the
      # job's directory, so the five hold across the three kinds and reruns
      if [ -n "${MADB_REBOOT_LEDGER:-}" ]; then
        local sent=0
        [ ! -s "$MADB_REBOOT_LEDGER" ] || sent="$(grep -c . "$MADB_REBOOT_LEDGER")"
        [ "$sent" -lt 5 ] || madb_refuse "a reboot past the five the ledger $MADB_REBOOT_LEDGER allows"
        printf '%s %s %s\n' "$(date '+%Y-%m-%dT%H:%M:%S')" "$MEASURE_KIND" "$serial" >>"$MADB_REBOOT_LEDGER"
      fi
      MADB_REBOOTS=$((MADB_REBOOTS + 1))
      ;;
    "shell input "* | "shell pm "*) ;;
    *) madb_refuse "not a call madb_do sends: $*" ;;
  esac
  madb_ours "$serial" || return 4
  ${MADB_DEADLINE:+with_deadline "$MADB_DEADLINE"} "${ADB:-adb}" -s "$serial" "$@"
}

# madb_reads <args…>: the call is one of the read forms listed at the top
madb_reads() {
  case "$*" in
    # `am stack list` is the one `am` form that only reads: the task list the runner's /window-size reads back
    "shell am stack list" | "shell wm size" | "shell uiautomator dump /dev/tty" | "shell getprop") ;;
    "shell dumpsys activity activities" | "shell dumpsys window displays" | "shell dumpsys window windows") ;;
    "exec-out screencap -p" | "forward --list" | "logcat -d") ;;
    # whether the shell can become root: `id -u` run as uid 0 prints a number and changes nothing
    "shell su 0 id -u") ;;
    # the package-manager forms sim launch reads its launcher from
    "shell pm list packages") ;;
    "shell dumpsys package "*) [ $# = 4 ] ;;
    "shell cmd package resolve-activity --brief -c android.intent.category.LAUNCHER "*) [ $# = 8 ] ;;
    "shell dumpsys "* | "shell getprop "* | "shell pidof "*) [ $# = 3 ] ;;
    "shell settings get "*) [ $# = 5 ] ;;
    "shell cat /proc/"*) [ $# = 3 ] && case "$3" in *..*) false ;; esac ;;
    "logcat -d -t "*) [ $# = 4 ] && case "$4" in "" | *[!0-9]*) false ;; esac ;;
    *) false ;;
  esac
}

madb_read() {
  local serial="$1"
  shift
  madb_words "$@"
  madb_reads "$@" || madb_refuse "madb_read only reads, and only the forms it lists: $*"
  madb_named "$serial" || return 4
  ${MADB_DEADLINE:+with_deadline "$MADB_DEADLINE"} "${ADB:-adb}" -s "$serial" "$@"
}
