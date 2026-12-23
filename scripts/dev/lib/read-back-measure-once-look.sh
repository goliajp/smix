#!/usr/bin/env bash
# The looks after an answer, for read-back-measure-once.sh, which sources
# this file and has wait_until, now_ms, reading and unjudged.
# shellcheck disable=SC2153,SC2034  # OUT is the job's, T0 the caller's; BACK_MS, FIRST_SAID and UNREAD_FIRST are read by the callers

# look_after <id> <round> <every-ms> <for-ms> <probe> [[control] <at-ms> <act...>]:
# from the answer (T0, read by the caller right after the command returned)
# runs <probe> every <every-ms> (0: each look right after the last) until
# <for-ms>. A probe prints `as-asked …`, `back …` or `unread …`; the first
# `back` is the change coming back, kept in BACK_MS. <act> runs once, in the
# background, <at-ms> after the answer (once_act). A control's act waits as
# well for the first look that read the state as asked to return, and is
# not run when the looks end first; its BACK_MS is judge_look's: the act is
# what brings the change back, and a look that overlapped it says nothing of
# it. Each look's begin and return, in ms from T0, and what it said go to
# $OUT/<id>-r<round>.looks. FIRST_SAID is the first look that read the
# state, as asked or back, and UNREAD_FIRST the looks before it; 2 when no
# look did: what the state was after the answer is not known
look_after() {
  local id="$1" round="$2" every="$3" span="$4" probe="$5" b t said next act_pid="" act_rc looks=0 control=""
  local stamps="$OUT/$1-r$2-act.at" seen="$OUT/$1-r$2.looks" asked="$OUT/$1-r$2-act.asked" over="$OUT/$1-r$2-act.over"
  shift 5
  BACK_MS="" FIRST_SAID="" UNREAD_FIRST=0
  # marks a run before left in a reused $OUT would start or stop the act
  rm -f "${asked:?}" "${over:?}"
  : >"$seen"
  [ "${1:-}" != control ] || { control=yes; shift; }
  if [ $# -gt 0 ]; then
    local at="$1"
    shift
    once_act "$stamps" "$at" "${control:+$asked}" "$over" "$@" >"$OUT/$id-r$round-act.out" 2>&1 &
    act_pid=$!
  fi
  next="$T0"
  while :; do
    # the look begins at this stamp: nothing runs between it and the probe
    b=$(($(now_ms) - T0))
    [ "$b" -lt "$span" ] || break
    said="$("$probe")"
    # stamped when the look is back: what it read was true by then, and a
    # stamp before it would date a change early
    t=$(($(now_ms) - T0))
    looks=$((looks + 1))
    printf '%s %s %s\n' "$b" "$t" "$said" >>"$seen"
    reading "$id round=$round t=$t $said"
    case "$said" in
      as-asked* | back*) FIRST_SAID="${FIRST_SAID:-$said}" ;;
      *) [ -n "$FIRST_SAID" ] || UNREAD_FIRST="$looks" ;;
    esac
    case "$said" in
      back*) [ -n "$BACK_MS" ] || BACK_MS="$t" ;;
      as-asked*) [ -e "$asked" ] || : >"$asked" ;;
    esac
    next=$((next + every))
    [ "$every" = 0 ] || wait_until "$next"
  done
  : >"$over"
  if [ -n "$act_pid" ]; then
    act_rc=0
    wait "$act_pid" || act_rc=$?
    reading "$id round=$round act_at_ms=$at act_ran_ms=$(sed -n 's/^act-ran-ms //p' "$stamps") act=\"$*\" act_exit=$act_rc act_ended_ms=$(sed -n 's/^act-ended-ms //p' "$stamps") act_said=$(tail -c 300 "$OUT/$id-r$round-act.out" | tr '\n' ' ')"
    [ -z "$control" ] || BACK_MS="$(judge_look "$seen" "$stamps")"
  fi
  # the window is the bound of what was looked for: a change back after it is not seen
  reading "$id round=$round back=$([ -n "$BACK_MS" ] && echo yes || echo no) back_ms=${BACK_MS:--} looks=$looks window_ms=$span"
  [ -n "$FIRST_SAID" ] || { unjudged "$id round=$round no look after its answer read the state"; return 2; }
}

# once_act <stamps> <at-ms> <asked mark or nothing> <over mark> <act…>:
# look_after's act, run <at-ms> after T0 and, given an asked mark, once that
# mark is there too, whichever is later; not run (`act-ran-ms -`) when the
# over mark, written before look_after waits for it, comes first. When the
# setup before the first look runs past that, it runs late and its stamps
# say so: `act-ran-ms <ms>` just before the act and `act-ended-ms <ms>` once
# it returned, in ms from T0
once_act() {
  local stamps="$1" asked="$3" over="$4" rc=0
  wait_until $((T0 + $2))
  shift 4
  if [ -n "$asked" ]; then
    until [ -e "$asked" ] || [ -e "$over" ]; do wait_until $(($(now_ms) + 10)); done
    [ ! -e "$over" ] || { echo "act-ran-ms -" >"$stamps"; return 0; }
  fi
  echo "act-ran-ms $(($(now_ms) - T0))" >"$stamps"
  "$@" || rc=$?
  echo "act-ended-ms $(($(now_ms) - T0))" >>"$stamps"
  return "$rc"
}

# judge_look <looks file> <act stamps>: the return of the first `back` look
# that began once the act had returned, when a look before it read the state
# as asked and returned by the time the act began; nothing otherwise
judge_look() {
  awk -v ran="$(sed -n 's/^act-ran-ms //p' "$2")" -v ended="$(sed -n 's/^act-ended-ms //p' "$2")" '
    ran !~ /^[0-9]+$/ || ended !~ /^[0-9]+$/ { exit }
    $3 == "as-asked" && $2 + 0 <= ran + 0 { asked = 1 }
    $3 == "back" && $1 + 0 >= ended + 0 && asked { print $2; exit }' "$1"
}
