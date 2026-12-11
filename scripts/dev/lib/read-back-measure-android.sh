#!/usr/bin/env bash
# Measurements on the emulator taken before a read-back changes, sourced by
# the device job. Every raw adb call goes through read-back-measure-adb.sh,
# so it names the job's serial and first reads that serial's AVD name.
#
# Each measurement prints `MEASURE <id> <field>=<value> ...` lines, one a
# reading, and carries a control that proves the instrument can read the
# other outcome; a control that did not read it prints
# `MEASURE-UNJUDGED <id> <why>` and the readings are not counted.

# the command lines that send their first request to the runner without
# asking /health first: the same commands the CLI tests walk on a port with
# no runner behind it (a test reads this list and holds it to theirs).
# @AVD@ is the emulator, @OUT@ the job's output directory; every line gets
# `--runner-port <port> --json` added
# no-health-lines: begin
NO_HEALTH_LINES=(
  'tap id:fixture_submit --device @AVD@'
  'fill id:fixture_input --text typed --device @AVD@'
  'press-key enter --device @AVD@'
  'scroll id:fixture_submit --direction down --device @AVD@'
  'pinch point:50%,50% --from 1 --to 2 --device @AVD@'
  'rotate-crown 1 --device @AVD@'
  'long-press id:fixture_submit --device @AVD@'
  'drag point:20%,50% point:80%,50% --device @AVD@'
  'hover --away --device @AVD@'
  'window-size 800x600 --device @AVD@'
  'swipe --direction up --device @AVD@'
  'hide-keyboard --device @AVD@'
  'find id:fixture_submit --device @AVD@'
  'wait-for id:fixture_submit --timeout-ms 300 --device @AVD@'
  'tree --device @AVD@'
  'describe --device @AVD@'
  'system-popups --device @AVD@'
  'system-popup-action popup-1 button-1 --device @AVD@'
  'sim screenshot --device @AVD@ @OUT@/shot.png'
  'authoring suggest Submit'
  'authoring capture-tree @OUT@/capture-tree.json'
  'authoring capture-taps --output @OUT@/capture-taps.json'
  'authoring diff-tree @OUT@/baseline.json'
  'authoring sample-tree @OUT@/sample-tree.json --duration-ms 300'
  'sim orientation landscape --device @AVD@'
  'sim notification tap --device @AVD@ --app dev.smix.fixture --title Order'
)
# no-health-lines: end
