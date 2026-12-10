#!/usr/bin/env bash
# Sourced by `perf-baseline-on-temp-devices.sh --selftest`. What the
# script decides without a device: which system image the temporary AVD
# is made from, whether a round's idle samples let it be judged against
# its platform's floors, and what the sample writer refuses to save.

st_fail=0
st_red() { printf 'RED: %s\n' "$*"; st_fail=1; }

st_listing='Installed packages:
  Path                                            | Version | Description                                | Location
  -------                                         | ------- | -------                                    | -------
  build-tools;36.0.0                              | 36.0.0  | Android SDK Build-Tools 36                 | build-tools/36.0.0
  emulator                                        | 36.2.12 | Android Emulator                           | emulator
  system-images;android-9;google_apis;arm64-v8a   | 1       | Google APIs ARM 64 v8a System Image        | system-images/android-9/google_apis/arm64-v8a
  system-images;android-35;google_apis;arm64-v8a  | 9       | Google APIs ARM 64 v8a System Image        | system-images/android-35/google_apis/arm64-v8a
  system-images;android-36.1;google_apis;arm64-v8a | 3      | Google APIs ARM 64 v8a System Image        | system-images/android-36.1/google_apis/arm64-v8a
  system-images;android-36;google_apis;arm64-v8a  | 7       | Google APIs ARM 64 v8a System Image        | system-images/android-36/google_apis/arm64-v8a
  system-images;android-37;google_apis_playstore;arm64-v8a | 2 | Google Play ARM 64 v8a System Image   | system-images/android-37/google_apis_playstore/arm64-v8a
  system-images;android-37;google_apis;x86_64     | 2       | Google APIs Intel x86_64 Atom System Image | system-images/android-37/google_apis/x86_64
  system-images;android-38;default;arm64-v8a      | 1       | ARM 64 v8a System Image                    | system-images/android-38/default/arm64-v8a'

st_got="$(printf '%s\n' "$st_listing" | pick_image)"
[ "$st_got" = "system-images;android-38;default;arm64-v8a" ] \
  || st_red "the highest-API default or google_apis arm64-v8a image is android-38 default (not playstore, not x86_64) — pick_image chose '${st_got}'"

st_got="$(printf '%s\n' "$st_listing" | grep -v 'android-38' | pick_image)"
[ "$st_got" = "system-images;android-36.1;google_apis;arm64-v8a" ] \
  || st_red "36.1 is above 36 and 9 as a number, and playstore and x86_64 do not count — pick_image chose '${st_got}'"

st_got="$(printf '%s\n' "$st_listing" | grep -vE 'android-3[68]' | pick_image)"
[ "$st_got" = "system-images;android-35;google_apis;arm64-v8a" ] \
  || st_red "35 is above 9 as a number — pick_image chose '${st_got}'"

st_got="$(printf 'Installed packages:\n  system-images;android-37.0;default;arm64-v8a | 1 | ARM 64 v8a System Image | system-images/android-37.0/default/arm64-v8a\n' | pick_image)"
[ "$st_got" = "system-images;android-37.0;default;arm64-v8a" ] \
  || st_red "a machine with only the default android-37.0 image uses it — pick_image chose '${st_got}'"

st_got="$(printf 'system-images/android-37.0/default/arm64-v8a\nsystem-images/android-36/google_apis/arm64-v8a\n' | pick_image)"
[ "$st_got" = "system-images;android-37.0;default;arm64-v8a" ] \
  || st_red "an image named by its directory under the SDK is read too, and answered as sdkmanager names it — pick_image chose '${st_got}'"

st_got="$(printf 'Installed packages:\n  emulator | 36.2.12 | Android Emulator | emulator\n' | pick_image)"
[ -z "$st_got" ] || st_red "with no default or google_apis arm64-v8a image installed, pick_image must choose nothing — it chose '${st_got}'"

# st_floors: the two during floors as the script's own lines set them in the calling environment
st_floors() {
  eval "$(grep -E '^IDLE_FLOOR_DURING_(IOS|ANDROID)=' "$ROOT/scripts/dev/perf-baseline-on-temp-devices.sh")"
  printf '%s %s\n' "$IDLE_FLOOR_DURING_IOS" "$IDLE_FLOOR_DURING_ANDROID"
}
st_got="$(unset IDLE_FLOOR_DURING_IOS IDLE_FLOOR_DURING_ANDROID; st_floors)"
awk -v f="$st_got" 'BEGIN { n = split(f, v, " "); exit !(n == 2 && v[1] + 0 > v[2] + 0 && v[2] + 0 > 0) }' \
  || st_red "the default during floors are '${st_got}': want two, the iOS one above the Android one, an emulator being the busier of the two"
st_got="$(IDLE_FLOOR_DURING_IOS=12 IDLE_FLOOR_DURING_ANDROID=7 st_floors)"
[ "$st_got" = "12 7" ] || st_red "during floors given in the environment are 12 and 7 — the script took '${st_got}'"

IDLE_FLOOR=90 IDLE_FLOOR_DURING_IOS=70 IDLE_FLOOR_DURING_ANDROID=40
st_dir="$(mktemp -d)"
trap 'rm -rf "${st_dir:?}"' EXIT
# st_idle <label> <want rc> <want text> <sed script changing an idle round>; an iOS round unless st_plat says android
st_idle() {
  local said rc=0
  printf 'before 95.1 2.10\nduring 93.0 2.30\nduring 96.4 2.20\nround 24 12\nafter 97.2 1.90\n' | sed "$4" >"$st_dir/ios.idle"
  said="$(judge_round "${st_plat:-ios}" "$st_dir/ios.idle")" || rc=$?
  [ "$rc" = "$2" ] || st_red "$1: judge_idle exited $rc, want $2 — it said: $said"
  case "$said" in *"$3"*) ;; *) st_red "$1: judge_idle did not say '$3' — it said: $said" ;; esac
}
st_idle "busy before" 2 "before 80.0 during 93.0 during 96.4 after 97.2; load1: 2.10 2.30 2.20 1.90; round 24 s; floor 90, during 70 — the before sample is under the floor" 's/^before 95.1/before 80.0/'
st_idle "busy during" 2 "1 sample(s) during the round under the during floor" 's/^during 93.0/during 69.99/'
st_idle "busy after" 2 "the after sample is under the floor" 's/^after 97.2/after 0.0/'
st_idle "a during sample between the two floors" 0 "during 80.0 during 96.4" 's/^during 93.0/during 80.0/'
st_idle "an after sample between the two floors" 2 "the after sample is under the floor" 's/^after 97.2/after 80.0/'
st_idle "an iOS round with a during sample between the two platforms' during floors" 2 "floor 90, during 70 — 1 sample(s) during the round under the during floor" 's/^during 93.0/during 60.0/'
st_plat=android st_idle "an Android round with a during sample between the two platforms' during floors" 0 "during 60.0 during 96.4 after 97.2; load1: 2.10 2.30 2.20 1.90; round 24 s; floor 90, during 40" 's/^during 93.0/during 60.0/'
st_plat=tvos st_idle "a round of a platform with no during floor" 2 "tvos is no platform with a during floor" ''
st_idle "a before sample that could not be read" 2 "no before sample" 's/^before 95.1/before -/'
st_idle "a during sample that could not be read" 2 "a sample during the round has no reading" 's/^during 93.0/during -/'
st_idle "no after sample" 2 "no after sample" '/^after/d'
st_idle "nothing during a round of 24 s" 2 "no sample during a round of 24 s" '/^during/d'
# last, so the file the sample writer reads below is the idle round
st_idle "an idle round" 0 "after 97.2; load1: 2.10 2.30 2.20 1.90; round 24 s; floor 90, during 70" ''

# the sample writer reads the same file, and refuses what judge_idle refuses
python3 - "$ROOT/scripts/dev/perf-device-samples.py" "$st_dir" "$IDLE_FLOOR" "$IDLE_FLOOR_DURING_IOS" <<'PY' || st_fail=1
import copy, importlib.util, json, math, pathlib, sys
spec = importlib.util.spec_from_file_location("samples", sys.argv[1])
samples = importlib.util.module_from_spec(spec)
spec.loader.exec_module(samples)
work, floor, during_floor, red = pathlib.Path(sys.argv[2]), float(sys.argv[3]), float(sys.argv[4]), []
rows = [{"label": f"ios.{a}", "iteration": i, "wall": 120, "total": 110, "untracked": 4, "spans": {"runner request": 80}}
        for a in ("tap", "tree", "flow5") for i in (1, 2)]
(work / "ios.jsonl").write_text("".join(json.dumps(r) + "\n" for r in rows))
got = samples.measured(work, "ios", "UDID", "iOS 26", 2, floor, during_floor)
if [s["idle"] for s in got["idle"]["samples"]] != [95.1, 93.0, 96.4, 97.2] or got["idle"]["round_seconds"] != 24 \
        or got["idle"]["period_seconds"] != 12 or (got["load1_before"], got["load1_after"]) != (2.1, 1.9):
    red.append(f"an idle round was read as {got['idle']}, load1 {got['load1_before']} / {got['load1_after']}")


def refused(label, want, change, rows=rows):
    idle, rows = copy.deepcopy(got["idle"]), copy.deepcopy(rows)
    change(idle["samples"], idle, rows)
    try:
        samples.check_round("ios", rows, 2, idle, floor, during_floor)
    except ValueError as e:
        if want not in str(e):
            red.append(f"{label}: check_round refused it for another reason: {e}")
    else:
        red.append(f"{label}: check_round accepted it")


def idle_at(i, value):
    return lambda s, idle, rows: s[i].update(idle=value)


refused("busy before", "idle before or after the round under the floor", idle_at(0, 89.9))
refused("busy during", "idle during the round under the during floor", idle_at(1, 50.0))
refused("busy after", "idle before or after the round under the floor", idle_at(-1, 89.0))
refused("a before sample between the two floors", "idle before or after the round under the floor", idle_at(0, 80.0))
refused("an after sample between the two floors", "idle before or after the round under the floor", idle_at(-1, 80.0))
refused("a during sample just under the during floor", "idle during the round under the during floor", idle_at(2, 69.9))
between = copy.deepcopy(got["idle"])
between["samples"][1]["idle"] = 80.0
try:
    samples.check_round("ios", rows, 2, between, floor, during_floor)
except ValueError as e:
    red.append(f"a during sample between the two floors: check_round refused it: {e}")
at_the_floors = copy.deepcopy(got["idle"])
at_the_floors["samples"][0]["idle"], at_the_floors["samples"][1]["idle"] = floor, during_floor
try:
    samples.check_round("ios", rows, 2, at_the_floors, floor, during_floor)
except ValueError as e:
    red.append(f"samples exactly at their floors: check_round refused them: {e}")
# an Android round for the writer below, with a during sample between the two platforms' during floors
(work / "android.idle").write_text((work / "ios.idle").read_text().replace("during 93.0", "during 60.0"))
(work / "android.jsonl").write_text("".join(json.dumps(dict(r, label=r["label"].replace("ios.", "android."))) + "\n" for r in rows))
refused("no after sample", "not one before, those during, one after", lambda s, idle, rows: s.pop())
refused("no before sample", "not one before, those during, one after", lambda s, idle, rows: s.pop(0))
refused("an after sample that could not be read", "missing or not a percentage", idle_at(-1, None))
refused("a before sample that could not be read", "missing or not a percentage", idle_at(0, None))
refused("a during sample that could not be read", "missing or not a percentage", idle_at(1, None))
refused("idle that is not a number", "missing or not a percentage", idle_at(1, math.nan))
refused("idle that is infinite", "missing or not a percentage", idle_at(1, math.inf))
refused("idle over 100", "missing or not a percentage", idle_at(1, 100.5))
refused("idle under 0", "missing or not a percentage", idle_at(1, -1.0))
refused("nothing during a round of 24 s", "no idle sample during a round of 24 s", lambda s, idle, rows: s.__delitem__(slice(1, -1)))
refused("a round that was not timed", "the round was not timed", lambda s, idle, rows: idle.update(round_seconds=None))
refused("a missing cell", "missing, unexpected or duplicate", lambda s, idle, rows: rows.pop())
refused("a duplicate cell", "missing, unexpected or duplicate", lambda s, idle, rows: rows.append(dict(rows[0])))
refused("a cell without its timing", "missing or invalid timing", lambda s, idle, rows: rows[0].update(total=None))
refused("a cell without spans", "missing or invalid span", lambda s, idle, rows: rows[0].update(spans={}))
for line in red:
    print(f"RED: {line}")
sys.exit(1 if red else 0)
PY

# through the script's own call of the writer, so each platform's during floor reaches its round and the evidence
WORK="$st_dir" SAMPLES="$st_dir/samples.json" SMIX="$ROOT/scripts/dev/perf-device-samples.py" REPS=2
UDID=UDID IOS_RUNTIME="iOS 26" port=5600 IMAGE=android-36
if save_samples 2>"$st_dir/save.err"; then
  python3 - "$SAMPLES" "$IDLE_FLOOR" "$IDLE_FLOOR_DURING_IOS" "$IDLE_FLOOR_DURING_ANDROID" <<'PY' || st_fail=1
import json, sys
written = json.load(open(sys.argv[1]))
floor, ios, android = (float(x) for x in sys.argv[2:])
got = (written["idle_floor"], written["idle_floor_during"])
if got != (floor, {"ios": ios, "android": android}) or len({floor, ios, android}) != 3:
    print(f"RED: the evidence carries floors {got[0]} / {got[1]}, want {floor} / ios {ios}, android {android}")
    sys.exit(1)
PY
else
  st_red "an Android round with a during sample of 60.0, over its floor of $IDLE_FLOOR_DURING_ANDROID: the sample writer refused it: $(tail -1 "$st_dir/save.err")"
fi
cp "$st_dir/android.idle" "$st_dir/ios.idle"
if save_samples 2>"$st_dir/save.err"; then
  st_red "an iOS round with a during sample of 60.0, under its floor of $IDLE_FLOOR_DURING_IOS: the sample writer saved it"
else
  grep -q "ios: idle during the round under the during floor of 70" "$st_dir/save.err" \
    || st_red "an iOS round with a during sample of 60.0: the sample writer refused it for another reason: $(tail -1 "$st_dir/save.err")"
fi
rm -rf "${st_dir:?}"

if [ "$st_fail" = 0 ]; then
  printf 'perf-baseline-on-temp-devices selftest: ok (image choice, idle samples, sample writer)\n'
fi
return "$st_fail"
