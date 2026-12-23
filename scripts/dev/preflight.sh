#!/usr/bin/env bash
# Run, locally, the checks CI will run — over exactly the crates you
# touched.
#
# CI clippies the whole workspace; local runs are per-crate because the
# workspace takes too long to be a habit. That gap shipped a clippy
# failure to CI: two collapsible-if lints in a crate whose tests were
# green locally, because the local clippy named three OTHER crates.
# Deriving the crate list from `git diff` closes it — you cannot forget
# a crate you edited.
#
# Usage: scripts/dev/preflight.sh [base-ref]   (default: origin/develop)
set -euo pipefail
cd "$(dirname "$0")/../.."

BASE="${1:-origin/develop}"
# Crates with changed files, derived — not maintained by hand.
# All four sources matter, and the first version of this script used
# only the first: run against a just-pushed branch it announced "no
# crate changes" and reported clean, having skipped the uncommitted fix
# it was written to check. A preflight that cannot see your working
# tree passes by knowing nothing.
CRATES=$(
    {
        git diff --name-only "$BASE"...HEAD -- 'crates/*' # committed
        git diff --name-only -- 'crates/*'                # unstaged
        git diff --name-only --cached -- 'crates/*'       # staged
        git ls-files --others --exclude-standard 'crates/*'
    } | cut -d/ -f2 | sort -u
)

# Crates whose tests read a changed file from outside `crates/`.
#
# Several gates compile a document into themselves with `include_str!`
# and then check what it says. Narrowing by changed crates alone made
# those invisible to the exact edit they guard: touch only
# `docs/ai-guide/04-actions.md` and the gate that executes its examples
# never ran.
#
# Every tracked path, not just `docs/*`: the first version of this
# globbed `docs/` and the release-record gate reads `CHANGELOG.md` at
# the repo root, so editing only the changelog skipped the one check
# that reads it. A gate this list cannot see is a gate that runs
# everywhere except where it matters.
# `|| true` on the grep: a perfectly clean tree at $BASE feeds it
# nothing, and grep answers no-input with exit 1 — fatal under
# pipefail, and silently so under `set -e`, before a single line of
# output. The readers loop below already knew this about grep; this
# pipeline learned it the day the branch was merged and the tree was
# clean for the first time in the script's life.
CHANGED_DOCS=$(
    {
        git diff --name-only "$BASE"...HEAD
        git diff --name-only
        git diff --name-only --cached
        git ls-files --others --exclude-standard
    } | { grep -v '^crates/' || true; } | sort -u
)
for d in $CHANGED_DOCS; do
    # `|| true`: no crate reads most docs, and grep's "no match" exit 1
    # is fatal under `set -o pipefail`.
    readers=$(grep -rl "include_str!(\"[^\"]*$d\")" crates/*/src crates/*/tests 2>/dev/null |
        cut -d/ -f2 | sort -u || true)
    if [ -n "$readers" ]; then
        CRATES=$(printf '%s\n%s\n' "$CRATES" "$readers" | sort -u | sed '/^$/d')
    fi
done

# Crates that embed a copy of a whole tree from outside `crates/`.
#
# The rule above finds a crate that reads a changed *file* by name.
# `smix-runner-sources` embeds a tarball of `swift-bridge/` and
# `android-runner/` and compares it against them, and it names only the
# two directories — so bumping the version, which edits a README and a
# Kotlin constant inside those trees, matched nothing and the test that
# exists to catch a stale tarball did not run. Preflight said clean; the
# ship found both tarballs stale an hour later. A consumer would have
# had `smix runner up` build the old Swift and report success.
#
# The directory is matched as the tail of a string literal, so
# `join("../../swift-bridge")` selects it and `"docs/ai-guide/x.md"`
# does not select every crate that says docs.
for d in $CHANGED_DOCS; do
    case "$d" in */*) tree=${d%%/*} ;; *) continue ;; esac
    # `|| true`: grep answers no-match with exit 1, fatal under pipefail.
    embedders=$(grep -rl "\"[^\"]*/$tree\"" crates/*/src crates/*/tests 2>/dev/null |
        cut -d/ -f2 | sort -u || true)
    if [ -n "$embedders" ]; then
        CRATES=$(printf '%s\n%s\n' "$CRATES" "$embedders" | sort -u | sed '/^$/d')
    fi
done

if [ -z "$CRATES" ]; then
    echo "preflight: no crate changes vs $BASE"
else
    ARGS=""
    for c in $CRATES; do
        [ -d "crates/$c" ] && ARGS="$ARGS -p $c"
    done
    echo "preflight: crates $(echo "$CRATES" | tr '\n' ' ')"
    echo "--- fmt"
    cargo fmt --all --check
    echo "--- clippy (the step that caught CI out)"
    # No `-- -D warnings`: [workspace.lints] already denies warnings and
    # clippy::all, and CI's step is a bare `cargo clippy`. A local flag
    # CI does not pass would make this script disagree with the thing it
    # exists to predict.
    # -j 4: this machine shares its cores with other builds; a full-core
    # cargo here loses more time to contention than it saves.
    # shellcheck disable=SC2086
    cargo clippy -j 4 $ARGS --all-targets
    echo "--- rustdoc"
    # shellcheck disable=SC2086
    RUSTDOCFLAGS="-D warnings" cargo doc -j 4 --no-deps $ARGS
    echo "--- test"
    # shellcheck disable=SC2086
    cargo test -j 4 $ARGS
fi

# The Swift suite, when the Swift sources moved.
#
# CI runs it and this did not, so changing a handler's return type in
# `SmixRunnerServer` and not updating the one test that stubs that
# handler passed preflight clean and would have failed CI. The header of
# this file says it runs the checks CI will run; for two steps it was
# not true.
#
# Narrowed by changed files like the crate steps above, and for the same
# reason — a cold `swift test` is too slow to be a habit — using the
# same four sources, so an uncommitted edit counts.
if printf '%s\n' "$CHANGED_DOCS" | grep -q '^swift-bridge/'; then
    echo "--- swift test"
    (cd swift-bridge && swift test)
fi

echo "--- runner tarballs match their sources"
# Unconditional, and that is the point. The embedder rule above selects
# `smix-runner-sources` into $CRATES when something under `swift-bridge/`
# or `android-runner/` changed — and that rule has already missed once
# (its own comment, forty lines up, records the ship finding both
# tarballs stale an hour later). A condition that has failed is a worse
# deal than 64 seconds.
cargo test -p smix-runner-sources

echo "--- ffi bindings are what smix-ffi generates"
# Unconditional too: what moves a uniffi checksum is a doc comment on an
# exported method, and nothing about that edit looks like an SDK change.
bash scripts/dev/ffi-bindings-fresh.sh || exit 1

echo "--- runner ports match the wire contract"
python3 scripts/dev/gen-runner-ports.py --check || exit 1
python3 scripts/dev/gen-runner-ports.test.py || exit 1
echo "--- the language SDKs' usual look is the Rust table's"
python3 scripts/sdk/gen-target-look.py --check || exit 1
echo "--- selector matrix in the guide"
python3 scripts/dev/gen-selector-matrix.py --check || exit 1

echo "--- android: unit tests + androidTest compile"
# Unconditional, unlike the crate steps above. Those narrow by git diff
# because a whole-workspace clippy is too slow to be a habit; this is a
# second or two against a warm daemon, and narrowing it by changes under
# android-runner/ would reproduce the hole it was added to close. The
# three defects this gate exists for were cross-language contract breaks
# — a header sent from Rust that the Kotlin side never read — so the
# edit that breaks the Android assertion lands in crates/.
#
# assembleDebugAndroidTest compiles both androidTest source sets without
# running either. :app's is the runner body that ships to users, and no
# gate compiled it until now — the same species iOS logged twice as "the
# ship gate never compiles the runner it distributes".
#
# Compile only, and that is a DOWNGRADE with a name: instrumentation
# needs a device, preflight runs dozens of times a day, and booting an
# emulator here would contend with whatever the developer is doing. The
# device layer lives in ship.sh via android-instrumentation-gate.sh.
#
# Bare task names: a module added later is inside the gate on arrival.
( cd android-runner && ./gradlew testDebugUnitTest assembleDebugAndroidTest --console=plain )

echo "--- source gates"
# One gate per line, its self-test beside it, in the order they run.
#
# This was a single line of 1043 characters. A gate added to it
# needed horizontal scrolling to see, and a gate removed from it
# left almost no trace in a diff — a poor place to keep the list of
# everything that has to be true.
SOURCE_GATES=(
  hygiene-scan hygiene-scan.test
  inline-python-compiles
  route-conformance
  route-conformance.test
  _step_arms.test every-verb-reads-a-locale-map every-verb-reads-a-locale-map.test
  _rust_production.test every-cell-is-declared every-cell-is-declared.test
  fact-scan fact-scan.test
  two-swift-manifests-agree
  workflow-scan
  android-gate-scan
  gate-subject-diversity
  route-context-scan
  gate-port-scan gate-port-scan.test
  every-runner-a-gate-starts-comes-down
  the-publish-graph-builds the-publish-graph-builds.test
  ci-is-green-on-this-commit.test
  fuzz-targets-compile
  preflight-parity-scan
  mcp-cli-parity-scan
  runner-commands-match-the-cli runner-commands-match-the-cli.test
  three-readers-agree
  fuzz-lockfiles-are-usable fuzz-lockfiles-are-usable.test
  probe-source-since-is-current probe-source-since-is-current.test
  android-a4-verdict.test
  android-a1-verdict.test
  a-verdict-answers-in-sentences a-verdict-answers-in-sentences.test
  a-gate-without-its-subject a-gate-without-its-subject.test
  known-unstable-scan known-unstable-scan.test
  corpus-portability-scan
  portable-tier-parity
  yield-is-not-failure-scan
  teardown-restores-scan teardown-restores-scan.test
  an-act-route-says-what-ok-means an-act-route-says-what-ok-means.test
  android-subject-scan
  device-facts-are-machine-scoped device-facts-are-machine-scoped.test
  leases-are-machine-scoped
  no-second-ledger-path no-second-ledger-path.test
  retired-claims-scan
  selector-surface-scan
  health-is-not-a-session-check
  probes-name-the-app
  tap-then-capture-is-one-path
  every-flag-says-what-it-does
  an-authorised-hatch-reaches-every-surface
  a-tap-proves-aim-not-arrival
  no-script-picks-a-device-by-accident
  a-wait-ends-by-when-it-looked
  generated-artifacts-are-load-bearing gen-llms.test
  project-pointer-holds-no-facts
  publish-dag-is-complete publish-dag-is-complete.test
  actions-are-pinned actions-are-pinned.test
  jobs-have-a-ceiling jobs-have-a-ceiling.test hosted-macs-are-few hosted-macs-are-few.test
  a-selftest-nobody-runs a-selftest-nobody-runs.test
  verify-published-reads-registries.test
  cheap-gates-come-first.test
  a-published-crate-can-run-its-tests
  a-verb-does-not-assume-a-platform a-verb-does-not-assume-a-platform.test
  a-hand-copied-table-says-a-number
  an-app-that-is-gone an-app-that-is-gone.test
  a-refusal-devicectl-outgrew a-refusal-devicectl-outgrew.test
  discard-ledger
  sizes-only-shrink sizes-only-shrink.test
  wiremock-only-shrinks wiremock-only-shrinks.test
  one-source-for-the-target-bound one-source-for-the-target-bound.test
  the-schedule-says-what-it-runs the-schedule-says-what-it-runs.test no-private-symbol-is-linked.test
  no-shipped-library-names-a-home no-shipped-library-names-a-home.test
)

for gate in "${SOURCE_GATES[@]}"; do
    python3 "scripts/dev/$gate.py"
done
python3 scripts/dev/discard-ledger.py --self-test

# Takes a flag, so it cannot ride the loop above. Its own docstring calls
# `--check` "the gate", and until 2026-08-06 nothing ran it — a check
# that never runs reads as coverage while providing none, which is worse
# than not having written it: the guides could drift from the corpus the
# tests actually execute, and the drift would be invisible precisely
# because a gate appeared to be watching.
python3 scripts/dev/guide-corpus-sync.py --check

# The device guards decide what may touch a simulator or a phone. Their
# own judgement is source too.
for harness in scripts/dev/*-guard.test.sh; do
    bash "$harness"
done

# So does the picker: it decides which simulator a release gate is
# handed, and it answered from a naming convention until that convention
# handed away a sim somebody was using.
bash scripts/dev/pick-dev-sim.test.sh
bash scripts/dev/pick-dev-emulator.test.sh
# And what the guards are allowed to judge in the first place: a body
# being written down is not a command being run.
python3 scripts/dev/hook-command.test.py
# And that the retired-wording scan can still go red: `llms.txt` kept
# "never a physical device" for two majors after the rule changed.
python3 scripts/dev/retired-claims-scan.test.py
python3 scripts/dev/three-readers-agree.py --assert-ci-union
python3 scripts/dev/three-readers-agree.test.py
bash scripts/dev/the-reference-is-what-the-code-says.sh
bash scripts/dev/the-reference-is-what-the-code-says.test.sh
# The runner every checkpoint's acceptance must name, and that it goes
# red when its reading of the workflows goes empty.
python3 scripts/dev/all-gates.test.py
# A status read after a pipeline is the last stage's, not the command's.
python3 scripts/dev/a-status-is-read-from-the-command.py
python3 scripts/dev/a-status-is-read-from-the-command.test.py
# Every place a result path could panic has a reason it cannot.
python3 scripts/dev/a-result-path-does-not-panic.py
python3 scripts/dev/a-result-path-does-not-panic.test.py
# Google's groups are asked of google() only, in every settings file and
# the packaged runner's.
python3 scripts/dev/google-groups-are-asked-of-google-only.py
python3 scripts/dev/google-groups-are-asked-of-google-only.test.py
# No test names a serial or dials a port a real emulator can hold.
python3 scripts/dev/a-test-reaches-no-real-emulator-port.py
python3 scripts/dev/a-test-reaches-no-real-emulator-port.test.py
# A script drives the smix this tree builds, never the PATH's.
python3 scripts/dev/a-script-drives-this-tree.py
python3 scripts/dev/a-script-drives-this-tree.test.py
# What a test or a script makes in the temporary directory leaves with it.
python3 scripts/dev/a-test-leaves-nothing-in-the-temp-directory.py
python3 scripts/dev/a-test-leaves-nothing-in-the-temp-directory.test.py
# A script touches a phone only when a person named it (2026-09-25).
python3 scripts/dev/an-e2e-leaves-the-phones-alone.py
python3 scripts/dev/an-e2e-leaves-the-phones-alone.test.py
# A script booting a device beyond the release's two queues for room.
python3 scripts/dev/an-extra-device-waits-for-room.py
# A device gate keeps what the device recorded when the app left mid-flow.
python3 scripts/dev/a-device-gate-keeps-crash-evidence.py
python3 scripts/dev/a-device-gate-keeps-crash-evidence.test.py
bash scripts/lib/crash-evidence.sh --selftest
# An Android device gate keeps what the runner logged when it goes red.
python3 scripts/dev/a-device-gate-keeps-the-runner-log.py
python3 scripts/dev/a-device-gate-keeps-the-runner-log.test.py
bash scripts/lib/android-runner-log.sh --selftest
# A plugin e2e whose claude session was cut short cannot judge the plugin.
bash scripts/lib/claude-session.sh --selftest
# A flash the watch could have looked away from is not judged either way.
bash scripts/lib/flash-verdict.sh --selftest
# A flow run is judged by the code smix reported, not by the script's rule.
python3 scripts/dev/a-run-is-judged-by-its-code.py
python3 scripts/dev/a-run-is-judged-by-its-code.test.py
python3 scripts/dev/a-read-back-says-which-kind.py
python3 scripts/dev/a-read-back-says-which-kind.test.py
# A class drawn with `matches!` over our own enum lets a new variant in silently.
python3 scripts/dev/a-classification-names-every-variant.py
python3 scripts/dev/a-classification-names-every-variant.test.py
# Whose failure a runner read that failed is comes from one translation.
python3 scripts/dev/a-runner-read-s-cause-is-read-in-one-place.py
python3 scripts/dev/a-runner-read-s-cause-is-read-in-one-place.test.py
python3 scripts/dev/a-message-keeps-its-line-joins.py
python3 scripts/dev/a-message-keeps-its-line-joins.test.py
# A key name is read in one place; three copies of the table drifted.
python3 scripts/dev/one-key-table.py
python3 scripts/dev/one-key-table.test.py
# The reference's key tables against the parser's, sentences included.
python3 scripts/dev/verb-keys-match-the-reference.py
python3 scripts/dev/verb-keys-match-the-reference.test.py
# And that the selector-surface gate can still go red. Its subject is an
# axis nothing watched: `point` worked in flows and four SDKs and was
# missing from MCP and the CLI for two majors, with every gate green.
python3 scripts/dev/selector-surface-scan.test.py
# And that the health/session gate can still go red. Its subject is a
# question two commands answered with a different question: /health says
# the server answers and nothing about the app binding.
python3 scripts/dev/health-is-not-a-session-check.test.py
# And that the probe-naming gate can still go red. Its subject is the
# half of the session question C5 left open: asking without naming an app
# answers about whichever one the runner was bound to at startup.
python3 scripts/dev/probes-name-the-app.test.py
# And that the one-path gate can still go red. Its subject is two
# sentences no behaviour test can see: the combined action has one
# implementation, and the frame comes from the process that tapped.
python3 scripts/dev/tap-then-capture-is-one-path.test.py
# And that the flag-description gate can still go red. A consumer read a
# help text where one flag carried another's sentence and the second
# carried nothing; fifteen more were the same and nobody was looking.
python3 scripts/dev/every-flag-says-what-it-does.test.py
python3 scripts/dev/an-authorised-hatch-reaches-every-surface.test.py
python3 scripts/dev/a-tap-proves-aim-not-arrival.test.py
python3 scripts/dev/no-script-picks-a-device-by-accident.test.py
python3 scripts/dev/a-wait-ends-by-when-it-looked.test.py
python3 scripts/dev/generated-artifacts-are-load-bearing.test.py
python3 scripts/dev/project-pointer-holds-no-facts.test.py

# The AI tier is a judgement and the resolver is not; nothing about
# that separation is enforced by the type system. This ran in one
# checkpoint's acceptance block and then in nothing for the rest of the
# cycle.
bash scripts/dev/fence-check.sh
python3 scripts/dev/gen-llms.py --check

# The napi loader (index.d.ts / index.js) is auto-generated and committed,
# so it drifts from the crate between ships. Before 6.0.0, swipeAtCoord
# reached the Rust bindings but not the .d.ts. Regenerate and diff here —
# host-side, no device, unlike the uniffi bindings gate which is ship-only.
bash scripts/dev/napi-dts-fresh.sh --test-operations

# The stress/smoke tier selector decides which corpus flows a tier runs; its
# invariant (smoke ⊆ all) keeps stress-gate from maintaining a second list.
python3 scripts/release/stress-select.py --test
python3 scripts/release/mac-side.test.py; python3 scripts/release/nightly.test.py # the macOS proof, refused; the night's answer
bash scripts/release/stress-gate.sh --selftest

# The corpus gate's verdict — the part with a decision in it. FLAKE is
# not green, and a rule reachable only by booting a simulator is a rule
# nobody checks.
python3 scripts/dev/flake-classify.test.py
bash scripts/release/corpus-gate.sh --selftest
bash scripts/dev/v3.0-c3-determinism.sh --selftest
bash scripts/release/portable-tier.sh --selftest
# The site check's own judgement: it has to recognise the SPA fallback,
# because that is what a missing file answers with.
bash scripts/release/site-is-current.sh --selftest
# Whether the shipping machine runs what it shipped. The cases it has to
# refuse are the ones this machine was actually in: `smix` without
# `smix-mcp`, and a plugin current in one Claude profile and not the rest.
bash scripts/release/this-machine-is-current.sh --selftest
# The deadline every e2e device call now runs under (2026-09-24): it has
# to bite past its deadline and keep a command's own status inside it.
bash scripts/lib/deadline.sh --selftest
# The wrapper every e2e flow run goes through (2026-09-24).
bash scripts/lib/smix-run --selftest
# The Device Hub instrument: it must tell "the window did not move" from
# "the window could not be read", because only one of those is a fact.
bash scripts/dev/device-hub-shows-a-boot.sh --selftest

# The Claude Code plugin. Both are device-free and take under a second;
# what they cover is a plugin that parses perfectly and does nothing —
# a manifest pointing at a directory that moved, a hook that is not
# executable, or components filed inside `.claude-plugin/` where they are
# silently not loaded.
python3 scripts/dev/plugin-structure.test.py
bash scripts/dev/plugin-readiness.test.sh
# The invariant the plugin is built on: it adds initiative, not
# capability. A skill naming a command the CLI does not have would be
# documenting something that only exists inside Claude Code.
python3 scripts/dev/plugin-capability-parity.test.py
bash scripts/dev/plugin-monitor.test.sh

# What every e2e answers with its exit code and what the tier makes of it, device-free.
python3 scripts/dev/an-e2e-says-whether-it-judged.py
python3 scripts/dev/an-e2e-says-whether-it-judged.test.py
# A serial adb no longer has reads as not there, not as a failed job.
python3 scripts/dev/read-back-adb-state.test.py
# The measurements' raw adb calls go out only to smix's own AVD.
python3 scripts/dev/read-back-measure-adb.test.py
# The runner-death measurement reads the fixture's count only with no runner up.
python3 scripts/dev/read-back-measure-android.test.py
# The stay-awake check changes the setting only on the AVD it booted.
python3 scripts/dev/read-back-android-awake.test.py
# Every read of an emulator's AVD name is timed and written down.
python3 scripts/dev/avd-name-reads.test.py
# The route measurements see a value turn back, and say when they cannot.
python3 scripts/dev/read-back-measure-routes.test.py
# The iOS measurements print their readings, and unjudged when a control cannot read.
python3 scripts/dev/read-back-measure-ios.test.py
# The read-once measurements read what a stand-in device is scripted to do.
python3 scripts/dev/read-back-measure-once.test.py
# The boot, reboot, made-device and turn measurements read what they say, and their controls bite.
python3 scripts/dev/read-back-measure-boot.test.py
python3 scripts/dev/read-back-measure-made.test.py
python3 scripts/dev/read-back-measure-turn.test.py
# The cleared-preferences measurement tells a missing plist from one it did not read, and counts nothing without its control.
python3 scripts/dev/read-back-measure-clear-data.test.py
# A turn series stops cleanly on load, time or an unanswered runner or console.
python3 scripts/dev/read-back-measure-turn-stop.test.py
# The device check's capitals field passes only on the settled answer, the checks that accept an unverified answer say which kind, and the smoke chain keeps each link's answer.
python3 scripts/dev/read-back-rewrites.test.py
python3 scripts/dev/read-back-outcomes.test.py
python3 scripts/dev/smoke-chain-e2e.test.py
# CI's wait for two quick answers of the simulator list in a row, against a stand-in xcrun.
bash scripts/dev/simctl-list-answers-in-time.selftest.sh
# Every check of the device read-back script that judges an answer can go red, against kept answers.
bash scripts/dev/v27.0-c11-what-a-command-says-is-read-back-e2e.test.sh
bash scripts/release/device-e2e-tier.sh --selftest
# The release perf gates compile, and what they and the device baseline decide.
bash scripts/dev/perf-gate-release.sh --compile-only
bash scripts/dev/perf-gate-release.sh --selftest
bash scripts/dev/perf-baseline-on-temp-devices.sh --selftest
# Which e2e scripts the tier may run side by side.
python3 scripts/dev/e2e-lanes.py --selftest
# Whether the apk a device gate installs is the one this tree builds.
# C7 spent a day measuring a probe that was not this one (open-items O1).
python3 scripts/dev/fixture-apk-stamp.test.py
python3 scripts/dev/fixture-apk-stamp.py --check --kind ios
# The inline-python gate still goes red on an indented snippet.
python3 scripts/dev/inline-python-compiles.test.py
# The dex smix-adb runs on emulators is built from the source beside it.
python3 scripts/dev/the-shell-dex-is-built-from-its-source.py
bash scripts/dev/hide-build-paths.test.sh
# The two-paths gate over recorded payloads, without a runner.
python3 scripts/dev/two-paths-agree.test.py
# No runner route can take longer than the host waits for it.
python3 scripts/dev/runner-waits-fit-the-host.py
python3 scripts/dev/runner-waits-fit-the-host.test.py
# How the release verifier reads a registry that has not caught up. The
# same lateness answered NOT YET on one registry and FAIL on another.
bash scripts/release/verify-published.sh --selftest

# The device e2e scripts (record/propose/federation) each need a booted
# sim or emulator, so preflight — device-free and run dozens of times a
# day — only runs them when SMIX_DEVICE_E2E is set.
#
# Through the tier rather than a bare loop. The loop ran the same
# scripts and could not say how many of them did anything: a run where
# every one of them skipped exited 0 and read as success.
if [[ -n "${SMIX_DEVICE_E2E:-}" ]]; then
    SMIX_E2E_UDID="${SMIX_E2E_UDID:-$(bash scripts/dev/pick-dev-sim.sh)}" \
        bash scripts/release/device-e2e-tier.sh
fi

echo "preflight: clean"
