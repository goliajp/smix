# shellcheck shell=bash
# shellcheck disable=SC2034,SC2153  # DEV, PORT, POPUP, BUTTON and APPEARANCE_WAS are the sourcing script's
# Sourced by the script that holds what a command says about its change
# against the device: how one check is run, judged and printed.
#
# Every check prints one line on stdout, `C11 <TAG> <VERDICT> <text>`:
#
#   PASS / FAIL   an assertion, counted
#   RECORD        a reading nobody decided the right answer to yet
#   SKIP          a check this device cannot be asked
#
# A failed check does not end the run: the next command is still asked,
# and the script's last line counts the failures.
#
# Needs $SMIX, $WORK (with an empty $WORK/verbs) and `with_deadline` (scripts/lib/deadline.sh).

PASSES=0 FAILS=0 SKIPS=0 RC=0 SAW=""

line() { printf 'C11 %s %s %s\n' "$1" "$2" "$(printf '%s' "$3" | tr '\n' ' ')"; }
pass() { PASSES=$((PASSES + 1)); line "$1" PASS "$2"; }
# a line that is not a PASS leaves what it was judged from (read-back-evidence.sh);
# flunk takes the tag of the answer judged as a third argument when it is not its own
flunk() { FAILS=$((FAILS + 1)); line "$1" FAIL "$2$(keep "$1" "${3:-}")"; }
note() { line "$1" RECORD "$2"; keep "$1" >/dev/null; }
left_out() { SKIPS=$((SKIPS + 1)); line "$1" SKIP "$2"; keep "$1" >/dev/null; }
# shellcheck source=read-back-evidence.sh
source "$(dirname "${BASH_SOURCE[0]}")/read-back-evidence.sh"
# shellcheck source=read-back-popups.sh
source "$(dirname "${BASH_SOURCE[0]}")/read-back-popups.sh"
# shellcheck source=read-back-rewrites.sh
source "$(dirname "${BASH_SOURCE[0]}")/read-back-rewrites.sh"

# timed <file> <seconds> <command…>: run it with a deadline, its status
# kept (142 when the deadline passed), the seconds it took in <file>
timed() {
  python3 -c '
import subprocess, sys, time
t = time.monotonic()
try:
    rc = subprocess.call(sys.argv[3:], stdin=subprocess.DEVNULL, timeout=float(sys.argv[2]))
except subprocess.TimeoutExpired:
    rc = 142
open(sys.argv[1], "w").write("%.3f" % (time.monotonic() - t))
sys.exit(rc if rc >= 0 else 128 - rc)' "$@"
}

# ask <tag> <seconds> <smix arguments…>: the command with `--json`. Its
# status is in RC, its answer in $WORK/<tag>.json, stderr in .err, the
# seconds it took in .took; the command it says it was goes on the list
# of commands this run asked.
ask() {
  local tag="$1" secs="$2" argv=() put=0 a
  shift 2
  for a in "$@"; do
    if [ "$a" = "--" ] && [ "$put" = 0 ]; then argv+=(--json); put=1; fi
    argv+=("$a")
  done
  [ "$put" = 1 ] || argv+=(--json)
  timed "$WORK/$tag.took" "$secs" "$SMIX" "${argv[@]}" >"$WORK/$tag.json" 2>"$WORK/$tag.err"
  RC=$? LAST_ASKED="$tag"
  python3 -c '
import json, sys
try:
    verb =json.load(open(sys.argv[1])).get("verb")
except ValueError:
    verb = None
if verb:
    open(sys.argv[2], "a").write(verb + "\n")' "$WORK/$tag.json" "$WORK/verbs"
}

# tell <tag> <seconds> <smix arguments…>: the command without `--json`. Its
# status is in RC, its text in $WORK/<tag>.out, stderr in .err.
tell() {
  local tag="$1" secs="$2"
  shift 2
  timed "$WORK/$tag.took" "$secs" "$SMIX" "$@" >"$WORK/$tag.out" 2>"$WORK/$tag.err"
  RC=$? LAST_ASKED="$tag"
}
# whole <tag> <json|out|err>: all the command printed there, for a line
whole() { tr '\n' ' ' <"$WORK/$1.$2"; }

# said <tag>: the answer's result fields it has, on one line, or what was printed instead
said() {
  python3 -c '
import json, sys
try:
    text = open(sys.argv[1]).read(); r = json.loads(text)
    print(json.dumps({k: r[k] for k in ("ok", "verified", "readOutcome", "readOnce", "cause", "read", "why", "before", "after") if k in r}, ensure_ascii=False)[:700])
except ValueError:
    print("stdout is not one JSON object: %r" % text[:200])' "$WORK/$1.json"
  [ ! -s "$WORK/$1.err" ] || printf ' stderr: %s' "$(tail -2 "$WORK/$1.err" | cut -c1-300)"
}

# is <tag> <python expression over r> [a]: whether the answer holds it;
# an answer that is not JSON, or lacks the field, does not
is() {
  python3 -c '
import json, sys
a = sys.argv[3]
try:
    r = json.load(open(sys.argv[1]))
    sys.exit(0 if eval(sys.argv[2]) else 1)
except Exception:
    sys.exit(1)' "$WORK/$1.json" "$2" "${3:-}"
}

# field <tag> <python expression over r>: its value, or nothing
field() {
  python3 -c '
import json, sys
try:
    r = json.load(open(sys.argv[1]))
    v = eval(sys.argv[2])
    print("" if v is None else v)
except Exception:
    pass' "$WORK/$1.json" "$2"
}

# verified <tag> <what was asked>: exit 0, ok, read back as asked, no reason given
verified() {
  if [ "$RC" = 0 ] && is "$1" 'r["ok"] is True and r["verified"] is True and r["why"] is None'; then
    pass "$1" "$2: exit 0, ok, verified in $(cat "$WORK/$1.took") s :: $(said "$1")"
  else
    flunk "$1" "$2: exit $RC, and the answer is not ok and verified :: $(said "$1")"
  fi
}

# unverified <tag> <what was asked> <the command's name in the table>:
# exit 0, ok, not verified because nothing was read, and `why` is the
# table's sentence word for word
unverified() {
  local want
  want="$(why_of "$3")"
  if [ -z "$want" ]; then
    flunk "$1" "$2: the table of commands has no reason for \`$3\`"
  elif [ "$RC" = 0 ] && is "$1" 'r["ok"] is True and r["verified"] is False and r["readOutcome"] == "unread" and r["why"] == a' "$want"; then
    pass "$1" "$2: exit 0, ok, not verified, unread, why is the table's sentence :: $(said "$1")"
  else
    flunk "$1" "$2: exit $RC, expected ok, verified false, readOutcome unread and why \"$want\" :: $(said "$1")"
  fi
}

# holds <tag> <answer's tag> <what> <python expression over r> [a]
holds() {
  if is "$2" "$4" "${5:-}"; then
    pass "$1" "$3 :: $(said "$2")"
  else
    flunk "$1" "$3 does not hold :: $(said "$2")" "$2"
  fi
}

# until_ok <seconds> <command…>: again and again until it succeeds
until_ok() {
  local end=$((SECONDS + $1))
  shift
  while ! "$@"; do
    [ "$SECONDS" -lt "$end" ] || return 1
    sleep 0.5
  done
}

# witness <tag> <kind> <what> <seconds> <predicate…>: a reading the script
# makes itself, polled until it holds; the predicate leaves what it read
# in SAW. <kind> says how far the reading is from the product's own:
#   independent   another observer (the app's own label, another tool)
#   same-runner   another route or another read through the same runner
#   same-source   the store the product reads, asked by the script
witness() {
  local tag="$1" kind="$2" what="$3" secs="$4"
  shift 4
  SAW=""
  if until_ok "$secs" "$@"; then
    pass "$tag" "[$kind] $what :: $SAW"
  else
    flunk "$tag" "[$kind] $what: not within $secs s :: $SAW"
  fi
}

# ---- the table of commands, read from the source this tree builds ------

# table_read <changes.rs>: one line a command into $WORK/table.tsv,
# `kind<TAB>command<TAB>why`
table_read() {
  python3 -c '
import re, sys
src = open(sys.argv[1]).read()
body = src[src.index("changes! {"):]
row = re.compile(r"(\w+)\s*=\s*(Read|ReadAt|ReadAtOneOf|Unread|ReadInPart)\(\s*\"([^\"]*)\"\s*(?:,\s*(?:\"([^\"]*)\"|smix_input::unread::(\w+)|ReadFrom::\w+|&\[[^]]*\])\s*)?\)\s*;")
# a reason the table takes from smix-input is read where it is written
named = dict(re.findall(r"pub const (\w+): &str =\s*\"([^\"]*)\";", open(sys.argv[3]).read()))
out = open(sys.argv[2], "w")
for _, kind, verb, why, const in row.findall(body):
    out.write("%s\t%s\t%s\n" % (kind, verb, named[const] if const else why))' "$1" "$WORK/table.tsv" "$(dirname "$1")/../../../smix-input/src/unread.rs"
}
why_of() { awk -F'\t' -v v="$1" '$2 == v { print $3 }' "$WORK/table.tsv"; }

# table_not_asked: the commands of the table this run never asked
table_not_asked() {
  python3 -c '
import sys
table = [l.split("\t")[1] for l in open(sys.argv[1]) if l.strip()]
asked = set(open(sys.argv[2]).read().split("\n"))
left = [v for v in table if v not in asked]
print("%d of %d: %s" % (len(left), len(table), ", ".join(left)))' "$WORK/table.tsv" "$WORK/verbs"
}

# ---- the screen, read through a runner ---------------------------------

# look <device> <port> [--keyboard]: the tree into $WORK/tree.json
look() {
  local dev="$1" port="$2"
  shift 2
  with_deadline 90 "$SMIX" tree --json "$@" --device "$dev" --runner-port "$port" \
    >"$WORK/tree.json" 2>"$WORK/tree.err" </dev/null
}

# node <id> <said|raw|box>: the first element carrying the id in the tree
# last read. said: its words; raw: the fields a field's value is read
# from; box: `x y w h`. Nothing when no element has the id.
node() {
  python3 -c '
import json, sys
want, how = sys.argv[2], sys.argv[3]
def walk(n):
    if (n.get("identifier") or "").split("/")[-1] == want:
        if how == "said":
            print(n.get("label") or n.get("title") or n.get("text") or n.get("value") or "")
        elif how == "raw":
            print(json.dumps({k: n.get(k) for k in ("role", "label", "value", "text", "placeholderValue")}, ensure_ascii=False))
        else:
            b = n["bounds"]
            print("%d %d %d %d" % (round(b["x"]), round(b["y"]), round(b["w"]), round(b["h"])))
        sys.exit(0)
    for c in n.get("children") or []:
        walk(c)
try:
    walk(json.load(open(sys.argv[1]))["root"])
except (ValueError, KeyError):
    pass' "$WORK/tree.json" "$1" "$2"
}

# tree_counts <identifier prefix>: `<nodes whose identifier starts with it> <nodes> <keyboards>`
tree_counts() {
  python3 -c '
import json, sys
own = total = keyboards = 0
def walk(n):
    global own, total, keyboards
    total += 1
    own += (n.get("identifier") or "").startswith(sys.argv[2])
    keyboards += n.get("rawType") == "keyboard" or n.get("role") == "keyboard"
    for c in n.get("children") or []:
        walk(c)
try:
    walk(json.load(open(sys.argv[1]))["root"])
except (ValueError, KeyError):
    pass
print(own, total, keyboards)' "$WORK/tree.json" "$1"
}

# predicates for `witness`, each over the device and port in DEV and PORT

# app_says <id> <text>: the element says exactly that
app_says() { look "$DEV" "$PORT" && SAW="$1 says \"$(node "$1" said)\"" && [ "$(node "$1" said)" = "$2" ]; }
# app_has <id> <text>: the element is there and its words contain the text
app_has() {
  look "$DEV" "$PORT" || return 1
  [ -n "$(node "$1" box)" ] || { SAW="no $1 on the screen"; return 1; }
  SAW="$1 says \"$(node "$1" said)\""
  case "$(node "$1" said)" in *"$2"*) return 0 ;; *) return 1 ;; esac
}
# field_holds <id> <text>: the field's value or text is the text
field_holds() {
  look "$DEV" "$PORT" || return 1
  SAW="$1 reads $(node "$1" raw)"
  python3 -c 'import json, sys; n = json.loads(sys.argv[1]); sys.exit(0 if sys.argv[2] in (n.get("value"), n.get("text")) else 1)' \
    "$(node "$1" raw)" "$2" 2>/dev/null
}
# row_whole <id>: the element lies wholly inside the root's box
row_whole() {
  look "$DEV" "$PORT" || return 1
  local box screen
  box="$(node "$1" box)"
  screen="$(python3 -c '
import json, sys
b = json.load(open(sys.argv[1]))["root"]["bounds"]
print("%d %d %d %d" % (round(b["x"]), round(b["y"]), round(b["w"]), round(b["h"])))' "$WORK/tree.json" 2>/dev/null)"
  SAW="$1 at (${box:-not in the tree}) in a screen of ($screen)"
  python3 -c '
import sys
n = [int(v) for v in (sys.argv[1] + " " + sys.argv[2]).split()]
sys.exit(0 if len(n) == 8 and n[3] > 0 and n[0] >= n[4] and n[1] >= n[5] and n[0] + n[2] <= n[4] + n[6] and n[1] + n[3] <= n[5] + n[7] else 1)' "$box" "$screen"
}
# root_is <wide|tall>: the root's box is wider than tall, or taller than wide
root_is() {
  look "$DEV" "$PORT" || return 1
  SAW="$(python3 -c '
import json, sys
b = json.load(open(sys.argv[1]))["root"]["bounds"]
print("%dx%d" % (round(b["w"]), round(b["h"])))' "$WORK/tree.json" 2>/dev/null)"
  shape_is "$1" "$SAW"
}
# shape_is <wide|tall> <WxH>
shape_is() {
  python3 -c '
import sys
w, h = (int(v) for v in sys.argv[2].split("x"))
sys.exit(0 if (w > h) == (sys.argv[1] == "wide") and w != h else 1)' "$1" "$2" 2>/dev/null
}
# keyboard_in_tree <yes|no>: whether `tree --keyboard` has a keyboard in it
keyboard_in_tree() {
  look "$DEV" "$PORT" --keyboard || return 1
  local n
  n="$(tree_counts "" | cut -d' ' -f3)"
  SAW="tree --keyboard has $n keyboard node(s)"
  if [ "$1" = yes ]; then [ "$n" -gt 0 ]; else [ "$n" = 0 ]; fi
}
health_answers() { SAW="GET /health on $1"; curl -s -m 3 -o /dev/null "http://127.0.0.1:$1/health"; }
health_silent() { SAW="GET /health on $1"; ! curl -s -m 3 -o /dev/null "http://127.0.0.1:$1/health"; }

# ---- checks both platforms make the same way ---------------------------

# appearance_checks <P> <device> <predicate reading the device, given
# dark|light> <the witness's kind> <what the witness reads>: set the other
# appearance, hold the answer to the device, put it back
appearance_checks() {
  local p="$1" dev="$2" store="$3" was other
  ask "$p-APPEARANCE-READ" 90 sim settings --device "$dev"
  was="$(field "$p-APPEARANCE-READ" 'r["settings"]["appearance"]')"
  case "$was" in
    light) other=dark ;;
    dark) other=light ;;
    *) flunk "$p-APPEARANCE" "sim settings does not read the appearance as light or dark :: $(said "$p-APPEARANCE-READ")"; return 0 ;;
  esac
  ask "$p-APPEARANCE" 120 sim settings --device "$dev" "appearance=$other"
  APPEARANCE_WAS="$was" APPEARANCE_ON="$dev"
  verified "$p-APPEARANCE" "sim settings appearance=$other"
  holds "$p-APPEARANCE-FIELDS" "$p-APPEARANCE" "before and after carry the appearance read" \
    'r["before"]["settings"]["appearance"] == a.split()[0] and r["after"]["settings"]["appearance"] == a.split()[1]' "$was $other"
  witness "$p-APPEARANCE-WITNESS" "$4" "$5" 15 "$store" "$other"
  ask "$p-APPEARANCE-BACK" 120 sim settings --device "$dev" "appearance=$was"
  verified "$p-APPEARANCE-BACK" "sim settings appearance=$was"
  witness "$p-APPEARANCE-BACK-WITNESS" "$4" "$5" 15 "$store" "$was"
  if [ "$RC" = 0 ]; then APPEARANCE_WAS=""; fi
}

# fill_checks <P> <field id> <text>: fill, and read the field in the tree
fill_checks() {
  local p="$1" text="$3"
  ask "$p-FILL" 120 fill "id:$2" --text "$text" --device "$DEV" --runner-port "$PORT"
  verified "$p-FILL" "fill id:$2"
  holds "$p-FILL-CHARS" "$p-FILL" "after.chars is the length typed" 'r["after"]["chars"] == len(a)' "$text"
  witness "$p-FILL-WITNESS-TREE" same-runner "tree --json reads the field as holding the text" 15 field_holds "$2" "$text"
}

# scroll_stage <P> <selector that opens the scrolling screen>: tap a row,
# scroll to one far below, tap it, swipe
scroll_stage() {
  local p="$1" y0 y1
  ask "$p-TAP-OPEN" 120 tap "$2" --device "$DEV" --runner-port "$PORT"
  verified "$p-TAP-OPEN" "tap $2"
  until_ok 30 app_has scroll_result "" || { flunk "$p-SCROLL-STAGE" "the scrolling screen did not open :: $SAW"; return 1; }
  ask "$p-TAP" 120 tap id:scroll_row_0 --device "$DEV" --runner-port "$PORT"
  verified "$p-TAP" "tap id:scroll_row_0"
  witness "$p-TAP-WITNESS" independent "the app's own label says which row it was pressed on" 15 app_says scroll_result "tapped 0"
  ask "$p-SCROLL" 240 scroll id:scroll_row_30 --direction down --device "$DEV" --runner-port "$PORT"
  verified "$p-SCROLL" "scroll id:scroll_row_30 --direction down"
  witness "$p-SCROLL-WITNESS-TREE" same-runner "tree --json has the row wholly inside the screen" 15 row_whole scroll_row_30
  ask "$p-TAP-SCROLLED" 120 tap id:scroll_row_30 --device "$DEV" --runner-port "$PORT"
  verified "$p-TAP-SCROLLED" "tap id:scroll_row_30"
  witness "$p-SCROLL-WITNESS-APP" independent "the row scrolled to takes a press: the app says so" 15 app_says scroll_result "tapped 30"
  look "$DEV" "$PORT" && y0="$(node scroll_row_30 box | cut -d' ' -f2)"
  ask "$p-SWIPE" 90 swipe --direction down --device "$DEV" --runner-port "$PORT"
  unverified "$p-SWIPE" "swipe --direction down" swipe
  look "$DEV" "$PORT" && y1="$(node scroll_row_30 box | cut -d' ' -f2)"
  note "$p-SWIPE-MOVED" "scroll_row_30 was at y=${y0:-?} before the swipe and at y=${y1:-out of the tree} after it"
  ask "$p-BACK" 90 press-key back --device "$DEV" --runner-port "$PORT"
  holds "$p-BACK" "$p-BACK" "press-key back from the scrolling screen is ok (whether it is verified is the runner's word, recorded here)" 'r["ok"] is True'
}
