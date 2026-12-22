#!/usr/bin/env bash
# The reference-pages gate goes red on each way the pages and the code can
# part, and on a generator that wrote nothing. A stand-in for cargo writes
# the pages, so nothing is built here.
set -uo pipefail

gate="$(cd "$(dirname "$0")" && pwd)/the-reference-is-what-the-code-says.sh"
work="$(mktemp -d)" || exit 1
trap 'rm -rf "${work:?}"' EXIT
pass=0
fail=0

cat >"$work/cargo" <<'S'
#!/bin/sh
[ "$STAND_IN" = broken ] && { echo "error[E0000]: the stand-in does not compile"; exit 101; }
[ "$STAND_IN" = no-test ] && { echo "running 0 tests"; exit 0; }
printf '# Commands\n### `smix tap`\n' >"$SMIX_REFERENCE_TO/cli-reference.md"
[ "$STAND_IN" = one-page ] || printf '# Matrix\n| launch | works |\n' >"$SMIX_REFERENCE_TO/capability-matrix.md"
S
chmod 755 "$work/cargo"

# case <name> <stand-in> <wanted exit> <wanted words> [argument]
case_of() {
  local said got
  said="$(STAND_IN="$2" REFERENCE_CARGO="$work/cargo" REFERENCE_DOCS="$work/docs" bash "$gate" ${5:+"$5"} 2>&1)"
  got=$?
  if [ "$got" -eq "$3" ] && [[ "$said" == *"$4"* ]]; then
    pass=$((pass + 1))
  else
    fail=$((fail + 1))
    printf 'FAIL %s: exit %s, wanted %s and "%s"\n%s\n' "$1" "$got" "$3" "$4" "$said"
  fi
}
pages_as_written() {
  mkdir -p "$work/docs"
  printf '# Commands\n### `smix tap`\n' >"$work/docs/cli-reference.md"
  printf '# Matrix\n| launch | works |\n' >"$work/docs/capability-matrix.md"
}

pages_as_written
case_of "pages as the code says" "" 0 "ok — 2 pages, 4 lines"
case_of "an unknown argument" "" 2 "unknown argument --fix" --fix
case_of "a generator that does not compile" broken 1 "does not compile"
case_of "a filter that matches no test" no-test 1 "wrote no cli-reference.md"
case_of "one page of two" one-page 1 "wrote no capability-matrix.md"
printf '# Commands\n' >"$work/docs/cli-reference.md"
case_of "a section taken out of the page" "" 1 '+### `smix tap`'
pages_as_written
printf '# Matrix\n| launch | refused |\n' >"$work/docs/capability-matrix.md"
case_of "a cell edited by hand" "" 1 "capability-matrix.md is not what the code says"
rm -f "${work:?}/docs/cli-reference.md"
case_of "a page that is not there" "" 1 "cli-reference.md is not what the code says"
case_of "--write puts both back" "" 0 "ok — 2 pages" --write
case_of "and they then compare equal" "" 0 "ok — 2 pages, 4 lines"

[ "$fail" -eq 0 ] && [ "$pass" -eq 10 ] || { echo "the-reference-is-what-the-code-says.test: $pass passed, $fail failed, 10 wanted"; exit 1; }
echo "the-reference-is-what-the-code-says.test: 10 cases pass"
