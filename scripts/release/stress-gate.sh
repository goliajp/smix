#!/usr/bin/env bash
#
# Graded stress+smoke gate. Runs the corpus at a tier and reports a
# per-flow pass/fail + timing as structured JSON, so CI judges by
# machine rather than by log-reading. One corpus, two tiers:
#   --tier smoke   a key subset, per PR
#   --tier all     the full corpus, run by hand on a machine whose simulators match the corpus' Settings ids
# The tier -> flow-list decision lives in stress-select.py, never
# duplicated here.
#
# Modes:
#   stress-gate.sh --tier smoke|all [--parallel N] [--sim <ref>]
#   stress-gate.sh --tier smoke|all --dry-run     # select + parse, no device
#   stress-gate.sh --selftest                     # aggregation logic, no device
#
# Device selection: --sim <ref>, else $SMIX_CORPUS_SIM. Exit 0 = all
# green; 1 = a flow failed; 2 = usage/setup error.

set -uo pipefail
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

# A port of this gate's own, so a bystander runner cannot turn it red.
. "$REPO_ROOT/scripts/lib/gate-port.sh"
# What the device recorded when a flow's app went away (K2).
. "$REPO_ROOT/scripts/lib/crash-evidence.sh"
SELECT="$REPO_ROOT/scripts/release/stress-select.py"

# aggregate "flow|ok|ms" ... -> JSON array on stdout; returns 1 if any
# flow's ok is not 1. The pure core, exercised by --selftest.
aggregate() {
  local fails=0 json="[" first=1
  for r in "$@"; do
    IFS='|' read -r flow ok ms <<<"$r"
    [ "$ok" = "1" ] || fails=$((fails + 1))
    if [ "$first" = "1" ]; then first=0; else json+=","; fi
    local okj=false
    [ "$ok" = "1" ] && okj=true
    json+="{\"flow\":\"$flow\",\"ok\":$okj,\"ms\":$ms}"
  done
  json+="]"
  echo "$json"
  [ "$fails" -eq 0 ]
}

if [ "${1:-}" = "--selftest" ]; then
  out="$(aggregate 'a|1|100' 'b|1|200')" && rc=0 || rc=$?
  [ "$rc" = "0" ] || { echo "selftest FAIL: all-pass must exit 0"; exit 1; }
  echo "$out" | grep -q '"flow":"a"' || { echo "selftest FAIL: json missing flow"; exit 1; }
  out="$(aggregate 'a|1|100' 'b|0|200')" && rc=0 || rc=$?
  [ "$rc" != "0" ] || { echo "selftest FAIL: a failed flow must be non-zero"; exit 1; }
  echo "$out" | grep -q '"ok":false' || { echo "selftest FAIL: json missing the failure"; exit 1; }
  echo "stress-gate: selftest ok"
  exit 0
fi

TIER="smoke"; PARALLEL=""; DRY=0; SIM="${SMIX_CORPUS_SIM:-}"
# The runner's initial target bundle. `runner up` refuses to start
# without one (it would latch to a built-in default), and each flow
# rebinds to its own appId per request anyway, so this is just the
# initial binding. Defaults to the starter corpus's app.
BUNDLE="${SMIX_CORPUS_BUNDLE:-com.apple.Preferences}"
while [ $# -gt 0 ]; do
  case "$1" in
    --tier) TIER="$2"; shift 2 ;;
    --parallel) PARALLEL="$2"; shift 2 ;;
    --sim) SIM="$2"; shift 2 ;;
    --bundle) BUNDLE="$2"; shift 2 ;;
    --dry-run) DRY=1; shift ;;
    *) echo "unknown arg: $1" >&2; exit 2 ;;
  esac
done

# `mapfile` is bash 4+; macOS ships bash 3.2, so read into the array by
# hand to keep the gate runnable on the default shell.
FLOWS=()
while IFS= read -r _line; do
  [ -n "$_line" ] && FLOWS+=("$_line")
done < <(python3 "$SELECT" --tier "$TIER")
[ "${#FLOWS[@]}" -gt 0 ] || { echo "no flows for tier $TIER" >&2; exit 2; }
echo "stress-gate: tier=$TIER flows=${#FLOWS[@]}"

# shellcheck source=../lib/e2e-binary.sh
. "$REPO_ROOT/scripts/lib/e2e-binary.sh"

if [ "$DRY" = "1" ]; then
  # CI-safe: prove the tier's flows all parse, no device.
  # raw run: --dry-run parses the tier's flows on the host; no device, and a parse failure is the answer
  "$SMIX_BIN" run "${FLOWS[@]}" --device dry --dry-run
  exit $?
fi

[ -n "$SIM" ] || { echo "error: --sim <ref> or SMIX_CORPUS_SIM required for a device run" >&2; exit 2; }
STAMP="$(date +%Y%m%d-%H%M%S)"
LOG_DIR="$REPO_ROOT/target/stress-gate/$STAMP"; mkdir -p "$LOG_DIR"
# Not silenced: a teardown that fails leaves a runner on $SIM, and what
# it costs is not this gate but the next one to start one there.
cleanup() {
  local down_said
  if ! down_said="$("$SMIX_BIN" runner down --device "$SIM" 2>&1)"; then
    echo "stress gate: WARNING — the runner was not taken down. What it said:"
    printf '%s\n' "$down_said" | tail -3 | sed 's/^/  /'
  fi
}
trap cleanup EXIT

"$SMIX_BIN" sim boot --device "$SIM" >"$LOG_DIR/boot.log" 2>&1 || true
"$SMIX_BIN" runner up --device "$SIM" --app "$BUNDLE" >"$LOG_DIR/up.log" 2>&1 \
  || { echo "error: runner up failed"; tail -20 "$LOG_DIR/up.log" >&2; exit 3; }

# Run the flows. --parallel shards them across sims when the caller
# provides extra --sim refs via SMIX_CORPUS_ALSO_SIMS (space-separated);
# otherwise each runs on the one sim.
RESULTS=()
if [ -n "$PARALLEL" ] && [ -n "${SMIX_CORPUS_ALSO_SIMS:-}" ]; then
  also=(); for s in $SMIX_CORPUS_ALSO_SIMS; do also+=(--also-device "$s"); done
  start=$(python3 -c 'import time;print(int(time.time()*1000))')
  # raw run: the claim is that every flow passes under load; any failure fails it, and the log carries smix's line
  "$SMIX_BIN" run "${FLOWS[@]}" --device "$SIM" "${also[@]}" --parallel "$PARALLEL" \
    >"$LOG_DIR/parallel.log" 2>&1 && ok=1 || ok=0
  end=$(python3 -c 'import time;print(int(time.time()*1000))')
  # One log for a batch sharded across devices: which flow's app left, and
  # on which device, is not in it. Every device and every flow's app is
  # asked, and the summary says what was asked.
  for dev in "$SIM" $SMIX_CORPUS_ALSO_SIMS; do
    for flow in "${FLOWS[@]}"; do
      keep_crash_evidence_if_the_app_left ios "$dev" "$flow" "$((start / 1000))" \
        "$LOG_DIR/parallel.log" "$LOG_DIR/crash-evidence/$dev/$(basename "$flow" .yaml)"
    done
  done
  RESULTS+=("parallel-batch|$ok|$((end - start))")
else
  for flow in "${FLOWS[@]}"; do
    name="$(basename "$flow" .yaml)"
    start=$(python3 -c 'import time;print(int(time.time()*1000))')
    # raw run: the claim is that every flow passes under load; any failure fails it, and the log carries smix's line
    if "$SMIX_BIN" run "$flow" --device "$SIM" >"$LOG_DIR/$name.log" 2>&1; then ok=1; else ok=0; fi
    end=$(python3 -c 'import time;print(int(time.time()*1000))')
    keep_crash_evidence_if_the_app_left ios "$SIM" "$flow" "$((start / 1000))" \
      "$LOG_DIR/$name.log" "$LOG_DIR/crash-evidence/$name"
    echo "stress-gate: [$name] $([ $ok = 1 ] && echo PASS || echo FAIL) $((end - start))ms"
    RESULTS+=("$name|$ok|$((end - start))")
  done
fi

JSON="$(aggregate "${RESULTS[@]}")" && RC=0 || RC=1
echo "$JSON" >"$LOG_DIR/results.json"
echo "$JSON"
[ "$RC" = "0" ] && echo "stress-gate: GREEN tier=$TIER" || echo "stress-gate: RED tier=$TIER (see $LOG_DIR)"
exit "$RC"
