# --- workflow scan -----------------------------------------------------
# The development contract survives a clone: charter and rule cards
# tracked, hook scripts present and wired, guards tested, no GNU-only
# tools, and every source gate running in all three places. That last
# check is what found this script missing two gates.
log "workflow scan"
python3 "$ROOT/scripts/dev/workflow-scan.py" > /tmp/smix-ship-workflow.log 2>&1 \
  || fail "workflow scan FAILED — see /tmp/smix-ship-workflow.log"

# --- swift-bridge unit tests ------------------------------------------
# NOT bypassable. This suite sat outside the gate long enough for a test
# asserting a two-release-old contract to fail unnoticed for 15+ releases.
# ~18 s.
log "swift-bridge unit tests"
( cd "$ROOT/swift-bridge" && swift test ) > /tmp/smix-ship-swift-test.log 2>&1 \
  || fail "swift-bridge tests FAILED — see /tmp/smix-ship-swift-test.log"

# --- ffi bindings -----------------------------------------------------
# The Swift and Kotlin bindings are committed next to binary blobs, and
# nothing regenerated them: the build scripts Package.swift and
# build.gradle.kts name did not exist. Clean at the time this was added; here
# so the boundary cannot drift away from the crate again.
log "ffi bindings"
# --against-source here and nowhere else: a commit on develop may leave
# the libraries behind the tree, a release may not. The ship does not
# rebuild them itself — what is published has to be a commit CI has seen.
"$ROOT/scripts/dev/ffi-bindings-fresh.sh" --against-source > /tmp/smix-ship-ffi-bindings.log 2>&1 \
  || fail "FFI bindings or libraries are not what this tree builds — see /tmp/smix-ship-ffi-bindings.log; run scripts/sdk/regenerate-bindings.sh, commit, and release that commit"
# --- corpus gate (real sim) -------------------------------------------
# Runs the bootstrap corpus end-to-end on a simulator. Device selection
# is explicit env first, else this repo's own booted dev sim.
#
# Not "the first booted sim", which is what it used to be. This machine
# also runs a consumer's sim, and picking blind meant the release gate
# could install its runner onto someone else's device and drive it —
# whichever one simctl happened to list first that day.
if [[ -z "${SMIX_CORPUS_SIM:-}" ]]; then
  SMIX_CORPUS_SIM="$(bash "$ROOT/scripts/dev/pick-dev-sim.sh")" \
    || fail "corpus gate needs SMIX_CORPUS_SIM (no unambiguous dev sim booted)"
fi
[[ -n "$SMIX_CORPUS_SIM" ]] \
  || fail "corpus gate needs SMIX_CORPUS_SIM or a booted dev sim"

# --- the two device chains, side by side ------------------------------
# The Android emulator and the iOS simulator share nothing: no device, no
# runner, no port. Run in turn they cost the sum of the two; run side by
# side they cost the longer. Each chain logs to a file of its own so the
# two do not interleave, brings down what it started when it ends -- red
# or green -- and closes its own last profile line: a background subshell
# does not inherit this script's EXIT trap.
android_chain() {
  SHIP_LAST=""
  # A deadline, not a number of attempts. Counting attempts made the budget
  # depend on which branch each one took: fifteen busy attempts are 150
  # seconds, fifteen free ones are fifteen minutes, and the log said "up to
  # 15m" either way. Measured 2026-08-30: it gave up after three minutes
  # and said it had waited fifteen.
  log "android: waiting for $ANDROID_DEVICE to stay free for a minute"
  if android_device_is_busy; then
    log "android: $ANDROID_DEVICE is held by another process — waiting for a clear minute, up to 15m"
  fi
  android_wait_until=$(( SECONDS + 900 ))
  while [ "$SECONDS" -lt "$android_wait_until" ]; do
    android_free_for_60s && break
  done
  android_device_is_busy \
    && log "android: $ANDROID_DEVICE still held after 15m — letting the gates judge it" \
    || log "android: $ANDROID_DEVICE has been free for a minute"

  log "android instrumentation (device)"
  bash "$ROOT/scripts/release/android-instrumentation-gate.sh" \
    || fail "android instrumentation gate FAILED — see the verdict above. To give it an emulator it may \
  drive, start one through the ledger: smix sim boot sim-smix-android-01 (an emulator started by hand \
  writes no ledger, and the picker is right to refuse it)"

  # --- android behaviour (device) ----------------------------------------
  # Three assertions that each go red when their fix is reverted: the
  # key-events flag actually changing the driver's path, every driving
  # request carrying the app under test, and the qualified view-id
  # spelling being what found the node. All three shipped broken once
  # without failing anything.
  #
  # Adjacent to the instrumentation gate because they share the emulator:
  # a missing device should fail once, in one place, early.
  log "android behaviour (device)"
  SMIX_BIN="$ROOT/target/release/smix" \
    bash "$ROOT/scripts/release/android-behaviour-gate.sh" \
    || fail "android behaviour gate FAILED — see the verdict above"


  # --- v10's device gates ------------------------------------------------
  # The probe's four, run where they can go red for someone other than the
  # person who wrote them. Written during v10 and wired here in the same
  # release: a gate that only ever ran by hand stops running the day its
  # author stops typing it, and nothing says so.
  #
  # They need the fixture with `debugImplementation("jp.golia.smix:smix-probe")`
  # installed on the emulator; each says which line is missing when it is not.
  V10_DEVICE="$ANDROID_DEVICE"

  # These five need a runner and none of them starts one. They passed for
  # weeks because a runner happened to be up on 22095 from a hand-run, and
  # the first ship without one said the two readers disagreed -- when what
  # had happened is that one of them was never asked. A gate whose
  # precondition nobody owns is a gate that reports on the wrong thing.
  #
  # The port comes from the OS for the reason written at gate-port-scan:
  # a literal is a socket somebody else can be holding.
  # `runner up` refuses a port another runner holds. It says nothing about
  # a device somebody else is already driving -- and this emulator is the
  # one the dogfood consumer runs its suites on. Bringing a second
  # instrumentation up on it would end their run mid-flow, which is not a
  # thing a release of ours gets to do. Seen 2026-08-29: a consumer batch
  # was on this serial while the ship was still four hours from needing it.
  #
  # So: wait for it to go quiet, then say who has it rather than taking it.
  if [[ -z "${SMIX_V10_ANDROID_PORT:-}" ]]; then
    V10_PORT="$(python3 -c 'import socket
s = socket.socket()
s.bind(("127.0.0.1", 0))
print(s.getsockname()[1])
s.close()')"
    # `adb` has to still be able to see it. This emulator is managed by
    # another session and went away and came back twice during dry-run
    # nineteen; the third time it was gone for the one minute this leg
    # needed, and `runner up` refused with `adb has no ready device` --
    # after the instrumentation gate had passed 4/4 and the behaviour gate
    # 14/14 on it, minutes earlier. Waiting for the device to be free is
    # not the same as waiting for it to be there.
    for _ in $(seq 1 60); do
      adb devices 2>/dev/null | grep -qE "^${V10_DEVICE}[[:space:]]+device" && break
      sleep 5
    done
    adb devices 2>/dev/null | grep -qE "^${V10_DEVICE}[[:space:]]+device" \
      || fail "v10: adb still does not list $V10_DEVICE as ready after 5m.
      This is about the emulator being attached, not about the runner.
      Attached now: $(adb devices 2>/dev/null | tail -n +2 | tr '\n' ' ')"

    log "v10: runner up on $V10_DEVICE:$V10_PORT"
    V10_LOG_SINCE="$(android_device_now "$V10_DEVICE" || true)"
    SMIX_RUNNER_PORT="$V10_PORT" "$ROOT/target/release/smix" runner up "$V10_DEVICE" \
      --platform android --runner-port "$V10_PORT" > /tmp/smix-ship-v10-runner.log 2>&1 \
      || fail "v10: runner up failed on $V10_DEVICE (see /tmp/smix-ship-v10-runner.log)"
    V10_RUNNER_OURS=1
  else
    V10_PORT="$SMIX_V10_ANDROID_PORT"
    V10_RUNNER_OURS=0
  fi

  v10_runner_down() {
    [[ "${V10_RUNNER_OURS:-0}" == "1" ]] || return 0
    SMIX_RUNNER_PORT="$V10_PORT" "$ROOT/target/release/smix" runner down \
      --platform android --device "$V10_DEVICE" >> /tmp/smix-ship-v10-runner.log 2>&1 || true
    V10_RUNNER_OURS=0
  }
  # ship_profile_close already owns EXIT (line ~73). Replacing it would have
  # silently dropped the profile written at the end of every run, so this
  # chains rather than overwrites.
  trap 'v10_runner_down; ship_profile_close' EXIT

  # A red here keeps what the runner logged: each route, its answer and
  # where its time went.
  v10_fail() {
    local n
    n="$(collect_android_runner_log "$V10_DEVICE" "${V10_LOG_SINCE:-}" /tmp/smix-ship-v10-runner-routes.log || true)"
    fail "$1 (the runner's log, $n route line(s): /tmp/smix-ship-v10-runner-routes.log)"
  }

  log "v10: two perception paths agree"
  run_gate two-paths-agree python3 "$ROOT/scripts/dev/two-paths-agree.py" --device "$V10_DEVICE" \
    --port "$V10_PORT" --min-both 16 --min-bounds-compared 16 --focus compose_input || v10_fail "$GATE_SAID"

  # The same reader, on the screen that has a View hosted inside Compose.
  #
  # It drove one screen for two majors and passed the whole time, while the
  # probe could not see into an `AndroidView` at all — the claim was right
  # and its subject never appeared. A consumer found that for us.
  log "v10.2: the two paths agree where Compose hosts a View"
  python3 "$ROOT/scripts/dev/two-paths-agree.py" --device "$V10_DEVICE" \
    --port "$V10_PORT" --activity .InteropActivity --min-both 8 \
    --min-bounds-compared 8 --prove-differences-exhibited --focus fixture_interop_input \
    || v10_fail "two-paths-agree FAILED on the interop screen"

  log "v10: the three that went red"
  run_gate the-three-that-went-red python3 "$ROOT/scripts/dev/the-three-that-went-red.py" \
    --device "$V10_DEVICE" --port "$V10_PORT" || v10_fail "$GATE_SAID"

  log "v10: a wait that does not end early"
  # Exit 2 is "could not judge": three scrolls and this side never read
  # the list closely enough to see it moving. Named, like a tier leg that
  # could not judge; only a judged failure stops the release.
  wait_rc=0
  python3 "$ROOT/scripts/dev/a-wait-that-does-not-end-early.py" --device "$V10_DEVICE" \
    --port "$V10_PORT" || wait_rc=$?
  case "$wait_rc" in
    0) : ;;
    2) log "v10: a-wait-that-does-not-end-early COULD NOT JUDGE (see its output above)" ;;
    *) v10_fail "a-wait-that-does-not-end-early FAILED" ;;
  esac

  log "v10: a semantics action is not a touch"
  run_gate a-semantics-action-is-not-a-touch python3 "$ROOT/scripts/dev/a-semantics-action-is-not-a-touch.py" \
    --device "$V10_DEVICE" --port "$V10_PORT" || v10_fail "$GATE_SAID"

  v10_runner_down
  trap - EXIT
  ship_profile_close
}

ios_chain() {
  SHIP_LAST=""
  trap ship_profile_close EXIT
  # v10's iOS gate, on the sim the corpus already picked — a control behind a
  # modal is still in the tree and a touch aimed at it is swallowed, and smix
  # used to report that as a success.
  log "v10: a tap that cannot land says so"
  run_gate a-tap-that-cannot-land-says-so bash "$ROOT/scripts/dev/a-tap-that-cannot-land-says-so.sh" \
    "$SMIX_CORPUS_SIM" "${SMIX_V10_IOS_PORT:-}" || fail "$GATE_SAID"

  # The same shape one layer up. A request naming an app that is not on the
  # device used to hang XCUITest's `.activate()` on the main actor until the
  # watchdog killed the runner; the corpus then reported `runner unreachable`
  # about twenty-three flows that never got to run.
  log "v10: a foreground that cannot happen says so"
  run_gate a-foreground-that-cannot-happen-says-so \
    bash "$ROOT/scripts/dev/a-foreground-that-cannot-happen-says-so.sh" "$SMIX_CORPUS_SIM" || fail "$GATE_SAID"

  log "corpus gate on $SMIX_CORPUS_SIM"
  SMIX_CORPUS_SIM="$SMIX_CORPUS_SIM" \
  SMIX_BIN="$ROOT/target/release/smix" \
    "$ROOT/scripts/release/corpus-gate.sh" \
      > /tmp/smix-ship-corpus.log 2>&1 \
    || fail "corpus gate FAILED — see /tmp/smix-ship-corpus.log"

  trap - EXIT
  ship_profile_close
}

# --- cargo-semver-checks, beside the device chains ---------------------
# Asks crates.io what it holds, so it stays here rather than in CI: on
# develop between releases it would judge every commit against the last
# published version before the version has been raised. It needs no
# device, so it runs beside the chains, as a background task on the
# efficiency cores (taskpolicy -b) — the device gates are the ones that
# go red when the machine is loaded, and this must not be what loads it.
semver_lane() {
  SHIP_LAST=""
  trap ship_profile_close EXIT
  #
  # A crate with no published baseline is EXCLUDED, not tolerated. The
  # comment here used to say the tool was "blind to brand-new crates" —
  # it is not. It stops:
  #
  #     error: failed to retrieve index of crate versions from registry
  #     Caused by: smix-ai-tier not found in registry (crates.io)
  #
  # and exits 1, which this step reads as a failed gate. Nobody had run it
  # with a new crate in the workspace, so the sentence went unchallenged
  # until the ship it would have blocked.
  #
  # Which crates those are is asked, not listed: a hand-kept list of
  # exceptions is the thing that goes stale. The skipped set is logged,
  # because a gate that quietly checks three fewer crates reads exactly
  # like one that checked them all.
  if command -v cargo-semver-checks >/dev/null 2>&1; then
    log "cargo-semver-checks"
    # Some crates cannot be checked at all, and the tool ABORTS THE WHOLE
    # RUN rather than skipping them. Two shapes seen here:
    #
    #   error: ... smix-ai-tier not found in registry (crates.io)
    #   error: failed to build rustdoc for crate smix-mcp v1.0.27
    #        (its 1.0.27 baseline was bin-only; it gained a lib in v2)
    #
    # The comment here used to call the tool "blind to brand-new crates".
    # It is not blind, it stops — and nobody had run it with a new crate
    # in the workspace, so the sentence stood until the ship it would have
    # blocked.
    #
    # Rather than keep a list of exceptions (the thing that goes stale) or
    # guess the reason from metadata (the current version's targets do not
    # predict the baseline's), run it and let its own error name the crate
    # it cannot handle, exclude that one, and go again. Every exclusion is
    # logged with the reason the tool gave, because a gate that quietly
    # checks fewer crates reads exactly like one that checked them all.
    SEMVER_EXCLUDE=()
    SEMVER_SKIPPED=()
    SEMVER_LOG=/tmp/smix-ship-semver.log
    SEMVER_ATTEMPTS=0
    SEMVER_MAX=$(cd "$ROOT" && cargo metadata --no-deps --format-version 1 |
        python3 -c 'import json,sys; print(len(json.load(sys.stdin)["packages"]))')
    while :; do
        SEMVER_ATTEMPTS=$((SEMVER_ATTEMPTS + 1))
        # `${arr[@]+"${arr[@]}"}` — bash 3.2 (macOS) errors on `"${arr[@]}"`
        # when the array is empty under `set -u`; this expands to nothing
        # when unset and to the array's quoted elements otherwise.
        if ( cd "$ROOT" && taskpolicy -b nice -n 19 cargo semver-checks check-release --workspace \
                ${SEMVER_EXCLUDE[@]+"${SEMVER_EXCLUDE[@]}"} ) > "$SEMVER_LOG" 2>&1; then
            break
        fi
        if [ "$SEMVER_ATTEMPTS" -gt "$SEMVER_MAX" ]; then
            fail "cargo-semver-checks kept failing after $SEMVER_ATTEMPTS attempts — see $SEMVER_LOG"
        fi
        # Both patterns are taken from real output, not guessed: the
        # registry one is a `Caused by:` continuation line, indented and
        # with no colon before the name.
        UNCHECKABLE="$(sed -n 's/.*failed to build rustdoc for crate \([^ ]*\) .*/\1/p;
                               s/^[[:space:]]*\([a-z0-9._-]*\) not found in registry.*/\1/p' \
                           "$SEMVER_LOG" | head -1)"
        if [ -z "$UNCHECKABLE" ]; then
            fail "cargo-semver-checks FAILED — see $SEMVER_LOG"
        fi
        # The reason, taken now. Each attempt truncates $SEMVER_LOG, so by
        # the time the loop succeeds the refusal that caused an exclusion
        # is gone and only the name survives. The comment above promised
        # the reason was logged; it was not, and an exclusion without one
        # reads as a decision somebody made rather than a tool that
        # stopped.
        SEMVER_WHY="$(grep -m1 -E 'not found in registry|failed to build rustdoc' "$SEMVER_LOG" \
                      | sed 's/^[[:space:]]*//' | cut -c1-120)"
        SEMVER_EXCLUDE+=(--exclude "$UNCHECKABLE")
        SEMVER_SKIPPED+=("$UNCHECKABLE (${SEMVER_WHY:-no reason line found})")
    done
    # Report coverage from the run's own output, not from the exclusion
    # count. The tool also skips crates silently — anything with
    # `publish = false` or no library target — so "4 excluded" would have
    # read as "26 checked" when 21 were. The number that matters is how
    # many it actually looked at.
    SEMVER_CHECKED=$(grep -c '^ *Checking ' "$SEMVER_LOG" || true)
    SEMVER_TOTAL=$(cd "$ROOT" && cargo metadata --no-deps --format-version 1 |
        python3 -c 'import json,sys; print(len(json.load(sys.stdin)["packages"]))')
    note "semver-checks: $SEMVER_CHECKED of $SEMVER_TOTAL crates checked"
    if [ ${#SEMVER_SKIPPED[@]} -gt 0 ]; then
        note "semver-checks: excluded by name after the tool refused them: ${SEMVER_SKIPPED[*]}"
    fi
  else
    fail "cargo-semver-checks not installed — cargo install cargo-semver-checks (required for a 2.0.0 ship)"
  fi
  trap - EXIT
  ship_profile_close
}

# The step before this line is still open in the profile; close it here
# so neither chain's time is charged to it.
ship_profile_close
SHIP_LAST=""
note "device chains: android on $ANDROID_DEVICE, ios on $SMIX_CORPUS_SIM, and cargo-semver-checks — side by side"
android_chain > /tmp/smix-ship-android-chain.log 2>&1 & ANDROID_CHAIN_PID=$!
ios_chain > /tmp/smix-ship-ios-chain.log 2>&1 & IOS_CHAIN_PID=$!
semver_lane > /tmp/smix-ship-semver-lane.log 2>&1 & SEMVER_LANE_PID=$!
wait "$ANDROID_CHAIN_PID" && ANDROID_CHAIN_RC=0 || ANDROID_CHAIN_RC=$?
wait "$IOS_CHAIN_PID" && IOS_CHAIN_RC=0 || IOS_CHAIN_RC=$?
wait "$SEMVER_LANE_PID" && SEMVER_LANE_RC=0 || SEMVER_LANE_RC=$?
cat /tmp/smix-ship-android-chain.log /tmp/smix-ship-ios-chain.log /tmp/smix-ship-semver-lane.log
[ "$ANDROID_CHAIN_RC" = 0 ] \
  || fail "the android device chain FAILED (exit $ANDROID_CHAIN_RC) — see /tmp/smix-ship-android-chain.log"
[ "$IOS_CHAIN_RC" = 0 ] \
  || fail "the ios device chain FAILED (exit $IOS_CHAIN_RC) — see /tmp/smix-ship-ios-chain.log"
[ "$SEMVER_LANE_RC" = 0 ] \
  || fail "cargo-semver-checks FAILED (exit $SEMVER_LANE_RC) — see /tmp/smix-ship-semver-lane.log and /tmp/smix-ship-semver.log"
SHIP_TPREV="$(date +%s)"


# --- the checkpoint evidence, run by someone other than its author ----
# Every `*-e2e.sh` is a checkpoint's proof, and until this line none of
# them ran here: they were written, run once by hand the day they landed,
# and never again. One had been red since the checkpoint after it — C7
# changed the rectangle C5's Android leg picks its subject from, and
# nothing said so for six checkpoints.
#
# The tier is what counts: a leg that could not judge (exit 2) is named,
# a leg that failed (exit 1) fails this, and everything skipping is a
# failure of its own — a measurement that did not happen must not look
# like one that passed.
#
# One binary for all of them, the release one this ship built, for the
# reason in scripts/lib/e2e-binary.sh.
log "device e2e tier"
SMIX_E2E_UDID="$SMIX_CORPUS_SIM" \
SMIX_BIN="$ROOT/target/release/smix" \
  bash "$ROOT/scripts/release/device-e2e-tier.sh" \
    > /tmp/smix-ship-e2e-tier.log 2>&1 \
  || fail "device e2e tier FAILED — see /tmp/smix-ship-e2e-tier.log"

# fuzz smoke runs in CI (ci.yml `fuzz-smoke`) on this commit, and
# ci-green above requires it; cargo-semver-checks ran beside the chains.

# `smix-lease` sits before `smix-simctl` and `smix-adapter-maestro`,
# which now depend on it: the machine root — where this machine keeps
# smix's data — is resolved in one place, and that place is there. It
# used to come after them, back when nothing above the capsule needed it.
# --- gate ordering ----------------------------------------------------
# Every gate has now run and the profile is complete. Before anything
# irreversible, read it: a judgement costing seconds that sat behind an
# hour of compiling is the shape that cost 6.3.0 four ninety-minute
# rounds, and until now the only thing preventing a recurrence was
# somebody remembering.
log "the ordering gate can still go red"
python3 "$ROOT/scripts/dev/cheap-gates-come-first.test.py" > /tmp/smix-ship-ordertest.log 2>&1 \
  || fail "cheap-gates-come-first no longer goes red on a bad ordering (see /tmp/smix-ship-ordertest.log)"

log "gate ordering"
ship_profile_close
python3 "$ROOT/scripts/dev/cheap-gates-come-first.py" "$SHIP_PROFILE" \
  > /tmp/smix-ship-ordering.log 2>&1 \
  || fail "gate ordering FAILED — a cheap judgement sits behind expensive work (see /tmp/smix-ship-ordering.log)"

