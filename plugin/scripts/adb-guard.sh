#!/usr/bin/env bash
#
# adb-guard — PreToolUse Bash hook enforcing explicit-emulator
# addressing for Android device mutations. The Android counterpart of
# sim-guard.sh, and the parity gap it closes: iOS has had explicit-UDID
# enforcement for a while, Android had nothing, so any `adb install` or
# `am instrument` with no `-s` went to whatever single device was
# attached — which on a developer machine is often a physical phone.
# One has been wiped that way before (memory: a Samsung SM-S9010).
#
# It BLOCKS (exit 2) a command that mutates a device's app state unless
# that command names an emulator serial explicitly:
#
#   1. `adb install` / `uninstall` / `am instrument` / `adb push` with
#      no `-s emulator-NNNN`, or with a `-s` that names a non-emulator
#      (a physical serial like R5CT52DF07D), and
#   2. `gradlew installDebug*` / `connectedAndroidTest` / `connectedCheck`
#      unless the command line pins `ANDROID_SERIAL=emulator-NNNN` — the
#      gradle android plugin fans install/connected tasks out to EVERY
#      attached device, so an unpinned run reaches the phone too.
#
# smix serves app development, and this guard keeps that work off a phone
# it reaches by accident. Administering the phone itself is not its
# business: a physical serial written out on the command (`-s R5CT…`) may
# do anything that does not change an app — settings, dumpsys, appops,
# roles, permissions, logcat, a reboot. Changing an app on it — install,
# uninstall, push, start / stop / instrument / drive an app, clear its
# data or permissions — stays refused, pinned or not. A serial held in a
# variable is a script's, and only reading passes there.
#
# Read-only adb is never touched — `devices`, `shell getprop`, `logcat`,
# and the `--list` form of `forward` / `reverse`. Non-adb, non-gradle
# commands pass untouched.
#
# Opening a forward or a reverse is NOT in that set, and the header said
# it was until 2026-09-23: `is_read_only` has only ever allowed
# `forward --list`, so `adb -s <phone> forward tcp:1 tcp:2` was refused
# while this paragraph promised it would not be. Same shape as the
# `shell getprop` correction below, and the same lesson — a rule whose
# stated form is kinder than its real one gets discovered the hard way.
#
# The refusal is right, and the reason is not that a route writes app
# state. It is that a route nothing recorded is an orphan: it outlives
# the command that opened it, and no teardown can close what no ledger
# names. `smix sim reverse --device <device> <port>` opens the same route, writes
# it down, and closes it on `--remove` or at the next reconcile.
#
# The emulator serial pattern is `emulator-<port>`; a physical device
# serial is anything else. Requiring the emulator form (rather than
# denylisting one known phone) means a newly-plugged phone is safe by
# default — the same stance sim-guard takes with UDIDs.
#
# The command under judgement comes from hook-command.py, which drops
# heredoc bodies that are written rather than run — writing a paragraph
# about an install command is not performing one.

set -euo pipefail

command="$(python3 "$(dirname "$0")/hook-command.py" 2>/dev/null || true)"

# Fast path: nothing that could mutate an Android device → allow.
case "$command" in
  *adb\ *|*gradlew*|*am\ instrument*) ;;
  *) exit 0 ;;
esac

# What program a command runs, with `VAR=value` prefixes and a few
# wrappers stepped over.
#
# Because this guard reads TEXT, and a command that merely contains the
# word `adb` is not an adb call. Searching this repository for its own
# rules — `grep -rn "am instrument" plugin/` — was refused as a device
# mutation, which is the guard telling a reader it does not know the
# difference between doing a thing and naming it. A refusal that lands
# on a read-only search is how a guard teaches people to work around it.
#
# Wrappers are stepped over rather than trusted: `sudo`, `env`, `xargs`,
# `timeout`, `nohup`, `stdbuf` all take a command as their argument, and
# an `adb install` behind one is still an `adb install`.
command_program() {
  local one="$1" word
  for word in $one; do
    case "$word" in
      *=*) continue ;;                                   # VAR=value prefix
      sudo|env|xargs|timeout|nohup|stdbuf|nice|command) continue ;;
      -*) continue ;;                                    # a wrapper's own flag
      *) printf '%s' "${word##*/}"; return 0 ;;
    esac
  done
  printf ''
}

deny() {
  echo "adb-guard: $1" >&2
  # A guard that only says no gets worked around rather than obeyed. Name
  # the way to do the same thing safely — and the intended way is smix,
  # which names the device up front so a bare command can never reach a
  # phone by accident.
  echo "adb-guard: drive the device through smix, not raw adb — smix takes the device explicitly, so it cannot fall through to an attached phone: 'smix run <flow> --device emulator-5554', 'smix fill/find <selector> --device emulator-5554', 'smix tree --device emulator-5554', 'smix runner up --platform android --device emulator-5554', 'smix sim boot --device <alias>'. A physical device must be registered first ('smix sim register')." >&2
  echo "adb-guard: to let a device reach a server on this machine, 'smix sim reverse --device <device> <port>' (and '--remove' to close it) — it takes the device explicitly and records the route, so a teardown can close it" >&2
  echo "adb-guard: to arrange or read a device, 'smix sim wake --device <device>', 'smix sim stay-awake --device <device> on|off', 'smix sim permission --device <device> --app <bundle> <name> grant|revoke', 'smix sim frontmost --device <device>', 'smix sim crashes --device <device>' — each names the device and reads the result back from it" >&2
  echo "adb-guard: administering a physical phone itself is not refused — 'adb -s <serial> shell dumpsys|settings|cmd appops|cmd role …', 'adb -s <serial> logcat'; what is refused on a phone is changing an app on it" >&2
  echo "adb-guard: if you must use raw adb, pin an emulator — 'adb -s emulator-5554 …' or 'ANDROID_SERIAL=emulator-5554 ./gradlew …'; never an unpinned app change (it reaches whatever phone is attached) and never an app change on a physical serial" >&2
  exit 2
}

# Subcommands that read and change nothing, named one by one.
#
# The header has always said read-only adb is never touched. Until
# 2026-08-12 that was not true of a physical serial: `-s <phone>` was
# refused for any subcommand at all, so `adb -s R5CT… shell getprop
# ro.product.cpu.abi` — which writes nothing — came back as a policy
# refusal that reads like a typo. A rule whose stated form is kinder
# than its real one gets discovered the hard way, and by someone who
# then stops believing the rest of it.
#
# An allowlist rather than a denylist, and a narrow one: `shell` on its
# own is not read-only (`shell pm uninstall`, `shell rm`), so only
# `shell getprop` is here. Anything not named falls through to the
# refusals below.
is_read_only() {
  case "$1" in
    *' devices'*|*' get-state'*|*' get-serialno'*|*' start-server'*) return 0 ;;
    *' logcat'*|*' forward --list'*|*' reverse --list'*) return 0 ;;
    *' shell getprop'*) return 0 ;;
    *) return 1 ;;
  esac
}

# Every judgement below reads ONE command, and it is the same one the
# pattern matched.
#
# It used to read the whole Bash call for both, and the two could land on
# different commands. An `adb -s emulator-5554 shell getprop` in front of
# an `adb -s <phone> install -r app.apk` allowed the install: the pin on
# the first answered for the second, and a phone got an APK. A `devices`
# anywhere in the call released an `rm -rf` on a phone somewhere else in
# it. The mirror image refused honest work — a `curl -s <url>` beside a
# legitimate device command had its URL read as the device name.
#
# The one thing that does travel between commands is an exported
# `ANDROID_SERIAL`, because in shell it genuinely does. A `VAR=value cmd`
# prefix does not: it applies to that command alone, and treating it as a
# pin for the next line would restore the hole in gradle's half. A `-s`
# never travels — it is one invocation's argument — and neither does
# being read-only, which is a fact about one command and says nothing
# about what another one does.
# What a test of an app does to a device, as opposed to administering
# the device: these are refused on a physical serial.
is_app_operation() {
  local shell_app='(am[[:space:]]+(instrument|start|start-activity|startservice|start-service|stopservice|stop-service|force-stop|kill|broadcast|set-debug-app)|(pm|cmd[[:space:]]+package)[[:space:]]+(install|install-existing|install-create|uninstall|clear|reset-permissions)|monkey|run-as|input)'
  printf '%s' "$1" | grep -qE \
    "adb[^|;&]*[[:space:]](install|install-multiple|install-multi-package|uninstall|push|sideload)([[:space:]]|\$)|adb[^|;&]*[[:space:]]shell[[:space:]]+$shell_app([[:space:]]|\$)|(^|[[:space:]])am[[:space:]]+instrument([[:space:]]|\$)"
}

judge_one() {
  local one="$1"
  local carried="$2"
  local serial prog

  # Command position, not anywhere in the text. `adb`, `am` and a
  # gradle wrapper are judged when they are what the command RUNS; a
  # `grep`, `rg` or `cat` whose arguments name them is reading about
  # them. Anything else that could still reach a device by running one
  # of these (a shell, a script) is not in this list and therefore
  # still judged by the rules below.
  prog="$(command_program "$one")"
  case "$prog" in
    adb|am|gradlew|*gradlew*) ;;
    grep|rg|ag|git|cat|sed|awk|head|tail|less|printf|echo|wc|sort|uniq|python3|ruby|jq)
      return 0 ;;
    *) ;;
  esac

  if printf '%s' "$one" | grep -qE 'adb[[:space:]]+(-[a-z]+[[:space:]]+)*-s[[:space:]]+[^[:space:]]+' ; then
    serial="$(printf '%s' "$one" | grep -oE '\-s[[:space:]]+[^[:space:]]+' | head -1 | sed -E 's/^-s[[:space:]]+//')"
    case "$serial" in
      emulator-*) ;;  # explicit emulator — the safe case
      *)
        if is_app_operation " $one"; then
          deny "adb -s '$serial' names a physical device, and this changes an app on it (install, uninstall, push, start / stop / instrument / drive an app, clear its data), in: $one"
        fi
        # A serial written out is a person naming the phone they mean to
        # administer. One held in a variable is a script's, and what it
        # holds is not on the line: a script that resolved the phone by
        # accident and changed its settings is the accident this guard is
        # for, so only reading passes there.
        case "$serial" in
          *'$'*|*'`'*|*'"'*|*"'"*)
            is_read_only " $one" \
              || deny "adb -s $serial names its device through a variable, so whether it is a phone cannot be read here, and this is not read-only, in: $one" ;;
        esac
        return 0
        ;;
    esac
  fi

  # Changing an app must name an emulator explicitly: unpinned, it goes
  # to whatever single device is attached, which may be a phone.
  if is_app_operation " $one"; then
    if ! printf '%s' "$one" | grep -qE '\-s[[:space:]]+emulator-[0-9]+'; then
      deny "a device-mutating adb command with no explicit '-s emulator-NNNN', in: $one"
    fi
  fi

  # gradle install / connected tasks fan out to every attached device.
  if printf '%s' "$one" | grep -qE 'gradlew[^|;&]*(install(Debug|Release)[A-Za-z]*|connectedAndroidTest|connectedCheck|connectedDebugAndroidTest)'; then
    if [ "$carried" != "yes" ] \
       && ! printf '%s' "$one" | grep -qE 'ANDROID_SERIAL=emulator-[0-9]+'; then
      deny "a gradle install/connected task with no 'ANDROID_SERIAL=emulator-NNNN' pin — it installs to ALL attached devices, in: $one"
    fi
  fi
}

carried_pin=""
while IFS= read -r one; do
  [ -n "$one" ] || continue
  if printf '%s' "$one" | grep -qE '^[[:space:]]*export[[:space:]]+ANDROID_SERIAL=emulator-[0-9]+([[:space:]]|$)' \
     || printf '%s' "$one" | grep -qE '^[[:space:]]*ANDROID_SERIAL=emulator-[0-9]+[[:space:]]*$'; then
    carried_pin="yes"
  fi
  judge_one "$one" "$carried_pin"
done <<< "$command"

exit 0
