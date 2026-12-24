"""The MCP sessions the device scripts drive, step by step, as data.

`mcp-session-driver.py` sends a session and `mcp-session-judge.py` holds the
answers against it, so a step cannot be sent and not judged. The number of
steps is written again in each script that runs one: a step that left this
table would otherwise leave both ends at once.

A step is one `tools/call`. Its `wants` say what its answer has to be:

  refused      the call is refused, and `says` is in the refusal
  verified     the answer's `verified`, where the tool reads its change back
  says         texts that are all in the answer
  is_text      the whole text of the answer
  lists        the answer lists the device as one `smix_use` takes

and `looks` names what is read of the device beside the server (`_mcp_looks`),
before the call and after it; `check` names what the judge holds those to.
`{device}`, `{port}`, `{bundle}` and the like are filled in from the call's
context.
"""

from dataclasses import dataclass, field, replace


@dataclass(frozen=True)
class Step:
    tool: str
    args: dict = field(default_factory=dict)
    says: tuple = ()
    verified: object = None
    refused: bool = False
    is_text: object = None
    lists: bool = False
    arrange: tuple = ()
    looks: tuple = ()
    check: object = None


ANSWERED = False  # `verified: false`: the tool says nothing was read back


def _use(device="{device}", port="{port}", bundle="{bundle}"):
    return Step(
        "smix_use",
        {"udid": device, "port": port, "bundleId": bundle},
        says=(f"driving {device} on port {port}",),
        verified=True,
    )


_DEVICES = Step("smix_devices", lists=True)
_LAUNCH = Step("smix_launch_app", {"bundleId": "{bundle}"}, verified=True)
_RELEASE = Step(
    "smix_release",
    says=("released {device} on port {port}",),
    verified=True,
    looks=("port",),
    check="port_let_go",
)

# every count but the last at zero: one double tap, and no single one
_ONE_DOUBLE_TAP = (
    "vbtn 0 vview 0 vcheck 0 cbtn 0 cclick 0 ctap 0 ccombined 0 clong 0 web 0 "
    "csingle 0 cdouble 1"
)

SESSIONS = {
    # an Android emulator from nothing bound to nothing bound
    "android": (
        _DEVICES,
        _use(),
        _LAUNCH,
        Step("smix_describe", {"compact": True}, says=("fixture_open_code", "fixture_input")),
        Step("smix_tap", {"id": "fixture_open_code"}, verified=True),
        Step(
            "smix_fill",
            {"target": {"id": "fixture_code_email"}, "text": "ada@example.com"},
            verified=True,
        ),
        Step("smix_hide_keyboard", verified=True, looks=("keyboard",), check="keyboard_left"),
        Step("smix_press_key", {"key": "back"}, verified=True, looks=("front",), check="back_to_main"),
        Step(
            "smix_swipe",
            {"direction": "up"},
            verified=ANSWERED,
            arrange=("open:.ScrollActivity",),
            looks=("rows:scroll_row_",),
            check="rows_moved_up",
        ),
        Step(
            "smix_scroll",
            {"target": {"id": "scroll_row_30"}, "direction": "down"},
            says=("scroll_row_30",),
            verified=True,
        ),
        Step(
            "smix_double_tap",
            {"id": "press_cdouble"},
            verified=ANSWERED,
            arrange=("open:.PressActivity",),
        ),
        Step("smix_assert_visible", {"text": _ONE_DOUBLE_TAP}, says=("visible:",)),
        Step(
            "smix_screenshot",
            {"path": "{work}/screen.png"},
            says=("screenshot:",),
            looks=("png:{work}/screen.png",),
            check="a_whole_png",
        ),
        Step(
            "smix_open_url",
            {"url": "https://example.com"},
            verified=ANSWERED,
            looks=("front:moved",),
            check="another_app_in_front",
        ),
        Step(
            "smix_clear_app_data",
            {"bundleId": "{bundle}"},
            verified=ANSWERED,
            arrange=("plant",),
            looks=("planted", "front"),
            check="planted_file_gone",
        ),
        Step("smix_stop_app", {"bundleId": "{bundle}"}, verified=True),
        _RELEASE,
    ),
    # an iOS simulator, by a client that starts knowing nothing
    "ios": (
        Step("smix_tree", refused=True, says=("smix_use",)),
        _DEVICES,
        _use(),
        Step("smix_find", {"id": "fixture-submit"}, is_text="true"),
        Step("smix_fill", {"target": {"id": "fixture-input"}, "text": "smix"}, verified=True),
        Step("smix_press_key", {"key": "delete"}, verified=ANSWERED),
        # the key is not read back, so what it did is
        Step("smix_assert_visible", {"text": "smi", "timeoutMs": 5000}, says=("visible:",)),
        Step("smix_hide_keyboard", verified=True, looks=("keyboard",), check="keyboard_left"),
        Step("smix_scroll", {"target": {"id": "fixture-doubletap"}}, verified=True),
        Step("smix_double_tap", {"id": "fixture-doubletap"}, verified=ANSWERED),
        Step("smix_assert_visible", {"text": "double taps 1", "timeoutMs": 5000}, says=("visible:",)),
        Step(
            "smix_swipe",
            {"direction": "up"},
            verified=ANSWERED,
            looks=("rows:fixture-row-",),
            check="rows_moved_up",
        ),
        Step("smix_scroll", {"target": {"id": "fixture-row-39"}}, says=("fixture-row-39",), verified=True),
        Step("smix_open_url", {"url": "https://example.com"}, verified=ANSWERED),
        Step("smix_clear_app_data", {"bundleId": "{bundle}"}, verified=True),
        # the session drives the app that was started again
        Step("smix_describe", {"compact": True}, says=("fixture-input",)),
        _RELEASE,
    ),
    # bind, look, act, read back, let go: one short session of each platform
    "android-short": (
        _DEVICES,
        _use(),
        Step("smix_describe", {"compact": True}, says=("fixture_open_code",)),
        Step("smix_tap", {"id": "fixture_open_code"}, verified=True),
        Step(
            "smix_fill",
            {"target": {"id": "fixture_code_email"}, "text": "ada@example.com"},
            verified=True,
        ),
        _RELEASE,
    ),
    "ios-short": (
        _DEVICES,
        _use(),
        Step("smix_describe", {"compact": True}, says=("fixture-input",)),
        Step("smix_fill", {"target": {"id": "fixture-input"}, "text": "smix"}, verified=True),
        _RELEASE,
    ),
    # the data an iOS app wrote is gone, by the tool and by its container
    "ios-clear": (
        _use(),
        _LAUNCH,
        Step(
            "smix_clear_app_data",
            {"bundleId": "{bundle}"},
            verified=True,
            looks=("container:Documents/hk_state.json",),
            check="container_file_gone",
        ),
        Step("smix_describe", {"compact": True}, says=("fixture-input",)),
        _RELEASE,
    ),
    # an Android device nobody commands is given back
    "android-idle": (
        _use(),
        _LAUNCH,
        Step("smix_find", {"id": "fixture_submit"}, is_text="true", looks=("holder", "port"), check="held"),
        Step(
            "smix_find",
            {"id": "fixture_submit"},
            refused=True,
            says=("given back after", "smix_use"),
            arrange=("quiet",),
            looks=("holder", "port"),
            check="given_back",
        ),
    ),
    # an emulator that is off: the refusal says how to start it
    "android-off": (
        Step(
            "smix_use",
            {"udid": "{device}", "bundleId": "{bundle}"},
            refused=True,
            says=("smix sim boot --device {device}",),
        ),
        Step("smix_session_state", says=('"bound": false',)),
    ),
    # the same screen, read by a tool and by the command line
    "same-screen": (
        _use(),
        _LAUNCH,
        Step("smix_tree", looks=("tree",), check="same_tree"),
        Step("smix_find", {"id": "fixture_submit"}, looks=("find:id:fixture_submit",), check="same_find"),
        Step("smix_find", {"text": "Compose screen"}, looks=("find:text:Compose screen",), check="same_find"),
        # one that is not there, so an answer that is always true is seen
        Step("smix_find", {"id": "no_such_row"}, looks=("find:id:no_such_row",), check="same_find"),
        _RELEASE,
    ),
    # one server, an iOS simulator and then an Android emulator: moving to the
    # second gives the first one up, and the release gives up the second
    "moves": (
        replace(_use("{ios}", "{ios_port}", "{ios_bundle}"), looks=("both",)),
        replace(_use(), looks=("both",), check="first_let_go"),
        replace(_RELEASE, looks=("both",), check="second_let_go"),
    ),
}


def filled(value, ctx):
    """`value` with every `{name}` in its texts taken from `ctx`; a text that
    is one name alone keeps the type of what it names, so a port is a number."""
    if isinstance(value, dict):
        return {k: filled(v, ctx) for k, v in value.items()}
    if isinstance(value, (list, tuple)):
        return type(value)(filled(v, ctx) for v in value)
    if not isinstance(value, str):
        return value
    for name, said in ctx.items():
        if value == "{" + name + "}":
            return said
        value = value.replace("{" + name + "}", str(said))
    return value


# the ids the handshake takes; the first step's follows
INITIALIZE, TOOLS_LIST = 1, 2


def id_of(index):
    return TOOLS_LIST + 1 + index
