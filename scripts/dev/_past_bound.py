"""The iOS cut past a tap by id's bound, held to the runner's number and
the host's wait, and the iOS bound of a launch read. Part of
`runner-waits-fit-the-host.py`."""

from __future__ import annotations

import os
import re

from _kotlin_reading import code_only

TABLE = "crates/smix-runner-client/src/route_limits.rs"
LAUNCHED = "swift-bridge/Sources/SmixRunnerCore/AppLaunchedRoute.swift"
PAST_BOUND = "swift-bridge/Sources/SmixRunnerCore/PastBound.swift"
WAITS = "crates/smix-runner-client/src/route_limits/waits.rs"
MARGIN = "crates/smix-runner-client/src/input_text/timed.rs"


def read(root: str, rel: str) -> str:
    with open(os.path.join(root, rel), encoding="utf-8") as fh:
        return fh.read()


def swift_number(root: str, rel: str, name: str) -> int | str | None:
    """`static let name: Int = n` read to the end of its line: the number,
    "nil", or None when it is written any other way or not once."""
    found = re.findall(
        rf"^\s*(?:public )?static let {name}: Int\?? = (nil|\d[\d_]*)[ \t]*$", code_only(read(root, rel)), re.M
    )
    if len(found) != 1:
        return None
    return "nil" if found[0] == "nil" else int(found[0].replace("_", ""))


def past_bound(root: str, host: dict[str, int]) -> list[str]:
    """The iOS cut past a tap by id's bound, against the runner and the host's wait."""
    limit, room = host["IOS_TAP_BY_ID_PAST_BOUND_MS"], host["IOS_TAP_BY_ID_PRESS_ROOM_MS"]
    said = swift_number(root, PAST_BOUND, "pastBoundMs")
    if said is None or said == "nil":
        return [f"tap parts: pastBoundMs of {PAST_BOUND} could not be read"]
    if said != limit:
        return [f"tap parts: {PAST_BOUND} has pastBoundMs = {said} and {TABLE} has IOS_TAP_BY_ID_PAST_BOUND_MS = {limit}"]
    body = re.search(r"pub fn tap_by_id_longest\([^)]*\) -> Duration \{(.*?)\n\}", code_only(read(root, WAITS)), re.S)
    waited = body and re.search(r"IOS_TAP_BY_ID_PAST_BOUND_MS\s*\.max\(\s*ANDROID_TAP_AFTER_POLL_MS\s*\)", body.group(1))
    if not waited:
        return [f"tap parts: tap_by_id_longest of {WAITS} does not wait by IOS_TAP_BY_ID_PAST_BOUND_MS"]
    margin = re.search(r"const ANSWER_MARGIN: Duration = Duration::from_secs\((\d+)\);", read(root, MARGIN))
    if not margin:
        return [f"tap parts: ANSWER_MARGIN of {MARGIN} could not be read"]
    past = max(limit, host["ANDROID_TAP_AFTER_POLL_MS"]) + host["XCUI_STALL_MS"] + 1000 * int(margin.group(1))
    if past < limit + room:
        return [
            f"tap parts: the host waits {past} ms past a tap by id's bound and the iOS runner may go on "
            f"for IOS_TAP_BY_ID_PAST_BOUND_MS = {limit} and its press for IOS_TAP_BY_ID_PRESS_ROOM_MS = {room}"
        ]
    return []


def launch_read(root: str, host: dict[str, int]) -> list[str]:
    """When the iOS runner answers a launch read at the latest, against the table,
    and the whole look inside it."""
    names = ("answerWithinMs", "lookForMs", "promptMs")
    if not os.path.isfile(os.path.join(root, LAUNCHED)):
        return [f"launch read: {LAUNCHED} missing"]
    said = [swift_number(root, LAUNCHED, n) for n in names]
    for n, v in zip(names, said):
        if v is None or v == "nil":
            return [f"launch read: {n} of {LAUNCHED} could not be read"]
    within, look, prompt = said
    if "APP_LAUNCHED_MS" not in host:
        return [f"launch read: APP_LAUNCHED_MS could not be read from {TABLE}"]
    if within != host["APP_LAUNCHED_MS"]:
        return [f"launch read: {LAUNCHED} has answerWithinMs = {within} and {TABLE} has APP_LAUNCHED_MS = {host['APP_LAUNCHED_MS']}"]
    if look + prompt >= within:
        return [f"launch read: a whole look may end {look + prompt} ms after the request and {LAUNCHED} answers at {within}"]
    return []
