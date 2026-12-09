#!/usr/bin/env bash
# v2.12-C3 federation single-node e2e: the scheduler machine drives one
# remote node (mini by default) end to end — source sync -> config
# authority sync -> rebuild + freshness stamp -> readiness gate -> sim
# prep (explicit UDID, §9#1 sims only) -> the ignored Rust e2e test
# (parse_nodes → expand_slots → assign_flows → gate → remote_argv →
# run_ssh → JSON report lines) -> teardown. Every stage is machine
# judged; any failure stops the script with a FAIL marker.
set -euo pipefail

HOST="${SMIX_FED_NODE_HOST:-mini}"
REPO="${SMIX_FED_NODE_REPO:-workspace/goliajp/smix}"   # remote, relative to $HOME
SIM_NAME="sim-simx-001"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source=../lib/e2e-devices.sh
source "$ROOT/scripts/lib/e2e-devices.sh"
# shellcheck source=../lib/gate-port.sh
. "$ROOT/scripts/lib/gate-port.sh"

# Only shut down what this script booted, here and on the far node.
#
# In teardown `sim shutdown` reads as tidiness; in a suite it is how one
# script fails the ones after it. `smix sim boot` on a booted device is
# a no-op, so booting is not a way to acquire the right to shut down —
# what matters is whether it was already up when we arrived. The far
# node is somebody else's machine, so the same question is asked there.
WAS_BOOTED_LOCAL=no
WAS_BOOTED_REMOTE=no
FLOW_A="scripts/release/stress-corpus/launch-and-capture.yaml"
FLOW_B="scripts/release/stress-corpus/screenshot-twice.yaml"

log()  { printf '[c3-fed] %s\n' "$*"; }
fail() { printf '[c3-fed] FAIL: %s\n' "$*" >&2; exit 1; }

# An unmet precondition is not this suite's failure to report. Yielding to
# somebody else's batch, or a node that is not reachable here, says nothing
# about whether smix works — and FAIL says it does not, to whoever reads
# the suite next. A suite that cries wolf gets skimmed, and then a real
# failure gets skimmed with it.
cannot_judge() { printf '[c3-fed] %s\n' "$*" >&2; printf '%s\n' "C3-FEDERATION-SINGLE-SKIP"; exit 2; }


rssh() { ssh -o ConnectTimeout=5 -o BatchMode=yes "$HOST" "$@"; }

# --- 1. guards: node reachable, no batch owner on either side, flows exist ---
log "guard: $HOST reachable"
rssh true || cannot_judge "$HOST is not reachable over BatchMode ssh — this node is not available here"
REMOTE_REPO="$(rssh "cd $REPO && pwd")" || fail "remote repo $REPO missing on $HOST"
# The node's runner port, asked of the node. Its default is whoever else
# runs smix there — the node is somebody's machine too.
gate_free_port_on NODE_PORT rssh || fail "could not ask $HOST for a free port"
. "$ROOT/scripts/lib/remote-heavy-lock.sh"
log "taking bench-lock heavy on $HOST for this run (a benchmark there is waited for, up to 20 min)"
remote_heavy_lock "$HOST" 1200 || case $? in
  75) cannot_judge "a benchmark held $HOST for 20 min — re-run when it is done" ;;
  *) fail "could not take bench-lock heavy on $HOST: $REMOTE_LOCK_SAID" ;;
esac
[ -f "$ROOT/$FLOW_A" ] || fail "corpus flow missing: $FLOW_A"
[ -f "$ROOT/$FLOW_B" ] || fail "corpus flow missing: $FLOW_B"

WORK="$(mktemp -d)"
UDID=""
cleanup() {
  log "teardown: runner down + sim shutdown + remote artifacts + workdir"
  if [ -n "$UDID" ]; then
    rssh "cd '$REMOTE_REPO' && target/release/smix runner down --device $UDID --runner-port $NODE_PORT" || true
    if [ "$WAS_BOOTED_REMOTE" != "yes" ]; then
      rssh "cd '$REMOTE_REPO' && target/release/smix sim shutdown --device $UDID" || true
    fi
  fi
  rssh "cd '$REMOTE_REPO' && rm -f launch-capture.png shot-1.png shot-2.png" || true
  rm -rf "$WORK"
}
trap 'cleanup; remote_heavy_unlock' EXIT

# --- 2. source sync (house rsync shape; exclusion set not shrunk) ---
log "rsync sources -> $HOST:$REPO/"
# The machine's global git ignore keeps local-only files out of the copy.
rsync -a --stats --exclude-from="$HOME/.config/git/ignore" \
  --exclude='target/' --exclude='.git/' --exclude='node_modules/' \
  --exclude='.smix/' --exclude='swift-bridge/.build/' --exclude='*/build/' \
  "$ROOT/" "$HOST:$REPO/"

# --- 3. config authority sync: remote mirrors studio's .smix/config.yaml ---
if [ -f "$ROOT/.smix/config.yaml" ]; then
  log "config sync: studio config.yaml -> $HOST"
  rsync -a "$ROOT/.smix/config.yaml" "$HOST:$REPO/.smix/config.yaml"
  rssh "test -f '$REMOTE_REPO/.smix/config.yaml'" || fail "config sync: remote config.yaml missing after sync"
else
  log "config sync: studio has no config.yaml — ensuring $HOST has none"
  rssh "rm -f '$REMOTE_REPO/.smix/config.yaml'"
  rssh "test ! -f '$REMOTE_REPO/.smix/config.yaml'" || fail "config sync: remote config.yaml still present"
fi

# --- 4. rebuild + freshness stamp (cargo judges freshness; stamp only on success) ---
log "remote rebuild (cargo build --release -p smix-cli) + stamp"
rssh "cd '$REMOTE_REPO' && cargo build --release -p smix-cli && touch target/.smix-fed-stamp" \
  || fail "remote rebuild failed — not running stale"

# --- 5. readiness gate, independent recheck (same shape as readiness_argv) ---
log "readiness gate recheck"
rssh "cd '$REMOTE_REPO' && test -f target/.smix-fed-stamp && test -x target/release/smix && [ -z \"\$(find crates -name '*.rs' -newer target/.smix-fed-stamp)\" ]" \
  || fail "readiness gate red after rebuild — sync/rebuild sequence did not converge"

# --- 6. device resolution + prep (§9#1 sims only, explicit UDID) ---
log "resolve $SIM_NAME UDID on $HOST"
SIM_LINES="$(rssh "cd '$REMOTE_REPO' && m=\$(mktemp -d) && trap 'rm -rf \"\$m\"' EXIT && SMIX_MACHINE_DIR=\"\$m\" target/release/smix sim list 2>/dev/null" | grep -F "$SIM_NAME")" \
  || fail "$SIM_NAME not in remote sim list"
[ "$(printf '%s\n' "$SIM_LINES" | wc -l | tr -d ' ')" = 1 ] \
  || fail "$SIM_NAME matches more than one sim list line: $SIM_LINES"
UDID="$(printf '%s\n' "$SIM_LINES" | grep -oE '[0-9A-F]{8}-[0-9A-F]{4}-[0-9A-F]{4}-[0-9A-F]{4}-[0-9A-F]{12}')" \
  || fail "no UDID in sim list line: $SIM_LINES"
# Asked now that the device is known. Asked before (as this was since
# v2.12), the question was about an empty UDID, and the answer decided
# whether teardown shut down a simulator somebody else may have booted.
[ "$(simulator_state "$UDID" rssh)" = Booted ] && WAS_BOOTED_REMOTE=yes
# The device, not the machine: another project's batch on its own device
# is not a reason to stand down (2026-09-26).
e2e_yield_if_held "$UDID" rssh "cd '$REMOTE_REPO' && target/release/smix"
log "sim boot + runner up ($UDID, port $NODE_PORT)"
rssh "cd '$REMOTE_REPO' && target/release/smix sim boot --device $UDID" || true
rssh "cd '$REMOTE_REPO' && target/release/smix runner up --device $UDID --app com.apple.Preferences --runner-port $NODE_PORT" \
  || fail "runner up did not reach ready on $HOST"

# --- 7. drive the ignored Rust e2e test (the product-side leg) ---
log "drive federation_e2e_single_node_runs_flows_on_mini (ignored test)"
cat >"$WORK/nodes.yaml" <<YAML
nodes:
  - name: c3-node
    host: $HOST
    repo: $REMOTE_REPO
    devices: [{ device: $UDID, platform: ios }]
    runnerPort: $NODE_PORT
YAML
(
  cd "$ROOT"
  SMIX_FED_E2E_NODES="$WORK/nodes.yaml" \
  SMIX_FED_E2E_FLOWS="$FLOW_A,$FLOW_B" \
    cargo test -p smix-cli --bin smix federation::tests::federation_e2e_single_node_runs_flows_on_mini -- --ignored --exact --nocapture
) > "$WORK/cargo-test.log" 2>&1 || { cat "$WORK/cargo-test.log"; fail "ignored e2e test red — the single-node loop did not close"; }
cat "$WORK/cargo-test.log"
# An exact name that matches nothing runs zero tests and exits 0. The filter
# used to be a prefix, which also matched the other federation e2e and
# panicked on its missing environment (2026-09-26).
grep -q 'test result: ok. 1 passed' "$WORK/cargo-test.log" \
  || fail "the single-node e2e test did not run exactly once — is its name still federation::tests::federation_e2e_single_node_runs_flows_on_mini?"

# --- 8. marker (teardown runs via trap) ---
log "C3-FED-E2E-PASS"
