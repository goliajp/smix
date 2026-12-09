# The selftest of device-e2e-tier.sh, sourced by `device-e2e-tier.sh
# --selftest` once its functions are defined. No device is touched.
# shellcheck shell=bash
fails=0
check() { # label expected-exit expected-substring input
  local label="$1" want_rc="$2" want_sub="$3" input="$4"
  local out rc
  out="$(printf '%s\n' "$input" | e2e_verdict)" && rc=0 || rc=$?
  if [ "$rc" -ne "$want_rc" ]; then
    echo "device-e2e-tier selftest: $label — exit $rc, wanted $want_rc" >&2
    fails=$((fails + 1))
  fi
  case "$out" in
    *"$want_sub"*) ;;
    *) echo "device-e2e-tier selftest: $label — output lacks '$want_sub': $out" >&2
       fails=$((fails + 1)) ;;
  esac
}

check "everything drove" 0 "DROVE 3/3" "$(printf 'a drove\nb drove\nc drove')"
check "some skipped, rest drove" 0 "DROVE 2/3" "$(printf 'a drove\nb skip\nc drove')"
# The one this exists for.
check "everything skipped" 1 "NOTHING DRIVEN" "$(printf 'a skip\nb skip\nc skip')"
check "a failure is not hidden by skips" 1 "FAIL b" "$(printf 'a skip\nb fail\nc skip')"
check "a skipped script is named" 0 "skip b" "$(printf 'a drove\nb skip')"
check "nothing at all" 1 "NOTHING DRIVEN" ""
count_check() { # label expected-exit listed results
  local out rc
  out="$(e2e_count_check "$3" "$4")" && rc=0 || rc=$?
  if [ "$rc" -ne "$2" ]; then
    echo "device-e2e-tier selftest: $1 — exit $rc, wanted $2: $out" >&2
    fails=$((fails + 1))
  fi
}
count_check "every placed script reported" 0 3 "$(printf 'a drove\nb drove\nc skip')"
# A lane that died in the background left its scripts out entirely.
count_check "a lane that died took scripts with it" 1 3 "$(printf 'a drove\nb drove')"

# The classification itself, which is where the reading used to be
# wrong. Each of these was a real misreading: a passing script whose
# log mentions SKIP counted as skipped, and a script that could not
# judge had no way to say so.
state_check() { # label rc expected
  local got
  got="$(e2e_state "$2")"
  if [ "$got" != "$3" ]; then
    echo "device-e2e-tier selftest: $1 — exit $2 read as $got, wanted $3" >&2
    fails=$((fails + 1))
  fi
}
state_check "a script that drove and passed" 0 drove
state_check "a script that could not judge" 2 skip
state_check "a script that failed" 1 fail
state_check "a script killed by a signal" 143 fail

# Whether the Android device can show an app at all. Each input is what
# the device reported on 2026-09-26 or the healthy baseline.
screen_check() { # label expected-substring(empty = healthy) wake keyguard systemui anr
  local got
  got="$(e2e_android_screen_problem "$3" "$4" "$5" "$6")"
  if [ -z "$2" ] && [ -n "$got" ]; then
    echo "device-e2e-tier selftest: $1 — a healthy screen was called '$got'" >&2
    fails=$((fails + 1))
  elif [ -n "$2" ]; then
    case "$got" in
      *"$2"*) ;;
      *) echo "device-e2e-tier selftest: $1 — said '$got', wanted '$2'" >&2
         fails=$((fails + 1)) ;;
    esac
  fi
}
screen_check "a healthy device" "" Awake false 734 ""
screen_check "system UI gone" "system UI is not running" Awake true "" ""
screen_check "a not-responding dialog" "com.android.systemui isn't responding" Awake false 734 com.android.systemui
screen_check "display off" "display is off" Asleep false 734 ""
screen_check "lock screen" "lock screen is showing" Awake true 734 ""
screen_check "nothing could be read" "could not read" "" "" "" ""

# A failure says why where it is read: its exit code, its last line,
# and where the rest of its output went.
E2E_LOG_DIR="$(mktemp -d)"
trap 'rm -rf "${E2E_LOG_DIR:?}"' EXIT
printf '#!/usr/bin/env bash\necho first line\necho the last thing it said\nexit 7\n' \
  > "$E2E_LOG_DIR/stub-e2e.sh"
one_out="$(run_one "$E2E_LOG_DIR/stub-e2e.sh" 2>"$E2E_LOG_DIR/err")" || true
one_err="$(cat "$E2E_LOG_DIR/err")"
case "$one_err" in
  *"[stub-e2e] FAIL exit 7 — the last thing it said (log $E2E_LOG_DIR/device-e2e-stub-e2e.log)"*) ;;
  *) echo "device-e2e-tier selftest: a failure's stderr lacks its exit, last line and log: $one_err" >&2
     fails=$((fails + 1)) ;;
esac
if [ "$one_out" != "stub-e2e fail 7" ]; then
  echo "device-e2e-tier selftest: run_one printed '$one_out', wanted 'stub-e2e fail 7'" >&2
  fails=$((fails + 1))
fi
check "a failure names its exit and log" 1 \
  "FAIL b (exit 7, log $E2E_LOG_DIR/device-e2e-b.log)" "$(printf 'a drove 0\nb fail 7')"
rm -rf "${E2E_LOG_DIR:?}"

if [ "$fails" -ne 0 ]; then
  echo "device-e2e-tier selftest: FAIL ($fails)" >&2
  exit 1
fi
echo "device-e2e-tier selftest: 20 cases pass — a count, every placed script reported, the verdict, what each exit code means, and whether a screen can show an app"
exit 0
