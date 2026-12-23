# shellcheck shell=bash
# shellcheck disable=SC2034  # the flags and names below are the device script's, read by its legs
# Run by v27.0-c11-what-a-command-says-is-read-back-e2e.test.sh: one leg of
# the device script, replayed against the answers smix gave on a device.
#
#   bash read-back-replay.sh <the script's functions> <android|ios>
#
# The libraries are sourced as the script sources them, and its functions
# are the ones written there; then what reaches a device is replaced:
#
#   ask, tell   copy the answer kept for the tag (REPLAY_FIX/<tag>.json,
#               .out, .err, its status in .rc), changed as REPLAY_KIND says
#   witness     says nothing: a reading of the device is not an answer
#   the tree, adb, simctl, a popup or a notification listed, waiting
#               read as they did on the device the answers came from
#   kill, sleep do nothing
#
# Needs ROOT, WORK, SMIX (a stand-in), REPLAY_FIX, REPLAY_KIND, REPLAY_DATA.
set -uo pipefail
MAIN_FUNCTIONS="$1" PLAT="$2"
SCRIPT="$ROOT/scripts/dev/v27.0-c11-what-a-command-says-is-read-back-e2e.sh"

# the script's own sources and names, read from it
# shellcheck disable=SC2016  # the pattern is the text `$ROOT` as the script spells it
eval "$(grep -E '^source "\$ROOT/scripts/(lib|dev/lib)/[a-z0-9-]+\.sh"$' "$SCRIPT")"
eval "$(grep -E '^(AND_APPID|AND_RUNNER|IOS_APPID|TYPED)=' "$SCRIPT")"
AND="sim-smix-stand-in-android" IOS="stand-in-ios"
APK="$MAIN_FUNCTIONS" APP="$REPLAY_DATA"
REBOOTS=1 CAPSULE=1 LEGS="$PLAT" ONLY=""
SERIAL="" UDID="" DEV="" PORT="" POPUP="" BUTTON="" MADE=""
AND_UP=0 IOS_UP=0 AND_WE_BOOTED=0 IOS_WE_BOOTED=0 AND_INSTALLED=0 IOS_INSTALLED=0
APPEARANCE_WAS="" APPEARANCE_ON="" AND_TURNED=0 IOS_TURNED=0 HK_WAS="" RECORDING=0 CAPSULE_UP=0 STAY_AWAKE_RAW="" FULL_ACCESS_SET=0
# shellcheck disable=SC1090
source "$MAIN_FUNCTIONS"

# kept <tag> <python expression over r>: a value of an answer as it was kept
kept() {
  python3 -c '
import json, sys
try:
    r = json.load(open(sys.argv[1]))
    print(eval(sys.argv[2]))
except Exception:
    pass' "$REPLAY_FIX/$1.json" "$2"
}
AND_PORT="$(kept AND-RUNNER-UP 'r["after"]["port"]')"
IOS_PORT="$(kept IOS-RUNNER-UP 'r["after"]["port"]')"

# serve <tag> <json|out> [<kept as>]: the kept answer into WORK, changed; prints the status
serve() {
  python3 -c '
import json, os, sys
fix, work, tag, ext, kind, kept_as = sys.argv[1:7]
def changed(v, shape=None):
    if v is None and shape is dict:
        return {"~": "~"}
    if isinstance(v, bool):
        return not v
    if isinstance(v, (int, float)):
        return v + 1
    if isinstance(v, str):
        return "" if v else "~"
    if isinstance(v, list):
        return [changed(x) for x in v] if v else ["~"]
    if isinstance(v, dict):
        return {k: changed(x) for k, x in v.items()} if v else {"~": "~"}
    return "~"
src = os.path.join(fix, kept_as)
rc = int(open(src + ".rc").read()) if os.path.exists(src + ".rc") else 127
for e in (ext, "err"):
    text = open(src + "." + e).read() if os.path.exists(src + "." + e) else ""
    if kind == "text":
        # only what is read as text: a check of a JSON field must go red on its field
        if e != "json":
            text = "the replay changed this\n"
    elif e == "json" and kind in ("ok", "verified", "why", "after", "before") and text.strip():
        try:
            r = json.loads(text)
        except ValueError:
            r = None
        if isinstance(r, dict):
            if kind == "why":
                r["why"] = "the replay changed this" if r.get("why") is None else r["why"] + "~"
            elif kind == "verified" and r.get("verified") is None:
                r["verified"] = True
            else:
                # a null after or before becomes a dict, so r["after"]["x"] fails on a value, not on a type error
                r[kind] = changed(r.get(kind), dict if kind in ("after", "before") else None)
            text = json.dumps(r)
    open(os.path.join(work, tag + "." + e), "w").write(text)
open(os.path.join(work, tag + ".took"), "w").write("0.100")
if kind == "rc":
    rc = 1 if rc == 0 else 0
print(rc)' "$REPLAY_FIX" "$WORK" "$1" "$2" "$REPLAY_KIND" "${3:-$1}"
}
ask() { RC="$(serve "$1" json)" LAST_ASKED="$1"; }
tell() { RC="$(serve "$1" out)" LAST_ASKED="$1"; }
# the boot without --json: the script sends its stdout and stderr to the
# two files serve writes, so they are not printed (a copy of a file onto
# itself is refused by GNU cat). It is kept as <tag>-lines: ios-boot and
# the IOS-BOOT asked with --json are one name where case is ignored
timed() {
  local tag
  tag="$(basename "$1" .took)"
  return "$(serve "$tag" out "$tag-lines")"
}

witness() { :; }
# a predicate is asked once, for what it sets; the device answered as it did on the run kept
until_ok() { "${@:2}" >/dev/null 2>&1; return 0; }
look() { :; }
node() { :; }
# the launch's own count of app elements in the tree: none after a terminate, some after a launch
tree_counts() { case "$LAST_ASKED" in *TERMINATE*) echo "0 1 0" ;; *) echo "1 1 0" ;; esac; }
and_sh() { case "$*" in "su 0 id -u") echo 0 ;; esac; }
adb_lists() { return 1; }
adb_gone() { return 0; }
e2e_yield_if_held() { :; }
e2e_android_screen_problem_of() { :; }
# the simulator is off on arrival and on from its boot
simulator_state() {
  if [ -e "$WORK/booted" ]; then echo Booted; else : >"$WORK/booted"; echo Shutdown; fi
}
notification_listed() { return 0; }
notifications_read() { NOTIFICATIONS_ALLOWED=1; }
popup_listed() {
  POPUP="$(kept "$PLAT_POPUP" 'r["before"]["popups"][0]')"
  BUTTON="the-button"
  [ -n "$POPUP" ]
}
case "$PLAT" in android) PLAT_POPUP="AND-POPUP-ACTION" ;; ios) PLAT_POPUP="IOS-POPUP-ACTION" ;; esac
kill() { :; }
sleep() { :; }

table_read "$ROOT/crates/smix-cli/src/outcome/changes.rs"
case "$PLAT" in
  android) android_leg ;;
  ios) ios_leg ;;
esac
