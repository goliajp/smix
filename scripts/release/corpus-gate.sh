#!/usr/bin/env bash
#
# v1.0.10 §D7 — release-gate that runs every `.yaml` under a corpus
# directory against a booted sim, refusing to succeed on any failure.
# Intended to be run BEFORE `scripts/release/ship.sh` — no publish
# proceeds if any yaml in the corpus fails.
#
# Corpus directory selection (in priority order):
#   1. --corpus-dir=<path> CLI flag
#   2. $SMIX_CORPUS_DIR env var
#   3. crates/smix-cli/tests/fixtures/bootstrap-corpus/
#
# The corpus is expected to be a flat directory of maestro-format
# `.yaml` files. Each file runs as its own `smix run --script <path>`
# invocation. The gate:
#   - Boots the target sim (via `smix sim boot --device <ref>`) if not already up
#   - Brings `smix runner up` (auto-syncs sources on version drift; §D2)
#   - Runs each yaml; a non-zero exit fails the gate immediately
#   - After completion, dumps `smix diagnostic dump --json` to a
#     timestamped file in target/release-gate/ for post-mortem
#   - Never leaves the sim in a modified state on refusal — teardown
#     runs regardless via trap
#
# Environment:
#   SMIX_CORPUS_SIM       — device ref (name / UDID / registry alias)
#                            required
#   SMIX_CORPUS_DIR       — corpus root (see priority above)
#   SMIX_CORPUS_TIMEOUT_S — per-yaml timeout in seconds (default 120)
#
# Exit codes:
#   0 — corpus green
#   1 — one or more yamls failed
#   2 — misconfiguration (missing sim, missing corpus, etc.)
#   3 — infrastructure failure (runner boot, sim boot)

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
# Default corpus: the 20-flow stress corpus built in-tree at v2.8-C5. The
# older default pointed at a consumer PR path that is not tracked in this
# repo; the in-tree corpus is what ship.sh and preflight can reach without
# a consumer checkout.
DEFAULT_CORPUS="$REPO_ROOT/scripts/release/stress-corpus"

CORPUS_DIR=""
SELFTEST=0
for arg in "$@"; do
  case "$arg" in
    --corpus-dir=*) CORPUS_DIR="${arg#*=}" ;;
    --help|-h)
      sed -n '2,30p' "${BASH_SOURCE[0]}"
      exit 0
      ;;
    --selftest) SELFTEST=1 ;;
  esac
done
: "${CORPUS_DIR:=${SMIX_CORPUS_DIR:-$DEFAULT_CORPUS}}"
: "${SMIX_CORPUS_TIMEOUT_S:=120}"

# --- guards --------------------------------------------------------------

# The verdict, given how many flows landed in each bucket.
#
# A separate function because it is the part with a decision in it, and
# a decision reachable only by booting a simulator is a decision nobody
# tests. `--selftest` drives it below.
#
# FLAKE IS NOT GREEN. A flow that needed a second attempt is a finding,
# and the exit code must not improve because one was granted — that is
# the whole difference between retrying to classify and retrying to
# absolve. The `--retry` restored here was removed once for being the
# second kind: it had been quietly forgiving a tap that reported itself
# missed because the hit chain was snapshotted after the touch, and
# retrying only made the gate quieter about it.
corpus_verdict() {
  local total="$1" passed="$2" flaky="$3" failed="$4"
  if [[ "$failed" -eq 0 && "$flaky" -eq 0 ]]; then
    echo "corpus gate: GREEN — $passed/$total passing"
    return 0
  fi
  echo "corpus gate: RED — $failed/$total failing, $flaky flaky ($passed clean)"
  return 1
}

if [[ "$SELFTEST" -eq 1 ]]; then
  fails=0
  check() { # label expected-exit expected-substring args...
    local label="$1" want_rc="$2" want_sub="$3"; shift 3
    local out rc
    out="$(corpus_verdict "$@")" && rc=0 || rc=$?
    if [[ "$rc" -ne "$want_rc" ]]; then
      echo "corpus-gate selftest: $label — exit $rc, wanted $want_rc" >&2
      fails=$((fails + 1))
    fi
    case "$out" in
      *"$want_sub"*) ;;
      *) echo "corpus-gate selftest: $label — output lacks '$want_sub': $out" >&2
         fails=$((fails + 1)) ;;
    esac
  }
  check "all clean is green"       0 "GREEN"     21 21 0 0
  check "a failure is red"         1 "1/21 failing" 21 20 0 1
  # The one that matters: no failures at all, one retry, still red.
  check "a flake alone is red"     1 "1 flaky"   21 20 1 0
  check "flakes are counted apart" 1 "2/21 failing, 3 flaky" 21 16 3 2
  if [[ "$fails" -ne 0 ]]; then
    echo "corpus-gate selftest: FAIL ($fails)" >&2
    exit 1
  fi
  echo "corpus-gate selftest: 4 cases pass"
  exit 0
fi

if [[ -z "${SMIX_CORPUS_SIM:-}" ]]; then
  echo "error: SMIX_CORPUS_SIM env var required (sim name / UDID / registry alias)" >&2
  exit 2
fi

if [[ ! -d "$CORPUS_DIR" ]]; then
  echo "error: corpus dir not found: $CORPUS_DIR" >&2
  echo "hint: pass --corpus-dir=<path>, or set SMIX_CORPUS_DIR, or place the insight-bootstrap-corpus PR at the default." >&2
  exit 2
fi

# Portable to macOS's /bin/bash 3.2 (which has no `mapfile`): read into
# an array via while-read on NUL-safe input isn't needed here — the file
# names come from `find`, and none in-tree carry newlines.
YAMLS=()
while IFS= read -r line; do
  YAMLS+=("$line")
done < <(find "$CORPUS_DIR" -type f -name '*.yaml' | sort)
if [[ ${#YAMLS[@]} -eq 0 ]]; then
  echo "error: no .yaml files under $CORPUS_DIR" >&2
  exit 2
fi

# Exported by the helper, so the flake classifier below reads the
# records of the binary this gate drives. It read the PATH's while this
# was a plain assignment.
# shellcheck source=../lib/e2e-binary.sh
. "$REPO_ROOT/scripts/lib/e2e-binary.sh"

# A port of this gate's own, so a bystander runner cannot turn it red.
. "$REPO_ROOT/scripts/lib/gate-port.sh"
# What the device recorded when a flow's app went away (K2).
. "$REPO_ROOT/scripts/lib/crash-evidence.sh"

STAMP="$(date +%Y%m%d-%H%M%S)"
LOG_DIR="$REPO_ROOT/target/release-gate/$STAMP"
mkdir -p "$LOG_DIR"

# Which runtime this ran against, because a verdict without it cannot be
# attributed. `portable-nav-detail-and-back` fails on CI and passes here
# every time, and the logs could not say whether that is a runtime
# difference: this machine has only 26.5 and the runner has 18.5 through
# 26.2, but nothing recorded which one the gate's own sim landed on.
SIM_RUNTIME="$(xcrun simctl list devices -j 2>/dev/null | python3 -c '
import json, sys
udid = sys.argv[1]
for runtime, devices in json.load(sys.stdin)["devices"].items():
    for d in devices:
        if d["udid"] == udid:
            print(runtime.rsplit(".", 1)[-1], d.get("name", ""))
            raise SystemExit
print("unknown")
' "$SMIX_CORPUS_SIM" 2>/dev/null || echo unknown)"
echo "corpus gate: sim=$SMIX_CORPUS_SIM runtime=$SIM_RUNTIME corpus=$CORPUS_DIR yamls=${#YAMLS[@]} port=$SMIX_RUNNER_PORT log=$LOG_DIR"

# --- teardown ------------------------------------------------------------

cleanup() {
  echo "corpus gate: tearing down runner"
  # Not silenced. A teardown that fails leaves a runner on this sim, and
  # the next thing to start one there gets two xcodebuild sessions
  # terminating each other's runner app -- measured 2026-08-29 from the
  # other side: 23 of these 26 flows red, every one of them blaming
  # `runner unreachable`. The failure that caused it was an argument
  # error, and it had been going to /dev/null for a whole cycle.
  local down_said
  if ! down_said="$("$SMIX_BIN" runner down --runner-port "$SMIX_RUNNER_PORT" 2>&1)"; then
    echo "corpus gate: WARNING — the runner was not taken down. What it said:"
    printf '%s\n' "$down_said" | tail -3 | sed 's/^/  /'
  fi
  # The corpus's `takeScreenshot` steps write to the working directory,
  # which for the release gate is the repo root — so a gate run left six
  # untracked PNGs behind every time. They are named by the flows, so
  # the list comes from the flows rather than from a copy of it here.
  for shot in $(grep -rh 'takeScreenshot' "$CORPUS_DIR"/*.yaml \
                | sed 's/.*takeScreenshot: *//' | sort -u); do
    rm -f "$REPO_ROOT/$shot"
  done
  # The runner's own log, beside the flows' — the other side of every
  # request. A step that "was sent and no answer came back" cannot be told
  # from the host alone: CI once had only the host's half. `runner up`
  # names the file, as `Log: <path>.` on a cold start and `log <path>,`
  # on a warm one; copied after `down` so the stop is in it too.
  local runner_log
  runner_log="$(grep -oE '[Ll]og:? /[^ ,]+\.log' "$LOG_DIR/runner-up.log" 2>/dev/null \
    | head -1 | sed -E 's/^[Ll]og:? //')"
  if [ -n "$runner_log" ] && [ -f "$runner_log" ]; then
    cp "$runner_log" "$LOG_DIR/runner.log"
  else
    echo "corpus gate: WARNING — no runner log to keep (runner up named '${runner_log:-nothing}')"
  fi
  # Diagnostic dump AFTER runner down — captures the last observed state.
  "$SMIX_BIN" diagnostic dump --json \
    > "$LOG_DIR/diagnostic-dump.json" 2>/dev/null || true
}
trap cleanup EXIT

# --- setup ---------------------------------------------------------------

# `sim boot` is idempotent in intent — an already-booted sim is fine here,
# the gate needs it up not freshly cycled. `xcrun simctl` returns exit 149
# with SimError 405 ("Unable to boot device in current state: Booted") on a
# booted sim; treat that as success.
echo "corpus gate: ensuring sim $SMIX_CORPUS_SIM is booted"
if "$SMIX_BIN" sim boot --device "$SMIX_CORPUS_SIM" >"$LOG_DIR/sim-boot.log" 2>&1; then
  :
elif grep -q 'current state: Booted' "$LOG_DIR/sim-boot.log"; then
  echo "corpus gate: sim already booted"
else
  echo "error: sim boot failed"
  cat "$LOG_DIR/sim-boot.log" >&2
  exit 3
fi

# The Settings flows name what Settings shows in English, and on a
# simulator in another language they fail as "not visible", which reads as
# a product defect: sim-smix-02 came back from `simctl erase` in the host's
# language (zh-Hans) and two flows went red for that alone.
SIM_LANG="$(xcrun simctl spawn "$SMIX_CORPUS_SIM" defaults read -g AppleLanguages 2>/dev/null \
  | tr -d ' \n()"' | cut -d, -f1)"
case "$SIM_LANG" in
  en | en-* | en_*) : ;;
  *)
    echo "error: $SMIX_CORPUS_SIM's first language is '${SIM_LANG:-unreadable}', and the Settings flows read English names — set it: smix sim locale --device $SMIX_CORPUS_SIM en_US --reboot" >&2
    exit 3
    ;;
esac

# The fixture app, which is what makes this corpus more than one subject.
#
# Twenty flows against Settings is one subject walked twenty ways, and a
# system app is not an ordinary one — preinstalled, stable ids, windows
# owned by the system. A defect that only shows on an ordinary app was
# invisible to every device gate here at once, which is how a consumer
# found `/tree` carrying the SystemUI windows and not their app's while
# everything in this repository was green.
#
# A build failure fails the gate rather than letting the fixture flow go
# red on "the app is not installed": those are different causes and the
# second one names the wrong thing.
echo "corpus gate: building and installing the fixture app"
if ! bash "$REPO_ROOT/scripts/dev/build-fixture-app.sh" >"$LOG_DIR/fixture-build.log" 2>&1; then
  echo "error: the fixture app did not build" >&2
  tail -20 "$LOG_DIR/fixture-build.log" >&2
  exit 3
fi
FIXTURE_APP="$REPO_ROOT/test-fixtures/demo-app/build/SmixFixture.app"
if ! "$SMIX_BIN" sim install --device "$SMIX_CORPUS_SIM" "$FIXTURE_APP"      >"$LOG_DIR/fixture-install.log" 2>&1; then
  echo "error: the fixture app did not install on $SMIX_CORPUS_SIM" >&2
  tail -20 "$LOG_DIR/fixture-install.log" >&2
  exit 3
fi

# iOS `runner up` requires --app: the runner latches XCUIApplication to
# it. The stress corpus drives Preferences (v2.8-C5 shipping form); a flow
# naming a different appId rebinds per request through the App-Bundle-Id
# header, which is how the fixture flow reaches its own app.
: "${SMIX_CORPUS_BUNDLE:=com.apple.Preferences}"
echo "corpus gate: bringing runner up --app $SMIX_CORPUS_BUNDLE (auto-syncs sources on version drift)"
"$SMIX_BIN" runner up --device "$SMIX_CORPUS_SIM" --app "$SMIX_CORPUS_BUNDLE" >"$LOG_DIR/runner-up.log" 2>&1 \
  || { echo "error: runner up failed"; tail -25 "$LOG_DIR/runner-up.log" >&2; exit 3; }

# --- run corpus ----------------------------------------------------------

FAILURES=()
FLAKY=()

# Flows whose FLAKE is excused, from a local list named by
# SMIX_KNOWN_UNSTABLE that must carry a measured rate and a history for
# each one (known-unstable-scan enforces that). Without one, nothing is
# excused. Excused flows still RUN and a FAIL still fails the gate — what
# is excused is "needed a retry", not "did not work".
EXCUSED=""
if [[ -n "${SMIX_KNOWN_UNSTABLE:-}" ]]; then
  [[ -r "$SMIX_KNOWN_UNSTABLE" ]] || { echo "error: SMIX_KNOWN_UNSTABLE names $SMIX_KNOWN_UNSTABLE, which cannot be read" >&2; exit 3; }
  EXCUSED="$(sed -n 's/^| `\([a-z0-9-]*\)` |.*/\1/p' "$SMIX_KNOWN_UNSTABLE")"
fi
EXCUSED_HIT=()
for yaml in "${YAMLS[@]}"; do
  name="$(basename "$yaml" .yaml)"
  echo "corpus gate: [$name] running..."
  yaml_log="$LOG_DIR/${name}.log"
  # Hard limit per yaml so one hang does not stall the gate. 124 on
  # timeout, as GNU timeout does — treated as fail either way.
  #
  # NOT `timeout` itself: that is GNU coreutils and macOS does not ship
  # it, so on a stock Mac this line was "command not found" for every
  # yaml, every one was recorded FAIL, and the gate could never be
  # anything but RED. A missing tool has to read as a missing tool, not
  # as a product failing all of its tests.
  # `smix run` takes the flow yaml as a positional (per `smix run --help`);
  # a stale `--script` flag would be rejected as "unexpected argument".
  # --device is required (post-fold: App is not bound to a UDID otherwise).
  #
  # `--retry 2`, and read the attempts afterwards.
  #
  # This flag was removed once, and the reason it was removed is still
  # true: TAP_MISSED on the two nav flows was called an iOS animation
  # race, and it was the hit chain being snapshotted after the touch —
  # a tap that opened a screen saw the destination under its own
  # coordinate and reported itself a miss. Retrying made the gate
  # quieter about that. "A flow that needs two attempts here is a
  # finding, not a pass."
  #
  # It is back on the other reading. The retry now exists to CLASSIFY,
  # not to absolve: a flow that needed a second attempt is reported
  # FLAKE, counted, and still fails the gate. What changes is that
  # "unsteady" and "broken" stop being the same red — they call for
  # different work, and until now the gate could not tell them apart.
  # If a FLAKE ever turns this gate green, the old objection is back and
  # the change was wrong.
  flow_started="$(date +%s)"
  # raw run: the claim is that every corpus flow passes; any failure fails it, and flake-classify reads smix's own record
  python3 "$REPO_ROOT/scripts/dev/run-with-timeout.py" "$SMIX_CORPUS_TIMEOUT_S" \
    "$SMIX_BIN" run "$yaml" --device "$SMIX_CORPUS_SIM" --retry 2 \
    >"$yaml_log" 2>&1 && rc=0 || rc=$?
  # Any attempt, including one a retry then passed: an app that left and
  # came back is the same finding as one that stayed gone.
  keep_crash_evidence_if_the_app_left ios "$SMIX_CORPUS_SIM" "$yaml" "$flow_started" \
    "$yaml_log" "$LOG_DIR/crash-evidence/$name"

  # The flow name as `smix run` records it, which is the yaml's stem.
  verdict="$(python3 "$REPO_ROOT/scripts/dev/flake-classify.py" "$name")"

  # The classifier reads a file `smix run` writes; the exit code comes
  # from the process itself. When they disagree the exit code wins, and
  # the disagreement is printed rather than swallowed — a classifier
  # reading the wrong record would otherwise look exactly like a flow
  # behaving well.
  case "$verdict:$rc" in
    PASS:0)  echo "corpus gate: [$name] PASS" ;;
    FLAKE:0)
      if printf '%s\n' "$EXCUSED" | grep -qx "$name"; then
        echo "corpus gate: [$name] FLAKE (known-unstable, excused) — passed on a retry"
        EXCUSED_HIT+=("$name")
      else
        echo "corpus gate: [$name] FLAKE — passed on a retry"
        FLAKY+=("$name")
      fi
      ;;
    NORECORD:0)
      # The flow ran, so a record must exist. None means the
      # classifier is not reading what `smix run` writes, and every
      # verdict it gives is worthless — which is exactly how this
      # shipped once: it parsed a JSON file smix stopped writing in
      # July, answered NORECORD twenty-one times, and the gate printed
      # PASS beside each one and GREEN at the end. A broken instrument
      # must not read as a clean result.
      echo "corpus gate: [$name] INSTRUMENT — the flow ran and left no attempt record"
      FAILURES+=("$name")
      ;;
    *:0)
      echo "corpus gate: [$name] PASS (attempts said $verdict)"
      ;;
    *)
      # rc is non-zero here: the arm above took every rc-zero case.
      echo "corpus gate: [$name] FAIL (exit $rc, attempts said $verdict)"
      FAILURES+=("$name")
      ;;
  esac
done

# The flake count, on disk, so C3 can compare runs rather than compare
# impressions.
echo "${#FLAKY[@]}" > "$LOG_DIR/flake-count.txt"

for f in "${FAILURES[@]+"${FAILURES[@]}"}"; do
  echo "  - FAIL  $f (log: $LOG_DIR/$f.log)"
done
for f in "${FLAKY[@]+"${FLAKY[@]}"}"; do
  echo "  - FLAKE $f (log: $LOG_DIR/$f.log)"
done

# Printed on every run, like the Android gate prints its downgrade: a
# reduction in what this gate promises should be visible in the output
# that reports the result, not only in a file someone may read.
for f in "${EXCUSED_HIT[@]+"${EXCUSED_HIT[@]}"}"; do
  echo "  - EXCUSED $f (known-unstable; see $SMIX_KNOWN_UNSTABLE)"
done

passed=$(( ${#YAMLS[@]} - ${#FAILURES[@]} - ${#FLAKY[@]} ))
corpus_verdict "${#YAMLS[@]}" "$passed" "${#FLAKY[@]}" "${#FAILURES[@]}"
