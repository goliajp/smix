#!/usr/bin/env bash
# The package queries `sim launch` reads its launcher from, asked again
# right after a launch returned and kept raw, so a launch that answered
# "has no MAIN activity" can be judged: a package manager that had not
# answered yet, or answered DEAD_OBJECT, from an app that has no launcher.
# smix asks them in this order, the lock settings only of a user that is
# locked and the list only of a package described without its activities,
# and stops at a verdict; here all are asked every time.
#
# Sourced by read-back-measure-boot.sh, which sets SERIAL, OUT and
# FIXTURE_PKG and sources read-back-measure-adb.sh and
# read-back-adb-state.sh. Every call goes through madb_read, and only while
# adb has the serial as a device; otherwise the file says why nothing was read.
# shellcheck disable=SC2153  # SERIAL and OUT are the job's

# launch_queries_of <package>: the queries, one per line, words as adb takes them
launch_queries_of() {
  printf '%s\n' \
    "shell cmd package resolve-activity --brief -c android.intent.category.LAUNCHER $1" \
    "shell dumpsys user" \
    "shell getprop sys.boot_completed" \
    "shell dumpsys lock_settings" \
    "shell dumpsys package $1" \
    "shell pm list packages"
}

# launch_queries <tag>: the answers into $OUT/<tag>.queries, one section per
# query: the command, its exit, its stdout and its stderr, each with its line
# count. Prints one reading naming the file and how many exited 0
launch_queries() {
  local tag="$1" file="$OUT/$1.queries" q rc state exited_0=0
  local o="$OUT/$1.query-out" e="$OUT/$1.query-err"
  printf '# the package queries of sim launch, asked at %s (epoch ms), after %s returned\n' "$(now_ms)" "$tag" >"$file"
  state="$(adb_state)"
  if [ "$state" != device ]; then
    printf '== not read: adb says %s\n' "$state" >>"$file"
    reading "M7-queries tag=$tag exited_0=0 adb=$state file=$file"
    return 0
  fi
  # the list on fd 3: adb reads its own stdin, which is not the list
  while IFS= read -r q <&3; do
    # shellcheck disable=SC2086  # each query is its words
    MADB_DEADLINE=10 madb_read "$SERIAL" $q </dev/null >"$o" 2>"$e"
    rc=$?
    [ "$rc" != 0 ] || exited_0=$((exited_0 + 1))
    {
      printf '== query: adb -s %s %s\n== exit: %s\n' "$SERIAL" "$q" "$rc"
      printf '== stdout: %s lines\n' "$(grep -c '' "$o")"
      tr -d '\r' <"$o"
      printf '== stderr: %s lines\n' "$(grep -c '' "$e")"
      tr -d '\r' <"$e"
    } >>"$file"
  done 3< <(launch_queries_of "$FIXTURE_PKG")
  rm -f "${o:?}" "${e:?}"
  reading "M7-queries tag=$tag exited_0=$exited_0 adb=$state file=$file"
}
