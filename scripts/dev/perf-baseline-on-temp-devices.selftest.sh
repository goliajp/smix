#!/usr/bin/env bash
# Sourced by `perf-baseline-on-temp-devices.sh --selftest`. Two things the
# script decides without a device: which system image the temporary AVD
# is made from, and whether a run's load readings let it be judged.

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

st_rc=0
st_said="$(judge_load 3.6 1.0)" || st_rc=$?
[ "$st_rc" = 2 ] || st_red "load1 3.6 at the start: judge_load exited $st_rc, want 2"
case "$st_said" in *"3.6"*"1.0"*) ;; *) st_red "the readings are not both in the sentence — it said: $st_said" ;; esac
st_rc=0
st_said="$(judge_load 1.0 3.01)" || st_rc=$?
[ "$st_rc" = 2 ] || st_red "load1 3.01 at the end: judge_load exited $st_rc, want 2"
st_rc=0
judge_load 2.5 3 >/dev/null || st_rc=$?
[ "$st_rc" = 0 ] || st_red "load1 2.5 / 3 is within the ceiling of 3: judge_load exited $st_rc, want 0"
st_rc=0
judge_load "" 1.0 >/dev/null || st_rc=$?
[ "$st_rc" = 2 ] || st_red "no start reading: judge_load exited $st_rc, want 2"

if [ "$st_fail" = 0 ]; then
  printf 'perf-baseline-on-temp-devices selftest: ok (image choice, load readings)\n'
fi
return "$st_fail"
