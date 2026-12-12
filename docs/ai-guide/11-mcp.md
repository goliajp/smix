# 11 — MCP

> Give an agent the simulator. Launch, look, tap, type, assert — over MCP,
> with no yaml in between.

## When this is the right tool

YAML flows are for tests you run again. MCP is for the loop *before* that
exists: an agent building a feature, reproducing a bug, or finding out what a
screen actually contains.

The rule of thumb: if you'd write the flow down and keep it, write yaml. If
you're exploring, drive it over MCP.

## Setup

Two pieces: the runner drives the simulator, the MCP server talks to the
runner. Bring the runner up first — the server does not start it.

`smix-mcp` is its own binary — `cargo install smix-cli` does **not**
include it:

```bash
cargo install smix-mcp
smix runner up --device <udid> --app com.example.app
```

Then point your MCP client at `smix-mcp`:

```json
{
  "mcpServers": {
    "smix": {
      "command": "smix-mcp",
      "env": {
        "SMIX_UDID": "<booted-simulator-udid>",
        "SMIX_RUNNER_PORT": "22087"
      }
    }
  }
}
```

One server process binds one simulator. Two simulators means two entries with
different `SMIX_UDID`s.

`SMIX_UDID` is optional. Without it, a session starts from nothing:

```
smix_devices                                          → the simulators, with UDIDs
smix_use        { "udid": "<udid>", "bundleId": "com.example.app" }
```

`udid` is the simulator's UDID, or its alias or device name in this machine's
registry (`smix sim list --registered`); `SMIX_UDID` takes the same. Without a
`port`, the runner's port comes from `SMIX_RUNNER_PORT`, then the runner smix
already brought up on that simulator, then its registered `runnerPort`, then
22087 — the order the CLI's `--device` follows. An Android emulator or a
physical device is refused by name: drive those with the CLI.

`smix_use` boots the simulator if it is off and brings the runner up for that
app; `bundleId` is required. Until a `smix_use` has succeeded, every other tool
answers that no device is bound and names `smix_use`.

While a session drives a device it holds the device's lease, and a `smix run`
against that device is refused (exit 7) naming the server. A session that has
had no command for 30 minutes gives the device back by itself — runner down,
lease released, as `smix_release` does — and its next tool call says so and
names `smix_use`. `SMIX_MCP_IDLE_RELEASE` sets the limit: `45m`, `2h`, `90s`,
or `off` to keep the device for as long as the server runs.

## On another machine

When the simulators are on another machine, run the server there over ssh;
it speaks over standard input and output, so every tool then runs on that
machine:

```json
{
  "mcpServers": {
    "smix": {
      "command": "ssh",
      "args": ["-T", "build-mac", "smix-mcp"],
      "env": {}
    }
  }
}
```

Settings such as `SMIX_UDID` go on that machine's side
(`"args": ["-T", "build-mac", "SMIX_UDID=<udid> smix-mcp"]`), and a tool that
writes a file (`smix_screenshot` with a path) writes it on that machine.
The CLI's `--host` is the same for single commands.

## A session

What driving actually looks like:

```
smix_launch_app { "bundleId": "com.example.app" }
smix_describe                                        → what's on screen
smix_tap        { "id": "tab-form" }
smix_tap        { "id": "form-email-input" }
smix_fill       { "target": { "id": "form-email-input" }, "text": "alice@example.com" }
smix_press_key  { "key": "return" }
smix_assert_visible { "id": "form-submitted-label" }
```

`smix_describe` first, most of the time. It returns the visible elements and
their ids, which is what you need to write the next call — guessing an id and
getting `ELEMENT_NOT_FOUND` is the slow path.

`smix_describe { "compact": true }` gives one line per element — role, name,
id — without bounds, around a tenth of the size. An element is listed once: a
button and the label inside it that carries the same name are one entry.

## Naming an element

Every element-facing tool takes the same shape. Exactly one of:

| | |
|---|---|
| `{ "id": "form-submit-btn" }` | The app's testID. **Prefer this.** |
| `{ "text": "Submit" }` | Visible text, case-insensitive. |
| `{ "label": "Close" }` | Accessibility label, exact. |
| `{ "role": "button", "name": "Reload" }` | Kind, optionally narrowed. |
| `{ "ocrText": "Submit" }` | Read off the pixels. Slower than the tree. |
| `{ "ocrText": "Zulassen", "locales": ["de"] }` | Which languages to read it in. |
| `{ "fallback": [ … ] }` | Ways to name the same thing, tried in order, first hit wins. |
| `{ "point": "50%,80%" }` | A place, not a thing. Only `smix_tap` takes one. |

`locales` is worth naming whenever the text is not English. Left out, the
recogniser works out the language itself; told the wrong one it does not fail,
it misreads, and what you then see is "no matching text" about a dialog the
word is plainly on. Android refuses a
script it cannot read rather than reporting the screen: its recogniser ships
the Latin package only.

`fallback` is the one to reach for when a name might not hold: each entry is a
whole selector, so `[{"id":"submit"},{"text":"Send"},{"point":"50%,90%"}]`
survives a missing testID and a copy edit without you looking first and
choosing. `point` may only be last — a coordinate always hits, so anything
after it would never be tried, and a chain with a dead tail reads as a plan
and is not one.

`point` is a fraction of the viewport, never pixels: `"50%,80%"`, or the same
place written `"0.5,0.8"`. Only tapping takes one — nothing is named at a
coordinate, so `smix_find`, the asserts, `smix_fill` and `smix_scroll` refuse
it and say so rather than answering about somewhere you did not ask.

Ids survive copy edits and translation. Text does not — a flow written against
`{"text": "Submit"}` breaks when someone changes the button to "Send", and
again in every other locale.

Naming nothing, or naming two, is an error. smix will not pick for you.

`smix_fill` and `smix_scroll` need a selector *and* something else, so theirs
goes under `target`:

```json
{ "target": { "id": "form-email-input" }, "text": "alice@example.com" }
{ "target": { "text": "Sign out" }, "direction": "down" }
```

## Read the failures

They are written to be read back:

```
FAIL [ELEMENT_NOT_FOUND]: no element matched id=form-submit-btn
  suggestions:
    - form-submit-button
  on screen: com.example.app (application, focused)
  visible elements (10 of 23, the focused app's first):
    - button "Submit" id=form-submit-button
    - textField id=form-email-input
```

The suggestion is the answer: the id has `-button`, not `-btn`. The failure
carries the near-misses and the elements that *were* there, so the next call
can be right rather than another guess.

One failure comes from `smix_use` rather than from the screen:

```
the runner on port 22087 answers /health, but its session is not usable:
not-running. That happens when the app is reinstalled or terminated out
from under the runner.
Recover it in place, then use this tool again:
  smix runner cycle
```

`smix_use` answers `already driving …` only when the session actually
works. `/health` on its own does not establish that: it says the runner's
HTTP server is answering, and it never touches the app binding — so a
reinstall leaves a runner that answers 200 and drives nothing. Reporting
that as "already driving" hands you a device you cannot drive, which is
what it did before 4.3.

## Tools

**Look** — `smix_describe` · `smix_tree` · `smix_screenshot` · `smix_find`
**Act** — `smix_tap` · `smix_tap_then_screenshot` · `smix_fill` · `smix_press_key` · `smix_swipe` · `smix_scroll` · `smix_long_press` · `smix_drag`
**Lifecycle** — `smix_launch_app` · `smix_stop_app`
**Assert** — `smix_assert_visible` · `smix_assert_not_visible`
**Diagnose** — `smix_session_state` · `smix_diagnostic_dump`
**Device** — `smix_devices` · `smix_use` · `smix_release`

`smix_find` returns true/false; `smix_assert_visible` fails. Use `find` to
decide what to do next, `assert` when absence is a problem. `smix_find`
looks once and takes no `timeoutMs` (an unknown parameter is refused, as on
every tool), as the CLI's `find` refuses `--timeout-ms`. The CLI's
`sim notification tap` and `system-popup-action`, which take `--timeout-ms`,
have no MCP tool.

### What a tool that changes something answers

The twelve tools that change the device, the app or the session — every
tool under **Act** and **Lifecycle**, and `smix_use` and `smix_release` —
end their text with one line, `verified: true` or `verified: false — <why>`,
and carry the same in the structured result:

```json
{ "ok": true, "verified": false, "why": "a swipe names no target to read back" }
```

`verified` is true only when something was read after the act and read as
asked; `why` is null then. `verified: false` is not a failure — the act
went — but it is not to be taken as checked either: look with
`smix_describe` or `smix_find` before building on it. A tool whose act
failed answers with an error, never with `ok: false`.

`verified: true` says what was read, and no more: each row below names the
read. None of these tools reads back a setting it wrote itself; the
commands that do (`smix sim orientation`, `sim settings`, `sim
permission` and others) are listed with what their read-back does not
read in the CLI guide, under "The result of a command that changes something".

| Tool | `verified: true` means | `verified: false` when |
|---|---|---|
| `smix_tap`, `smix_tap_then_screenshot` | the touch was checked to land on the element named; in a fallback chain, on the layer that answered | the target, or the chain's layer that answered, was a point or an `ocrText` hit: there is no element to compare the touch with. Or the hit check could not compare the touch with the element, and `why` says what it lacked: the element carries neither an identifier nor a label, say, or the runner could not be sure where the touch went |
| `smix_fill` | the field's value, read from the tree afterwards, is the text typed at two reads in a row, 0.1 s apart (one read of it is not the answer: an input whose app writes its own value back shows it for a moment); it is read again every 0.1 s, for up to 3 s, while it is empty, shows its placeholder or the beginning of the text, or while two reads in a row differ | the value differs: two reads in a row of the same other text are the answer (`why` says `read the same at two looks in a row`), and a field still on its way after 3 s says `after looking for 3 s`; or it cannot be read; a secure field shows it masked. A field that reads back its placeholder is an empty one: verified only when the text typed was empty. `why` gives character counts and never the text |
| `smix_scroll` | the scroll stopped on a look that found the element wholly in view; it fails otherwise | never |
| `smix_launch_app` | the simulator lists the app among its running apps | it does not, or the list could not be read |
| `smix_stop_app` | the simulator no longer lists it | it still does, or the list could not be read. The list is read for up to 3 s after the stop; an app still listed then answers `verified: false`, and `why` ends in `after looking for 3 s` |
| `smix_use` | the runner's port answers `/health` with a 200 | the port refuses the connection, answers another status, or gives nothing in time |
| `smix_release` | the runner's port refuses a connection: nothing listens there | a runner still answers; or the port was not refused and gave nothing to go on (no answer in time, another status), which does not say the runner is gone; or nothing was bound, so nothing was done and nothing read |
| `smix_long_press` | — | always: a press that missed its element fails the call, but one with nothing to be compared against returns the same as one that landed |
| `smix_swipe` | — | always: a swipe names no target to read back |
| `smix_drag` | — | always: where a drop lands is the app's to decide |
| `smix_press_key` | the focused element read after the key is another one than before it (an iPhone or iPad whose runner reports the keyboard state) | focus stayed on the same element, which `why` names; or nothing was read around the key: a device button, or a runner that reports no keyboard state |

`smix_swipe`, `smix_drag` and `smix_press_key` give the reason `smix
swipe`, `smix drag` and `smix press-key` give on the command line.

`smix_press_key` takes a key name or a combination (`shift+tab`, `cmd+a`)
and adds `(sent as: hardware key)`, `software keyboard`, `device button`
or `runner key` to its text. On an iPhone or iPad simulator tab, escape,
the arrows and combinations are hardware keys: they need `smix sim
settings --device <udid> hardware-keyboard=on` first, and are refused
naming that setting without it. A key press never connects a keyboard.

`smix_scroll` beats a loop of `smix_swipe` — it knows when to stop.

`smix_tap_then_screenshot` is for something that will not still be there
by the next call. What it saves is not wire time: a tap is about 336 ms
and a frame from the runner about 88 ms, so both together are well
inside a UI that lives three seconds. What it saves is **the turn
between two tool calls** — the model's own round trip, which is where
the seconds actually go. It answers with a line naming the route and the
delay, the file the PNG was written to, and the `verified` line. A tap
that fails returns no frame.

`smix_screenshot` writes the PNG to a file and returns its path, pixel
size and byte count, not the image: a full phone frame as base64 text is
about three quarters of a million characters, more than a tool result
holds. Open the file to look at it, or pass `maxWidth` (pixels) to also get
a copy scaled to that width as an image — `400` is enough to read a
layout. `path` chooses where the file goes; left out, it is a new file
under the system's temporary directory.

`smix_long_press` presses and holds an element or a `point` for
`durationMs` (default 500). `smix_drag` presses at `from`, holds `holdMs`,
moves to `to` over `durationMs`, rests `releaseMs`, and lifts — each end
named like `smix_tap`'s target or a point. Both drive whatever is on the
screen, the home screen included, once `smix_launch_app` has opened a
session.

## Directions

`smix_scroll` and `smix_swipe` take `up` / `down` / `left` / `right` and read
them differently. For `smix_scroll` the word is **which way to look**: `down`
brings what is below into view. For `smix_swipe` it is **the way the finger
moves**: `up` brings what is below into view. The CLI and flows read each verb
the same way on iOS and Android; the MCP server drives iOS simulators only for
now.

## What is deliberately absent

**The AI-assertion tier.** Whatever calls these tools is already a model, and
it can call `smix_screenshot` and look at the screen itself. Asking a tool to
ask another model about a screen the caller can already see is a detour. The
`assertCondition` verb exists for *yaml* flows, where nothing is watching.

**The rest of the SDK.** `smix-sdk` has dozens of methods. This is a driving
surface, not a mirror.

## See also

- [03-selectors.md](03-selectors.md) — the selector taxonomy in depth
- [07-errors.md](07-errors.md) — the failure format
- [10-ai-assertions.md](10-ai-assertions.md) — the fenced AI tier, for yaml
