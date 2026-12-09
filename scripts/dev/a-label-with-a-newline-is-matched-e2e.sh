#!/usr/bin/env bash
# An element whose label runs over several lines is found by its text and
# its label, and can be asserted gone.
#
# Each fixture has a screen for it (iOS `-lines`, Android `LinesActivity`):
# four elements of the kinds an app builds, each reading two or three lines,
# and a button whose title is two lines too and takes them away. The labels
# are read from the fixtures' own sources.
#
# On each platform asked for, while the elements are shown:
#   1. witness: `smix tree --json` holds each label, compared as bytes by
#      this script and by nothing of smix's selector code
#   2. iOS only: the runner's live `/find` finds each label, which is the
#      question an iOS wait asks after the tree matched — by its query
#      predicate, on screen or not, and by the comparison its `all-windows`
#      scope makes in the runner itself; each answer is written down
#   3. flow: assertVisible by the whole text (double-quoted with `\n`, and
#      as a `|-` block), by the label, by a regex that crosses the lines
#      (`(?s)` and `[\s\S]`), by a regex on the first line
#   4. flow: assertNotVisible fails while the element is there, and
#      assertVisible fails for the text with spaces where the breaks are
#      and for a regex whose `.` would have to cross a line
#   5. CLI: `wait-for` and `find` by text and by label
# Then a flow taps the button by its two-line title, and:
#   6. witness: the tree holds none of the labels, and the app says so —
#      which is also the tap's own verdict
#   7. flow: assertNotVisible by every selector of 3; assertVisible fails
#   8. CLI: `wait-for --absent` and `find` by text and by label
#
# Every check is run and written down before the verdict, so one run says
# which entries and which forms miss.
#
#   SMIX_LINES_PLATFORMS=both|ios|android   (default both)
#   SMIX_E2E_IOS / SMIX_E2E_ANDROID         the simulator / emulator
#
# Exit: 0 judged and passed, 1 judged and failed, 2 could not judge.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
source "$ROOT/scripts/lib/e2e-binary.sh"
source "$ROOT/scripts/lib/gate-port.sh"
source "$ROOT/scripts/lib/deadline.sh"
source "$ROOT/scripts/lib/e2e-devices.sh"
APK="$ROOT/test-fixtures/android-app/app/build/outputs/apk/debug/app-debug.apk"
FIXTURE="$ROOT/test-fixtures/demo-app/build/SmixFixture.app"
PROJECT="${SMIX_LINES_RUNNER_PROJECT:-$ROOT/swift-bridge/SmixRunner.xcodeproj}"
IOS_APP="jp.golia.smix.fixture"
ANDROID_APP="dev.smix.fixture"
WORK="$(mktemp -d)"
PORT="" IOS_PORT=""
gate_free_port PORT
gate_free_port IOS_PORT

log()  { printf '[lines] %s\n' "$*" >&2; }
fail() { printf '[lines] FAIL: %s\n' "$*" >&2; exit 1; }
cannot_judge() { printf '[lines] CANNOT JUDGE: %s\n' "$*" >&2; exit 2; }

MISSES=0
ok()   { log "ok    $*"; }
miss() { log "MISS  $*"; MISSES=$((MISSES + 1)); }

SERIAL="" UP=0 WE_BOOTED=0 UDID="" IOS_UP=0 WE_BOOTED_IOS=0
cleanup() {
  if [ "$UP" = 1 ]; then
    "$SMIX" runner down --platform android --device "$SERIAL" --runner-port "$PORT" >/dev/null 2>&1 || true
  fi
  if [ "$WE_BOOTED" = 1 ]; then "$SMIX" sim shutdown --device "$E2E_ANDROID" >/dev/null 2>&1 || true; fi
  if [ "$IOS_UP" = 1 ]; then "$SMIX" runner down --device "$UDID" --runner-port "$IOS_PORT" >/dev/null 2>&1 || true; fi
  if [ "$WE_BOOTED_IOS" = 1 ]; then "$SMIX" sim shutdown --device "$UDID" >/dev/null 2>&1 || true; fi
  rm -rf "${WORK:?}"
}
trap cleanup EXIT

PLATFORMS="${SMIX_LINES_PLATFORMS:-both}"
case "$PLATFORMS" in android | ios | both) : ;; *) fail "SMIX_LINES_PLATFORMS is '$PLATFORMS' — it takes 'both', 'android' or 'ios'" ;; esac

# plan <platform> <tree.json> <dir>: read the labels from the fixture's
# source, find each in the tree, and write the flows and CLI selectors of
# steps 3 to 8 under <dir>, with `<dir>/plan.tsv` listing them as
#   kind <TAB> name <TAB> expectation
# and `<dir>/labels.json` holding the labels themselves.
plan() {
  python3 - "$ROOT" "$1" "$2" "$3" <<'PY'
import json, os, re, sys

root, platform, tree_path, out = sys.argv[1:5]
if platform == "ios":
    source = os.path.join(root, "test-fixtures/demo-app/Lines.swift")
    declared = re.compile(r'static let (\w+) = "(.*)"$', re.M)
    app, remove_id = "jp.golia.smix.fixture", "lines-remove"
else:
    source = os.path.join(root, "test-fixtures/android-app/app/src/main/kotlin/dev/smix/fixture/LinesActivity.kt")
    declared = re.compile(r'const val (\w+) = "(.*)"$', re.M)
    app, remove_id = "dev.smix.fixture", "lines_remove"
labels = {name.lower(): json.loads('"' + raw + '"') for name, raw in declared.findall(open(source).read())}
if len(labels) != 5 or not all("\n" in v for v in labels.values()):
    sys.exit(f"{source}: expected five texts with a line break each, read {labels!r}")
remove = labels.pop("remove")

def walk(n):
    yield n
    for c in n.get("children", []):
        yield from walk(c)
nodes = list(walk(json.load(open(tree_path))["root"]))
def fields(label):
    return sorted({f for n in nodes for f in ("label", "text", "value", "title") if n.get(f) == label})

def quote(s):
    return re.sub(r"([\\.+*?()|\[\]{}^$])", r"\\\1", s)

head = f"appId: {app}\n---\n"
rows = []
def flow(name, step, expectation):
    with open(os.path.join(out, name + ".yaml"), "w") as f:
        f.write(head + step + "\n")
    rows.append(("flow", name, expectation))
def cli(name, selector, expectation):
    with open(os.path.join(out, name + ".sel"), "w") as f:
        f.write(selector)
    rows.append(("cli", name, expectation))

for name, label in labels.items():
    held = fields(label)
    rows.append(("tree", name, ",".join(held) or "absent"))
    lines = label.split("\n")
    first, last = lines[0], lines[-1]
    block = "|-\n" + "\n".join("      " + l for l in lines)
    forms = {
        "text-quoted": f"text: {json.dumps(label)}",
        "text-block": f"text: {block}",
        "regex-dotall": "text: { regex: " + json.dumps("(?s)^" + quote(first) + ".*" + quote(last) + "$") + " }",
        "regex-class": "text: { regex: " + json.dumps(quote(first) + r"[\s\S]*" + quote(last)) + " }",
        "regex-first-line": "text: { regex: " + json.dumps("^" + quote(first)) + " }",
    }
    if "label" in held:
        forms["label-quoted"] = f"label: {json.dumps(label)}"
        forms["label-block"] = f"label: {block}"
    for form, body in forms.items():
        flow(f"shown-{name}-{form}", f"- assertVisible:\n    {body}", "shown:pass")
        flow(f"gone-{name}-{form}", f"- assertNotVisible:\n    {body}", "gone:pass")
    flow(f"shown-{name}-not-visible-text", f"- assertNotVisible:\n    {forms['text-quoted']}", "shown:fail")
    flow(f"gone-{name}-visible-text", f"- assertVisible:\n    {forms['text-quoted']}", "gone:fail")
    cli(f"shown-{name}-text", "text:" + label, "shown:there")
    cli(f"gone-{name}-text", "text:" + label, "gone:absent")
    if "label" in held:
        flow(f"shown-{name}-not-visible-label", f"- assertNotVisible:\n    {forms['label-quoted']}", "shown:fail")
        cli(f"shown-{name}-label", "label:" + label, "shown:there")
        cli(f"gone-{name}-label", "label:" + label, "gone:absent")

plain = labels["plain"]
first, last = plain.split("\n")[0], plain.split("\n")[-1]
# a button's title is tapped as the tree reads it: UIKit gives a two-line title to
# accessibility with a space where the break is, Android keeps the break
said = sorted({n[f] for n in nodes for f in ("label", "text", "title")
               if isinstance(n.get(f), str) and n[f].split() == remove.split()})
if len(said) != 1:
    sys.exit(f"the tree reads the Remove button's title as {said!r}, expected one reading of {remove!r}")
rows.append(("tree", "remove-title", "kept the break" if said[0] == remove else "reads " + json.dumps(said[0])))
flow("remove-by-its-title", f"- tapOn:\n    text: {json.dumps(said[0])}", "remove")
flow("shown-plain-not-visible-regex",
     "- assertNotVisible:\n    text: { regex: " + json.dumps("(?s)^" + quote(first) + ".*" + quote(last) + "$") + " }",
     "shown:fail")
flow("shown-plain-spaces-for-breaks", f"- assertVisible:\n    text: {json.dumps(plain.replace(chr(10), ' '))}", "shown:fail")
flow("shown-plain-dot-across-a-line",
     "- assertVisible:\n    text: { regex: " + json.dumps(quote(first) + ".*" + quote(last)) + " }", "shown:fail")
flow("shown-plain-backslash-n", "- assertVisible:\n    text: '" + plain.replace("\n", "\\n") + "'", "shown:fail")

with open(os.path.join(out, "plan.tsv"), "w") as f:
    for row in rows:
        f.write("\t".join(row) + "\n")
with open(os.path.join(out, "labels.json"), "w") as f:
    json.dump({"labels": labels, "remove": remove_id}, f)
PY
}

# holds <tree.json> <labels.json> <shown|gone>: the witness. Prints one
# line per label, and exits 0 when every label is there (shown) or none
# is (gone).
holds() {
  python3 - "$1" "$2" "$3" <<'PY'
import json, sys
def walk(n):
    yield n
    for c in n.get("children", []):
        yield from walk(c)
nodes = list(walk(json.load(open(sys.argv[1]))["root"]))
labels = json.load(open(sys.argv[2]))["labels"]
want_there = sys.argv[3] == "shown"
bad = 0
for name, label in labels.items():
    n = sum(1 for node in nodes if label in (node.get("label"), node.get("text"), node.get("value"), node.get("title")))
    print(f"{name}: {n} element(s) read {label!r}")
    bad += (n == 0) if want_there else (n != 0)
status = [n.get("label") or n.get("text") for n in nodes if n.get("identifier") in ("lines-status", "lines_status")]
print(f"the app says: {status}")
bad += status != (["lines shown"] if want_there else ["lines removed"])
sys.exit(1 if bad else 0)
PY
}

# run_plan <dir> <shown|gone> <label of the platform> <flow command...>:
# every row of the plan for that phase, each written down
run_plan() {
  local dir="$1" phase="$2" tag="$3" kind name expect rc sel
  shift 3
  # fd 3: the commands in the loop read the script's stdin
  while IFS=$'\t' read -r kind name expect <&3; do
    case "$kind:$expect" in
      flow:"$phase":pass)
        if "$@" "$dir/$name.yaml" >"$dir/$name.log" 2>&1; then ok "$tag flow $name"
        else miss "$tag flow $name: $(grep -m2 -E 'FAIL|error|code' "$dir/$name.log" | tr '\n' ' ')"; fi ;;
      flow:"$phase":fail)
        if "$@" "$dir/$name.yaml" >"$dir/$name.log" 2>&1; then miss "$tag flow $name: passed, and it asserts what is not so"
        else ok "$tag flow $name (failed, as it must)"; fi ;;
      cli:"$phase":there)
        sel="$(cat "$dir/$name.sel")"
        rc=0; cli_on wait-for "$sel" --timeout-ms 5000 >"$dir/$name.log" 2>&1 || rc=$?
        if [ "$rc" = 0 ]; then ok "$tag cli wait-for $name"; else miss "$tag cli wait-for $name: $(tail -1 "$dir/$name.log")"; fi
        rc=0; cli_on find "$sel" >"$dir/$name.find.log" 2>&1 || rc=$?
        if [ "$rc" = 0 ] && grep -q '^exists=true' "$dir/$name.find.log"; then ok "$tag cli find $name"
        else miss "$tag cli find $name: $(tail -1 "$dir/$name.find.log")"; fi ;;
      cli:"$phase":absent)
        sel="$(cat "$dir/$name.sel")"
        rc=0; cli_on wait-for "$sel" --absent --timeout-ms 5000 >"$dir/$name.log" 2>&1 || rc=$?
        if [ "$rc" = 0 ]; then ok "$tag cli wait-for --absent $name"; else miss "$tag cli wait-for --absent $name: $(tail -1 "$dir/$name.log")"; fi
        rc=0; cli_on find "$sel" >"$dir/$name.find.log" 2>&1 || rc=$?
        if [ "$rc" = 0 ] && grep -q '^exists=false' "$dir/$name.find.log"; then ok "$tag cli find $name (not there)"
        else miss "$tag cli find $name: $(tail -1 "$dir/$name.find.log")"; fi ;;
      *) : ;;
    esac
  done 3<"$dir/plan.tsv"
}

# both_phases <dir> <label of the platform> <flow command...>: steps 1 to 8
# for a platform whose screen is open, `cli_on` and `read_tree` defined
both_phases() {
  local dir="$1" tag="$2" n=0 kind name expect
  shift 2
  mkdir -p "$dir"
  # a launched app's nodes reach the tree a moment after the launch returns
  while [ "$n" -lt 20 ]; do
    read_tree "$dir/shown.json" || fail "$tag: no tree: $(tail -2 "$dir/tree.err")"
    grep -q 'lines[-_]status' "$dir/shown.json" && break
    sleep 0.5; n=$((n + 1))
  done
  plan "$tag" "$dir/shown.json" "$dir" || fail "$tag: the plan could not be written"
  [ "$(grep -c "$(printf '^flow\t')" "$dir/plan.tsv")" -ge 40 ] || fail "$tag: the plan lists fewer than 40 flows"
  if holds "$dir/shown.json" "$dir/labels.json" shown >"$dir/witness-shown.log"; then ok "$tag tree holds every label"
  else miss "$tag tree: $(tr '\n' ';' <"$dir/witness-shown.log")"; fi
  while IFS=$'\t' read -r kind name expect; do
    if [ "$kind" = tree ]; then log "      $tag $name is carried in: $expect"; fi
  done <"$dir/plan.tsv"
  if [ "$tag" = ios ]; then live_find "$dir"; fi
  run_plan "$dir" shown "$tag" "$@"

  # the button is tapped by its two-line title; when that tap does not take
  # the elements away it is a miss, and the button's id does it instead
  "$@" "$dir/remove-by-its-title.yaml" >"$dir/remove-by-its-title.log" 2>&1 || true
  if gone_after "$dir"; then ok "$tag flow remove-by-its-title (the app took the elements away)"
  else
    miss "$tag flow remove-by-its-title: $(grep -m2 -E 'FAIL|error|code' "$dir/remove-by-its-title.log" | tr '\n' ' ') $(tr '\n' ';' <"$dir/witness-gone.log") the tree's nodes that say Remove: $(grep -o '"[a-zA-Z]*": *"[^"]*Remove[^"]*"' "$dir/shown.json" | sort -u | tr '\n' ';')"
    cli_on tap "id:$(python3 -c 'import json, sys; print(json.load(open(sys.argv[1]))["remove"])' "$dir/labels.json")" \
      >"$dir/remove.log" 2>&1 || fail "$tag: the Remove button was not tapped by its id either: $(tail -2 "$dir/remove.log")"
    gone_after "$dir" || fail "$tag: the fixture did not take the elements away: $(tr '\n' ';' <"$dir/witness-gone.log")"
  fi
  run_plan "$dir" gone "$tag" "$@"
}

# gone_after <dir>: the tree, read for up to ten seconds, holds none of the
# labels and the app says they were removed
gone_after() {
  local n=0
  while [ "$n" -lt 20 ]; do
    read_tree "$1/gone.json" || fail "no tree after the tap: $(tail -2 "$1/tree.err")"
    grep -q 'lines removed' "$1/gone.json" && break
    sleep 0.5; n=$((n + 1))
  done
  holds "$1/gone.json" "$1/labels.json" gone >"$1/witness-gone.log"
}

# live_find <dir>: step 2, what the iOS runner's own `/find` says for each
# label while it is on screen: three questions a label, each to be found
live_find() {
  local line asked=0 found=0
  python3 - "$1/labels.json" "$IOS_PORT" "$IOS_APP" <<'PY' >"$1/live-find.log" 2>&1 || true
import json, sys, urllib.request
labels = json.load(open(sys.argv[1]))["labels"]
# the default scope matches with a query predicate, `all-windows` by
# comparing each element's label in the runner: two readers of one label
asks = [(False, ""), (True, ""), (False, "?include=all-windows")]
for name, label in labels.items():
    for on_screen, scope in asks:
        body = json.dumps({"selector": {"text": label}, "requireOnScreen": on_screen}).encode()
        req = urllib.request.Request(
            f"http://127.0.0.1:{sys.argv[2]}/find{scope}", data=body,
            headers={"content-type": "application/json", "App-Bundle-Id": sys.argv[3]})
        said = json.load(urllib.request.urlopen(req, timeout=60))
        print(f"{name} requireOnScreen={on_screen} {scope or '(default scope)'}: "
              f"found={said.get('found')} {said.get('diagnostics') or ''}")
PY
  while IFS= read -r line; do
    log "      ios runner /find  $line"
    asked=$((asked + 1))
    case "$line" in *": found=True"*) found=$((found + 1)) ;; *) : ;; esac
  done <"$1/live-find.log"
  if [ "$asked" = 12 ] && [ "$found" = 12 ]; then ok "ios runner /find finds every label, 12 of 12"
  else miss "ios runner /find: $found found of $asked answers, and 12 are asked"; fi
}

# ---- Android ----------------------------------------------------------
if [ "$PLATFORMS" != ios ]; then
[ -f "$APK" ] || cannot_judge "no fixture apk — run: bash scripts/dev/build-android-fixture.sh"
python3 "$ROOT/scripts/dev/fixture-apk-stamp.py" --check >&2 \
  || cannot_judge "the fixture apk was not built from this tree — run: bash scripts/dev/build-android-fixture.sh"
if ! SERIAL="$("$SMIX" sim resolve --device "$E2E_ANDROID" 2>/dev/null | tail -1)" || [ -z "$SERIAL" ]; then
  WE_BOOTED=1
  with_deadline 2000 "$SMIX" sim boot --device "$E2E_ANDROID" --wait-ms 1800000 >/dev/null 2>&1 || cannot_judge "sim boot --device $E2E_ANDROID"
  SERIAL="$("$SMIX" sim resolve --device "$E2E_ANDROID" 2>/dev/null | tail -1)"
fi
case "$SERIAL" in emulator-*) : ;; *) cannot_judge "$E2E_ANDROID is '$SERIAL', not an emulator" ;; esac
with_deadline 180 "$SMIX" sim install --device "$E2E_ANDROID" "$APK" >/dev/null 2>&1 || fail "sim install"
with_deadline 300 "$SMIX" runner up --device "$E2E_ANDROID" --platform android --runner-port "$PORT" >"$WORK/up.log" 2>&1 \
  || fail "runner up: $(tail -3 "$WORK/up.log")"
UP=1
with_deadline 60 "${ANDROID_HOME:-$HOME/Library/Android/sdk}/platform-tools/adb" -s "$SERIAL" shell am start -S -W -n "$ANDROID_APP/.LinesActivity" >/dev/null 2>&1 \
  || cannot_judge "could not open the fixture's lines screen"
cli_on() { SMIX_RUNNER_PORT="$PORT" with_deadline 60 "$SMIX" "$@" --device "$SERIAL" --platform android; }
read_tree() { cli_on tree --json >"$1" 2>"$(dirname "$1")/tree.err"; }
run_android() { SMIX_RUNNER_PORT="$PORT" with_deadline 120 "$SMIX_RUN" --device "$SERIAL" --platform android --no-launch "$1"; }
both_phases "$WORK/android" android run_android
# one device at a time: an emulator and a simulator running together are
# more than a small device budget holds, so what was started here is
# stopped before the simulator is booted
if [ "$PLATFORMS" = both ]; then
  with_deadline 120 "$SMIX" runner down --platform android --device "$SERIAL" --runner-port "$PORT" >"$WORK/down.log" 2>&1 \
    || fail "runner down before the simulator: $(tail -3 "$WORK/down.log")"
  UP=0
  if [ "$WE_BOOTED" = 1 ]; then
    with_deadline 300 "$SMIX" sim shutdown --device "$E2E_ANDROID" >"$WORK/shutdown.log" 2>&1 \
      || fail "sim shutdown before the simulator: $(tail -3 "$WORK/shutdown.log")"
    WE_BOOTED=0
  fi
fi
fi

# ---- iOS --------------------------------------------------------------
if [ "$PLATFORMS" != android ]; then
command -v xcrun >/dev/null 2>&1 || cannot_judge "no xcrun"
[ -d "$FIXTURE" ] || cannot_judge "no iOS fixture at $FIXTURE (bash scripts/dev/build-fixture-app.sh)"
python3 "$ROOT/scripts/dev/fixture-apk-stamp.py" --check --kind ios >&2 \
  || cannot_judge "the iOS fixture was not built from this tree — run: bash scripts/dev/build-fixture-app.sh"
UDID="$("$SMIX" sim resolve --device "$E2E_IOS" 2>/dev/null | tr -d '[:space:]')" || true
[ -n "$UDID" ] || cannot_judge "no simulator resolves '$E2E_IOS'"
if [ "$(simulator_state "$UDID")" != Booted ]; then
  WE_BOOTED_IOS=1
  with_deadline 2000 "$SMIX" sim boot --device "$UDID" --wait-ms 1800000 >"$WORK/ios-boot.log" 2>&1 \
    || cannot_judge "boot: $(tail -3 "$WORK/ios-boot.log")"
fi
with_deadline 180 "$SMIX" sim install --device "$UDID" "$FIXTURE" >/dev/null 2>&1 || fail "install the iOS fixture"
xcrun simctl terminate "$UDID" "$IOS_APP" >/dev/null 2>&1 || true
xcrun simctl launch "$UDID" "$IOS_APP" -lines >"$WORK/ios-launch.log" 2>&1 || fail "launch: $(tail -3 "$WORK/ios-launch.log")"
SMIX_RUNNER_PORT="$IOS_PORT" with_deadline 600 "$SMIX" runner up --device "$UDID" --app "$IOS_APP" --no-launch --runner-port "$IOS_PORT" \
  --runner-project "$PROJECT" >"$WORK/ios-up.log" 2>&1 || fail "iOS runner up: $(tail -5 "$WORK/ios-up.log")"
IOS_UP=1
cli_on() { SMIX_RUNNER_PORT="$IOS_PORT" with_deadline 60 "$SMIX" "$@" --device "$UDID"; }
read_tree() { cli_on tree --json >"$1" 2>"$(dirname "$1")/tree.err"; }
run_ios() { SMIX_RUNNER_PORT="$IOS_PORT" with_deadline 120 "$SMIX_RUN" --device "$UDID" --no-launch "$1"; }
both_phases "$WORK/ios" ios run_ios
fi

[ "$MISSES" = 0 ] || fail "$MISSES check(s) missed on '$PLATFORMS' — every MISS line above names one"
log "LINES-E2E-PASS ($PLATFORMS: a label over several lines is found by text and by label, and asserted gone)"
