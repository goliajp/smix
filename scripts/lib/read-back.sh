# shellcheck shell=bash
# A change a script goes on to rely on has to have been read back.
#
# A command that changes a setting exits 0 once the change was sent: that
# the device then read as asked is `verified` in its `--json` answer, and
# a script that took exit 0 for it went on with a setting that had not
# taken.
#
# Source this after e2e-binary.sh; do not run it.
#
#   read_back <out> <smix arguments...>
#
# runs `"$SMIX" <arguments> --json` with stdout in <out> and stderr in
# <out>.err. Its status is the command's own when that is not 0, and 3
# when the command exited 0 and its answer does not say `verified: true`;
# <out> then holds the answer with the reason in `why`.
read_back() {
  local out="$1"
  shift
  "$SMIX" "$@" --json >"$out" 2>"$out.err" || return $?
  python3 -c 'import json, sys; sys.exit(0 if json.load(open(sys.argv[1])).get("verified") is True else 3)' "$out"
}
