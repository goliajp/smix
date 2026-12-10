# shellcheck shell=bash
# POPUP and BUTTON belong to the script that sources read-back-checks.sh
# shellcheck disable=SC2034
# Sourced by read-back-checks.sh: the system's popups, as the runner lists them.

# popup_listed <how the wanted button's label may start, lower case, `|` between>:
# the first popup the runner lists, its id in POPUP and the id of its
# first button whose label starts that way in BUTTON. SAW is what this
# call read and nothing an earlier one left: the popup, or that none is
# listed with the whole answer, or the command's status with what it
# printed when it failed.
popup_listed() {
  local found rc
  POPUP="" BUTTON=""
  with_deadline 30 "$SMIX" system-popups --json --device "$DEV" --runner-port "$PORT" \
    >"$WORK/popups.json" 2>"$WORK/popups.err" </dev/null
  rc=$?
  if [ "$rc" != 0 ]; then
    SAW="system-popups exited $rc :: stdout: $(head -c 400 "$WORK/popups.json" | tr '\n' ' ') stderr: $(tail -c 600 "$WORK/popups.err" | tr '\n' ' ')"
    return 1
  fi
  found="$(python3 -c '
import json, sys
text = open(sys.argv[1]).read()
try:
    popups = json.loads(text)["popups"]
except (ValueError, KeyError, TypeError):
    print("\t\tsystem-popups exited 0 and its answer has no list of popups :: %s" % " ".join(text.split())[:400])
    sys.exit(0)
if not popups:
    print("\t\tsystem-popups lists no popup :: %s" % " ".join(text.split())[:400])
    sys.exit(0)
p = popups[0]
words = sys.argv[2].split("|")
hit = [b for w in words for b in p.get("buttons") or [] if (b.get("label") or "").strip().lower().startswith(w)]
print("%s\t%s\t%s" % (p.get("id") or "", hit[0].get("id") or "" if hit else "", json.dumps(p, ensure_ascii=False)[:400]))' \
    "$WORK/popups.json" "$1")"
  POPUP="$(printf '%s' "$found" | cut -f1)"
  BUTTON="$(printf '%s' "$found" | cut -f2)"
  SAW="$(printf '%s' "$found" | cut -f3)"
  [ -n "$BUTTON" ]
}
