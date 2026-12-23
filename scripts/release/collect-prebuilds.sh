#!/usr/bin/env bash
# Everything prebuilt that a release publishes, for one commit, in one place:
#
#   <dest>/ci/<artifact>/   Linux binaries and the napi loader, from the CI run
#   <dest>/mac/<artifact>/  macOS binaries, from this commit's macOS proof
#
#   collect-prebuilds.sh <run id> <dest>           fetch, then verify
#   collect-prebuilds.sh --verify <dest>           verify what is there
#
# Nothing is published and nothing outside <dest> is written.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
CI_ARTIFACTS=(smix-node-x86_64-unknown-linux-gnu smix-node-loader smix-cli-x86_64-unknown-linux-gnu)
CI_FILES=(
  smix-node-x86_64-unknown-linux-gnu/smix-node.linux-x64-gnu.node
  smix-node-loader/index.js smix-node-loader/index.d.ts
  smix-cli-x86_64-unknown-linux-gnu/smix smix-cli-x86_64-unknown-linux-gnu/smix-mcp
)
die() { echo "collect-prebuilds: $*" >&2; exit 1; }

[ $# = 2 ] || die "usage: collect-prebuilds.sh <run id>|--verify <dest>"
dest="$2"
if [ "$1" != --verify ]; then
  rm -rf "${dest:?}/ci" "${dest:?}/mac"
  mkdir -p "$dest/ci"
  # each by its name: a run started by hand may hold macOS files too, and
  # those are not the ones the proof is about
  for name in "${CI_ARTIFACTS[@]}"; do
    gh run download "$1" --repo goliajp/smix --name "$name" --dir "$dest/ci/$name" \
      || die "run $1 gives no artifact $name"
  done
  cp -R "$(python3 "$ROOT/scripts/release/mac-side.py" where)/artifacts" "$dest/mac" \
    || die "no macOS artifacts for this commit"
  (cd "$dest/ci" && shasum -a 256 "${CI_FILES[@]}") >"$dest/ci.sha256" \
    || die "run $1 did not give every file"
fi
for f in "${CI_FILES[@]}"; do
  [ -s "$dest/ci/$f" ] || die "$f is not in the CI artifacts"
done
(cd "$dest/ci" && shasum -a 256 --quiet -c ../ci.sha256) \
  || die "a file from CI is not as it was fetched"
python3 "$ROOT/scripts/release/mac-side.py" check --artifacts "$dest/mac"
echo "collect-prebuilds: ${#CI_FILES[@]} files from CI, $(find "$dest/mac" -type f | wc -l | tr -d ' ') from the macOS proof"
