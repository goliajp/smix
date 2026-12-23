#!/usr/bin/env bash
# smix release ship script.
#
# Runs `scripts/release/smoke-v1.smoke.sh` as a hard gate, then
# publishes the release across all four ecosystems in the tested DAG
# order. Refuses to publish if the smoke gate hasn't passed in the
# last hour.
#
# Usage:
#   scripts/release/ship.sh 1.0.5
#   scripts/release/ship.sh 1.0.5 --i-know-what-im-doing   # bypass smoke gate
#
# Requires (see individual publish steps):
#   - CARGO_REGISTRY_TOKEN or `cargo login` state
#   - `npm login`
#   - ~/.gradle/gradle.properties with mavenCentral* + GPG key
#   - git remote origin with push access

set -euo pipefail

VERSION="${1:-}"
BYPASS="${2:-}"

[[ -n "$VERSION" ]] || { echo "usage: ship.sh <version> [--i-know-what-im-doing]"; exit 2; }

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"

SMOKE="$ROOT/scripts/release/smoke-v1.smoke.sh"
STAMP="$ROOT/.smoke-passed-at"

# Each gate's name, and how long the one before it took.
#
# 6.3.0 died four times on second-level judgements sitting at gate 50 of
# 53 — a stale version, an undefined variable, three platform packages
# left behind, an empty gpg key — each costing ninety minutes to reach.
# Moving them to the front fixed that release; nothing records the cost
# of the ones that remain, so the next gate added in the wrong place is
# invisible until it is paid for.
#
# The profile is written beside the log, one line per gate, so an
# ordering that has drifted can be read rather than remembered.
SHIP_T0="$(date +%s)"
SHIP_TPREV="$SHIP_T0"
SHIP_PROFILE="${SHIP_PROFILE:-/tmp/smix-ship-profile.tsv}"
: > "$SHIP_PROFILE"
SHIP_LAST=""
log() {
  local now elapsed since
  now="$(date +%s)"
  if [[ -n "$SHIP_LAST" ]]; then
    printf '%s\t%s\n' "$(( now - SHIP_TPREV ))" "$SHIP_LAST" >> "$SHIP_PROFILE"
  fi
  SHIP_TPREV="$now"
  SHIP_LAST="$*"
  elapsed=$(( now - SHIP_T0 ))
  printf '[ship] %3dm%02ds  %s\n' $(( elapsed / 60 )) $(( elapsed % 60 )) "$*"
}
# A line that reports rather than judges.
#
# It prints like a gate and must not be timed like one: a report costs
# nothing and, by definition, comes after the work it describes. The
# ordering check reads the profile and would otherwise see four
# zero-second entries sitting behind seventeen minutes and call each of
# them a gate in the wrong place — which is what it did on its first
# contact with a real profile.
note() {
  local elapsed=$(( $(date +%s) - SHIP_T0 ))
  printf '[ship] %3dm%02ds  %s\n' $(( elapsed / 60 )) $(( elapsed % 60 )) "$*"
}
# The last gate has no successor to close it out, so the summary does.
ship_profile_close() {
  [[ -n "$SHIP_LAST" ]] && printf '%s\t%s\n' "$(( $(date +%s) - SHIP_TPREV ))" "$SHIP_LAST" >> "$SHIP_PROFILE"
}
trap ship_profile_close EXIT
fail() { printf '[ship] FAIL: %s\n' "$*" >&2; exit 1; }
. "$ROOT/scripts/lib/gate-said.sh"
# shellcheck source=../lib/android-runner-log.sh
. "$ROOT/scripts/lib/android-runner-log.sh"

# --- pre-flight -------------------------------------------------------

if [[ "$BYPASS" != "--i-know-what-im-doing" ]]; then
  # Require smoke pass in the last hour.
  if [[ ! -f "$STAMP" ]] || \
     [[ $(( $(date +%s) - $(stat -f %m "$STAMP" 2>/dev/null || echo 0) )) -gt 3600 ]]; then
    log "smoke gate stale or missing — running smoke first"
    # The binary about to be published. The smoke was the one gate
    # handed none, and took the PATH's — the last release installed — so
    # a ship smoked the previous version. Built inside this step so its
    # minutes stay with the permission they are for.
    ( cd "$ROOT" && cargo build -p smix-cli --release ) || fail "cargo build smix-cli --release (for the smoke)"
    SMIX_BIN="$ROOT/target/release/smix" "$SMOKE" || fail "smoke gate FAILED — refusing to publish"
    touch "$STAMP"
  else
    log "smoke gate stamp fresh (< 1 h) — skipping re-run"
  fi
else
  log "WARNING: bypass smoke gate via --i-know-what-im-doing"
fi

# --- version match ---------------------------------------------------

WORKSPACE_VERSION="$(grep '^version' "$ROOT/Cargo.toml" | head -1 | sed 's/.*"\(.*\)".*/\1/')"
[[ "$WORKSPACE_VERSION" == "$VERSION" ]] \
  || fail "workspace Cargo.toml version=$WORKSPACE_VERSION doesn't match arg $VERSION"

# python3, not `node -p`: under nvm, `node` is a shell function that only
# exists in an interactive shell, so a ship started from a script or a
# non-interactive context died here with "node: command not found" after
# every gate had already passed. python3 is what the rest of this script
# already relies on.
NPM_VERSION="$(python3 -c 'import json;print(json.load(open("'"$ROOT"'/npm/smix-rn/package.json"))["version"])')"
[[ "$NPM_VERSION" == "$VERSION" ]] \
  || fail "npm package.json version=$NPM_VERSION doesn't match arg $VERSION"

# v1.0.26 — Android side version gates. Two spots historically drifted:
#   1. android-runner Kotlin runner VERSION (froze at v6.0-c3b for
#      multiple releases while the workspace advanced — /health lied).
#   2. android-runner/sdk gradle mavenCentralVersion.
KOTLIN_RUNNER_VERSION="$(grep 'const val VERSION' "$ROOT/android-runner/app/src/main/kotlin/dev/smix/runner/SmixRunner.kt" | sed 's/.*"\(.*\)".*/\1/')"
[[ "$KOTLIN_RUNNER_VERSION" == "$VERSION" ]] \
  || fail "android-runner SmixRunner.VERSION=$KOTLIN_RUNNER_VERSION doesn't match arg $VERSION (bump android-runner/app/src/main/kotlin/dev/smix/runner/SmixRunner.kt)"

GRADLE_VERSION="$(grep 'val mavenCentralVersion' "$ROOT/android-runner/sdk/build.gradle.kts" | sed 's/.*"\(.*\)".*/\1/')"
[[ "$GRADLE_VERSION" == "$VERSION" ]] \
  || fail "android-runner sdk mavenCentralVersion=$GRADLE_VERSION doesn't match arg $VERSION"

# v1.0.26 — README install snippet shows the current gradle release
# coordinate; gate it so it can't silently go stale across releases.
README_GRADLE_VERSION="$(grep 'jp.golia.smix:smix-sdk:' "$ROOT/README.md" | sed 's/.*smix-sdk:\([0-9.]*\).*/\1/' | head -1)"
[[ "$README_GRADLE_VERSION" == "$VERSION" ]] \
  || fail "README.md gradle coordinate=$README_GRADLE_VERSION doesn't match arg $VERSION (update the Install section)"

# The CLI's three per-platform packages are hand-written files, unlike
# the napi ones that `create-npm-dirs` regenerates from the crate version
# every run. 6.3.0 walked into the difference: the parent was bumped and
# already listed 6.3.0 in optionalDependencies while all three platform
# packages still said 6.2.0, so the publish tried to overwrite 6.2.0 and
# npm refused — after four packages had already gone out. Left unnoticed
# it is worse than a failed publish: a parent that resolves to platform
# versions nobody published installs as nothing at all.
for cli_pkg in "$ROOT/npm/smix-cli/package.json" \
               "$ROOT/npm/smix-cli/npm"/*/package.json; do
  cli_pkg_version="$(python3 -c "import json,sys;print(json.load(open(sys.argv[1]))['version'])" "$cli_pkg")"
  [ "$cli_pkg_version" = "$VERSION" ] \
    || fail "$cli_pkg is version $cli_pkg_version, not $VERSION — bump it with the rest"
done
cli_opt_mismatch="$(python3 -c "
import json,sys
d = json.load(open(sys.argv[1]))
want = sys.argv[2]
print(' '.join(f'{k}@{v}' for k, v in d.get('optionalDependencies', {}).items() if v != want))
" "$ROOT/npm/smix-cli/package.json" "$VERSION")"
[ -z "$cli_opt_mismatch" ] \
  || fail "npm/smix-cli optionalDependencies point at $cli_opt_mismatch, not $VERSION"

SHIP_DRY="${SMIX_SHIP_DRYRUN:-0}"
# Which channels go out: `all`, or `maven` alone — smix-sdk and smix-probe
# for a consumer that takes the probe from Maven Central, while crates.io,
# npm, the Swift tag and the site wait for a later release. The gates are
# the same either way; a maven-only ship installs nothing from a registry.
SHIP_CHANNELS="${SMIX_SHIP_CHANNELS:-all}"
case "$SHIP_CHANNELS" in
  all | maven) ;;
  *) fail "SMIX_SHIP_CHANNELS=$SHIP_CHANNELS — expected all or maven" ;;
esac
export SMIX_SHIP_CHANNELS="$SHIP_CHANNELS"
note "channels: $SHIP_CHANNELS"

# --- npm write preflight ---------------------------------------------
if [ "$SHIP_CHANNELS" = all ]; then

# Nine npm packages go out after crates.io, and crates.io cannot be
# unpublished. `npm whoami` is not the predicate that matters: 6.3.0 had a
# working whoami and still stopped dead at the first publish with EOTP,
# by which point all 30 crates were already out. Read permission is not
# write permission, so this asks the registry for a real write before the
# first crate goes out.
#
# The write is `latest` set to the version it already holds, sent as a raw
# PUT. Two earlier shapes of this check were wrong and both are worth
# remembering. A throwaway tag writes fine but cannot be cleaned up: the
# token can PUT a dist-tag and not DELETE one (403), so every run would
# leave another tag nothing can remove. Going through `npm dist-tag add`
# writes nothing at all when the tag already holds that version — it says
# "already set" and skips the request, which is green on a token that
# cannot publish. curl does not short-circuit, so the PUT is always real,
# and writing the value back over itself needs no cleanup.
if [ "$SHIP_DRY" != 1 ]; then
  log "npm write preflight (PUT latest over itself)"
  PREFLIGHT_PKG="@goliapkg/smix"
  PREFLIGHT_VER="$(npm view "$PREFLIGHT_PKG" version 2>/dev/null)"
  [ -n "$PREFLIGHT_VER" ] \
    || fail "npm write preflight: cannot read $PREFLIGHT_PKG from the registry"
  PREFLIGHT_TOKEN="$(grep -m1 '_authToken=' "$HOME/.npmrc" 2>/dev/null | sed -E 's/.*_authToken=//' || true)"
  [ -n "$PREFLIGHT_TOKEN" ] \
    || fail "npm write preflight: no //registry.npmjs.org/:_authToken= in ~/.npmrc"
  PREFLIGHT_CODE="$(curl -s -o /dev/null -w '%{http_code}' -X PUT \
    -H "Authorization: Bearer $PREFLIGHT_TOKEN" \
    -H 'Content-Type: application/json' \
    --data "\"$PREFLIGHT_VER\"" \
    "https://registry.npmjs.org/-/package/@goliapkg%2fsmix/dist-tags/latest")"
  case "$PREFLIGHT_CODE" in
    2*) log "  npm accepts a write without prompting (latest still $PREFLIGHT_VER)" ;;
    *)  fail "npm write preflight: the registry answered $PREFLIGHT_CODE to a dist-tag write. The token in ~/.npmrc cannot publish without a human — an EOTP token asks for a one-time password on every write. Generate one that bypasses 2FA at https://www.npmjs.com/settings/goliapanda/tokens and set it as //registry.npmjs.org/:_authToken= in ~/.npmrc" ;;
  esac
fi

# Everything above this line reads files and makes one HTTP request; it
# finishes in seconds. It used to sit at gate 50 of 53, behind an hour of
# `cargo test`, a release build and two device suites — so 6.3.0 spent
# four separate 90-minute runs discovering, at the very end, that a
# version string was stale or a token could not write. A check that costs
# a second belongs before the ones that cost an hour.

fi # SHIP_CHANNELS = all

# --- what this script judges, and what it takes from CI --------------
#
# CI runs every source judgement -- fmt, clippy, rustdoc, the workspace
# tests, the runner tarballs, the kotlin build and the source gates -- on
# this exact commit before anything here starts, and
# `ci-is-green-on-this-commit` refuses unless every job that needs no Mac
# passed there, the macOS jobs' commands passed on a Mac of our own for the
# same commit, and the worktree is clean. So the tree being published is byte for byte
# the tree CI judged, and running those judgements again here proved the
# same thing a second time: it was 94% of a three-hour run and changed no
# verdict. What stays is what CI cannot see: the devices, this machine's
# devicectl, Xcode and interpreter, the npm token, cargo-semver-checks
# against what crates.io holds, and the publish legs themselves. The
# napi loader and the Linux addon and CLI binaries are taken from CI's run,
# the macOS ones from the macOS proof. `cargo publish` still compiles every crate from its package
# before it uploads.


# --- CI is green on this commit ---------------------------------------
# First, because the ship cannot publish without it and everything below
# is wasted if it is false. It used to be asked at line 1349, beside the
# `gh run download` that consumes its answer: 10.0.0's sixth run reached
# it at 143m58s, having passed every gate, and failed on an unpushed
# commit. The npm and crates.io legs had already gone out by then.
#
# It also reads per job now rather than the run-level conclusion, and it
# refuses on a dirty worktree — CI judged HEAD, this publishes the
# worktree.
log "the ci-green gate can still go red"
python3 "$ROOT/scripts/dev/ci-is-green-on-this-commit.test.py" > /tmp/smix-ship-cigreen-test.log 2>&1 \
  || fail "ci-is-green-on-this-commit no longer goes red on broken input — in particular it may have gone back to reading the run-level conclusion, which is green while a continue-on-error job is red. See /tmp/smix-ship-cigreen-test.log"

log "ci is green on this commit"
CI_GREEN_OUT="$(python3 "$ROOT/scripts/dev/ci-is-green-on-this-commit.py" 2>&1)" || {
  printf '%s\n' "$CI_GREEN_OUT"
  fail "ci-is-green-on-this-commit FAILED — the release takes the Linux binaries from that run and the macOS ones from the proof of this commit (scripts/release/mac-side.py), so there is nothing to publish until both are there"
}
printf '%s\n' "$CI_GREEN_OUT" | sed 's/^/  /'
RUN_ID="$(printf '%s\n' "$CI_GREEN_OUT" | tail -1)"
HEAD_SHA="$(cd "$ROOT" && git rev-parse HEAD)"

# Fetched before anything is published: a missing or changed binary found
# at the npm leg would leave crates.io already out.
log "the prebuilt binaries of this commit"
PREBUILDS="$ROOT/target/ship-prebuilds"
bash "$ROOT/scripts/release/collect-prebuilds.sh" "$RUN_ID" "$PREBUILDS" \
  || fail "the prebuilt binaries of $HEAD_SHA are not all there"

# Ship only, never CI: CI has no device hub to read.
log "the device hub reader can still go red"
bash "$ROOT/scripts/dev/device-hub-shows-a-boot.sh" --selftest > /tmp/smix-ship-device-hub-selftest.log 2>&1 \
  || fail "device-hub-shows-a-boot cannot tell an unread window from an unmoved one (see /tmp/smix-ship-device-hub-selftest.log)"

# Ship only, never CI: its input is the devicectl installed on this
# machine, and the ubuntu job has none to ask.
log "a refusal that says devicectl cannot is checked against the installed devicectl"
python3 "$ROOT/scripts/dev/a-refusal-devicectl-outgrew.test.py" \
  > /tmp/smix-ship-devicectl-outgrew-selftest.log 2>&1 \
  || fail "a-refusal-devicectl-outgrew no longer goes red on broken input (see /tmp/smix-ship-devicectl-outgrew-selftest.log)"
python3 "$ROOT/scripts/dev/a-refusal-devicectl-outgrew.py" \
  > /tmp/smix-ship-devicectl-outgrew.log 2>&1 \
  || fail "a physical-device refusal says devicectl lacks a verb it has (see /tmp/smix-ship-devicectl-outgrew.log)"

# The napi loader (index.js / index.d.ts) is taken from CI's run on this
# commit at publish time, not regenerated here: see the publish block.
# --- devices first ---------------------------------------------------
#
# The release binary these gates drive, and then the gates. Ahead of
# every expensive judgement, because a device that is absent, held by
# somebody else, or unregistered can say so in seconds -- and this
# release found each of those three the hard way, hours in.
#
# `cheap-gates-come-first` named this four runs in a row, and each
# time moving them one step earlier only revealed the next expensive
# thing in front of them. The answer was not another step.

# Built here rather than just before the corpus gate: the android gates
# run first and used to fall back to whatever smix was on PATH, so a
# 6.2.0 binary spent this release verifying 6.3.0. The corpus gate had
# already been fixed for exactly that; the device gates above it had not.
# Build the workspace's own smix release for the gate — a global `smix` on
# PATH is whatever version was installed some other day, and a mismatch
# between it and the runner sources this workspace ships is exactly how a
# pre-fold binary drove the post-fold runner in dry-run and the gate turned
# red on a real driver/runner drift.
log "cargo build -p smix-cli --release (for corpus gate)"
( cd "$ROOT" && cargo build -p smix-cli -p smix-mcp --release ) || fail "cargo build smix-cli smix-mcp --release"
python3 "$ROOT/scripts/dev/no-private-symbol-is-linked.py" \
  "$ROOT/target/release/smix" "$ROOT/target/release/smix-mcp" \
  "$ROOT/swift-bridge/SmixCoreFFI.xcframework/macos-arm64/libsmix_ffi.a" \
  || fail "a binary links a private symbol"
# Every gate from here on drives this build, named once rather than gate
# by gate: the ones not handed a binary took their own default — the
# Python device gates `./target/release/smix` relative to the working
# directory, the MCP parity scan whichever build was newer. They resolve
# through scripts/lib/e2e-binary.sh now, which honours SMIX_BIN.
export SMIX_BIN="$ROOT/target/release/smix"
# The ship drives devices booted before it started, whose boot command has
# long exited. To `smix sim boot` that is a device left behind once it has
# sat idle for half an hour, and any boot inside the ship (the corpus
# gate's, a tier script's) closes it: 23.5.0 lost a run to the corpus
# gate shutting the emulator the android chain was about to use. The
# check that judges the reclaim sets its own limit per command.
export SMIX_IDLE_DEVICE_SECS=0
# Room for the device a tier script boots beside the two the ship keeps up,
# asked before anything runs: 23.5.0's tier had boots refused part way
# through, with somebody else's phone and tablet holding the budget, and
# passed only on a budget set by hand. The answer names what is running
# and what is short.
"$SMIX_BIN" sim budget --need phone \
  || fail "no room for the device the tier boots — see above; free some, or set SMIX_DEVICE_BUDGET_GIB"


# --- android instrumentation (device) ----------------------------------
# The :sdk assertion suite on a pinned emulator. Placed early — before
# fuzz, clippy, semver and anything that publishes — so a missing
# emulator costs seconds rather than being discovered after the long
# work. Device selection and the deadline live in the delegate, not
# here: keeping them inline would put an adb call in a script the
# PreToolUse guard can no longer read, and the delegate carries the same
# emulator-only rule the guard enforces.
# Three legs need this emulator -- instrumentation, behaviour, and v10's
# four gates -- and it is the one the dogfood consumer runs its suites
# on. Their `smix run` takes a lease, and ours refuses a device somebody
# else holds; that refusal is correct and it is not what a release wants
# to discover at minute 250. So: wait here, before the first of the
# three, rather than in front of each.
#
# This decides whether to WAIT, not whether it is safe. `smix run` and
# `runner up` decide that from the lease and name the holder; a second
# copy of that
# judgement here would be the copy that goes stale. So it asks the
# cheaper question off the same ledger -- is anything holding this
# device -- and when the wait ends, lets the product speak.
android_device_is_busy() {
  # a runner row of this device that is not known to have ended; the text
  # of `status` also carries dead holders' command lines, which can name it
  local said
  said="$("$ROOT/target/release/smix" status --all --json 2>/dev/null)"
  printf '%s' "$said" | python3 -c '
import json, sys
ended = ("ledger-only", "process-gone")
rows = json.load(sys.stdin)["runners"]
sys.exit(0 if any(r["deviceId"] == sys.argv[1] and r["seen"] not in ended for r in rows) else 1)
' "$ANDROID_DEVICE" 2>/dev/null && return 0
  python3 - "$ANDROID_DEVICE" <<'PYBUSY'
import json, os, subprocess, sys
serial = sys.argv[1]
path = os.path.join(
    os.environ.get("XDG_DATA_HOME", os.path.expanduser("~/.local/share")),
    "smix", "leases", f"{serial}.json",
)
try:
    holder = json.load(open(path))["holder"]
except Exception:
    sys.exit(1)
alive = subprocess.run(["ps", "-p", str(holder["pid"])], capture_output=True).returncode == 0
sys.exit(0 if alive and holder["pid"] != os.getpid() else 1)
PYBUSY
}
# One emulator for every Android leg, chosen once, and by whose it is --
# not by which port it answers on. This used to default to emulator-5554,
# a slot: on 2026-09-24 the AVD in that slot was a consumer's
# (`qip-consumer-36`), and the release checklist also exported
# ANDROID_SERIAL=emulator-5554, which every unpinned adb honours. Run as
# written, the ship would have installed our fixture and runner on their
# emulator. The instrumentation and behaviour gates already refused to
# guess (pick-dev-emulator: only a device this machine's ledger says smix
# booted); these legs were the half that still guessed. The same picker
# now answers for all of them, and the gates are handed its answer so the
# four cannot drive two different emulators.
if [[ -n "${SMIX_V10_ANDROID:-}" ]]; then
  ANDROID_DEVICE="$SMIX_V10_ANDROID"
else
  ANDROID_DEVICE="$(bash "$ROOT/scripts/dev/pick-dev-emulator.sh" 2>&1)" \
    || fail "no emulator this release may drive:
$ANDROID_DEVICE"
fi
export SMIX_ANDROID_SERIAL="${SMIX_ANDROID_SERIAL:-$ANDROID_DEVICE}"
[[ "$SMIX_ANDROID_SERIAL" == "$ANDROID_DEVICE" ]] \
  || fail "SMIX_ANDROID_SERIAL=$SMIX_ANDROID_SERIAL and SMIX_V10_ANDROID=$ANDROID_DEVICE name two emulators; the Android legs must drive one"
# Free once is not free enough. The consumer's batch runs flows back to
# back with gaps of seconds, and these three legs take minutes: a check
# that proceeds on the first idle sample walks into the next flow.
# Measured 2026-08-30 -- the ledger said free, the instrumentation gate
# passed, and `runner up` in the behaviour gate a minute later was
# refused by name. So: the device has to stay free for a whole minute
# before this goes on.
android_free_for_60s() {
  local i
  for i in $(seq 1 6); do
    # Sleeping on the busy branch too, or this waits for nothing: the
    # first draft returned immediately when the device was held and the
    # caller retried immediately, so fifteen "attempts" went by in under
    # a second and the fifteen-minute wait was a fifteen-minute claim.
    if android_device_is_busy; then
      sleep 10
      return 1
    fi
    sleep 10
  done
  return 0
}
. "$ROOT/scripts/release/ship/verify.sh"
. "$ROOT/scripts/release/ship/publish.sh"
