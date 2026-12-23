# smix-mcp

Drive an iOS simulator, an Android emulator or a registered Android phone from
an agent, over MCP.

This is the surface Claude Code (or any MCP client) gets: launch an app, look
at the screen, tap, type, scroll, assert. One server process drives one
device at a time. An iPhone or iPad is driven with the `smix` CLI. Clearing an
app's data on a phone is refused until its owner allows it at the command line;
no tool here does that.

```json
{
  "mcpServers": {
    "smix": {
      "command": "smix-mcp",
      "env": {
        "SMIX_UDID": "<simulator-udid-or-emulator-serial>"
      }
    }
  }
}
```

Bring the runner up first:

```bash
smix runner up --device <udid> --app com.example.app                         # an iOS simulator
smix runner up --device <serial> --platform android --app com.example.app    # an Android emulator
```

or leave `SMIX_UDID` out and let `smix_use` choose the device and bring its
runner up. It boots a simulator that is off; an Android emulator is started
first with `smix sim boot`.

## Environment

| | |
|---|---|
| `SMIX_UDID` | The device bound at startup: a simulator's UDID, an emulator's serial, or a registered alias. On Android the first tool that drives it checks that smix answers for it and that nobody else holds it. `smix_use` binds one later. |
| `SMIX_RUNNER_PORT` | Where the runner is listening. Left out, the runner smix brought up on the device, then its registered port, then `22087` on iOS and `28080` on Android. |

## Tools

For the [selector tools that accept `timeoutMs`](../../docs/ai-guide/11-mcp.md#target-lookup-with-timeoutms),
the default is 5 s for a named element and 20 s for scroll, and zero means
one look. `smix_find` always looks once and refuses `timeoutMs`.

**Look**

| | |
|---|---|
| `smix_describe` | The visible elements and their bounds — start here. |
| `smix_tree` | The full accessibility tree, when `describe` isn't enough. |
| `smix_screenshot` | Writes a PNG and returns its path; `maxWidth` also returns a scaled copy as an image. |
| `smix_find` | Is this element on screen? true/false, no failure. |

**Act**

| | |
|---|---|
| `smix_tap` | Tap an element. |
| `smix_fill` | Type into a field. |
| `smix_press_key` | Return, Delete, Tab, Space, Escape, arrows. |
| `smix_swipe` | Swipe once; `direction` is the way the finger moves. |
| `smix_scroll` | Swipe until an element is in view, then stop. |
| `smix_long_press` | Press and hold an element or a point. |
| `smix_double_tap` | Tap an element or a point twice, as one gesture. |
| `smix_drag` | Press, hold, move and lift as one touch: a home screen icon, a launcher widget. |
| `smix_hide_keyboard` | Put the keyboard away, and read that it went. |
| `smix_open_url` | Open a web address or an app's own link. |

**Lifecycle**

| | |
|---|---|
| `smix_launch_app` | Launch, or foreground if already running. |
| `smix_stop_app` | Terminate. |
| `smix_clear_app_data` | Empty an app's data and start it again. On a phone only once its owner allowed it. |

The tools under **Act** and **Lifecycle**, and `smix_use` and
`smix_release`, end their text with `verified: true` or `verified: false —
<why>` and carry `ok`, `verified` and `why` in the structured result:
whether the change was read back afterwards. `smix_swipe`, `smix_drag`,
`smix_press_key`, `smix_long_press`, `smix_double_tap` and `smix_open_url` are
always `verified: false`, and so are
`smix_clear_app_data` on Android and a `smix_release` with nothing bound. `smix_release` is verified only by
the runner's port refusing a connection; a read that timed out says
nothing either way.

**Assert**

| | |
|---|---|
| `smix_assert_visible` | Fails, with the visible elements and near-miss suggestions, when the element isn't there. |
| `smix_assert_not_visible` | The inverse. |

**Diagnose**

| | |
|---|---|
| `smix_session_state` | Which device this session is bound to, its kind and platform, and its runner's port. The one tool that answers with nothing bound. |
| `smix_diagnostic_dump` | The runner's runtime state — recent subprocesses, open sessions, sim-health, counters. |

## Naming an element

Every tool that touches an element takes the same shape — exactly one of:

```json
{ "id": "form-submit-btn" }
{ "text": "Submit" }
{ "label": "Close" }
{ "role": "button", "name": "Reload" }
{ "ocrText": "Submit" }
```

**Prefer `id`.** It survives copy edits and translation; `text` does not.
Reach for `ocrText` only when the accessibility tree cannot see the element at
all — a canvas, an image of text — because it costs an OCR pass.

Naming nothing, or naming two, is an error rather than a guess.

## When something fails

Failures arrive as a rendered `to_prompt()`: the code, the selector, ranked
near-miss suggestions, and the elements that *were* on screen. Read it — it
usually contains the answer:

```
FAIL [ELEMENT_NOT_FOUND]: no element matched id="form-submit-btn"
  suggestions:
    - form-submit-button
  visible elements (top 10):
    - button "Submit" id="form-submit-button"
```

That is a typo in the id, and the failure says so.

## What is not here

- **The AI-assertion tier.** Whatever is calling these tools is already a
  model, and it can call `smix_screenshot` and look. Routing that through a
  tool that asks another model about a screen the caller can see would be a
  detour, not a capability.
- **The whole SDK.** This is a driving surface, not a mirror of every method
  `smix-sdk` has. What is not a tool is a `smix` command; the MCP guide lists
  which.

## See also

- [MCP setup guide](../../docs/ai-guide/11-mcp.md)
- [Selectors](../../docs/ai-guide/03-selectors.md) — the same taxonomy, in depth
- [Errors](../../docs/ai-guide/07-errors.md) — reading a failure

## License

Dual-licensed under either Apache License 2.0 or MIT, at your option.
