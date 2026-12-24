#!/usr/bin/env python3
"""preflight runs what CI runs, or says out loud which step it skips.

The first line of `scripts/dev/preflight.sh` is "run, locally, the
checks CI will run". Nothing checked that sentence. Two CI steps had no
local counterpart at all — `swift test` and the UITest build — and a
change to a handler's return type in `SmixRunnerServer` left one Swift
test uncompilable while preflight reported clean. The commit went in.

That is the failure this file is about, and it is not the same as a gate
being wrong: preflight was right about everything it ran. The gap was
between what it ran and what it claimed. A promise nobody checks decays
into a description of the past.

Every CI step is therefore in one of two lists. LOCAL names the fragment
of `preflight.sh` that runs the same thing. NOT_LOCAL names the step and
why running it locally is not wanted — a downgrade stated on purpose
rather than one nobody noticed. A step in neither list fails this scan,
because "not listed" must never be the way something becomes exempt.
"""

import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
CI = os.path.join(ROOT, ".github", "workflows", "ci.yml")
PREFLIGHT = os.path.join(ROOT, "scripts", "dev", "preflight.sh")

# CI step name -> a fragment that must appear in preflight.sh.
LOCAL = {
    "rustfmt": "cargo fmt --all --check",
    # device-free: what an e2e's exit code says, and the tier's reading of it
    "an e2e says whether it judged": "an-e2e-says-whether-it-judged.py",
    "the judged-or-not scan can still go red": "an-e2e-says-whether-it-judged.test.py",
    "the fixture stamp can still go red": "fixture-apk-stamp.test.py",
    "the checked-in iOS fixture is built from its sources": "fixture-apk-stamp.py --check --kind ios",
    "the two-paths gate can still go red": "two-paths-agree.test.py",
    "the runner waits fit the host": "runner-waits-fit-the-host.py",
    "the runner-waits gate can still go red": "runner-waits-fit-the-host.test.py",
    "the device e2e tier reads an exit code": "device-e2e-tier.sh --selftest",
    "the release perf gate reads every perf_gate test": "perf-gate-release.sh --selftest",
    "perf_gate tests compile in release": "perf-gate-release.sh --compile-only",
    "the device baseline picks its image and reads its idle samples": "perf-baseline-on-temp-devices.sh --selftest",
    "the e2e lanes are read from the scripts": "e2e-lanes.py --selftest",
    # How the release verifier reads a registry that is merely late.
    "a late registry is not a failed one": "verify-published.sh --selftest",
    # Three hand-written readers of one recorded document, one per host language. Runs in
    # preflight, the ship and CI: a gate in one of them makes the other two green unchecked.
    # Split across two runners: the Swift package carries an .xcframework
    # and SwiftPM on Linux refuses it. Preflight, on a Mac, runs all three
    # in one go, so both CI halves map onto the same local gate.
    "three readers agree (rust, kotlin)": "three-readers-agree",
    "three readers agree (swift)": "three-readers-agree",
    "every reader is exercised somewhere in CI": "three-readers-agree",
    "clippy": "cargo clippy",
    "rustdoc": "cargo doc",
    "cargo test": "cargo test",
    "test native binding operations": "napi-dts-fresh.sh --test-operations",
    # preflight reaches this crate through the embedder rule near the
    # top of the file — a change under `swift-bridge/` or
    # `android-runner/` selects `smix-runner-sources` into $CRATES.
    "runner tarballs match their sources": "smix-runner-sources",
    "ffi bindings are what smix-ffi generates": "ffi-bindings-fresh.sh",
    "swift test": "swift test",
    "unit tests + androidTest compile (no device — instrumentation runs at ship)": "assembleDebugAndroidTest",
    "hygiene scan": "hygiene-scan",
    "inline python compiles": "inline-python-compiles",
    "the inline-python gate can still go red": "inline-python-compiles.test",
    "the shell dex is built from its source": "the-shell-dex-is-built-from-its-source",
    "no shipped library names a home": "no-shipped-library-names-a-home",
    "the library-homes gate can still go red": "no-shipped-library-names-a-home.test",
    "the sdk scripts hide build paths and keep the flags already set": "hide-build-paths.test.sh",
    "publish dag is complete": "publish-dag-is-complete",
    "actions are pinned": "actions-are-pinned",
    "jobs have a ceiling": "jobs-have-a-ceiling",
    "no run asks for a hosted mac by itself": "hosted-macs-are-few",
    "the publish-dag gate can still go red": "publish-dag-is-complete.test",
    "no self-test is left unrun": "a-selftest-nobody-runs",
    "the pinning gate can still go red": "actions-are-pinned.test",
    "the ceiling gate can still go red": "jobs-have-a-ceiling.test",
    "the orphan-self-test gate can still go red": "a-selftest-nobody-runs.test",
    "no test calls a port dead that it let go": "a-port-a-test-lets-go",
    "the gate for ports let go can still go red": "a-port-a-test-lets-go.test",
    "the publication verifier asks the right things": "verify-published-reads-registries.test",
    "the ordering gate can still go red": "cheap-gates-come-first.test",
    "a published crate can run its tests": "a-published-crate-can-run-its-tests",
    "a verb does not assume a platform": "a-verb-does-not-assume-a-platform",
    "the platform-verb gate can still go red": "a-verb-does-not-assume-a-platform.test",
    "a hand-copied table says a number": "a-hand-copied-table-says-a-number",
    "route conformance": "route-conformance",
    "Check that Android route regressions are detected": "route-conformance.test",
    "the step-arm reader can still go red": "_step_arms.test",
    "every verb reads a locale map": "every-verb-reads-a-locale-map",
    "the platform locale-map gate can still go red": "every-verb-reads-a-locale-map.test",
    "every cell is declared": "every-cell-is-declared",
    "the cell-dispatch gate can still go red": "every-cell-is-declared.test",
    "runner ports match the wire contract": "gen-runner-ports",
    "the language SDKs' usual look is the Rust table's": "gen-target-look",
    "selector matrix in the guide": "gen-selector-matrix",
    "fact scan": "fact-scan",
    "the published swift package builds what the repo builds": "two-swift-manifests-agree",
    "workflow scan": "workflow-scan",
    "gate subject diversity": "gate-subject-diversity",
    "route context scan": "route-context-scan",
    "gate port scan": "gate-port-scan",
    "the gate-port scan can still go red": "gate-port-scan.test",
    "every runner a gate starts comes down": "every-runner-a-gate-starts-comes-down",
    "the publish graph builds": "the-publish-graph-builds",
    "the publish-graph gate can still go red": "the-publish-graph-builds.test",
    "the ci-green gate can still go red": "ci-is-green-on-this-commit.test",
    "the macOS proof can still be refused": "mac-side.test",
    "the nightly run says what was red": "nightly.test",
    "fuzz targets compile": "fuzz-targets-compile",
    "preflight parity scan": "preflight-parity-scan",
    "mcp cli parity scan": "mcp-cli-parity-scan",
    "runner commands match the cli": "runner-commands-match-the-cli",
    "the runner-commands gate can still go red": "runner-commands-match-the-cli.test",
    "the three-readers gate can still go red": "three-readers-agree.test",
    "the reference pages are what the code says": "the-reference-is-what-the-code-says.sh",
    "the reference-pages gate can still go red": "the-reference-is-what-the-code-says.test.sh",
    "the plugin is laid out the way its host loads it": "plugin-structure.test",
    "the plugin teaches nothing smix cannot do": "plugin-capability-parity.test",
    "every discarded result is on the ledger": "discard-ledger",
    "files and functions over the size limit only shrink": "sizes-only-shrink",
    "wiremock only shrinks": "wiremock-only-shrinks",
    "one source for the target bound": "one-source-for-the-target-bound",
    "the schedule says what it runs": "the-schedule-says-what-it-runs",
    "fuzz lockfiles are usable": "fuzz-lockfiles-are-usable",
    "the fuzz-lockfile gate can still go red": "fuzz-lockfiles-are-usable.test",
    "the probe source matches the release smix names for it": "probe-source-since-is-current",
    "the probe-source gate can still go red": "probe-source-since-is-current.test",
    "the A4 window verdict can still speak": "android-a4-verdict.test",
    "the A1 key-events verdict can still go red": "android-a1-verdict.test",
    "every verdict answers in sentences": "a-verdict-answers-in-sentences",
    "the verdict sweep can still go red": "a-verdict-answers-in-sentences.test",
    "no gate says yes with its subject gone": "a-gate-without-its-subject",
    "the subject sweep can still go red": "a-gate-without-its-subject.test",
    "known-unstable list scan": "known-unstable-scan",
    "the known-unstable scan can still go red": "known-unstable-scan.test",
    "corpus portability scan": "corpus-portability-scan",
    "portable tier parity": "portable-tier-parity",
    "a yield is not a failure": "yield-is-not-failure-scan",
    "teardown restores rather than imposes": "teardown-restores-scan",
    "an act route says what ok means": "an-act-route-says-what-ok-means",
    "the ok-means scan can still go red": "an-act-route-says-what-ok-means.test",
    "android gates drive our own app": "android-subject-scan",
    "device facts are machine-scoped": "device-facts-are-machine-scoped",
    "the machine-scope gate can still go red": "device-facts-are-machine-scoped.test",
    "leases are machine-scoped": "leases-are-machine-scoped",
    "the hook tells commands from prose": "hook-command.test",
    "the dev-sim picker asks the ledger": "pick-dev-sim.test",
    "the emulator picker says when there is nothing to drive": "pick-dev-emulator.test",
    "no second ledger path": "no-second-ledger-path",
    "the ledger-path gate can still go red": "no-second-ledger-path.test",
    "a retired sentence is off the surfaces": "retired-claims-scan",
    "the retired-wording scan can still go red": "retired-claims-scan.test",
    "the all-gates runner can still go red": "all-gates.test",
    "every status read is the judged command's": "a-status-is-read-from-the-command.py",
    "the status gate can still go red": "a-status-is-read-from-the-command.test",
    "every place that can panic on a result path says why it cannot": "a-result-path-does-not-panic.py",
    "the panic gate can still go red": "a-result-path-does-not-panic.test",
    "google's groups are asked of google() only": "google-groups-are-asked-of-google-only.py",
    "the google-groups gate can still go red": "google-groups-are-asked-of-google-only.test",
    "no test reaches a port a real emulator can hold": "a-test-reaches-no-real-emulator-port.py",
    "the emulator-port gate can still go red": "a-test-reaches-no-real-emulator-port.test",
    "every script drives this tree's smix": "a-script-drives-this-tree.py",
    "the this-tree gate can still go red": "a-script-drives-this-tree.test",
    "a test leaves nothing in the temp directory": "a-test-leaves-nothing-in-the-temp-directory.py",
    "the temp-directory gate can still go red": "a-test-leaves-nothing-in-the-temp-directory.test",
    "an e2e leaves the phones alone": "an-e2e-leaves-the-phones-alone.py",
    "the phones gate can still go red": "an-e2e-leaves-the-phones-alone.test",
    "an extra device waits for room": "an-extra-device-waits-for-room.py",
    "every device gate keeps the crash evidence": "a-device-gate-keeps-crash-evidence.py",
    "the crash-evidence gate can still go red": "a-device-gate-keeps-crash-evidence.test",
    "the crash-evidence collector's self-test": "crash-evidence.sh --selftest",
    "every Android device gate keeps the runner's log": "a-device-gate-keeps-the-runner-log.py",
    "the runner-log gate can still go red": "a-device-gate-keeps-the-runner-log.test",
    "the runner-log collector's self-test": "android-runner-log.sh --selftest",
    "the claude-session reader's self-test": "claude-session.sh --selftest",
    "the flash verdict's self-test": "flash-verdict.sh --selftest",
    "every flow run is judged by smix's own code": "a-run-is-judged-by-its-code.py",
    "the run-judging gate can still go red": "a-run-is-judged-by-its-code.test",
    "a read-back says which kind it is": "a-read-back-says-which-kind.py",
    "the read-back gate can still go red": "a-read-back-says-which-kind.test",
    "the run wrapper can still go red": "smix-run --selftest",
    "the shared test-item reader can still go red": "_rust_production.test",
    "every class over our own enums names every variant": "a-classification-names-every-variant.py",
    "the classification gate can still go red": "a-classification-names-every-variant.test",
    "a runner read's cause comes from one translation": "a-runner-read-s-cause-is-read-in-one-place.py",
    "the runner read cause gate can still go red": "a-runner-read-s-cause-is-read-in-one-place.test",
    "a message keeps its line joins": "a-message-keeps-its-line-joins.py",
    "the line-joins gate can still go red": "a-message-keeps-its-line-joins.test",
    "a key name is read in one place": "one-key-table.py",
    "the key-table gate can still go red": "one-key-table.test",
    "the reference lists the keys the parser reads": "verb-keys-match-the-reference.py",
    "the reference-keys gate can still go red": "verb-keys-match-the-reference.test",
    "every selector form is declared on every surface": "selector-surface-scan",
    "the selector-surface gate can still go red": "selector-surface-scan.test",
    "every health_ok call site says whether it decides": "health-is-not-a-session-check",
    "the health/session gate can still go red": "health-is-not-a-session-check.test",
    "every session probe says which app it asks about": "probes-name-the-app",
    "the probe-naming gate can still go red": "probes-name-the-app.test",
    "tap-then-frame is one path": "tap-then-capture-is-one-path",
    "the one-path gate can still go red": "tap-then-capture-is-one-path.test",
    "every flag says what it does": "every-flag-says-what-it-does",
    "the flag-description gate can still go red": "every-flag-says-what-it-does.test",
    "an-authorised-hatch-reaches-every-surface": "an-authorised-hatch-reaches-every-surface",
    "an-authorised-hatch-reaches-every-surface harness": "an-authorised-hatch-reaches-every-surface.test",
    "a-tap-proves-aim-not-arrival": "a-tap-proves-aim-not-arrival",
    "a-tap-proves-aim-not-arrival harness": "a-tap-proves-aim-not-arrival.test",
    "no-script-picks-a-device-by-accident": "no-script-picks-a-device-by-accident",
    "no-script-picks-a-device-by-accident harness": "no-script-picks-a-device-by-accident.test",
    "a-wait-ends-by-when-it-looked": "a-wait-ends-by-when-it-looked",
    "a-wait-ends-by-when-it-looked harness": "a-wait-ends-by-when-it-looked.test",
    "generated-artifacts-are-load-bearing": "generated-artifacts-are-load-bearing",
    "generated-artifacts-are-load-bearing harness": "generated-artifacts-are-load-bearing.test",
    "project-pointer-holds-no-facts": "project-pointer-holds-no-facts",
    "project-pointer-holds-no-facts harness": "project-pointer-holds-no-facts.test",
    "portable tier selftest": "portable-tier.sh --selftest",
    "guide corpus in step with the guides": "guide-corpus-sync.py --check",
    "fence check": "fence-check.sh",
    "android gate scan": "android-gate-scan",
    "stress tier selector self-test": "stress-select.py --test",
    "stress-gate aggregation self-test": "stress-gate.sh --selftest",
    "flake classifier self-test": "flake-classify.test.py",
    "corpus-gate verdict self-test": "corpus-gate.sh --selftest",
    "determinism verdict self-test": "v3.0-c3-determinism.sh --selftest",
    "the private-symbol check can still go red": "no-private-symbol-is-linked.test",
    "this-machine-is-current self-test": "this-machine-is-current.sh --selftest",
    "the deadline helper can still go red": "deadline.sh --selftest",
    "every Simulator.app mention says which Xcode": "an-app-that-is-gone",
    "the Simulator.app-mention gate can still go red": "an-app-that-is-gone.test",
    "the devicectl-refusal gate can still go red": "a-refusal-devicectl-outgrew.test",
    "llms.txt freshness": "gen-llms.py --check",
    "the llms.txt gate can still go red": "gen-llms.test",
    "smix-server wiring suite": "cargo test",
    # device-free: the device measurement scripts against stand-in adb, smix and xcrun
    "a serial adb no longer has reads as not there": "read-back-adb-state.test.py",
    "a measurement's adb call goes out only to its own emulator": "read-back-measure-adb.test.py",
    "the runner-death measurement reads the fixture's count with no runner up": "read-back-measure-android.test.py",
    "the stay-awake check changes the setting only on the avd it booted": "read-back-android-awake.test.py",
    "every read of an avd name is timed and written down": "avd-name-reads.test.py",
    "a route measurement sees a value turn back": "read-back-measure-routes.test.py",
    "an ios measurement says unjudged when its control cannot read": "read-back-measure-ios.test.py",
    "a read-once measurement reads what a stand-in device does": "read-back-measure-once.test.py",
    "the boot and reboot measurements read what they say": "read-back-measure-boot.test.py",
    "the made-device measurement reads the records come and go": "read-back-measure-made.test.py",
    "the cleared-preferences measurement tells a missing plist from one it did not read": "read-back-measure-clear-data.test.py",
    "the kept-preferences measurement tells an old value that stays from a write that never lands": "read-back-measure-kept-prefs.test.py",
    "the verb table's measurement finds a cell that is not as the table says": "read-back-verb-cells.test.py",
    "the measurements of an emulator's guest tell a restart from a cold boot": "read-back-guest-measures.test.py",
    "the measurements of what a screen shows judge only what they read": "read-back-screen-measures.test.py",
    "the turn measurement reads a turn back only when there is one": "read-back-measure-turn.test.py",
    "a turn series stops cleanly when it must": "read-back-measure-turn-stop.test.py",
    "the capitals field check passes only on the settled answer": "read-back-rewrites.test.py",
    "a device check that accepts an unverified answer says which kind": "read-back-outcomes.test.py",
    "the judge of an mcp session names a step that failed or was not answered": "mcp-session-judge.test.py",
    "the judge of the runner verbs names a step that failed or was not answered": "runner-verbs-judge.test.py",
    "the judge of the state words can still go red": "android-state-description-judge.test.py",
    "the smoke chain keeps what each link answered": "smoke-chain-e2e.test.py",
    "the simulator-list wait goes on only after two quick answers in a row": "simctl-list-answers-in-time.selftest.sh",
    "every check of the device read-back script that judges an answer can go red": "v27.0-c11-what-a-command-says-is-read-back-e2e.test.sh",
}

# CI step -> why preflight does not run it. Each of these is a real
# downgrade; naming it is the point.
NOT_LOCAL = {
    "a stdout that cannot be written ends smix with exit 1": (
        "the tests need /dev/full, which only Linux has; preflight runs on a Mac, "
        "where they are not compiled"
    ),
    "what each repository answered (after a red only)": "runs only after a step of the android job is red on a hosted runner, to print what that runner's network was answered; it checks nothing",
    "SmixRunner UITest build": "xcodebuild build-for-testing is minutes, not seconds, and preflight runs dozens of times a day",
    "install (workspace)": "bun install is CI setup, not a check",
    "gradle's downloads of an earlier run": "a hosted runner starts with none; a machine of ours keeps its own",
    "keep gradle's downloads": "same",
    "build napi addon": "prerequisite of the vitest step below, not a check itself",
    "upload the napi loader": "hands the release the loader this commit generates; locally there is no release to hand it to",
    "install cargo-fuzz": "CI setup for the fuzz job below, not a check",
    "fuzz smoke": (
        "nightly toolchain and cargo-fuzz, fifteen targets at twenty seconds each "
        "plus their builds; run `scripts/dev/fuzz-smoke.sh` yourself when working "
        "on a parser"
    ),
    "typecheck": "the TS SDK's own toolchain; run from npm/smix-rn when working there",
    "vitest": "same",
    "the cli package's own tests": "the npm launcher's own toolchain; run from npm/smix-cli when working there",
    "the prebuilds are uploaded for exactly the published targets": (
        "node reading ci.yml against two package manifests; run the one file when editing the prebuild jobs"
    ),
    "clean-room install + drive": (
        "packs and installs into an empty project on a PATH without cargo — "
        "the point is a machine unlike this one"
    ),
    "what became of each macOS job": "writes down the results of a CI run's own jobs; locally there is no run",
    "build binaries": "release builds for every published target, on native runners",
    "build .node": "same, for the napi addon",
    "package structure": "part of the prebuild jobs",
    "no private symbol is linked in the binaries": "reads the prebuild jobs' Mac builds; ship.sh asks its own",
    "no private symbol is linked in the binding": "same, for the napi addon; only those jobs build it",
    "build smix (for the MCP parity scan)": (
        "a fresh checkout has no binary; locally the gate should judge whatever "
        "you last built, and it refuses rather than guessing when there is none"
    ),
    "what runtimes this runner has": "a runner's image is not this machine; printed there, meaningless here",
    "build smix": "CI setup for the job below, not a check",
    "boot a simulator": "CI setup; locally you already have one",
    "the logs of whatever went red": (
        "carries the corpus gate's own log directory out of a runner that is "
        "about to be destroyed; locally that directory is still there to read"
    ),
    "portable corpus tier": (
        "needs a booted simulator, so it stays out of a device-free preflight; "
        "run `scripts/release/portable-tier.sh` yourself when working on it"
    ),
    "upload artifact": "CI plumbing",
}

problems: list[str] = []
if not os.path.isfile(CI) or not os.path.isfile(PREFLIGHT):
    print("preflight-parity-scan: FAIL")
    print("  - ci.yml or preflight.sh is missing")
    sys.exit(1)

# What preflight RUNS, not what it says about what it runs: a comment or
# an `echo "--- swift test"` banner kept a deleted `swift test` looking
# covered in two earlier drafts of this line, and prose read as evidence
# of execution fails in the direction that reports coverage.
NARRATION = re.compile(r"^\s*(?:#|echo\b|printf\b|log\b)")
preflight = "\n".join(
    line
    for line in open(PREFLIGHT, encoding="utf-8").read().splitlines()
    if not NARRATION.match(line)
)
steps = re.findall(r"^\s+- name: (.+)$", open(CI, encoding="utf-8").read(), re.M)

# A parser that finds nothing agrees with any workflow at all.
if len(steps) < 15:
    problems.append(
        f"only {len(steps)} CI steps parsed — the workflow's shape changed and "
        "this scan is now reading air"
    )

for step in steps:
    step = step.strip()
    if step in LOCAL:
        if LOCAL[step] not in preflight:
            problems.append(
                f'CI runs "{step}" and preflight is supposed to as well, but '
                f"{LOCAL[step]!r} is not in preflight.sh"
            )
    elif step not in NOT_LOCAL:
        problems.append(
            f'CI step "{step}" is in neither list. Either run it in preflight '
            "and add it to LOCAL, or add it to NOT_LOCAL with the reason it "
            "stays remote — silence must not be how a step becomes exempt"
        )

for step in LOCAL:
    if step not in [s.strip() for s in steps]:
        problems.append(f'"{step}" is listed here and CI no longer runs it — drop it')

if problems:
    print("preflight-parity-scan: FAIL")
    for p in problems:
        print(f"  - {p}")
    sys.exit(1)

print(
    f"preflight-parity-scan: clean — {len(LOCAL)} CI steps have a local "
    f"counterpart, {len(NOT_LOCAL)} deliberately do not"
)
