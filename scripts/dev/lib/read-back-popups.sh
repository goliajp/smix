# shellcheck shell=bash
# POPUP and BUTTON belong to the script that sources read-back-checks.sh
# shellcheck disable=SC2034
# Sourced by read-back-checks.sh: the system's popups, as the runner lists them.

# popup_listed <how the wanted button's label may start, lower case, `|` between>:
# the first popup the runner lists, its id in POPUP and the id of its
# first button whose label starts that way in BUTTON
popup_listed() {
  local found
  with_deadline 30 "$SMIX" system-popups --json --device "$DEV" --runner-port "$PORT" \
    >"$WORK/popups.json" 2>"$WORK/popups.err" </dev/null || return 1
  found="$(python3 -c '
import json, sys
popups = json.load(open(sys.argv[1]))["popups"]
if not popups:
    sys.exit(1)
p = popups[0]
words = sys.argv[2].split("|")
hit = [b for w in words for b in p.get("buttons") or [] if (b.get("label") or "").strip().lower().startswith(w)]
print("%s\t%s\t%s" % (p["id"], hit[0]["id"] if hit else "", json.dumps(p, ensure_ascii=False)[:400]))' \
    "$WORK/popups.json" "$1" 2>/dev/null)" || { SAW="no popup listed"; return 1; }
  POPUP="$(printf '%s' "$found" | cut -f1)"
  BUTTON="$(printf '%s' "$found" | cut -f2)"
  SAW="$(printf '%s' "$found" | cut -f3)"
  [ -n "$BUTTON" ]
}
