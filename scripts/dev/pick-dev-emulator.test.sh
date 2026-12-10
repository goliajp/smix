#!/usr/bin/env bash
# What the emulator picker exits with.
#
# Exit 2 means there is no emulator this run may drive: none running, or
# only ones somebody else holds or nobody booted through smix. Exit 1 is
# kept for a setup that cannot be judged (no smix that answers, no adb)
# and for a choice the picker will not make (more than one). A gate that
# reads only "non-zero" is unaffected; one that wants to say "skipped,
# no device" can tell it from a broken setup.
#
# Fakes only: a stub `adb devices` and a stub `smix status --device`.
set -uo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
PICKER="$ROOT/scripts/dev/pick-dev-emulator.sh"
PASS=0
FAIL=0

ok()  { echo "  PASS: $*"; PASS=$((PASS + 1)); }
bad() { echo "  FAIL: $*"; FAIL=$((FAIL + 1)); }

WORK="$(mktemp -d)"
trap 'rm -rf "${WORK:?}"' EXIT
mkdir -p "$WORK/bin" "$WORK/noadb"

# `adb devices`: one "serial state" row per argument
make_adb() {
    {
        echo '#!/usr/bin/env bash'
        echo 'echo "List of devices attached"'
        for row in "$@"; do
            echo "printf '%s\\tdevice\\n' '$row'"
        done
    } > "$WORK/bin/adb"
    chmod +x "$WORK/bin/adb"
}

# `smix status --device <serial> --json` names a per-serial owner: `smix`,
# `claim`, `scope` or `null`; `unasked` makes the command fail
make_smix() {
    {
        echo '#!/usr/bin/env bash'
        echo 'if [ "$1 $2" = "status --help" ]; then echo "--device <DEVICE>"; exit 0; fi'
        echo 'if [ "$1 $2 $4" != "status --device --json" ]; then exit 1; fi'
        echo 'case "$3" in'
        for pair in "$@"; do
            echo "  ${pair%%:*}) owner='${pair##*:}' ;;"
        done
        echo '  *) owner=null ;;'
        echo 'esac'
        echo '[ "$owner" != unasked ] || exit 1'
        echo '[ "$owner" = null ] || owner="\"$owner\""'
        echo 'printf "{\"ok\": true, \"devices\": [{\"id\": \"%s\", \"owner\": %s}], \"runners\": [], \"hidden\": 0}\n" "$3" "$owner"'
    } > "$WORK/smix"
    chmod +x "$WORK/smix"
}

# the picker with the stubs first on PATH; prints "<rc> <stdout>"
run_picker() {
    local out rc=0
    out="$(PATH="$1:/usr/bin:/bin" SMIX_BIN="$WORK/smix" /bin/bash "$PICKER" 2>"$WORK/err")" || rc=$?
    echo "$rc $out"
}

expect() {  # name, want, got
    if [ "$2" = "$3" ]; then ok "$1"; else bad "$1: want '$2', got '$3' ($(tr '\n' ' ' < "$WORK/err"))"; fi
}

echo "=== no emulator running → 2 ==="
make_adb
make_smix
expect "nothing running" "2 " "$(run_picker "$WORK/bin")"

echo "=== only another session's (owner scope) → 2 ==="
make_adb emulator-5554
make_smix emulator-5554:scope
expect "only another scope's" "2 " "$(run_picker "$WORK/bin")"

echo "=== only one smix did not boot (owner null) → 2 ==="
make_adb emulator-5554
make_smix emulator-5554:null
expect "only unclaimed" "2 " "$(run_picker "$WORK/bin")"

echo "=== no adb → 1 ==="
if PATH="$WORK/noadb:/usr/bin:/bin" command -v adb >/dev/null 2>&1; then
    bad "no adb: this machine has adb in /usr/bin or /bin, so the case cannot be built"
else
    make_smix
    expect "no adb" "1 " "$(run_picker "$WORK/noadb")"
fi

echo "=== two of this machine's own → 1 ==="
make_adb emulator-5554 emulator-5556
make_smix emulator-5554:smix emulator-5556:claim
expect "two eligible" "1 " "$(run_picker "$WORK/bin")"

echo "=== exactly one → 0 and its serial ==="
make_adb emulator-5554 emulator-5556
make_smix emulator-5554:smix emulator-5556:null
expect "one eligible" "0 emulator-5554" "$(run_picker "$WORK/bin")"

echo
echo "pick-dev-emulator: $PASS passed, $FAIL failed"
[ "$FAIL" = 0 ] && [ "$PASS" = 6 ]
