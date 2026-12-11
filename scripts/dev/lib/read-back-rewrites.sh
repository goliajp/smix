# shellcheck shell=bash
# Sourced by read-back-checks.sh: `fill` into a field that turns what is
# typed into capitals, on the fixture screen made for it.
#
# The field never holds the lower-case text typed, so the read-back sees
# other text, and sees the same other text twice running: the answer is
# ok, not verified, and its `why` says so in the words the read-back uses
# for a field that settled on something else. The tree read afterwards
# is the witness that the field holds the capitals.
#
# Needs what read-back-checks.sh gives (`ask`, `is`, `said`, `pass`,
# `flunk`, `witness`, `app_has`, `field_holds`, `until_ok`), DEV and PORT;
# on iOS `launch_fresh`, on Android AND_APPID.

REWRITE_TYPED="read back lower"
REWRITE_SETTLED="read the same at two looks in a row"

# rewrites_check <AND|IOS>: open the screen, fill the capitals field, judge
# the answer and read the field, then leave the app for the next check to
# launch afresh
rewrites_check() {
  local p="$1" field
  case "$p" in
    AND)
      field=fixture_rw_upper
      ask AND-REWRITE-OPEN 120 tap id:fixture_open_rewriting --device "$DEV" --runner-port "$PORT"
      ;;
    IOS)
      field=rw-upper
      launch_fresh IOS-REWRITE-OPEN -- -rewriting
      ;;
  esac
  until_ok 30 app_has "$field" "" || { flunk "$p-REWRITE" "the screen with $field did not come up :: $SAW"; return 0; }
  ask "$p-REWRITE" 120 fill "id:$field" --text "$REWRITE_TYPED" --device "$DEV" --runner-port "$PORT"
  if [ "$RC" = 0 ] && is "$p-REWRITE" 'r["ok"] is True and r["verified"] is False and a in (r["why"] or "")' "$REWRITE_SETTLED"; then
    pass "$p-REWRITE" "fill id:$field (a field that turns its text into capitals) with \"$REWRITE_TYPED\": exit 0, ok, not verified, and why says the field $REWRITE_SETTLED :: $(said "$p-REWRITE")"
  else
    flunk "$p-REWRITE" "fill id:$field with \"$REWRITE_TYPED\": exit $RC, expected ok, verified false and a why that says \"$REWRITE_SETTLED\" :: $(said "$p-REWRITE")"
  fi
  witness "$p-REWRITE-WITNESS-TREE" same-runner "tree --json reads the field as holding the text in capitals" 15 \
    field_holds "$field" "$(printf '%s' "$REWRITE_TYPED" | tr '[:lower:]' '[:upper:]')"
  case "$p" in
    AND) ask AND-REWRITE-END 90 sim terminate --device "$DEV" --app "$AND_APPID" ;;
    IOS) ask IOS-REWRITE-END 90 sim terminate --device "$DEV" --app "$IOS_APPID" ;;
  esac
}
