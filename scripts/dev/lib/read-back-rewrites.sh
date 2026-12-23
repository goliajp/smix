# shellcheck shell=bash
# Sourced by read-back-checks.sh. The capitals field accepts the same
# input with --reads and fails without it. A tree read witnesses the
# capitals after the second fill.

REWRITE_TYPED="read back lower"
REWRITE_READS="$(printf '%s' "$REWRITE_TYPED" | tr '[:lower:]' '[:upper:]')"

rewrites_reset() {
  case "$1" in
    AND)
      ask AND-REWRITE-RESET-STOP 90 sim terminate --device "$DEV" --app "$AND_APPID"
      [ "$RC" = 0 ] || return 1
      ask AND-REWRITE-RESET-LAUNCH 120 sim launch --device "$DEV" --app "$AND_APPID"
      [ "$RC" = 0 ] || return 1
      ask AND-REWRITE-RESET-OPEN 120 tap id:fixture_open_rewriting --device "$DEV" --runner-port "$PORT"
      ;;
    IOS)
      launch_fresh IOS-REWRITE-RESET -- -rewriting
      ;;
  esac
  [ "$RC" = 0 ]
}

# field_empty <id>: in the tree last read the field is there and holds no text
field_empty() {
  python3 -c '
import json, sys
n = json.loads(sys.argv[1])
sys.exit(1 if n["value"] or n["text"] else 0)' "$(node "$1" raw)"
}

rewrites_check() {
  local p="$1" field held before='r["before"]["chars"] == 0'
  case "$p" in
    AND)
      field=fixture_rw_upper
      ask AND-REWRITE-OPEN 120 tap id:fixture_open_rewriting --device "$DEV" --runner-port "$PORT"
      ;;
    IOS)
      field=rw-upper
      # iOS gives an empty field no value, so the answer has no count for it;
      # it has none either when nothing was read, so the tree has to say empty
      before='(r["before"] is None or r["before"]["chars"] == 0)'
      launch_fresh IOS-REWRITE-OPEN -- -rewriting
      ;;
  esac
  if until_ok 30 app_has "$field" ""; then
    ask "$p-REWRITE" 120 fill "id:$field" --text "$REWRITE_TYPED" --reads "$REWRITE_READS" --device "$DEV" --runner-port "$PORT"
    if [ "$RC" = 0 ] && is "$p-REWRITE" 'r["verified"] is True and r["readOutcome"] == "matched"'; then
      pass "$p-REWRITE" "fill id:$field with --reads: exit 0, verified, matched :: $(whole "$p-REWRITE" json)"
    else
      flunk "$p-REWRITE" "fill id:$field with --reads: exit $RC, expected exit 0, verified, matched :: $(whole "$p-REWRITE" json)"
    fi

    if rewrites_reset "$p" && until_ok 30 app_has "$field" ""; then
      held=""
      if [ "$p" = IOS ] && ! field_empty "$field"; then held="; the tree before it reads $field as $(node "$field" raw)"; fi
      ask "$p-REWRITE-DIFFERS" 120 fill "id:$field" --text "$REWRITE_TYPED" --device "$DEV" --runner-port "$PORT"
      if [ -z "$held" ] && [ "$RC" = 1 ] && is "$p-REWRITE-DIFFERS" 'r["ok"] is False and r["readOutcome"] == "differs" and r["cause"] == "app" and r["read"] == a and '"$before" "$REWRITE_READS"; then
        pass "$p-REWRITE-DIFFERS" "fill id:$field without --reads: exit 1, differs, the app left capitals :: $(whole "$p-REWRITE-DIFFERS" json)"
      else
        flunk "$p-REWRITE-DIFFERS" "fill id:$field without --reads: exit $RC, expected an empty field before, exit 1, differs, cause app and capitals in read$held :: $(whole "$p-REWRITE-DIFFERS" json)"
      fi
    else
      flunk "$p-REWRITE-DIFFERS" "the screen with $field was not reopened before the second fill :: $SAW" "$LAST_ASKED"
    fi
    witness "$p-REWRITE-WITNESS-TREE" same-runner "tree --json reads the field as holding the text in capitals" 15 \
      field_holds "$field" "$REWRITE_READS"
  else
    flunk "$p-REWRITE" "the screen with $field did not come up :: $SAW"
  fi
  case "$p" in
    AND) ask AND-REWRITE-END 90 sim terminate --device "$DEV" --app "$AND_APPID" ;;
    IOS) ask IOS-REWRITE-END 90 sim terminate --device "$DEV" --app "$IOS_APPID" ;;
  esac
}
