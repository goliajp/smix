#!/usr/bin/env bash
# Run a command with a deadline, and say when it ran out.
#
# Source this, do not run it. macOS has no `timeout`, so the scripts here
# called adb and smix with no deadline at all, and a device that had been
# pushed into a state it could not answer from held them there silently.
# The screen-height sweep did exactly that on 2026-09-23: after three
# `wm size` changes `adb shell` stopped answering, and the gate sat in its
# poll for ten minutes with no verdict (open-items Q2).
#
#   with_deadline SECS cmd args...
#
# Exits with the command's own status, or DEADLINE_STATUS (142) when the
# deadline passed — the status of a process killed by SIGALRM, which is
# what this is. A caller that sees it has not learned anything about the
# device except that it did not answer, and must say so as a verdict it
# cannot give (exit 2), never as a pass or as the product failing.

DEADLINE_STATUS=142

with_deadline() {
  local secs="$1"
  shift
  perl -e 'alarm shift @ARGV; exec @ARGV or die "with_deadline: cannot run $ARGV[0]: $!\n"' \
    "$secs" "$@"
}

# with_group_deadline SECS cmd args...: the same, for a command that
# starts processes of its own (smix starts adb): the command runs in a
# process group of its own, and at the deadline the whole group gets TERM,
# then KILL after GROUP_GRACE_S, so no child is left behind holding a
# device. The same is done within a second when the shell that waits for it
# or the script itself is gone, or when this is told to end. In `&` and
# `$(…)` the two are different processes, and that shell outlives a script
# that is killed. A caller whose work begins when its script is gone, as a
# watch that turns devices off, declares it for as long as it runs:
#   local DEADLINE_OUTLIVES_SCRIPT=1
# The command's stdin is /dev/null, as for any background command of a script.
#
# One perl process starts the command and keeps the time. The shell sends
# no signal to a child it has just started: until that child is another
# program it is a copy of the script, and bash 3.2 answers a signal there
# by running the script's EXIT trap in the child.
GROUP_GRACE_S=3
with_group_deadline() {
  local pid script=$$
  [[ -z "${DEADLINE_OUTLIVES_SCRIPT:-}" ]] || script=0
  perl -e 'my ($left, $grace, $over, $script) = (int shift @ARGV, map { shift @ARGV } 1 .. 3);
    my ($asks, $pid) = (getppid, 0);
    # a signal the script ignores stays ignored, here and in the command
    my @told = grep { ($SIG{$_} || "") ne "IGNORE" } qw(TERM HUP INT);
    # what ends the wait is heard once, or a second one would end this
    # before the group is ended
    my $deaf = sub { $SIG{$_} = "IGNORE" for @told, "ALRM" };
    $SIG{$_} = sub { $deaf->(); $over = 143; die "ended\n" } for @told;
    my $ended = 0;
    eval {
      $pid = fork;
      defined $pid or die "with_group_deadline: cannot fork: $!\n";
      if (!$pid) {
        $SIG{$_} = "DEFAULT" for @told;
        setpgrp(0, 0);
        exec @ARGV or do {
          my $errno = $! + 0;
          print STDERR "with_group_deadline: cannot run $ARGV[0]: $!\n";
          exit $errno;
        };
      }
      # both sides set the group, so it is there whichever runs first
      setpgrp($pid, $pid);
      $SIG{ALRM} = sub {
        my $gone = getppid != $asks || ($script && !kill 0, $script);
        if (--$left <= 0 || $gone) { $deaf->(); die "over\n" }
        alarm 1;
      };
      die "over\n" if $left <= 0;
      alarm 1;
      $ended = waitpid($pid, 0) == $pid;
      alarm 0;
    };
    my $said = $?;
    $deaf->();
    alarm 0;
    $pid or die $@;
    if ($ended) { exit($said & 127 ? 128 + ($said & 127) : $said >> 8) }
    # told right after the fork, neither side may have set the group yet
    setpgrp($pid, $pid);
    kill "TERM", -$pid;
    for (1 .. $grace * 5) {
      waitpid($pid, 1);    # WNOHANG
      last unless kill 0, -$pid;
      select undef, undef, undef, 0.2;
    }
    kill "KILL", -$pid;
    waitpid($pid, 0);
    exit $over' -- "$1" "$GROUP_GRACE_S" "$DEADLINE_STATUS" "$script" "${@:2}" &
  pid=$!
  wait "$pid"
}

# end_group_deadlines: for the first line of an EXIT trap. A script told to
# end runs its trap while the command of with_group_deadline still works, in
# a group of its own, and what the trap would stop is still held by it. This
# tells each to end and waits until it has.
end_group_deadlines() {
  local pid
  for pid in $(jobs -p); do
    kill -TERM "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
  done
}

# `--selftest`: prove the deadline bites and that it does not bite early.
if [[ "${BASH_SOURCE[0]}" == "$0" && "${1:-}" == "--selftest" ]]; then
  set -u
  with_deadline 1 sleep 5
  rc=$?
  [[ "$rc" == "$DEADLINE_STATUS" ]] || { echo "deadline.sh: a 5 s sleep under a 1 s deadline exited $rc, not $DEADLINE_STATUS" >&2; exit 1; }
  with_deadline 5 true
  rc=$?
  [[ "$rc" == 0 ]] || { echo "deadline.sh: \`true\` under a 5 s deadline exited $rc" >&2; exit 1; }
  with_deadline 5 false
  rc=$?
  [[ "$rc" == 1 ]] || { echo "deadline.sh: \`false\` under a deadline exited $rc, not its own 1" >&2; exit 1; }
  # a command that ends at once: no child just started, still a copy of
  # this script, may be signalled and run its EXIT trap
  ran="$(mktemp -d)"
  trap 'echo "in a child" >>"$ran/traps"' EXIT
  wait() { :; }
  for _ in $(seq 1 60); do with_group_deadline 5 true; done 2>/dev/null
  unset -f wait
  wait
  trap - EXIT
  traps="$(cat "$ran/traps" 2>/dev/null)"
  rm -rf "${ran:?}"
  [[ -z "$traps" ]] || { echo "deadline.sh: the script's EXIT trap ran $(wc -l <<<"$traps" | tr -d ' ') times in a child of with_group_deadline" >&2; exit 1; }
  with_group_deadline 5 true
  rc=$?
  [[ "$rc" == 0 ]] || { echo "deadline.sh: \`true\` under a group deadline exited $rc" >&2; exit 1; }
  with_group_deadline 1 sleep 5
  rc=$?
  [[ "$rc" == "$DEADLINE_STATUS" ]] || { echo "deadline.sh: a 5 s sleep under a 1 s group deadline exited $rc, not $DEADLINE_STATUS" >&2; exit 1; }
  with_group_deadline 5 sh -c 'exit 7'
  rc=$?
  [[ "$rc" == 7 ]] || { echo "deadline.sh: \`exit 7\` under a group deadline exited $rc" >&2; exit 1; }
  with_group_deadline 5 sh -c 'kill -TERM $$'
  rc=$?
  [[ "$rc" == 143 ]] || { echo "deadline.sh: a command ended by TERM under a group deadline exited $rc, not 143" >&2; exit 1; }
  # the script that asked is killed: the command goes with it
  ran="$(mktemp -d)"
  bash -c 'source "$1"; with_group_deadline 60 sh -c "echo \$\$ >\"$2/pid\"; exec sleep 60"' asks "${BASH_SOURCE[0]}" "$ran" &
  asks=$!
  until [[ -s "$ran/pid" ]]; do sleep 0.1; done
  kill -KILL "$asks"
  left="$(cat "$ran/pid")"
  rm -rf "${ran:?}"
  for _ in $(seq 1 50); do kill -0 "$left" 2>/dev/null || break; sleep 0.1; done
  if kill -0 "$left" 2>/dev/null; then
    kill -KILL "$left"
    echo "deadline.sh: a command under a group deadline outlived the script that asked" >&2
    exit 1
  fi
  # the same where another shell of the script waits for it: that shell
  # lives on when the script is killed, and the command must not
  outlives() { # <how> <the script's line, "$2" its scratch directory> -> 0 when still running 5 s after the KILL
    local ran asks left alive=1
    ran="$(mktemp -d)"
    bash -c 'source "$1"; step() { with_group_deadline 60 sh -c "echo \$\$ >\"$1/pid\"; exec sleep 60"; }; '"$2" asks "${BASH_SOURCE[0]}" "$ran" >/dev/null &
    asks=$!
    until [[ -s "$ran/pid" ]]; do sleep 0.1; done
    kill -KILL "$asks"
    wait "$asks" 2>/dev/null
    left="$(cat "$ran/pid")"
    rm -rf "${ran:?}"
    for _ in $(seq 1 50); do kill -0 "$left" 2>/dev/null || { alive=0; break; }; sleep 0.1; done
    [[ "$alive" == 0 ]] || kill -KILL "$left"
    said_of+=" $1:$alive"
  }
  said_of=""
  outlives "in-&" 'step "$2" & wait'
  outlives 'in-$()' 'said="$(step "$2")"; echo "$said"'
  outlives declared 'watch() { local DEADLINE_OUTLIVES_SCRIPT=1; step "$1"; }; watch "$2" & wait'
  if [[ "$said_of" != ' in-&:0 in-$():0 declared:1' ]]; then
    echo "deadline.sh: 5 s after the script was killed, still running (1) or gone (0):$said_of; a command goes with the script unless its caller declares otherwise" >&2
    exit 1
  fi
  # and where only the shell that waits is killed, the script living on
  ran="$(mktemp -d)"
  (with_group_deadline 60 sh -c "echo \$\$ >\"$ran/pid\"; exec sleep 60") &
  asks=$!
  until [[ -s "$ran/pid" ]]; do sleep 0.1; done
  kill -KILL "$asks"
  left="$(cat "$ran/pid")"
  rm -rf "${ran:?}"
  for _ in $(seq 1 50); do kill -0 "$left" 2>/dev/null || break; sleep 0.1; done
  if kill -0 "$left" 2>/dev/null; then
    kill -KILL "$left"
    echo "deadline.sh: a command under a group deadline outlived the shell that waited for it" >&2
    exit 1
  fi
  # a script that ignores TERM has its steps finished, not cut
  ran="$(mktemp -d)"
  bash -c 'source "$1"; trap "" TERM; with_group_deadline 20 sh -c "echo \$PPID >\"$2/pid\"; sleep 1; exit 7"; echo "$?" >"$2/said"' asks "${BASH_SOURCE[0]}" "$ran" &
  asks=$!
  until [[ -s "$ran/pid" ]]; do sleep 0.1; done
  kill -TERM "$(cat "$ran/pid")"
  wait "$asks"
  said="$(cat "$ran/said")"
  # told to end twice, over a command that ignores it: the command is gone
  bash -c 'source "$1"; with_group_deadline 60 sh -c "trap \"\" TERM; echo \$\$ \$PPID >\"$2/two\"; while :; do sleep 1; done"; echo "$?" >"$2/said"' asks "${BASH_SOURCE[0]}" "$ran" &
  asks=$!
  until [[ -s "$ran/two" ]]; do sleep 0.1; done
  read -r left asked <"$ran/two"
  kill -TERM "$asked"
  sleep 1
  kill -TERM "$asked"
  wait "$asks"
  twice="$(cat "$ran/said")"
  rm -rf "${ran:?}"
  if [[ "$said" != 7 ]]; then
    echo "deadline.sh: a step of a script that ignores TERM ended $said after a TERM, not 7" >&2
    exit 1
  fi
  if kill -0 "$left" 2>/dev/null || [[ "$twice" != 143 ]]; then
    kill -KILL "$left" 2>/dev/null
    echo "deadline.sh: told to end twice it said $twice, not 143, or left its command running" >&2
    exit 1
  fi
  # an EXIT trap that ends them first finds the command gone
  ran="$(mktemp -d)"
  bash -c 'source "$1"; at_end() { end_group_deadlines; kill -0 "$(cat "$2/pid")" 2>/dev/null && echo there || echo gone; }
    trap "at_end x \"$2\" >\"$2/said\"" EXIT; trap "exit 143" TERM
    with_group_deadline 60 sh -c "echo \$\$ >\"$2/pid\"; exec sleep 60"' asks "${BASH_SOURCE[0]}" "$ran" &
  asks=$!
  until [[ -s "$ran/pid" ]]; do sleep 0.1; done
  kill -TERM "$asks"
  wait "$asks" 2>/dev/null
  said="$(cat "$ran/said" 2>/dev/null)"
  rm -rf "${ran:?}"
  if [[ "$said" != gone ]]; then
    echo "deadline.sh: in the EXIT trap, after end_group_deadlines, the command was '$said', not gone" >&2
    exit 1
  fi
  echo "deadline.sh: a command past its deadline exits $DEADLINE_STATUS; one inside it keeps its own status"
fi
