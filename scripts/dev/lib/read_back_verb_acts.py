"""What is sent to show each cell of the verb table on the fixture apps, and
what of the screen must have changed after it."""

from dataclasses import dataclass, field

IOS_LIST_UP = {"fromNx": 0.5, "fromNy": 0.75, "toNx": 0.5, "toNy": 0.45}
FINGER = {"holdMs": 100, "durationMs": 600, "releaseMs": 100}
NOT_THERE = "zzqqxx nowhere"


@dataclass
class Act:
    verb: str
    # (route, body): `at` puts the middle of that element into the body as nx, ny
    raw: list = field(default_factory=list)
    # words of one smix command, or a flow's steps
    cli: tuple = ()
    flow: str = ""
    at: str = ""
    # how far down that element: another window may lie over its middle
    down: float = 0.5
    # the text is on the screen this many times, and the runner is to say so
    times: int = 1
    # the part of the screen's state that shows the verb was carried out; empty when the fixture cannot show it
    shows: str = ""
    wants: object = None  # of the state after: whether it is what the verb leaves
    # what is done first; not part of the reading
    first: tuple = ()
    screen: str = ""
    # a refusal on a device without this says nothing of the cell
    needs: str = ""


def refusals(screen: str = "", target: str = "text:nothing") -> dict:
    """each verb some system refuses, sent as if it could be carried out"""
    return {a.verb: a for a in (
        Act("rotate_crown", [("/rotate-crown", {"rotations": 1})], ("rotate-crown", "1"), screen=screen),
        Act("mouse", [("/mouse-at-norm-coord", {"kind": "hover", "nx": 0.5, "ny": 0.5})], ("hover", target), screen=screen),
        Act("set_window_size", [("/window-size", {"widthDp": 800, "heightDp": 600})], ("window-size", "800x600", "--app", "{app}"), screen=screen),
        Act("window_bounds", [("/window-bounds", {})], ("sim", "screenshot", "{out}/window.png", "--window", "--app", "{app}"), screen=screen),
        Act("set_text", [], ("fill", target, "--text", "abc", "--set-text"), screen=screen),
        Act("press_key_combo", [], ("press-key", "cmd+a"), screen=screen),
        Act("drag", [("/drag-at-norm-coord", {**IOS_LIST_UP, **FINGER})], ("drag", "point:50%,75%", "point:50%,45%"), screen=screen),
        Act("swipe_at_norm_coord", [("/swipe-at-norm-coord", IOS_LIST_UP)], ("swipe", "--from", "50%,75%", "--to", "50%,45%"), screen=screen),
        Act("find_text_by_ocr", [("/find-text-by-ocr", {"text": "Press", "locales": ["en"], "recognition_level": "accurate"})], ("find", "ocrText:Press"), screen=screen),
    )}


def ocr(text: str, screen: str = "", times: int = 1) -> Act:
    body = {"text": text, "locales": ["en"], "recognition_level": "accurate"}
    return Act("find_text_by_ocr", [("/find-text-by-ocr", body)], ("find", f"ocrText:{text}"), screen=screen, times=times)


def list_acts(screen: str = "") -> list:
    """a finger over a list, there and back"""
    back = {"fromNx": 0.5, "fromNy": 0.45, "toNx": 0.5, "toNy": 0.75}
    return [
        Act("drag", [("/drag-at-norm-coord", {**IOS_LIST_UP, **FINGER})], ("drag", "point:50%,45%", "point:50%,75%"), shows="row", screen=screen),
        # the direction is what is to be seen, and the list stands at its top
        Act("swipe_once", [("/swipe-once", {"direction": "down"}), ("/swipe-once", {"direction": "up"})], shows="row", screen=screen),
        Act("swipe_at_norm_coord", [("/swipe-at-norm-coord", IOS_LIST_UP), ("/swipe-at-norm-coord", back)],
            ("swipe", "--from", "50%,75%", "--to", "50%,45%"), shows="row", screen=screen)]


def ios() -> list:
    no = refusals(target="id:fixture-input")
    return [no[v] for v in ("rotate_crown", "mouse", "set_window_size", "window_bounds", "set_text")] + [
        ocr("nothing submitted"),
        # the title of the screen and a line of its list
        ocr("smix fixture", times=2),
        Act("double_tap_at_norm_coord", [("/tap-at-norm-coord", {"doubleTap": True})], flow="- doubleTapOn: { id: fixture-doubletap }", at="fixture-doubletap", shows="fixture-doubletap"),
        Act("long_press_at_norm_coord", [("/tap-at-norm-coord", {"holdMs": 1000})], ("long-press", "id:fixture-longpress", "--duration-ms", "1000"),
            at="fixture-longpress", shows="fixture-longpress-count"),
        *list_acts(),
        # delete takes one letter of `abc`, and all of it once cmd+a has selected it
        Act("press_key_combo", cli=("press-key", "cmd+a"), shows="fixture-input", wants=lambda s: s.get("fixture-input") not in ("abc", "ab", None),
            first=(("sim", "settings", "hardware-keyboard=on"), ("!fresh",), ("fill", "id:fixture-input", "--text", "abc")))]


def android() -> list:
    desk, press, rows, words = ".DesktopActivity", ".PressActivity", ".ScrollActivity", ".TextActivity"
    window = "a desktop window"
    return [
        refusals(desk)["rotate_crown"],
        Act("mouse", [("/mouse-at-norm-coord", {"kind": "hover"})], ("hover", "id:desk_button"), at="desk_hover_row", down=0.85, shows="desk_hover_state+desk_button", screen=desk),
        Act("set_window_size", [("/window-size", {"package": "{app}", "widthDp": 839, "heightDp": 768})], ("window-size", "700x600", "--app", "{app}"),
            shows="desk_window", screen=desk, needs=window),
        Act("window_bounds", [("/window-bounds", {"package": "{app}"})], ("sim", "screenshot", "{out}/window.png", "--window", "--app", "{app}"), screen=desk, needs=window),
        Act("press_key_combo", [("/press-key-combo", {"key": "B", "ctrl": True})], ("press-key", "ctrl+k"), shows="desk_keys", screen=desk,
            wants=lambda s: s.get("desk_keys", "").rsplit("+", 1)[-1] in ("B", "K")),
        Act("drag", [("/drag-at-norm-coord", {"toNx": 0.6, "toNy": 0.9, **FINGER})], ("drag", "id:desk_drag", "point:40%,85%"), at="desk_drag", shows="desk_drag", screen=desk),
        ocr("hover row", desk),
        Act("set_text", [("/input-text", {"text": "raw words", "budgetMs": 10000, "method": "setText"})], ("fill", "id:fixture_text_input", "--text", "cli words", "--set-text"),
            shows="fixture_text_input", screen=words, first=(("tap", "id:fixture_text_input"),)),
        Act("double_tap_at_norm_coord", [("/double-tap-at-norm-coord", {})], flow="- doubleTapOn: { id: press_cdouble }", at="press_cdouble", shows="press_counts", screen=press,
            wants=lambda s: s.get("press_counts", "").split(" cdouble ")[-1] not in ("", "0")),
        Act("long_press_at_norm_coord", [("/long-press-at-norm-coord", {"durationMs": 1000})], ("long-press", "id:press_ccombined", "--duration-ms", "1000"),
            at="press_ccombined", shows="press_counts", screen=press, wants=lambda s: " clong 0" not in s.get("press_counts", " clong 0")),
        *list_acts(rows)[1:]]


def tvos() -> list:
    no = refusals(target="id:tv-middle")
    return [*(no[v] for v in no if v != "find_text_by_ocr"), ocr("Middle"),
            Act("swipe_once", [("/swipe-once", {"direction": "right"}), ("/swipe-once", {"direction": "left"})], shows="focus"),
            Act("double_tap_at_norm_coord", [("/tap-at-norm-coord", {"doubleTap": True})], flow="- doubleTapOn: { id: tv-right }", at="tv-middle", shows="tv-count"),
            Act("long_press_at_norm_coord", [("/tap-at-norm-coord", {"holdMs": 1000})], ("long-press", "id:tv-middle", "--duration-ms", "1000"), at="tv-middle")]


def watchos() -> list:
    no = refusals(target="id:watch-press")
    return [*(no[v] for v in ("mouse", "set_window_size", "window_bounds", "set_text", "press_key_combo", "find_text_by_ocr")),
            Act("double_tap_at_norm_coord", [("/tap-at-norm-coord", {"doubleTap": True})], flow="- doubleTapOn: { id: watch-press }", at="watch-press", shows="watch-count"),
            Act("long_press_at_norm_coord", [("/tap-at-norm-coord", {"holdMs": 1000})], ("long-press", "id:watch-press", "--duration-ms", "1000"), at="watch-press"),
            Act("rotate_crown", [("/rotate-crown", {"rotations": 1})], ("rotate-crown", "-1"), shows="row"),
            *list_acts()]


ACTS = {"ios": ios, "android": android, "tvos": tvos, "watchos": watchos}
