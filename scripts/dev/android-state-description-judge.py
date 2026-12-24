#!/usr/bin/env python3
"""Hold what smix read of the state-words screen against what the screen says.

android-state-description-e2e.sh leaves one directory for each way smix reads
an Android app: `probe`, the fixture that carries the probe, and `a11y`, the
same app without it. In each is what the command line answered, stdout in
`<name>.json` and the exit code in `<name>.rc`:

  tree    the screen before anything touched it
  state   `find text:3 of 5`, a state's words
  tap     a tap on the row that says Wi-Fi and is On
  fill    a fill that names the form, which leads to the one field in it
  filled  the tree after that
  row     a fill that names the Wi-Fi row by its words; it is no field
  last    the tree after that

What the system's own Switch and CheckBox say is Android's to choose, so the
words are printed and held to one thing: both ways read the same.

Usage: android-state-description-judge.py <dir>
Exit: 0 everything is as the screen says, 1 something is not.
"""

import json
import os
import sys

from _mcp_looks import nodes

ROADS = {"probe": "semantics", "a11y": "a11y"}
TYPED = "Osaka"

STATES = {"words_steps": "3 of 5", "words_chalf": "half"}
# a field's `value` is what it holds: each of these is empty and says a state
FIELDS = {"words_field": "half", "words_field_no_input": "closed", "words_coff": "Empty"}
SYSTEM = ("words_switch", "words_check")
SYSTEM_READS = SYSTEM + ("words_ctoggle",)


class NotThere(Exception):
    pass


def answer(road_dir, name):
    """(exit code, the JSON printed) of one command."""
    try:
        with open(os.path.join(road_dir, name + ".rc"), encoding="utf-8") as f:
            code = int(f.read())
        with open(os.path.join(road_dir, name + ".json"), encoding="utf-8") as f:
            return code, json.load(f)
    except (OSError, ValueError) as e:
        raise NotThere(f"{name} was not answered: {e}") from e


def tree(road_dir, name, source):
    code, said = answer(road_dir, name)
    if code != 0:
        raise NotThere(f"{name} exited {code}: {json.dumps(said)[:300]}")
    if said["source"] != source:
        raise NotThere(f"{name} was read through {said['source']}, not {source}")
    return list(nodes(said["root"]))


def named(all_nodes, wanted, key="identifier"):
    found = [n for n in all_nodes if n.get(key) == wanted]
    if len(found) != 1:
        raise NotThere(f"{len(found)} elements have the {key} {wanted!r}")
    return found[0]


def values_are_states(road_dir, source):
    screen = tree(road_dir, "tree", source)
    for element, state in STATES.items():
        value = named(screen, element).get("value")
        if value != state:
            yield f"{element} says {state!r} and its value is {value!r}"
    row = named(screen, "Wi-Fi", "text")
    if row.get("value") != "On":
        yield f"the Wi-Fi row says 'On' and its value is {row.get('value')!r}"
    for element, state in FIELDS.items():
        value = named(screen, element).get("value")
        if value:
            yield f"{element} is an empty field and its value is {value!r} (its state is {state!r})"


def a_state_is_found_by_its_words(road_dir, _source):
    code, said = answer(road_dir, "state")
    if code != 0 or said.get("exists") is not True:
        yield f"'text:3 of 5' was not found: exit {code}, {json.dumps(said)[:200]}"


def the_row_is_tapped(road_dir, _source):
    code, said = answer(road_dir, "tap")
    if code != 0 or said.get("verified") is not True:
        yield f"the tap on 'text:Wi-Fi' is not verified: exit {code}, {json.dumps(said)[:400]}"


def the_form_leads_to_its_field(road_dir, source):
    code, said = answer(road_dir, "fill")
    if code != 0 or said.get("verified") is not True:
        yield f"'fill id:words_form' is not verified: exit {code}, {json.dumps(said)[:400]}"
    yield from the_form_holds(tree(road_dir, "filled", source), "after the fill of the form")


def the_form_holds(screen, when):
    for element, holds in (("words_form_field", TYPED), ("words_form_pick", "Japan")):
        text = named(screen, element).get("text")
        if text != holds:
            yield f"{element} reads {text!r}, not {holds!r}, {when}"


def the_row_is_found_by_its_words_and_is_no_field(road_dir, source):
    code, said = answer(road_dir, "row")
    if code == 0:
        yield f"a fill of the Wi-Fi row was carried out: {json.dumps(said)[:300]}"
    message = str(said.get("message"))
    # the runner's word that it saw what was tapped, which it knows by the
    # words the host sent: with those hidden behind the state it says that
    # what was tapped is not on the screen
    if "did not put the keyboard focus inside what it matched" not in message:
        yield f"the fill of the Wi-Fi row does not say the row was matched and took no focus: {message[:400]}"
    yield from the_form_holds(tree(road_dir, "last", source), "after the fill of the Wi-Fi row")


RULES = (
    values_are_states,
    a_state_is_found_by_its_words,
    the_row_is_tapped,
    the_form_leads_to_its_field,
    the_row_is_found_by_its_words_and_is_no_field,
)


def system_words(work):
    """What the controls the system words say, by way of reading."""
    said = {}
    for road, source in ROADS.items():
        try:
            screen = tree(os.path.join(work, road), "tree", source)
            said[road] = {e: named(screen, e).get("value") for e in SYSTEM_READS}
        except NotThere:
            said[road] = None
    return said


def main(argv):
    if len(argv) != 1:
        print(__doc__, file=sys.stderr)
        return 2
    wrong, held = [], 0
    for road, source in ROADS.items():
        for rule in RULES:
            try:
                found = list(rule(os.path.join(argv[0], road), source))
            except NotThere as e:
                found = [str(e)]
            held += not found
            print(f"  {'WRONG' if found else 'ok   '} {road}: {rule.__name__.replace('_', ' ')}")
            wrong += [f"{road}: {f}" for f in found]
    words = system_words(argv[0])
    for element in SYSTEM_READS:
        said = {road: row and row[element] for road, row in words.items()}
        print(f"  read  {element}: " + ", ".join(f"{road} {json.dumps(v)}" for road, v in said.items()))
        if element in SYSTEM and all(words.values()) and len(set(said.values())) != 1:
            wrong.append(f"{element} says {said}: the two ways differ")
    print("\n".join(f"  WRONG {w}" for w in wrong))
    print(f"state words: {held} of {len(ROADS) * len(RULES)} rules held")
    return 1 if wrong else 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
