# A1 — --force-key-events changes how the characters are sent, never where.
#
# Three runs, each judged from the requests the recorder saw during it.
# A1a and A1b run the same flow, which types where focus is with no
# selector, with and without the flag: only the flag decides whether
# /input-text carries Input-Dispatch-Mode: key-events. A1c names a field
# that is not there, with the flag: the typing step itself runs and fails
# as not found, and nothing that types or clears is sent; a run that
# stopped at an earlier step cannot judge it. The flag once skipped that look
# and typed into whatever held focus, and this gate passed on exactly that.

A1_FOCUS_FLOW="$SCRIPT_DIR/android-behaviour/force-key-events.yaml"
A1_ABSENT_FLOW="$SCRIPT_DIR/android-behaviour/named-field-absent.yaml"
A1_VERDICT="$SCRIPT_DIR/android-a1-verdict.py"

# The first row of the next run: rows already in the wire log are earlier runs'.
wire_rows() { grep -c . "$WIRE" || true; }

settings_home
from="$(wire_rows)"
run_flow with-flag "$A1_FOCUS_FLOW" --force-key-events \
  || die "A1a: the flow failed WITH --force-key-events. Log: $WORK/with-flag.log"
python3 "$A1_VERDICT" "$WIRE" "$from" with-flag || die "A1a: see above. Wire log: $WIRE"

settings_home
from="$(wire_rows)"
run_flow without-flag "$A1_FOCUS_FLOW" \
  || die "A1b: the flow failed WITHOUT --force-key-events. Log: $WORK/without-flag.log"
python3 "$A1_VERDICT" "$WIRE" "$from" without-flag || die "A1b: see above. Wire log: $WIRE"

settings_home
from="$(wire_rows)"
if run_flow absent-field "$A1_ABSENT_FLOW" --force-key-events; then
  die "A1c: a flow naming a field that is not on screen PASSED with
  --force-key-events: the text went wherever focus was. Log: $WORK/absent-field.log"
fi
python3 "$A1_VERDICT" "$WIRE" "$from" absent-field "$WORK/absent-field.log" "$A1_ABSENT_FLOW" \
  || die "A1c: see above. Wire log: $WIRE, run log: $WORK/absent-field.log"
