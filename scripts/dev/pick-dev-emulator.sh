#!/usr/bin/env bash
# Print the serial of a running Android emulator this machine's ledger
# says smix booted, or refuse.
#
# The Android counterpart of pick-dev-sim.sh, and the same rule for the
# same reason. Two release gates and five e2e scripts here took "the
# first emulator-* adb lists", and one day another person driving smix
# on this machine had an emulator on that port — so the gates drove
# theirs, and six smoke scripts defaulting to emulator-5554 stopped it
# on teardown. Nobody did anything wrong. Nothing asked whose it was.
#
# Eligible = adb lists it as `device` AND `smix status --device <serial>`
# names an owner of this machine's, meaning a ledger says smix booted it
# OR somebody said out loud that this machine answers for it. An emulator started by hand, from
# Android Studio, or from a tool that writes no ledger has neither and is
# left alone. The cost of refusing is a message telling you what to run;
# the cost of claiming is somebody's session.
#
# The second half of that used to be missing, and the gap had a shape:
# this machine's own dedicated AVD, running, started by a hand that wrote
# no ledger, was drivable by nobody. The way through was
# SMIX_ANDROID_SERIAL, which records nothing and is gone when the command
# exits — so every release made the same decision again and none of them
# could be read afterwards. `smix lease claim --device <serial>` is that decision
# with somewhere to live. This script did not change to gain it.
#
# Usage:  SERIAL="$(bash scripts/dev/pick-dev-emulator.sh)" || exit $?
# Exit:   0 with the serial on stdout; 2 when no emulator here may be
#         driven (none running, or only others'); 1 when this cannot be
#         judged (no smix, no adb) or more than one is eligible. A reason
#         is always on stderr.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"

# Which smix answers the ownership question. `SMIX_BIN` is authoritative
# when set; otherwise this tree's debug build, resolved where every other
# script resolves it. Not the PATH: that holds the last release
# installed, which may lack `status --device` ("nothing is eligible" rather
# than "this binary cannot answer") and is not the binary under test.
# shellcheck source=../lib/e2e-binary.sh
. "$ROOT/scripts/lib/e2e-binary.sh"
case "$("$SMIX" status --help 2>/dev/null)" in
    *--device*) ;;
    *) SMIX="" ;;
esac

# Who answers for a device, in `smix status`'s word: `smix` (a ledger says
# smix booted it), `claim`, `scope` (a scope somebody else holds covers
# it), `none`, or `unasked` when the question could not be put.
owner_of() {
    local said
    if ! said="$("$SMIX" status --device "$1" --json 2>/dev/null)"; then
        echo unasked
        return
    fi
    printf '%s' "$said" | python3 -c '
import json, sys
try:
    rows = json.load(sys.stdin)["devices"]
    print((rows[0].get("owner") if len(rows) == 1 else None) or "none")
except (ValueError, KeyError, TypeError, AttributeError):
    print("unasked")
'
}

if [ -z "$SMIX" ]; then
    echo "pick-dev-emulator: no smix here can answer who booted a device — \
build this workspace, or set SMIX_BIN." >&2
    echo "pick-dev-emulator: refusing rather than taking the first emulator adb \
lists, which is the proxy that handed a release gate somebody else's device." >&2
    exit 1
fi

command -v adb >/dev/null 2>&1 || {
    echo "pick-dev-emulator: no adb on PATH — this needs the Android SDK" >&2
    exit 1
}

RUNNING="$(adb devices 2>/dev/null | awk '/^emulator-[0-9]+[[:space:]]+device$/ { print $1 }')"
if [ -z "$RUNNING" ]; then
    echo "pick-dev-emulator: adb lists no running emulator — boot one with \
\`smix sim boot --device <alias>\`, or pass the serial explicitly" >&2
    exit 2
fi

# Of those, the ones a ledger says smix booted or somebody claimed. Only
# those two answers are eligible: "no ledger" is precisely the state a
# hand-started emulator is in, and "cannot answer" is not a licence. An
# emulator in a scope somebody else holds answers `scope`: smix booted it
# for another session, which is not this script's to drive.
ELIGIBLE=""
UNCLAIMED=""
SCOPED=""
while read -r serial; do
    [ -n "$serial" ] || continue
    owner="$(owner_of "$serial")"
    case "$owner" in
        smix|claim)
            ELIGIBLE="$ELIGIBLE$serial
"
            ;;
        scope)
            SCOPED="$SCOPED  $serial
"
            ;;
        *)
            UNCLAIMED="$UNCLAIMED  $serial (owner: $owner)
"
            ;;
    esac
done <<EOF2
$RUNNING
EOF2

COUNT="$(printf '%s' "$ELIGIBLE" | grep -c . || true)"
case "$COUNT" in
    1)
        printf '%s\n' "$ELIGIBLE" | head -1
        ;;
    0)
        if [ -n "$SCOPED" ]; then
            echo "pick-dev-emulator: these are another session's, in a scope it \
holds (\`smix status --device <serial>\` says which):" >&2
            printf '%s' "$SCOPED" >&2
        fi
        [ -n "$UNCLAIMED" ] || {
            echo "pick-dev-emulator: no emulator of this machine's own is \
running — boot one with \`smix sim boot --device <alias>\`" >&2
            exit 2
        }
        echo "pick-dev-emulator: emulators are running and none has a ledger \
saying smix booted it:" >&2
        printf '%s' "$UNCLAIMED" >&2
        echo "pick-dev-emulator: an emulator started by hand is not smix's to \
drive. Either boot one through smix — \`smix sim boot --device <alias>\` — or, if one \
of the above is this machine's and nobody is using it, say so once and it \
stays said: \`smix lease claim --device <serial>\`. That grants driving and not \
shutting down, and the ledger ends it when the device goes off." >&2
        exit 2
        ;;
    *)
        echo "pick-dev-emulator: $COUNT emulators are smix-booted and this script \
does not choose between them — pass the serial explicitly:" >&2
        printf '%s' "$ELIGIBLE" | sed 's/^/  /' >&2
        exit 1
        ;;
esac
