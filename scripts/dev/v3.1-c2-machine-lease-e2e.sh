#!/usr/bin/env bash
# One machine, one set of device ledgers.
#
# A lease says who holds a device, what they opened on it and on which
# port. Every field of that is about the machine, and until 2026-08-11
# they were written into whichever `.smix/` was above the working
# directory. That night a runner was found holding port 22087 with no
# record of it: the rule says find a runner's owner before touching it,
# the check came back empty, so it could neither be confirmed an orphan
# nor killed. It was on the books the whole time — in another
# workspace's books.
#
# The hard part of proving this is that "four checkouts agree" is also
# true of things that were never shared. `smix sim list` asks simctl, so
# it answers the same from every tree whether or not anything moved; the
# first version of the sibling checkpoint's acceptance measured exactly
# that and would have passed before the work started. So the load-bearing
# step here is step 7: a device that is booted *right now* and has no
# ledger must be reported as nobody's. Only a ledger can say that. simctl
# would say "Booted".
#
# Usage: bash scripts/dev/v3.1-c2-machine-lease-e2e.sh
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source=../lib/e2e-binary.sh
source "$ROOT/scripts/lib/e2e-binary.sh"
# shellcheck source=../lib/e2e-devices.sh
source "$ROOT/scripts/lib/e2e-devices.sh"
PASS=0
FAIL=0

step() { echo; echo "=== $* ==="; }
ok()   { echo "  PASS: $*"; PASS=$((PASS + 1)); }
bad()  { echo "  FAIL: $*"; FAIL=$((FAIL + 1)); }

step "0. build"
cargo build -p smix-cli --manifest-path "$ROOT/Cargo.toml" >/dev/null 2>&1 \
    || { echo "cannot build smix-cli"; exit 2; }
[ -x "$SMIX" ] || { echo "no smix at $SMIX"; exit 2; }

case "$("$SMIX" status --help 2>/dev/null)" in
    *--all*) ;;
    *) echo "this smix has no \`status --all\` — wrong binary"; exit 2 ;;
esac
# the devices a ledger describes, one per line: id, since when, holder pid.
# `status` also lists devices that are merely running; those have no `since`
ledger_rows() { python3 -c 'import json, sys
for d in json.load(sys.stdin)["devices"]:
    if d.get("since"):
        print(d["id"], d["since"], (d.get("holder") or {}).get("pid"))'; }

# what `status --all --json` printed, and success only when the command
# exited 0 and said `ok`: no rows is an answer only from a command that ran
status_all() {
    local out
    out="$("$SMIX" status --all --json 2>/dev/null)" || return 1
    printf '%s' "$out" | python3 -c 'import json, sys
sys.exit(0 if json.load(sys.stdin).get("ok") is True else 1)' || return 1
    printf '%s\n' "$out"
}

step "1. every ledger this machine has"
# Devices with a ledger are off limits: they belong to whoever is holding
# them, and this script is not it. A listing that failed says nothing about
# which those are, so nothing is picked from it.
if ! ALL_LEDGERS="$("$SMIX" status --all --json 2>/dev/null)"; then
    echo "smix status failed — which devices are somebody's cannot be told:"
    echo "$ALL_LEDGERS"
    exit 2
fi
echo "$ALL_LEDGERS"
LEDGERED="$(printf '%s\n' "$ALL_LEDGERS" | ledger_rows | awk '{print $1}')"
has_ledger() { grep -qx "$1" <<< "$LEDGERED"; }

step "2. pick two devices, neither of them anybody's"
# The one this script boots and shuts down is one of the suite's own
# simulators. Any shut-down simulator without a ledger used to qualify, and
# on a shared machine that booted another project's device — its not
# having a ledger says nobody is holding it now, not that it is ours.
OWN_IDLE=" $E2E_IOS_SECOND $E2E_IOS_THIRD "
DEVICES="$(xcrun simctl list devices -j)"
# BUSY first: booted, no ledger. IDLE second: not booted, no ledger.
# In that order, so the two can never be the same device.
BUSY=""
IDLE=""
while read -r udid state; do
    has_ledger "$udid" && continue
    if [ "$state" = "Booted" ] && [ -z "$BUSY" ]; then BUSY="$udid"; fi
    if [ "$state" = "Shutdown" ] && [ -z "$IDLE" ] && [[ "$OWN_IDLE" == *" $udid "* ]]; then IDLE="$udid"; fi
done <<EOF
$(printf '%s' "$DEVICES" | python3 -c '
import json, sys
for runtime, devs in json.load(sys.stdin)["devices"].items():
    for d in devs:
        if d.get("isAvailable"):
            print(d["udid"], d["state"])
')
EOF

if [ -z "$IDLE" ]; then
    echo "none of the suite's own simulators ($E2E_IOS_SECOND, $E2E_IOS_THIRD) is shut down without a ledger — cannot run"
    exit 2
fi
echo "  IDLE (this script will boot and shut down): $IDLE"
echo "  BUSY (booted, nobody's, never touched):     ${BUSY:-none available}"

# Teardown restores what this script changed and nothing else. The device
# was down when we arrived; that is the state it goes back to, through
# smix, which shuts down only a device its ledger says smix booted. A
# teardown that did not finish makes the script fail, whatever it judged.
WE_BOOTED=no
cleanup() {
    local rc=$? said
    [ -z "${FROZEN:-}" ] || rm -rf "$FROZEN"
    [ -z "${EMPTY:-}" ] || rm -rf "$EMPTY"
    if [ "$WE_BOOTED" = yes ]; then
        echo "  restoring $IDLE to shut down"
        if ! said="$("$SMIX" sim shutdown --device "$IDLE" 2>&1)"; then
            echo "  FAIL: sim shutdown --device $IDLE did not finish: $said"
            [ "$rc" = 0 ] && rc=1
        fi
        if ! said="$("$SMIX" lease prune 2>&1)"; then
            echo "  FAIL: lease prune did not finish: $said"
            [ "$rc" = 0 ] && rc=1
        fi
    fi
    exit "$rc"
}
trap cleanup EXIT

step "3. boot it from this checkout"
"$SMIX" sim boot --device "$IDLE" --wait-ms 600000 >/dev/null 2>&1 || { echo "boot failed"; exit 2; }
WE_BOOTED=yes
ok "booted $IDLE"

step "4. every checkout on this machine, one answer"
# Found rather than listed. A hard-coded set of paths would name
# somebody's working tree in a repository that ships, and would make
# this script answer "one checkout agrees with itself" anywhere else.
# `|| true`: find exits non-zero on the first directory it may not
# read, and under `set -e` that ends the script — which it did, one step
# after reporting a pass, leaving a booted simulator to the trap.
TREES="$( { find "$HOME" -maxdepth 4 -type d -name .smix 2>/dev/null || true; } | sed 's|/.smix$||' | head -8)"
TREES="$(printf '%s\n%s\n' "$ROOT" "$TREES" | sort -u)"
# Read from a frozen copy of the machine's ledgers, not the live ones:
# other sessions boot and lease devices on this machine while the script
# runs, and four reads a few seconds apart then disagree because the
# machine changed, not because the checkout does. A holder's liveness can
# still change under the copy, so every other checkout's read sits between
# two reads from this one; if those two differ, the round saw a change and
# says nothing about checkouts.
MACHINE="${SMIX_MACHINE_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/smix}"
FROZEN="$(mktemp -d)"
cp -R "$MACHINE/." "$FROZEN/" 2>/dev/null || true
# a read that failed is its own answer, never the hash of no rows
read_in() { (
    cd "$1" || { echo "no-such-tree"; exit; }
    said="$(SMIX_MACHINE_DIR="$FROZEN" status_all)" || { echo "status-failed"; exit; }
    printf '%s\n' "$said" | ledger_rows | sort | shasum | awk '{print $1}'
); }
SEEN=0
DISAGREE=""
UNSTABLE=""
while read -r w; do
    [ -n "$w" ] && [ -d "$w" ] || continue
    SEEN=$((SEEN + 1))
    [ "$w" = "$ROOT" ] && continue
    judged=no
    for round in 1 2 3; do
        before="$(read_in "$ROOT")"; theirs="$(read_in "$w")"; after="$(read_in "$ROOT")"
        [ "$before" = "$after" ] || continue
        [ "$before" != status-failed ] || continue
        judged=yes
        echo "  $(basename "$w"): $theirs (this checkout: $before)"
        [ "$theirs" = "$before" ] || DISAGREE="$DISAGREE $(basename "$w")"
        break
    done
    [ "$judged" = yes ] || UNSTABLE="$UNSTABLE $(basename "$w")"
done <<< "$TREES"
rm -rf "$FROZEN"
if [ "$SEEN" -lt 2 ]; then
    bad "only $SEEN checkout found — one tree agreeing with itself proves nothing"
elif [ -n "$DISAGREE" ]; then
    bad "checkouts disagree about what this machine holds:$DISAGREE"
elif [ -n "$UNSTABLE" ]; then
    echo "  the ledgers changed under every round for:$UNSTABLE — cannot judge them"
    echo "C2-MACHINE-LEASE-SKIP"; exit 2
else
    ok "all $SEEN checkouts read the same ledgers"
fi

step "5. the device this script booted is on the books"
# Captured, then searched. A listing piped into `grep -q` reads as "not found"
# when it means "grep closed the pipe on its first match, the writer took
# SIGPIPE, and `pipefail` called the pipeline failed" — which is what the
# first run of this script reported, one step before the next question found
# the very ledger it had just said was missing.
if ! SAID="$(status_all)"; then
    bad "smix status did not answer, so whether $IDLE has a ledger was not read"
else
    LIST="$(printf '%s\n' "$SAID" | ledger_rows)"
    case "$LIST" in
        *"$IDLE"*) ok "$IDLE has a ledger" ;;
        *) bad "$IDLE was booted through smix and has no ledger" ;;
    esac
fi

step "6. from a checkout that never held it, ask who booted it"
# Any tree that is not this one. Named by discovery for the same reason
# as step 4.
OTHER="$(printf '%s\n' "$TREES" | grep -v "^$ROOT\$" | head -1)"
if [ -n "$OTHER" ] && [ -d "$OTHER" ]; then
    SAID="$( cd "$OTHER" && "$SMIX" status --device "$IDLE" --json 2>/dev/null )" || SAID=""
    case "$SAID" in
        *'"owner":"smix"'*|*'"owner": "smix"'*) ok "answered from another tree (owner smix)" ;;
        *) bad "another tree cannot see who booted it: $SAID" ;;
    esac
else
    echo "  SKIP: no second checkout on this machine"
fi

step "7. a booted device nobody recorded is nobody's"
# The step that separates "the ledgers are shared" from "simctl answers
# the same everywhere". BUSY is running right now; only a ledger can say
# it is not smix's.
if [ -n "$BUSY" ]; then
    SAID="$( cd "$OTHER" 2>/dev/null || cd "$ROOT"; "$SMIX" status --device "$BUSY" --json 2>/dev/null )" || SAID=""
    case "$SAID" in
        *'"owner":null'*|*'"owner": null'*) ok "a booted device with no ledger reports as nobody's (owner null)" ;;
        *) bad "expected owner null for an unrecorded booted device: $SAID" ;;
    esac
else
    echo "  SKIP: no booted device without a ledger to ask about"
fi

step "8. the list comes from the ledgers, not from the devices"
EMPTY="$(mktemp -d)"
if ! SAID="$(SMIX_MACHINE_DIR="$EMPTY" status_all)"; then
    bad "smix status did not answer for an empty machine dir, so no rows proves nothing"
else
    OUT="$(printf '%s\n' "$SAID" | ledger_rows)"
    case "$OUT" in
        "") ok "pointed at an empty machine dir, no device has a ledger" ;;
        *) bad "an empty machine dir still gave a device a ledger — this is reading the devices: $OUT" ;;
    esac
fi
rmdir "$EMPTY" 2>/dev/null || true

step "9. a live holder is not something to reclaim"
# Every ledger on this machine whose holder is alive must read as held,
# not as gone. A `reconcile` acting on the other verdict would tear
# down somebody's session, and until the ledgers were shared only their
# own tree could make that mistake.
GONE=""
ASKED=yes
if SAID="$(status_all)"; then
    GONE="$(printf '%s\n' "$SAID" | python3 -c 'import json, sys
for d in json.load(sys.stdin)["devices"]:
    h = d.get("holder") or {}
    if h.get("alive") is False:
        print(d["id"], h["pid"])')"
else
    ASKED=no
fi
if [ "$ASKED" = no ]; then
    bad "smix status did not answer, so no holder was read"
elif [ -z "$GONE" ]; then
    ok "no holder on this machine is called gone"
else
    LIVE=""
    CHECKED=0
    while read -r id pid; do
        [ -n "$id" ] || continue
        CHECKED=$((CHECKED + 1))
        state="$(ps -p "$pid" -o state= 2>/dev/null || true)"
        case "$state" in "") ;; Z*) ;; *) LIVE="$LIVE $id" ;; esac
    done <<< "$GONE"
    if [ -n "$LIVE" ]; then
        bad "holder called gone while a process has its pid:$LIVE"
    else
        ok "all $CHECKED holders called gone have no process"
    fi
fi

echo
echo "=== $PASS passed, $FAIL failed ==="
[ "$FAIL" = 0 ]
