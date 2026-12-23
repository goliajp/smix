#!/usr/bin/env bash
# Every check of the device script that judges an answer can go red.
#
# The script (v27.0-c11-what-a-command-says-is-read-back-e2e.sh) holds what
# smix answers against the device. A check that passes whatever the answer
# says is a check of nothing, and on a device it looks exactly like one
# that passed for a reason. So the answers smix gave on a device are kept
# (scripts/dev/fixtures/read-back-answers/<platform>/, with the lines the
# script printed there), and the script's own legs are run again with no
# device: every `ask` gets the answer kept for its tag, and every reading
# the script makes of the device itself (a `witness`, the tree, adb,
# simctl) is left out, since an answer carries none of it.
#
# The replay with the answers as kept must pass exactly the checks that
# passed on the device and judged an answer (a PASS whose reading does not
# start with `[independent]`, `[same-runner]` or `[same-source]`). Then the
# answers are changed where a check reads them, one kind of change a run,
# every answer at once: the exit status, `ok`, `verified`, `why`, every
# value under `after` and under `before`, and the text on stdout and
# stderr. Each of those checks must FAIL under at least one change; one
# that passes under all of them judges nothing.
#
# A check the device passed that the replay cannot pass with the answers
# as kept is named in STALE below, with the reason; the list is held to
# what the replay reads, so it cannot keep a name that passes again. Those
# that ask for readOutcome or kept, and the launches, go red in
# read-back-outcomes.test.py.
#
# Nothing here starts smix, adb or simctl: stand-ins for all three are first
# on PATH, `kill` and `sleep` are inert, and the replay only reads files.
set -uo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
export ROOT
FIX="$ROOT/scripts/dev/fixtures/read-back-answers"
MAIN="$ROOT/scripts/dev/v27.0-c11-what-a-command-says-is-read-back-e2e.sh"
SCRATCH="$(mktemp -d)"
trap 'rm -rf "${SCRATCH:?}"' EXIT
FAILS=0
bad() { printf 'FAIL: %s\n' "$*"; FAILS=$((FAILS + 1)); }

# checks the device passed that judge something the kept answers no longer
# satisfy, each with why; `<platform> <tag> <reason>`
STALE="ios IOS-PERMISSION-FACEID the run kept answered exit 1; since then a name typed for a kind of device it cannot apply to is exit 2, and the check wants that
android AND-SWIPE the kept run answered before a result said readOutcome, and the check asks for it
android AND-PUSH the kept run answered before a result said readOutcome, and the check asks for it
android AND-CLEAR-DATA the kept run answered before a result said readOutcome, and the check asks for it
ios IOS-SWIPE the kept run answered before a result said readOutcome, and the check asks for it
ios IOS-PUSH the kept run answered before a result said readOutcome, and the check asks for it
ios IOS-KEYCHAIN-RESET the kept run answered before a result said readOutcome, and the check asks for it
ios IOS-RUNNER-CYCLE the kept run answered before a result said readOutcome, and the check asks for it
ios IOS-RUNNER-CYCLE-FIELDS the kept run answered before a result said readOutcome, and the check asks for it
android AND-RECONCILE the kept run answered a runner left serving as not verified; since then it is verified and listed under kept
ios IOS-RECONCILE the kept run answered a runner left serving as not verified; since then it is verified and listed under kept
ios IOS-LAUNCH the kept run answered a launch with no runner up as verified; since then the front is not read without one, and the answer is unread"
for n in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do
  STALE="$STALE
android AND-LAUNCH-WIN-$n the kept run read a launch through the window list alone; since then it is read through dumpsys activity as well, and says so"
done

# what the kept run holds, per platform: the checks its script.out passed,
# and of those the ones replayed (judged an answer, not stale); a set that
# shrinks or empties without this changing is red, not a smaller pass
COUNTS="android 88 40
ios 104 54"

# the changes, one a run; `none` replays the answers as kept
KINDS="rc ok verified why after before text"

# stand-ins: smix answers only `sim resolve`; adb names the emulator as the
# AVD the replay drives, so the guarded raw calls go out (to it); xcrun says
# the app is not on the simulator before its install and names a data
# directory of the scratch, so a file can be planted there
mkdir -p "$SCRATCH/bin" "$SCRATCH/data/Documents"
cat >"$SCRATCH/bin/smix" <<'EOF'
#!/bin/sh
case "$1 $2" in "sim resolve") echo 5EED0000-0000-4000-8000-00000000C11A ;; *) exit 1 ;; esac
EOF
cat >"$SCRATCH/bin/adb" <<'EOF'
#!/bin/sh
case "$*" in *"emu avd name") printf 'sim-smix-stand-in-android\r\nOK\r\n' ;; esac
exit 0
EOF
cat >"$SCRATCH/bin/xcrun" <<'EOF'
#!/bin/sh
case "$*" in
  *"get_app_container"*" data") echo "$REPLAY_DATA" ;;
  *"get_app_container"*" app") exit 1 ;;
esac
exit 0
EOF
chmod +x "$SCRATCH/bin/smix" "$SCRATCH/bin/adb" "$SCRATCH/bin/xcrun"

# the device script's own functions, as they are written there
python3 - "$MAIN" >"$SCRATCH/main-functions.sh" <<'EOF'
import re, sys
lines = open(sys.argv[1]).read().split("\n")
out, inside = [], False
for line in lines:
    if not inside and re.match(r"^[a-z_]+\(\) \{.*\}$", line):
        out.append(line)
    elif not inside and re.match(r"^[a-z_]+\(\) \{$", line):
        inside = True
        out.append(line)
    elif inside:
        out.append(line)
        inside = line != "}"
print("\n".join(out))
EOF
grep -c '^android_leg() {$' "$SCRATCH/main-functions.sh" >/dev/null || { echo "FAIL: no android_leg read from $MAIN"; exit 1; }

# replay <android|ios> <kind>: the leg's lines on stdout
replay() {
  local plat="$1" kind="$2" work="$SCRATCH/work-$1-$2"
  mkdir -p "$work"
  : >"$work/verbs"
  PATH="$SCRATCH/bin:$PATH" REPLAY_DATA="$SCRATCH/data" REPLAY_FIX="$FIX/$plat" REPLAY_KIND="$kind" \
    WORK="$work" SMIX_BIN="$SCRATCH/bin/smix" SMIX_E2E_EVIDENCE="" \
    bash "$ROOT/scripts/dev/lib/read-back-replay.sh" "$SCRATCH/main-functions.sh" "$plat" 2>"$work/stderr"
}

# tags <file> <verdict>: the tags of the lines with that verdict
tags() { awk -v v="$2" '$1 == "C11" && $3 == v { print $2 }' "$1" | sort -u; }
# judged <file>: the tags of the PASS lines whose reading is not one of the device's own
judged() { awk '$1 == "C11" && $3 == "PASS" && $4 !~ /^\[(independent|same-runner|same-source)\]$/ { print $2 }' "$1" | sort -u; }

for plat in android ios; do
  dev="$FIX/$plat/script.out"
  [ -s "$dev" ] || { bad "$plat: no device lines in $dev"; continue; }
  # the checks the device passed that judged an answer
  judged "$dev" >"$SCRATCH/$plat.judged"
  stale="$(printf '%s\n' "$STALE" | awk -v p="$plat" '$1 == p { print $2 }' | sort -u)"
  printf '%s\n' "$stale" | grep . >"$SCRATCH/$plat.stale" || : >"$SCRATCH/$plat.stale"
  comm -23 "$SCRATCH/$plat.judged" "$SCRATCH/$plat.stale" >"$SCRATCH/$plat.want"
  want="$(grep -c . "$SCRATCH/$plat.want")"
  device_pass="$(grep -c '^C11 [^ ]* PASS ' "$dev")"
  pinned="$(printf '%s\n' "$COUNTS" | awk -v p="$plat" '$1 == p { print $2 " " $3 }')"
  [ "$device_pass $want" = "$pinned" ] || bad "$plat: the device passed $device_pass and $want are replayed; COUNTS says (passed, replayed) = ($pinned)"
  [ "$want" -gt 0 ] || { bad "$plat: the device lines name no check that passed on an answer"; continue; }

  replay "$plat" none >"$SCRATCH/$plat.none"
  judged "$SCRATCH/$plat.none" >"$SCRATCH/$plat.passed"
  missing="$(comm -23 "$SCRATCH/$plat.want" "$SCRATCH/$plat.passed" | tr '\n' ' ')"
  [ -z "$missing" ] || bad "$plat: passed on the device on an answer and not in the replay: $missing(see $(tail -3 "$SCRATCH/work-$plat-none/stderr" | tr '\n' ' '))"
  extra="$(comm -13 "$SCRATCH/$plat.want" "$SCRATCH/$plat.passed" | tr '\n' ' ')"
  [ -z "$extra" ] || bad "$plat: passed in the replay and not on the device on an answer: $extra"
  back="$(comm -12 "$SCRATCH/$plat.stale" "$SCRATCH/$plat.passed" | tr '\n' ' ')"
  [ -z "$back" ] || bad "$plat: named stale and passing in the replay, so no longer stale: $back"

  : >"$SCRATCH/$plat.red"
  for kind in $KINDS; do
    replay "$plat" "$kind" >"$SCRATCH/$plat.$kind"
    tags "$SCRATCH/$plat.$kind" FAIL | sed "s/\$/ $kind/" >>"$SCRATCH/$plat.red"
  done
  empty=""
  while read -r t; do
    grep -q "^$t " "$SCRATCH/$plat.red" || empty="$empty $t"
  done <"$SCRATCH/$plat.want"
  [ -z "$empty" ] || bad "$plat: passed under every change of the answer it reads, so it judges nothing:$empty"
  red="$(awk '{ print $1 }' "$SCRATCH/$plat.red" | sort -u | comm -12 - "$SCRATCH/$plat.want" | grep -c .)"
  [ "$red" = "$want" ] || bad "$plat: $red of the $want checks went red under a change"
  printf '%s: %s checks passed on the device (%s judged an answer, %s of them stale); the replay passed %s and each went red under a change of the answer: %s\n' \
    "$plat" "$device_pass" "$(grep -c . "$SCRATCH/$plat.judged")" "$(grep -c . "$SCRATCH/$plat.stale")" "$want" "$red"
done

if [ "$FAILS" = 0 ]; then
  echo "read-back-e2e.test: ok"
else
  echo "read-back-e2e.test: $FAILS failure(s)"
  exit 1
fi
