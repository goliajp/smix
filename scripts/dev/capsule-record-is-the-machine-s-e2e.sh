#!/usr/bin/env bash
# `capsule up` records the capsule under this machine's directory and writes
# nothing about it into the checkout; `capsule down`, from another directory,
# finds it and takes the record away.
#
# Only the simulator E2E_IOS names is used, off on arrival and off again at the
# end. Exit 0 judged and passed, 1 judged and failed, 2 could not judge.
set -uo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
source "$ROOT/scripts/lib/e2e-binary.sh"
source "$ROOT/scripts/lib/gate-port.sh"
source "$ROOT/scripts/lib/deadline.sh"
# shellcheck source=../lib/e2e-devices.sh
source "$ROOT/scripts/lib/e2e-devices.sh"
# shellcheck source=../lib/runner-verbs.sh
source "$ROOT/scripts/lib/runner-verbs.sh"

PORT="$SMIX_RUNNER_PORT"

log() { printf '[capsule-record] %s\n' "$*" >&2; }
cannot_judge() { printf '[capsule-record] CANNOT JUDGE: %s\n' "$*" >&2; exit 2; }
fail() { printf '[capsule-record] FAIL: %s\n' "$*" >&2; exit 1; }

WORK="$(mktemp -d)"
udid="" UP=0 WE_BOOTED=0
cleanup() {
  end_group_deadlines
  if [ "$UP" = 1 ]; then
    "$SMIX" capsule down --device "$udid" >/dev/null 2>&1 || printf 'warning: the capsule on %s was not taken down\n' "$udid" >&2
  fi
  if [ "$WE_BOOTED" = 1 ] && [ "$(simulator_state "$udid")" = Booted ]; then
    "$SMIX" sim shutdown --device "$udid" >/dev/null 2>&1 || printf 'warning: %s was not shut down\n' "$udid" >&2
  fi
  rm -rf "${WORK:?}"
}

command -v xcrun >/dev/null 2>&1 || cannot_judge "no xcrun"
found="$("$SMIX" sim resolve --device "$E2E_IOS" 2>/dev/null | tail -1)"
[ -n "$found" ] || cannot_judge "no simulator registered as $E2E_IOS"
e2e_yield_if_held "$found"
[ "$(simulator_state "$found")" = Shutdown ] || cannot_judge "$found is not off on arrival — this boots it itself"
udid="$found"
trap cleanup EXIT
trap 'exit 143' TERM INT HUP

# this script's own checkout, so that whatever is in it a command put there
checkout="$WORK/checkout"
mkdir -p "$checkout/.smix" "$WORK/elsewhere/.smix"
record="$(dirname "$(dirname "$(e2e_ledger_path "$udid")")")/capsules/$udid.json"

# what the checkout has of a capsule: a file named for it, or one that says the
# simulator's id beside a runner port
beside() {
  local there=false
  [ ! -e "$record" ] || there=true
  python3 -c '
import json, pathlib, sys
root, udid = pathlib.Path(sys.argv[1]), sys.argv[2].encode()
found = [str(p.relative_to(root)) for p in sorted(root.rglob("*"))
         if p.is_file() and udid in (data := p.read_bytes()) and b"capture_endpoint" in data]
found += [str(p.relative_to(root)) for p in sorted(root.rglob("capsule"))]
print(json.dumps({"record": sys.argv[3] == "true", "checkout": found}))' "$checkout" "$udid" "$there"
}

log "capsule up and capsule down on $udid, port $PORT; its record is $record"
UP=1 WE_BOOTED=1
cd "$checkout" || cannot_judge "no $checkout"
said up 900 capsule up --device "$udid" --app com.apple.Preferences --runner-port "$PORT" --no-capture || stopped_early capsule-record
say recorded 0 "$(beside)"
cd "$WORK/elsewhere" || cannot_judge "no $WORK/elsewhere"
said down 300 capsule down --device "$udid" && UP=0
say unrecorded 0 "$(beside)"
cd "$ROOT" || cannot_judge "no $ROOT"
judged capsule-record CAPSULE-RECORD-E2E-PASS
