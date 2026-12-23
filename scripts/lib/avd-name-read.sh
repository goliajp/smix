#!/usr/bin/env bash
# Time each read of an emulator's AVD name, and count the reads.
#
# Source this, do not run it. `adb -s <serial> emu avd name` asks the
# emulator's console, and a console that did not answer has held a job for
# minutes. The bound each caller puts on the read is set from what the
# reads take, so every read is timed here and written down, one line each.
#
#   avd_name_timed <serial> <stderr-file> <cmd args...>
#
# Runs the command (the caller's whole read, its bound included) with its
# stderr appended to <stderr-file>, prints the first line of its answer
# without the carriage return, and exits with the command's own status.
# One line per read is appended to the file AVD_NAME_READS_LOG names; with
# no file named nothing is written: the reads sit inside command
# substitutions that fold stderr into what they read, so stderr is no place
# for the line.
#
#   AVD-NAME-READ ms=<n> answered=yes|no serial=<serial>
#
# answered=yes is a status of 0 with a name that is not empty; a read the
# bound ended, a serial adb does not have and an empty answer are all no.
# The clock is perl's Time::HiRes in milliseconds: the date of macOS has no
# %N and its bash 3.2 no EPOCHREALTIME, and perl is there on macOS and
# Linux alike. ms also holds the start of the second perl, a few ms.
#
#   avd_name_reads_summary <file>
#
# Prints `AVD-NAME-READS n=<n> max_ms=<m> over_1s=<k>` for the read lines
# in the file: over_1s counts the reads that took more than 1000 ms, and
# max_ms is `-` when there is no read (no read did not take 0 ms).

avd_name_ms() { perl -MTime::HiRes=time -e 'printf "%d\n", time() * 1000'; }

avd_name_timed() {
  local who="$1" err="$2" t0 t1 out rc=0 answered=no
  shift 2
  t0="$(avd_name_ms)"
  out="$("$@" 2>>"$err")" || rc=$?
  t1="$(avd_name_ms)"
  out="$(printf '%s\n' "$out" | head -1 | tr -d '\r')"
  [ "$rc" != 0 ] || [ -z "$out" ] || answered=yes
  [ -z "${AVD_NAME_READS_LOG:-}" ] ||
    printf 'AVD-NAME-READ ms=%s answered=%s serial=%s\n' "$((t1 - t0))" "$answered" "$who" >>"$AVD_NAME_READS_LOG"
  printf '%s\n' "$out"
  return "$rc"
}

avd_name_reads_summary() {
  awk '$1 == "AVD-NAME-READ" {
      ms = substr($2, 4) + 0; n++
      if (n == 1 || ms > max) max = ms
      if (ms > 1000) over++
    }
    END { printf "AVD-NAME-READS n=%d max_ms=%s over_1s=%d\n", n, (n ? max : "-"), over }' "$1"
}
