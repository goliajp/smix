#!/bin/bash
# The runner cargo gives each test binary to in the CI job that tests the
# workspace: it runs the integration tests of smix-cli on twelve threads
# and every other binary as it is.
#
# Those tests mostly wait, for bounds of the product to run out and for
# processes to end, so a thread for each core leaves the cores idle. A
# second cargo call for them alone would resolve other features than the
# workspace's and compile the crates again.
#
# With any runner set, rustdoc runs the merged doctests of a crate in one
# process: a doctest that exits would end the rest of them unseen.
set -eu
if [ "${CARGO_PKG_NAME:-}" = smix-cli ]; then
  case "${1##*/}" in
    it-*) export RUST_TEST_THREADS=12 ;;
  esac
fi
exec "$@"
