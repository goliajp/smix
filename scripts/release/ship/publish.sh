# `note`, not `log`: publishing is an action, not a judgement, and the
# ordering check reads the profile looking for cheap judgements stranded
# behind expensive ones. Every publish is seconds long and comes last by
# necessity, so each one read as a gate in the wrong place — thirteen
# complaints, none of them about a gate. Same reason `note` exists at
# all; this is the second kind of line that is not a gate.
# --- publish crates.io (DAG order) -----------------------------------
if [ "$SHIP_CHANNELS" = all ]; then
note "publish crates.io DAG at $VERSION"
CRATES=(
  smix-timing smix-lease smix-sim-health smix-runner-sources
  smix-screen smix-selector smix-input smix-error
  smix-verbs smix-metro-log smix-adb smix-contract
  smix-runner-wire smix-selector-resolver smix-ai-tier smix-fixture
  smix-annotate smix-migrate smix-authoring-ir
  smix-store smix-simctl smix-target smix-runner-client
  smix-usbmux
  smix-capsule
  smix-host-coord-resolver smix-driver
  smix-sdk smix-mcp smix-adapter-maestro smix-recorder
  smix-authoring-propose
  smix-cli
)
# SMIX_SHIP_DRYRUN=1 runs every publish leg without touching a registry:
# npm/napi/gradle go through their own dry-run, git-tag is skipped, and
# cargo is skipped here — 27 interdependent crates cannot be `cargo publish
# --dry-run`'d (a dependent's dry-run cannot find a sibling that is not on
# crates.io yet), so its validation is CI's `cargo test --workspace` + the
# version and DAG gates above, not a dry-run.
# Does the sparse index already carry this exact version? The index lays
# names out by length: 1/2 char names sit in /1/ and /2/, 3 char names in
# /3/<first>/, everything longer under <first two>/<next two>/.
index_has_version() {
  local name="$1" want="$2" path
  case ${#name} in
    1) path="1/$name" ;;
    2) path="2/$name" ;;
    3) path="3/${name:0:1}/$name" ;;
    *) path="${name:0:2}/${name:2:2}/$name" ;;
  esac
  curl -sf -A "smix-ship" "https://index.crates.io/$path" 2>/dev/null \
    | grep -qE "\"vers\":\"$want\""
}

[ "$SHIP_DRY" = 1 ] && export SMIX_SHIP_NAPI_DRYRUN=1

for c in "${CRATES[@]}"; do
  if [ "$SHIP_DRY" = 1 ]; then
    log "cargo publish -p $c — SKIPPED (dry-run; interdependent crates validated by CI)"
    continue
  fi
  # A ship that dies after crate 17 has to be re-runnable, and re-running
  # means most of the DAG is already on the index. Ask the index first:
  # packaging and verifying a crate only to be told the version exists
  # costs a minute each, thirty times over. A curl that fails answers
  # "not there" and falls through to the publish below, so a network
  # hiccup degrades to the slow path rather than skipping a real upload.
  if index_has_version "$c" "$VERSION"; then
    note "cargo publish -p $c — already $VERSION on crates.io, skipping"
    continue
  fi
  note "cargo publish -p $c"
  # v1.0.4+ pattern from prior ship cycles: crates.io rate-limits at
  # ~1-2 publishes per 90s window under aggressive sequential publish.
  # Retry-with-backoff on 429/already-in-progress until success.
  #
  # The verdict is read from the log file, not from the pipeline's status:
  # `set -o pipefail` at the top of this script hands back cargo's exit
  # code even when the grep matched, which made the "already exists"
  # tolerance dead code — 6.3.0 hit it, retried five times against a crate
  # that was already published, and aborted the run.
  attempt=0
  while :; do
    ( cd "$ROOT" && cargo publish -p "$c" ) 2>&1 | tee /tmp/pub-$c.log || true
    grep -qE "Published|already exists|already uploaded" /tmp/pub-$c.log && break
    attempt=$((attempt+1))
    if grep -qE "429|rate limit|too many requests" /tmp/pub-$c.log; then
      log "  rate-limited ($attempt), sleeping 90s"
      sleep 90
    elif [[ $attempt -gt 5 ]]; then
      fail "cargo publish $c — exhausted retries; check /tmp/pub-$c.log"
    else
      log "  attempt $attempt failed, retry after 30s"
      sleep 30
    fi
  done
  sleep 8
done

# --- publish napi smix-node (per-triple prebuilds + loader) -----------
#
# The TS SDK (`@goliapkg/smix`) declares an optionalDependency on
# `@goliapkg/smix-node`, so that package and its three per-triple `.node`
# addons must exist on npm BEFORE smix-rn is published — otherwise the
# published SDK resolves a dependency that is not there and `loadNodeDriver`
# throws at runtime for every consumer.
#
# The three addons are built by the `mac-prebuilds` and `napi-prebuild` CI
# jobs on native runners (darwin-arm64, darwin-x64, linux-x64-gnu). linux-x64-gnu cannot be
# cross-built on a mac ship host, so this step does not build — it collects
# the artifacts of the green CI run for THIS commit and publishes them. A
# missing or non-green run is a hard fail: no partial or stale publish.
#
# Set SMIX_SHIP_NAPI_DRYRUN=1 to run every publish here as `--dry-run`.
note "napi smix-node — collect prebuilds + publish"
NODE_DIR="$ROOT/crates/smix-node"
NAPI_DRY=""
[ "${SMIX_SHIP_NAPI_DRYRUN:-0}" = 1 ] && NAPI_DRY="--dry-run"

# Does the registry already carry this exact version? Nine publish legs
# run in sequence and any one of them can fail late; without this a rerun
# dies on the first package that already went out — the same defect the
# crates leg carried until 6.3.0 walked into it.
npm_has_version() {
  local pkg="$1" want="$2" esc
  esc="$(printf '%s' "$pkg" | sed 's|/|%2f|')"
  curl -sf -o /dev/null -A "smix-ship" "https://registry.npmjs.org/$esc/$want"
}

npm_publish_dir() {
  local dir="$1" pkg="$2"
  if [ -z "$NAPI_DRY" ] && npm_has_version "$pkg" "$VERSION"; then
    note "  npm publish $pkg@$VERSION — already published, skipping"
    return 0
  fi
  note "  npm publish $pkg@$VERSION${NAPI_DRY:+ (dry-run)}"
  ( cd "$dir" && bun publish --access public $NAPI_DRY ) || fail "npm publish $pkg"
}

# RUN_ID comes from the gate at the top of this script. It used to be
# fetched here, which is where it is consumed — 144 minutes in, after
# every gate and after crates.io had gone out. See that gate.

ART_DIR="$(mktemp -d)"
gh run download "$RUN_ID" --repo goliajp/smix --dir "$ART_DIR" \
  --pattern 'smix-node-*' || fail "gh run download of napi prebuilds failed"

# The platform-agnostic loader (index.js / index.d.ts) comes from the same
# CI run as the three addons (`smix-node-loader`, uploaded by ts-sdk), so
# the loader and what it loads are one build of one commit. It used to be
# regenerated here by a release build of smix-node — 482 s cold — and
# diffed against itself.
for f in index.js index.d.ts; do
  src="$(find "$ART_DIR" -path '*smix-node-loader*' -name "$f" | head -1)"
  [ -s "$src" ] || fail "the napi loader $f is not in CI run $RUN_ID's smix-node-loader artifact"
  cp "$src" "$NODE_DIR/$f" || fail "stage the napi loader $f"
done
( cd "$NODE_DIR" && bunx napi create-npm-dirs ) || fail "napi create-npm-dirs"

# Place each downloaded .node into its per-triple subpackage. The platform
# short-name is in the file name (smix-node.<platform>.node).
found=0
while IFS= read -r nodefile; do
  base="$(basename "$nodefile")"                       # smix-node.darwin-arm64.node
  plat="${base#smix-node.}"; plat="${plat%.node}"      # darwin-arm64
  [ -d "$NODE_DIR/npm/$plat" ] || fail "no subpackage dir for platform $plat"
  cp "$nodefile" "$NODE_DIR/npm/$plat/" || fail "stage $base"
  found=$((found + 1))
done < <(find "$ART_DIR" -name '*.node')
[ "$found" = 3 ] || fail "expected 3 prebuilt .node addons, collected $found"

# Publish the three per-triple subpackages, then the main loader package.
for plat in darwin-arm64 darwin-x64 linux-x64-gnu; do
  npm_publish_dir "$NODE_DIR/npm/$plat" "@goliapkg/smix-node-$plat"
done
npm_publish_dir "$NODE_DIR" "@goliapkg/smix-node"

# --- publish the CLI as prebuilt binaries -----------------------------

# The same shape as the napi addon above, for the same reason: someone
# whose app is Swift or Kotlin should not need a Rust toolchain to get
# smix. The per-triple binaries come from the `mac-prebuilds` and
# `cli-prebuild` CI jobs on native runners, so this collects that run's artifacts rather than
# cross-compiling here.
CLI_DIR="$ROOT/npm/smix-cli"
CLI_ART="$(mktemp -d)"
log "npm smix-cli — collect prebuilds + publish"
gh run download "$RUN_ID" --repo goliajp/smix --dir "$CLI_ART" \
  --pattern 'smix-cli-*' || fail "gh run download of the CLI prebuilds failed"

declare -a CLI_TRIPLES=(aarch64-apple-darwin darwin-arm64 x86_64-apple-darwin darwin-x64 \
                        x86_64-unknown-linux-gnu linux-x64-gnu)
i=0
while [ "$i" -lt "${#CLI_TRIPLES[@]}" ]; do
  triple="${CLI_TRIPLES[$i]}"
  plat="${CLI_TRIPLES[$((i + 1))]}"
  for exe in smix smix-mcp; do
    src="$CLI_ART/smix-cli-$triple/$exe"
    [ -f "$src" ] || fail "missing $exe for $triple in the CI artifacts"
    cp "$src" "$CLI_DIR/npm/$plat/$exe" || fail "stage $exe for $plat"
    chmod +x "$CLI_DIR/npm/$plat/$exe"
  done
  i=$((i + 2))
done

( cd "$CLI_DIR" && bun x tsc ) || fail "smix-cli launcher build"

for plat in darwin-arm64 darwin-x64 linux-x64-gnu; do
  npm_publish_dir "$CLI_DIR/npm/$plat" "@goliapkg/smix-cli-$plat"
done
npm_publish_dir "$CLI_DIR" "@goliapkg/smix-cli"

# --- publish npm ------------------------------------------------------

# v0.1.0 SDK ship cycle finding: `npm publish` crashes on nvm 26.5.0
# node ("Cannot find module npm.js"), `bun publish` works. Prefer bun.
( cd "$ROOT/npm/smix-rn" && bun run build ) || fail "smix-rn build"
npm_publish_dir "$ROOT/npm/smix-rn" "@goliapkg/smix"

else
  note "crates.io and npm — SKIPPED (channels: maven)"
fi # SHIP_CHANNELS = all

# --- publish Maven Central -------------------------------------------

# In dry-run, publish to the local Maven repo (validates POM + signing +
# artifact assembly) instead of Maven Central.
# Both artifacts. `smix-probe` is the line the guides tell a consumer to
# write, and a coordinate that resolves to nothing is worse than no line:
# they would add it, see no change, and conclude the feature does not work.
# An ARRAY, not a string. Quoted as one word, gradle reads two tasks as a
# single task name and answers "cannot locate tasks that match
# ':sdk:publish :probe:publish'" — the whole publish leg fails, an hour in,
# on a shell quoting mistake rather than on anything about the release.
GRADLE_PUB_TASKS=(":sdk:publish" ":probe:publish")
[ "$SHIP_DRY" = 1 ] && GRADLE_PUB_TASKS=(":sdk:publishToMavenLocal" ":probe:publishToMavenLocal")
# Names both artifacts. Publishing two and logging one is the shape §14
# is about: the record has to say what happened, not half of it.
note "gradle ${GRADLE_PUB_TASKS[*]} — jp.golia.smix:{smix-sdk,smix-probe}:$VERSION"
# `|| fail` is not enough here. 6.3.0 found gpg exiting 0 while printing
# nothing at all — its database was held by a lock whose owner had died,
# so the export was empty and that empty string went to gradle as the
# signing key. Gradle then failed with "no configured signatory" a screen
# later, naming neither gpg nor the lock. An empty key is a failure even
# when the command that produced it says it succeeded.
# A lock this ship's own gpg left behind stops the NEXT ship, every time:
# 9.0.0 was held by pid 26149 from the 8.0.1 release the night before.
# Reporting it was not enough — the remedy is mechanical, so it is done
# here, but ONLY when the holder is provably gone. A live holder is
# somebody else's gpg and is left alone; the export below then fails as
# it always did.
#
# The two files are hardlinks of the same inode, so both names go or
# neither does. This says what it removed rather than doing it quietly:
# a lock disappearing without a word is indistinguishable from there
# never having been one.
GPG_LOCK="$HOME/.gnupg/public-keys.d/pubring.db.lock"
if [ -f "$GPG_LOCK" ]; then
  LOCK_PID="$(awk 'NR==1{print $1}' "$GPG_LOCK" 2>/dev/null)"
  if [ -n "$LOCK_PID" ] && ! ps -p "$LOCK_PID" >/dev/null 2>&1; then
    note "gpg keybox lock held by pid $LOCK_PID, which is gone — removing it and its hardlink"
    rm -f "$GPG_LOCK" "$HOME"/.gnupg/public-keys.d/.#lk*
    gpgconf --kill keyboxd >/dev/null 2>&1 || true
  else
    note "gpg keybox lock held by pid ${LOCK_PID:-?}, which is alive — leaving it"
  fi
fi

GPG_KEY="$(gpg --export-secret-keys --armor FBD802632CFAD78B 2>/dev/null)" \
  || fail "gpg export failed for signing key FBD802632CFAD78B"
[ -n "$GPG_KEY" ] \
  || fail "gpg exported an empty key for FBD802632CFAD78B — a dead process still holds the keybox lock. There are TWO files and they are hardlinks of each other: ~/.gnupg/public-keys.d/pubring.db.lock and the .#lk* beside it. Removing one leaves the other, and gpg goes on naming the dead pid. Check the pid inside the lock is gone (\`cat\` it, then \`ps -p\`), remove BOTH, and \`gpgconf --kill keyboxd\`."
( cd "$ROOT/android-runner" && \
  ORG_GRADLE_PROJECT_signingInMemoryKey="$GPG_KEY" \
  ORG_GRADLE_PROJECT_signingInMemoryKeyId=2CFAD78B \
  ORG_GRADLE_PROJECT_signingInMemoryKeyPassword="" \
  ./gradlew "${GRADLE_PUB_TASKS[@]}" --console=plain ) \
  || fail "gradle publish (${GRADLE_PUB_TASKS[*]})"

# --- tag Swift Package + push ----------------------------------------

if [ "$SHIP_DRY" = 1 ]; then
  note "tag swift-v$VERSION — SKIPPED (dry-run)"
elif [ "$SHIP_CHANNELS" != all ]; then
  note "tag swift-v$VERSION — SKIPPED (channels: $SHIP_CHANNELS)"
else
  note "tag swift-v$VERSION + push"
  ( cd "$ROOT" && git tag -a "swift-v$VERSION" -m "Swift Package v$VERSION" && git push origin "swift-v$VERSION" ) \
    || fail "git tag + push"
fi

if [ "$SHIP_DRY" = 1 ]; then
  log "SHIP DRY-RUN COMPLETE — all gates green, every publish leg dry-run (cargo skipped, validated by CI)"
else
  # Ask the registries rather than assert on their behalf.
  #
  # This line used to read "live on crates.io + npm + Maven Central +
  # Swift Package", printed from control flow having asked none of
  # them. It was not merely unverified: Maven Central took three hours
  # to publish 6.5.0, so the sentence was false at the moment it was
  # printed, and every release since has been checked by hand instead.
  #
  # Maven is allowed to be late and never allowed to be claimed — the
  # verifier reports it as still to come and says so in the summary.
  log "verify what the registries took"
  if bash "$ROOT/scripts/release/verify-published.sh" "$VERSION" \
       2>&1 | tee /tmp/smix-ship-verify.log; then
    note "published — see the line above for what was confirmed"
  else
    fail "published, but a channel does not have v$VERSION — see /tmp/smix-ship-verify.log. \
The publish legs ran; this is about what the registries actually serve."
  fi

  # The machine that shipped it runs it. This was a paragraph in the
  # release list, and sixteen days after 10.0.0 this machine had smix
  # 9.0.0, no smix-mcp, and four different plugin versions across six
  # Claude profiles. After the registries have answered, because it
  # installs from them.
  if [ "$SHIP_CHANNELS" != all ]; then
    note "SHIP COMPLETE — $SHIP_CHANNELS published; the CLI is not on a registry, so put \
the workspace build on this machine and mini (cargo build --release -p smix-cli -p smix-mcp)"
    exit 0
  fi
  log "install v$VERSION on this machine"
  # The plugin marketplace reads the default branch, not this tag: until
  # the release is merged into develop and pushed, every profile finds
  # nothing to update and the judgement below is red for that reason only.
  git -C "$ROOT" fetch -q origin develop || true
  on_develop="$(git -C "$ROOT" show origin/develop:plugin/.claude-plugin/plugin.json 2>/dev/null \
    | python3 -c 'import json,sys; print(json.load(sys.stdin)["version"])' 2>/dev/null || true)"
  if [ "$on_develop" != "$VERSION" ]; then
    fail "v$VERSION is published and nothing about that is in doubt; the plugin marketplace reads \
develop, which carries ${on_develop:-no readable plugin version}. Merge this release into develop and push, \
then: bash scripts/release/install-on-this-machine.sh $VERSION"
  fi
  if bash "$ROOT/scripts/release/install-on-this-machine.sh" "$VERSION" \
       2>&1 | tee /tmp/smix-ship-this-machine.log; then
    note "SHIP COMPLETE — published, and this machine runs v$VERSION"
  else
    fail "v$VERSION is published and nothing about that is in doubt; THIS MACHINE is not running it — \
see /tmp/smix-ship-this-machine.log, then: bash scripts/release/install-on-this-machine.sh $VERSION"
  fi
fi
