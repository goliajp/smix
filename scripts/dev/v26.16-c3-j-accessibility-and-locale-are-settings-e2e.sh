#!/usr/bin/env bash
# `sim accessibility` and `sim locale` are `sim settings` under other
# names: what one writes the other reads, on a simulator booted or shut
# down and on an emulator.
#
#   1. simulator, shut down: `sim settings --json` holds only language and
#      region (before, a shut-down simulator read as every default);
#      `sim locale fr-FR` writes its preferences file and settings reads
#      fr / FR; `sim settings bold-text=on` is refused, naming the boot
#   2. simulator, booted: it starts with the file's language (or this
#      machine's default one, which a boot applies over it);
#      `sim accessibility --bold-text on` reads on in
#      `sim settings`, and `sim locale ja-JP` reads ja / JP there
#   3. emulator: the same two, and `--reduce-transparency` and `sim locale
#      --reboot` are refused by name
#
# What each device read at the start is put back at the end.
#
# Exit: 0 judged and passed, 1 judged and failed, 2 could not judge.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
source "$ROOT/scripts/lib/e2e-binary.sh"
source "$ROOT/scripts/lib/deadline.sh"
source "$ROOT/scripts/lib/e2e-devices.sh"
# `ios` or `android` runs one half; unset runs both
ONLY="${SMIX_C3J_ONLY:-}"
WORK="$(mktemp -d)"

log()  { printf '[c3-j] %s\n' "$*" >&2; }
fail() { printf '[c3-j] FAIL: %s\n' "$*" >&2; exit 1; }
cannot_judge() { printf '[c3-j] CANNOT JUDGE: %s\n' "$*" >&2; exit 2; }
case "$ONLY" in ""|ios|android) : ;; *) cannot_judge "SMIX_C3J_ONLY is ios or android, not $ONLY" ;; esac

UDID="" WE_BOOTED_SIM=0 SIM_LOCALE="" SIM_BOLD=""
SERIAL="" WE_BOOTED_EMU=0 EMU_RESTORE=""
cleanup() {
  if [ -n "$SIM_BOLD" ]; then "$SMIX" sim settings --device "$UDID" "bold-text=$SIM_BOLD" >/dev/null 2>&1 || log "could not put back bold-text=$SIM_BOLD"; fi
  if [ "$WE_BOOTED_SIM" = 1 ]; then "$SMIX" sim shutdown --device "$E2E_IOS" >/dev/null 2>&1 || true; fi
  # the simulator is off again here, so this is the shut-down path too
  if [ -n "$SIM_LOCALE" ]; then "$SMIX" sim locale --device "$UDID" "$SIM_LOCALE" >/dev/null 2>&1 || log "could not put back locale $SIM_LOCALE"; fi
  if [ -n "$EMU_RESTORE" ]; then
    # shellcheck disable=SC2086 # one word per setting
    "$SMIX" sim settings --device "$SERIAL" $EMU_RESTORE >/dev/null 2>&1 || log "could not put back: $EMU_RESTORE"
  fi
  if [ "$WE_BOOTED_EMU" = 1 ]; then "$SMIX" sim shutdown --device "$E2E_ANDROID" >/dev/null 2>&1 || true; fi
  rm -rf "${WORK:?}"
}
trap cleanup EXIT

# $1 json file of `sim settings --json`, $2 setting: its value, or `absent`
setting() {
  python3 - "$1" "$2" <<'PY'
import json, sys
s = json.load(open(sys.argv[1]))["settings"]
v = s.get(sys.argv[2], "absent")
print({True: "on", False: "off"}.get(v, v) if isinstance(v, bool) else v)
PY
}
settings_json() { with_deadline 60 "$SMIX" sim settings --device "$1" --json >"$2"; }

if [ "$ONLY" != android ]; then
UDID="$("$SMIX" sim resolve --device "$E2E_IOS" 2>/dev/null | tail -1)" || cannot_judge "no simulator $E2E_IOS"
[ "$(simulator_state "$UDID")" = Shutdown ] || cannot_judge "$E2E_IOS is booted; the first check needs it shut down"

# 1. shut down: only the preferences file, read and written
settings_json "$UDID" "$WORK/off.json" || fail "1: sim settings on a shut-down simulator"
KEYS="$(python3 -c 'import json,sys; print(" ".join(sorted(json.load(open(sys.argv[1]))["settings"])))' "$WORK/off.json")"
[ "$KEYS" = "language region" ] || fail "1: a shut-down simulator read as: $KEYS"
LANG0="$(setting "$WORK/off.json" language)"
REGION0="$(setting "$WORK/off.json" region)"
[ "$LANG0" != absent ] || cannot_judge "1: the simulator has no language in its preferences file"
SIM_LOCALE="$LANG0"; [ "$REGION0" = default ] || SIM_LOCALE="$LANG0-$REGION0"
with_deadline 60 "$SMIX" sim locale --device "$UDID" fr-FR >"$WORK/locale.out" || fail "1: sim locale fr-FR"
grep -q "shut down" "$WORK/locale.out" || fail "1: sim locale did not say it wrote a shut-down simulator: $(cat "$WORK/locale.out")"
settings_json "$UDID" "$WORK/off2.json" || fail "1: sim settings after sim locale"
[ "$(setting "$WORK/off2.json" language)/$(setting "$WORK/off2.json" region)" = fr/FR ] \
  || fail "1: after sim locale fr-FR settings reads $(setting "$WORK/off2.json" language)/$(setting "$WORK/off2.json" region)"
if "$SMIX" sim settings --device "$UDID" bold-text=on >"$WORK/refused.out" 2>&1; then
  fail "1: bold-text=on on a shut-down simulator passed"
fi
grep -q "boot it to set bold-text" "$WORK/refused.out" || fail "1: the refusal does not name the boot: $(cat "$WORK/refused.out")"
log "1: a shut-down simulator reads and takes only its language and region"

# 2. booted: accessibility and locale land where settings reads
WE_BOOTED_SIM=1
with_deadline 2000 "$SMIX" sim boot --device "$E2E_IOS" --wait-ms 1800000 >/dev/null 2>&1 || cannot_judge "sim boot --device $E2E_IOS"
settings_json "$UDID" "$WORK/on.json" || fail "2: sim settings on the booted simulator"
SIM_BOLD="$(setting "$WORK/on.json" bold-text)"
# a boot applies this machine's default language over the one in the file
BOOT_LANG="$("$SMIX" sim settings --default | sed -n 's/^ *language=//p')"
[ "$(setting "$WORK/on.json" language)" = "${BOOT_LANG:-fr}" ] \
  || fail "2: the simulator booted with $(setting "$WORK/on.json" language), not ${BOOT_LANG:-fr} (the file's fr, or this machine's default)"
with_deadline 60 "$SMIX" sim accessibility --device "$UDID" --bold-text on --json >"$WORK/a11y.json" || fail "2: sim accessibility --bold-text on"
python3 -c 'import json,sys; said = json.load(open(sys.argv[1])); assert said["verified"] is True and said["after"]["boldText"] is True' "$WORK/a11y.json" \
  || fail "2: sim accessibility reads bold text as $(cat "$WORK/a11y.json")"
with_deadline 60 "$SMIX" sim locale --device "$UDID" ja-JP >/dev/null || fail "2: sim locale ja-JP"
settings_json "$UDID" "$WORK/on2.json" || fail "2: sim settings after both"
GOT="$(setting "$WORK/on2.json" bold-text) $(setting "$WORK/on2.json" language)/$(setting "$WORK/on2.json" region)"
[ "$GOT" = "on ja/JP" ] || fail "2: settings reads $GOT, not on ja/JP"
log "2: on a booted simulator, accessibility and locale write what settings reads"
fi

if [ "$ONLY" != ios ]; then
# 3. emulator
if ! SERIAL="$("$SMIX" sim resolve --device "$E2E_ANDROID" 2>/dev/null | tail -1)" || [ -z "$SERIAL" ]; then
  WE_BOOTED_EMU=1
  with_deadline 2000 "$SMIX" sim boot --device "$E2E_ANDROID" --wait-ms 1800000 >/dev/null 2>&1 || cannot_judge "sim boot --device $E2E_ANDROID"
  SERIAL="$("$SMIX" sim resolve --device "$E2E_ANDROID" 2>/dev/null | tail -1)"
fi
case "$SERIAL" in emulator-*) : ;; *) cannot_judge "$E2E_ANDROID is '$SERIAL', not an emulator" ;; esac
settings_json "$SERIAL" "$WORK/emu.json" || fail "3: sim settings on the emulator"
EMU_RESTORE="bold-text=$(setting "$WORK/emu.json" bold-text) language=$(setting "$WORK/emu.json" language) region=$(setting "$WORK/emu.json" region)"
case "$EMU_RESTORE" in *absent*|*region=default*) EMU_RESTORE="bold-text=$(setting "$WORK/emu.json" bold-text)" ;; esac
with_deadline 60 "$SMIX" sim accessibility --device "$SERIAL" --bold-text on --json >"$WORK/ea11y.json" || fail "3: sim accessibility --bold-text on"
python3 -c 'import json,sys; said = json.load(open(sys.argv[1])); assert said["verified"] is True and said["after"]["boldText"] is True' "$WORK/ea11y.json" \
  || fail "3: sim accessibility reads bold text as $(cat "$WORK/ea11y.json")"
with_deadline 60 "$SMIX" sim locale --device "$SERIAL" ja-JP >/dev/null || fail "3: sim locale ja-JP"
settings_json "$SERIAL" "$WORK/emu2.json" || fail "3: sim settings after both"
GOT="$(setting "$WORK/emu2.json" bold-text) $(setting "$WORK/emu2.json" language)/$(setting "$WORK/emu2.json" region)"
[ "$GOT" = "on ja/JP" ] || fail "3: settings reads $GOT, not on ja/JP"
if "$SMIX" sim accessibility --device "$SERIAL" --reduce-transparency on >"$WORK/rt.out" 2>&1; then
  fail "3: --reduce-transparency passed on an emulator"
fi
grep -q "reduce-transparency" "$WORK/rt.out" || fail "3: the refusal does not name the setting: $(cat "$WORK/rt.out")"
if "$SMIX" sim locale --device "$SERIAL" en-US --reboot >"$WORK/rb.out" 2>&1; then
  fail "3: sim locale --reboot passed on an emulator"
fi
grep -q "reboot is for simulators" "$WORK/rb.out" || fail "3: the --reboot refusal says: $(cat "$WORK/rb.out")"
log "3: on an emulator, accessibility and locale write what settings reads"
fi

log "PASS"
