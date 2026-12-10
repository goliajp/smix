# shellcheck shell=bash
# Sourced by read-back-checks.sh: what a check that did not pass leaves
# behind, for whoever reads the run afterwards.
#
# A line of the run carries the last two lines of a command's stderr cut
# at 300 characters, and the directory the answers sit in is removed at
# the end. With SMIX_E2E_EVIDENCE naming a directory, every FAIL, SKIP and
# RECORD line leaves `<directory>/<TAG>/` with
#
#   what.txt        the check, the command asked last and its status
#   <TAG>.json .err .took (.out)   the whole stdout and stderr of the
#                   check's own command, and of the command asked last
#   read-*          the tree and the popup list the script last read
#   screen.png      the device at that moment, by `smix sim screenshot`
#   tree.json       the tree at that moment, by `smix tree --json`, when
#                   a runner answers on the port (asked of a device with
#                   no runner, `smix tree` would be a command of its own)
#
# and a FAIL line ends on ` :: evidence <directory>/<TAG>`. A tag printed
# twice gets `<TAG>.2`. At the end of the run every command's answer is
# under `<directory>/answers/`. Unset, nothing is kept, the device is
# asked nothing more and no line changes.
#
# Needs $SMIX, $WORK, `with_deadline`, and the script's DEV and PORT.

EVIDENCE="${SMIX_E2E_EVIDENCE:-}"
LAST_ASKED=""
if [ -n "$EVIDENCE" ]; then
  if ! mkdir -p "$EVIDENCE/answers"; then
    printf 'CANNOT JUDGE: SMIX_E2E_EVIDENCE names %s, which cannot be made a directory\n' "$EVIDENCE" >&2
    exit 2
  fi
  EVIDENCE="$(cd "$EVIDENCE" && pwd)"
fi

# keep <tag> [the tag of the answer judged]: prints ` :: evidence <dir>`.
# Reads the device and writes files; RC and SAW stay as they were.
keep() {
  [ -n "$EVIDENCE" ] || return 0
  local dir="$EVIDENCE/$1" n=1 t f shot=- tree="no runner answers on port ${PORT:-none}"
  while [ -e "$dir" ]; do
    n=$((n + 1))
    dir="$EVIDENCE/$1.$n"
  done
  mkdir "$dir" || return 0
  for t in "$1" "${2:-}" "$LAST_ASKED"; do
    [ -n "$t" ] || continue
    for f in "$WORK/$t".*; do
      [ ! -f "$f" ] || cp "$f" "$dir/"
    done
  done
  for f in tree.json tree.err popups.json popups.err; do
    [ ! -f "$WORK/$f" ] || cp "$WORK/$f" "$dir/read-$f"
  done
  if [ -n "${DEV:-}" ] && [ -n "${PORT:-}" ]; then
    with_deadline 60 "$SMIX" sim screenshot --device "$DEV" --runner-port "$PORT" "$dir/screen.png" >"$dir/screen.out" 2>"$dir/screen.err" </dev/null
    shot=$?
    if curl -s -m 3 -o /dev/null "http://127.0.0.1:$PORT/health"; then
      with_deadline 90 "$SMIX" tree --json --device "$DEV" --runner-port "$PORT" >"$dir/tree.json" 2>"$dir/tree.err" </dev/null
      tree="smix tree exit $?"
    fi
  fi
  printf 'check %s\ncommand asked last: %s, exit %s\ndevice %s, runner port %s\nsmix sim screenshot exit %s\ntree: %s\n' \
    "$1" "${LAST_ASKED:-none}" "$RC" "${DEV:-none}" "${PORT:-none}" "$shot" "$tree" >"$dir/what.txt"
  printf ' :: evidence %s' "$dir"
}

# keep_answers: every answer of the run, before the directory they sit in goes
keep_answers() {
  [ -z "$EVIDENCE" ] || cp -R "$WORK/." "$EVIDENCE/answers/"
}
