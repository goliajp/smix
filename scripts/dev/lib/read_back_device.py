"""What the measurements ask of the one device their job booted, on top of
read_back_rounds: smix commands on it, its runner's routes, the guest of an
emulator, and the app's own words on the screen.

Needs SMIX, OUT, DEVICE (a simulator's UDID or the emulator's serial) and,
where a runner is asked, PORT. An emulator's guest is reached with ADB
(default `adb`) and only while its console names AVD.
"""

import json
import os
import re
import time

from read_back_rounds import TIMED_OUT, Answer, ask, load1, node_of, now_ms, says_absent, seconds_left, smix, walk, words_of


def device() -> str:
    return os.environ["DEVICE"]


def bound(secs: float) -> float:
    """no command goes on past the time the job gave"""
    return max(1, min(secs, seconds_left()))


def on(tag: str, secs: float, *words: str) -> Answer:
    """a smix command on the device; `--device` stands after the verb's own words"""
    words = list(words)
    at = next((i for i, w in enumerate(words) if w.startswith("--")), len(words))
    return smix(tag, bound(secs), *words[:at], "--device", device(), *words[at:])


def act(tag: str, secs: float, *words: str) -> Answer:
    """the same through the runner on PORT"""
    words = list(words)
    at = next((i for i, w in enumerate(words) if w.startswith("--")), len(words))
    return on(tag, secs, *words[:at], "--runner-port", os.environ["PORT"], *words[at:])


def asked(tag: str, route: str, body=None, secs: float = 40) -> tuple:
    """(HTTP status or 0, the object the runner answered or {}); its raw words stay in <tag>.out"""
    secs = bound(secs)
    data = [] if body is None else ["-X", "POST", "-H", "Content-Type: application/json", "--data", json.dumps(body)]
    a = ask(tag, secs, ["curl", "-sS", "-m", str(secs - 0.5), "-w", "\n%{http_code}", *data, f"http://127.0.0.1:{os.environ['PORT']}{route}"])
    text, _, status = a.out.rpartition("\n")
    try:
        said = json.loads(text)
    except ValueError:
        said = {}
    return (int(status) if a.rc == 0 and status.strip().isdigit() else 0), said if isinstance(said, dict) else {}


def tree(tag: str, secs: float = 30) -> dict:
    """the runner's tree; {} when it was not read"""
    said = act(tag, secs, "tree").said
    return said.get("root", said)


def text_of(root: dict, ident: str) -> str:
    return words_of(node_of(root, ident)) if root else ""


def until(tag: str, secs: float, wanted):
    """trees, one after another, until `wanted(root)` is truthy; (that value, the last tree)"""
    end, root, n = time.time() + secs, {}, 0
    while True:
        n += 1
        root = tree(f"{tag}-{n:02d}")
        got = wanted(root) if root else None
        if got or time.time() >= end:
            return got, root
        time.sleep(0.3)


def shown_kinds(root: dict, *kinds: int) -> list:
    """the elements of these XCUITest types that have a part on the screen"""
    whole = root.get("bounds") or {}
    return [n for n in walk(root) if n.get("elementTypeRaw") in kinds and overlaps(n.get("bounds"), whole)]


def overlaps(a, b) -> bool:
    return bool(a and b and a["w"] > 0 and a["h"] > 0 and a["x"] < b["x"] + b["w"] and b["x"] < a["x"] + a["w"] and a["y"] < b["y"] + b["h"] and b["y"] < a["y"] + a["h"])


def minimized_setting(tag: str) -> str:
    """AutomaticMinimizationEnabled of the simulator: with it on, the software keyboard does not come up"""
    a = ask(tag, bound(15), ["xcrun", "simctl", "spawn", device(), "defaults", "read", "com.apple.keyboard.preferences", "AutomaticMinimizationEnabled"])
    if a.rc == 0:
        return a.out.strip()
    return "absent" if says_absent(a.err) else "unread"


def why_of(a: Answer) -> dict:
    """what a refused or failed command says: its cause and its words"""
    said = a.said
    return {"cause": said.get("cause"), "words": said.get("message") or said.get("why") or a.last_words}


def guest(tag: str, secs: float, *words: str) -> Answer:
    """one adb call to the emulator, sent only while its console answers the job's AVD"""
    adb, serial = os.environ.get("ADB", "adb"), device()
    if words != ("get-state",):
        named = ask(f"{tag}-avd", bound(6), [adb, "-s", serial, "emu", "avd", "name"])
        said = named.out.split()
        if named.rc != 0 or not said or said[0] != os.environ["AVD"]:
            at = now_ms()
            return Answer("not-sent", "", f"{serial} names {said[:1] or 'nothing'}, not {os.environ['AVD']}", at, at)
    return ask(tag, bound(secs), [adb, "-s", serial, *words])


def guest_state(tag: str) -> dict:
    """adb's word for the serial (`absent`: it said there is none; `unread`: it did not answer in time) and, while it is
    `device`, how far the guest has come; None: not read. A guest whose services are not up answers a part of it"""
    a = guest(f"{tag}-adb", 5, "get-state")
    row = {"adb": "unread" if a.rc == TIMED_OUT else a.out.strip() if a.rc == 0 else "absent", "user": None, "booted": None, "boot_id": None}
    if row["adb"] == "device":
        a = guest(f"{tag}-guest", 8, "shell", "cat /proc/sys/kernel/random/boot_id; getprop sys.boot_completed; dumpsys user | grep -m1 'Started users state'; true")
        lines = [x.strip() for x in a.out.splitlines()] if a.rc == 0 else []
        if lines and re.fullmatch(r"[0-9a-f-]{36}", lines[0]):
            row["boot_id"] = lines[0]
            row["booted"] = "1" in lines[1:2]
        found = re.search(r"\b0=([A-Z_]+)", a.out)
        row["user"] = found.group(1) if found else None
    return row


__all__ = ["act", "ask", "asked", "bound", "device", "guest", "guest_state", "load1", "minimized_setting", "node_of", "now_ms", "on", "seconds_left",
           "shown_kinds", "smix", "text_of", "tree", "until", "walk", "why_of", "words_of"]
