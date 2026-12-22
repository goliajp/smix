#!/usr/bin/env bash
# Check that the two generated guide pages are what the code says today:
# docs/ai-guide/cli-reference.md and docs/ai-guide/capability-matrix.md.
#
#   the-reference-is-what-the-code-says.sh           regenerate and compare
#   the-reference-is-what-the-code-says.sh --write   regenerate and replace
#
# The generator is a unit test of smix-cli that writes the pages into
# SMIX_REFERENCE_TO, so nothing of it ships in the binary. REFERENCE_CARGO
# and REFERENCE_DOCS exist for the self-test only.
set -uo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
docs="${REFERENCE_DOCS:-$root/docs/ai-guide}"
cargo="${REFERENCE_CARGO:-cargo}"
pages="cli-reference.md capability-matrix.md"

mode="${1:---check}"
case "$mode" in
  --check | --write) ;;
  *) echo "the-reference-is-what-the-code-says: unknown argument $mode"; exit 2 ;;
esac

made="$(mktemp -d)" || exit 1
trap 'rm -rf "${made:?}"' EXIT

cd "$root" || exit 1
if ! SMIX_REFERENCE_TO="$made" "$cargo" test -p smix-cli --bin smix reference:: >"$made/log" 2>&1; then
  tail -40 "$made/log"
  echo "the-reference-is-what-the-code-says: FAIL — the generator did not run through"
  exit 1
fi

red=0
for page in $pages; do
  # a filter that matches no test exits 0 and writes nothing
  if [ ! -s "$made/$page" ]; then
    echo "the-reference-is-what-the-code-says: FAIL — the generator wrote no $page"
    red=1
  elif [ "$mode" = --write ]; then
    cp "$made/$page" "$docs/$page" || red=1
  elif ! diff -u "$docs/$page" "$made/$page" >"$made/diff" 2>&1; then
    sed -n 1,40p "$made/diff"
    echo "the-reference-is-what-the-code-says: FAIL — $page is not what the code says; run $0 --write"
    red=1
  fi
done
[ "$red" -eq 0 ] || exit 1
echo "the-reference-is-what-the-code-says: ok — 2 pages, $(cat "$made"/*.md | wc -l | tr -d ' ') lines"
