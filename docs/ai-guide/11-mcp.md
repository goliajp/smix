# 11 — MCP

> Give an agent an iOS simulator, an Android emulator or a registered Android
> phone. Launch, look, tap, type, assert — over MCP, with no yaml in between.

## When this is the right tool

YAML flows are for tests you run again. MCP is for the loop *before* that
exists: an agent building a feature, reproducing a bug, or finding out what a
screen actually contains.

The rule of thumb: if you'd write the flow down and keep it, write yaml. If
you're exploring, drive it over MCP.

## Setup

Two pieces: the runner drives the device, the MCP server talks to the
runner. Bring the runner up first, or leave it to `smix_use` below.

`smix-mcp` is its own binary — `cargo install smix-cli` does **not**
include it:

```bash
cargo install smix-mcp
smix runner up --device <udid> --app com.example.app                         # an iOS simulator
smix runner up --device <serial> --platform android --app com.example.app    # an Android emulator
```

Then point your MCP client at `smix-mcp`:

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

The port is not in there: the server finds the runner smix brought up on that
device, on whichever port (the whole order is below). `SMIX_RUNNER_PORT` is
for a runner on a port smix does not know of.

One server process drives one device at a time. Two devices at once means
two entries with different `SMIX_UDID`s.

`SMIX_UDID` binds an Android emulator without asking anything of it. The first
tool that drives it checks what `smix_use` checks: that smix answers for the
emulator and that no other session holds it. That tool then holds the
emulator's lease, or fails naming the holder, and the next call asks again.
Every later tool checks the same, so a session whose emulator was given to
another one is refused, and leaves that one's run alone.

`SMIX_UDID` is optional. Without it, a session starts from nothing:

```
smix_devices                                          → the devices, and which are usable
smix_use        { "udid": "<udid>", "bundleId": "com.example.app" }
```

`udid` is the device's `udid` as `smix_devices` gives it (a simulator's UDID, an
emulator's serial such as `emulator-5554`), or its alias or device name in
this machine's registry (`smix sim list --registered`); `SMIX_UDID` takes the
same. Without a `port`, the runner's port comes from `SMIX_RUNNER_PORT`, then the runner smix
already brought up on that device, then its registered `runnerPort`, then
22087 on iOS and 28080 on Android — the order the CLI's `--device` follows. An
Android phone is taken once it is registered (`smix sim register <name>
--device <serial> --kind physical-android`), which is for its owner to
decide: an agent asks them first and never runs that command on its own. An
iPhone or iPad is refused by name: drive it with the CLI.

`smix_devices` lists the simulators, the Android emulators that are running,
and every device registered on this machine. Each row has `udid`, `name`,
`state`, `kind` (`simulator`, `emulator`, `physical-ios`,
`physical-android`), `platform`, `alias`, `usable` and `why`. `usable: false`
is a device `smix_use` refuses, and `why` is the reason; whether another
session holds a device is not read until `smix_use`. `udid` is `null` for a
registered emulator that is not up: its serial is a port that another
emulator can take, so name it by its alias. A phone that is attached and not
registered is not listed. When simctl or adb gives no list, the devices of
the other are listed still, and a second text says what was not read.

`smix_use` boots a simulator that is off and brings the runner up for that
app; an emulator it does not boot (see [On Android](#on-android)). `bundleId`
is required. Until a `smix_use` has succeeded, every other tool answers that no
device is bound and names `smix_use`.

`smix_use` takes the device's lease, and on Android so does the first tool for
a device `SMIX_UDID` named. While the session holds it, a `smix run` against
that device is refused (exit 7) naming the server. On iOS a session that
`SMIX_UDID` bound holds no lease, unless `smix_clear_app_data` took it. A session that has
had no command for 30 minutes gives the device back by itself — runner down,
lease released, as `smix_release` does — and its next tool call says so and
names `smix_use`. If the runner does not stop, the device stays bound and the
server tries again after as long. An Android device whose lease the
session does not hold is only unbound: the device and its runner stay as they
are. So is an iOS device whose lease it does not hold and that no tool has
driven since it was bound; one that `SMIX_UDID` named and a tool drove is given
back. `SMIX_MCP_IDLE_RELEASE` sets the limit: `45m`, `2h`, `90s`, or `off` to
keep the device for as long as the server runs.

A scope (`smix lease acquire`) keeps the server off its devices while somebody
else holds it, while nobody holds one declared with `--require-holder`, and
while it cannot be read. Every tool that drives a device is then refused.
`smix_release`, and the server itself once the device is idle, send the device
nothing: they unbind it, give the session's lease back so that nobody is kept
off by it, and leave the runner running. Set `SMIX_LEASE_HOLDER=<you>` in the
server's `env` to drive the devices of a scope you hold.

A phone is asked about in the registry before every tool and before every
request a tool sends its runner, not only when it is bound. Once its owner has removed it (`smix sim unregister`), or while the
registry cannot be read, every tool that drives it is refused with nothing
sent, one that is waiting for an element ends with that refusal, and
`smix_release` and the idle release unbind it as above. The runner stays on the
phone. To stop it with smix the phone has to be registered again, which is for
its owner to decide: an agent asks them first. After that,
`smix runner down --device <device>` stops it.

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
smix_tap        { "id": "tab-form", "timeoutMs": 2000 }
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

A session drives one device. `smix_use` with another udid, or another port,
lets the first one go before it touches the next: its runner is stopped and its
lease given back when this session drove it, and only the binding is dropped
when it did not, when another session holds the device by then, or when a scope
keeps this session off it. The answer says which, and `released` in the
structured result says whether the first runner was read to be gone. When the
next device is held by somebody else, its port reaches another device, or the
first one cannot be let go, the first stays bound and the error says so. When the next one does not come up, the
session is bound to nothing.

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
| `{ "fallback": [ … ] }` | Ways to name the same thing. In each pass, the first present layer wins. |
| `{ "point": "50%,80%" }` | A place on screen for `smix_tap`, `smix_double_tap`, `smix_long_press` or either end of `smix_drag`. |

Name `locales` whenever the text is not English. Left out, iOS reads the text
as English; in the wrong language it does not fail, it misreads, and what you
then see is "no matching text" about a dialog the word is plainly on. Android
reads Latin script whatever language is named, since its recogniser ships the
Latin package only. It refuses Chinese, Japanese, Korean, Russian, Arabic and
the few others it knows to be in another script; any other is read as Latin
and not found.

Put `timeoutMs` beside the selector keys in the slot shown below. It sets
the wait for the tool and does not help identify the element.

A tap or visible assertion walks a `fallback` chain within one bound, 5 s
by default. Each pass looks at the layers in order and stops at the first
hit. If two layers are present on that pass, the earlier one wins. No
layer gets its own wait. For `smix_tap`, a point must come last, even in a
nested chain. The tap uses it only after the bound is spent with no other
hit, or after one pass with `timeoutMs: 0`. A chain of only a point taps it
immediately. The assertions refuse points, including point layers.
`smix_tap_then_screenshot` requires a tree element. A point or an
`ocrText` selector on its own is invalid. In a chain, reaching a point
or matching an OCR layer returns `INVALID_PARAMS` without error data.

`point` is a fraction of the viewport, as in `"50%,80%"` or `"0.5,0.8"`.
A bare point takes no wait. `smix_tap`, `smix_double_tap` and
`smix_long_press` refuse `timeoutMs` on a bare point. `smix_drag` refuses it when both ends are
points and applies it to the element end when the other end is a point.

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
FAIL [ELEMENT_NOT_FOUND]: no element matched id="form-submit-btn"
  suggestions:
    - form-submit-button
  on screen: com.example.app (application, focused)
  visible elements (10 of 23, the focused app's first):
    - button "Submit" id="form-submit-button"
    - textField id="form-email-input"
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
what it did before 4.3. On iOS the app's session is asked. On Android it is
answered only for the app already driven, when the device says it is in front
and the runner sees it there; anything else goes through the bring-up.

A `smix_use` whose `port` is forwarded to another Android device is refused
before anything is started: pass another `port`.

When `smix_release` cannot stop the runner, it fails and the device stays
bound: the error says that the runner and this session's hold may still be
there, and calling `smix_release` again tries again. An Android device that
another session holds, or that smix does not answer for, is not touched: the
error says why, and the device stays bound.

## Tools

**Look** — `smix_describe` · `smix_tree` · `smix_screenshot` · `smix_find`
**Act** — `smix_tap` · `smix_tap_then_screenshot` · `smix_fill` · `smix_press_key` · `smix_swipe` · `smix_scroll` · `smix_long_press` · `smix_double_tap` · `smix_drag` · `smix_hide_keyboard` · `smix_open_url`
**Lifecycle** — `smix_launch_app` · `smix_stop_app` · `smix_clear_app_data`
**Assert** — `smix_assert_visible` · `smix_assert_not_visible`
**Diagnose** — `smix_session_state` · `smix_diagnostic_dump`
**Device** — `smix_devices` · `smix_use` · `smix_release`

`smix_session_state` answers `bound`, and with a device bound its `udid`, its
`kind` and `platform` (`simulator` and `ios`, or `emulator` or
`physical-android` and `android`), and the runner's `port`.

`smix_clear_app_data` empties an app's data and starts the app again. On iOS
it needs `smix_launch_app` for the same app first, since the runner's session
stops and starts only its own app. On Android it also takes back the runtime
permissions the app was granted. It is refused while another session holds the
device, or a scope of `smix lease acquire` covers it.

### A phone is asked first

On an Android phone `smix_clear_app_data` is refused, and nothing is sent,
until the phone is opted in. Whether to allow it is for the phone's owner to
decide. An agent asks them; once they agree, a person runs

```
smix sim allow-destructive --device <device>
```

at the command line, and `smix sim revoke-destructive` takes it back. No tool
of this server records or widens an opt-in, registers a phone, or takes a
device from the session that holds it.

### On Android

The tools take the same arguments and answer in the same fields. Four things
differ:

- `smix_use` does not boot an emulator. Start it with `smix sim boot --device
  <alias>` first; an alias whose emulator is not up is refused with that
  command.
- An emulator that smix did not start is refused, as `smix runner up` refuses
  it, unless somebody took it on with `smix lease claim`. `smix_devices` shows
  it with `usable: false` and says why.
- The Android runner has no app session. `smix_use` puts the app in front,
  starting it again when it had to start the runner, and `smix_launch_app`
  launches an app and makes it the one the other tools look at.
- `smix_diagnostic_dump` is refused: it reads a route only the iOS runner has.

An Android device has one runner, so a `smix_use` or `smix_release` on a
device that another session holds is refused, and that session keeps it: the
refusal names its process and since when that runs. Wait for it, ask whoever
runs it, or use another device.

### Target lookup with `timeoutMs`

| Tool | `timeoutMs` | Default | Use instead |
|---|---|---|---|
| `smix_assert_not_visible` | Honours | 5 s | — |
| `smix_assert_visible` | Honours | 5 s | — |
| `smix_double_tap` | Honours | 5 s | — |
| `smix_drag` | Honours | 5 s | — |
| `smix_fill` | Honours | 5 s | — |
| `smix_find` | Refuses | One look | `smix_assert_visible` |
| `smix_long_press` | Honours | 5 s | — |
| `smix_scroll` | Honours | 20 s | — |
| `smix_tap` | Honours | 5 s | — |
| `smix_tap_then_screenshot` | Honours | 5 s | — |

Give `timeoutMs` at the root for the tap tools, `smix_double_tap` and the assertions, inside
`target` for fill, long press and scroll, and inside `from` or `to` for
drag. It covers the search for the target only: once the field of a fill is
found, emptying it, typing and reading it back have the runner's own limits.
Drag shares one bound across both ends. If you set it on both ends,
the values must match. Zero means one look. For scroll, that look succeeds
if the element is wholly in view and fails as not found otherwise. It sends
no swipe. An already absent element passes `smix_assert_not_visible` on
the first look, even with a positive bound. Use `smix_find` for a true/false
answer about what's on screen now.

For a fallback chain, `smix_tap`, `smix_tap_then_screenshot` and
`smix_assert_visible` name the hit in their text and include `chainHit`
beside `lookedMs` and `lookedOnce` in the structured result. `lookedMs`
is the total time spent looking. For a chain that missed or stopped on a
layer failure, `chainHit` goes in the error's `data`. A miss also carries
`lookedMs` and `lookedOnce`. The object
always includes `outcome` and uses zero-based layer indices:

```json
[
  {"layer": 1, "selector": "{ id=\"b\" }", "pass": 3, "outcome": "hit"},
  {"layer": null, "selector": null, "pass": 11, "outcome": "missed"},
  {"layer": 0, "selector": "{ id=\"a\" }", "pass": 1, "outcome": "failed"}
]
```

For example, a single pass with no match returns this error `data`:

```json
{"chainHit": {"layer": null, "selector": null, "pass": 1, "outcome": "missed"}, "lookedMs": 28, "lookedOnce": true}
```

A runner error on the first layer returns this `data`:

```json
{"chainHit": {"layer": 0, "selector": "{ id=\"a\" }", "pass": 1, "outcome": "failed"}}
```

On a miss, `pass` is the number of passes walked. On a failure, the
object names the layer that failed. An invalid selector or unsupported
point layer is refused as a parameter error. A successful single-selector
`smix_assert_visible` answers with text only. `smix_assert_not_visible`
reports absence without `chainHit`. The CLI's `smix sim notification tap`
and `smix system-popup-action` have no MCP equivalent.

### What a tool that changes something answers

The tools that change the device, the app or the session — every
tool under **Act** and **Lifecycle**, and `smix_use` and `smix_release` —
end their text with one line, `verified: true` or `verified: false — <why>`,
and carry the same in the structured result:

```json
{ "ok": true, "verified": false, "why": "a swipe names no target to read back" }
```

`verified` is true only when something was read after the act and read as
asked; `why` is null then. The structured result also carries
`readOutcome`: `matched`, `differs` or `unread`, as on the CLI (see [the
CLI guide](05-cli.md), "The result of a command that changes something").

A reading that differs from what was asked is an error: a JSON-RPC error
with code -32603 whose `data` holds `ok: false`, `cause`, `readOutcome:
"differs"`, `verb` (the tool's name), `read` (the value read) and `why`.
`smix_fill` is the exception in its keys: its `data` has `ok`, `cause`,
`readOutcome`, `verb`, `read`, `code`, `before` and `after` (and
`focusJudged` when the focus was judged; `ok`, `cause`, `verb`, `code`
and `focus` when the runner refused to type), and no `why`; the reason is
in the error's message. The one exception to the error is a tap whose hit check is accepted by
`SMIX_TAP_HIT_MISMATCH=warn`: it answers a result with `verified: false`,
`readOutcome: "differs"`, `read`, and `allowedBy` naming the switch.

`verified: false` with `readOutcome: "unread"` is not a failure — the act
went and could not be read back — but it is not to be taken as checked
either: look with `smix_describe` or `smix_find` before building on it.
A reading still changing when the looking ended carries `lastReads`, the
last two reads, older first. A tool whose act failed answers with an
error, never with `ok: false` in a result.

`smix_launch_app`, `smix_stop_app` and `smix_press_key` (tab, return and
shift+tab) read again until they have an answer (the rows below say when),
and their structured result also carries `lookedMs`:
how long that took in whole milliseconds, from the start of the first read
to the end of the last, whichever way it ended. A `why` at the 3 s bound
names the bound (`after looking until the 3 s bound`), not the time taken.
The result of `smix_fill`, whose field the runner reads, and of the other
tools has no `lookedMs`.

`smix_launch_app` answers at the read that finds the app in front and
listed, and `smix_stop_app` at the first read that finds it gone; nothing
after it is read: a `verified: true` from them also carries `readOnce:
true` in the structured result. An app that crashes a moment after it was
listed, another app that comes in front, or something that starts the app
again after it stopped, can undo it; on a simulator neither was seen in 20 and
10 rounds read after the answer. `smix_hide_keyboard` answers the same way
at the first tree with no keyboard in it: a field that takes the focus back
raises the keyboard again. The same flag on the CLI is described in
[the CLI guide](05-cli.md).

`verified: true` says what was read, and no more: each row below names the
read. None of these tools reads back a setting it wrote itself; the
commands that do (`smix sim orientation`, `smix sim settings`,
`smix sim permission` and others) are listed with what their read-back does not
read in the CLI guide, under "The result of a command that changes something",
and say in `after.read` where their read was made.

| Tool | `verified: true` means | `verified: false` when |
|---|---|---|
| `smix_tap_then_screenshot` | the touch landed on the named tree element | the runner could not verify the landing and `why` explains what was missing. A point or OCR hit is a parameter error |
| `smix_tap` | the touch was checked to land on the element named; in a fallback chain, on the layer that answered | the target, or the chain's layer that answered, was a point or an `ocrText` hit: there is no element to compare the touch with. Or the hit check could not compare the touch with the element, and `why` says what it lacked: the element carries neither an identifier nor a label, say, or the runner could not be sure where the touch went |
| `smix_fill` | the expected value is present at two consecutive reads 100 ms apart. A masking field is checked by length. Two reads in a row that agree on other text fail the call; while the field shows nothing of the expected text yet, or only its beginning, smix first keeps reading, for up to 3 s by default | the runner could not judge what the field held, for example when it lost focus or continued changing for 3 s. `why` explains the reason |
| `smix_scroll` | the scroll stopped on a look that found the element wholly in view; it fails otherwise | never |
| `smix_launch_app` | XCUITest sees the app in front and the simulator's launchd lists its process, both read before the session is opened; an app already running is launched as it is, never stopped first. The structured result carries `after`: `running`, `front`, `readThrough` (the reads made, joined with `, `) and `over`, each where the read told it. On Android the read is the one `smix sim launch` makes with a runner up: the activity manager says the app's task is in front, and the runner lists a window of the app that can be read. A permission dialog in the app's own task is the app in front, and `after.over` names the dialog's package | XCUITest did not answer, another client's request held it for more than 0.5 s after it was asked and the app was not seen in front, or the process list could not be read; `why` says which. No process of the app after the launch is an error, and so is an app XCUITest sees in the background: a reading that differs, with the cause of `APP_NOT_IN_FOREGROUND` (`device`) and `read: "running-background"`. An app under a system alert still reads as in front. On Android: the activity manager or the window list could not be read, system UI held the focus, or another package was resumed and whose task it is in was not told; another app's task that stays in front, or no activity resumed, is an error, with what was resumed in `read` |
| `smix_stop_app` | no process of the app is listed any more: by the simulator's launchd on iOS, by `pidof` and `ps` on Android | the list could not be read. The list is read for up to 3 s after the stop: a process listed the same at the last two reads is an error, and `why` ends in `after looking until the 3 s bound`; one that changed between the last two reads answers `verified: false` with `lastReads`, and a single read that outlasted the bound answers `verified: false` without them |
| `smix_clear_app_data` | an iOS simulator: the app's folders were read after the clear and before the app started again, and nothing was in them. Something still there is an error, with the paths in `read` | Android: an app's data cannot be read from outside. The text then says that the device was asked to clear it, not that it is cleared. On iOS, the read failed |
| `smix_use` | the runner's port answers `/health` with a 200 | the port answers another status or gives nothing in time. A port that refuses the connection is an error |
| `smix_release` | the runner's port refuses a connection: nothing listens there | the port was not refused and gave nothing to go on (no answer in time, another status), which does not say the runner is gone; or another device's runner is recorded on the port, or its ledger could not be read, so the port was not asked; or nothing was bound, so nothing was done and nothing read; or a scope keeps the session off the device, so its runner was left as it is. A runner that still answers `/health` is an error |
| `smix_long_press` | — | always: a press that missed its element fails the call (unless `SMIX_TAP_HIT_MISMATCH=warn` accepts a miss), but one with nothing to be compared against returns the same as one that landed |
| `smix_double_tap` | — | always: two taps that missed their element fail the call (unless `SMIX_TAP_HIT_MISMATCH=warn` accepts a miss), but two with nothing to be compared against return the same as two that landed; at a point or an `ocrText` hit there is no element to compare them with |
| `smix_hide_keyboard` | a tree read after the keyboard was told to go has no keyboard in it. The tree is read again until then, for up to 2 s; one that still holds a keyboard at every read is an error with `read: true` | the tree could not be read |
| `smix_open_url` | — | always: what a URL opens is the app's or the system's choice |
| `smix_swipe` | — | always: a swipe names no target to read back |
| `smix_drag` | — | always: where a drop lands is the app's to decide |
| `smix_press_key` | tab, return and shift+tab: the focused element, read again until it is another one than before the key or 3 s have passed, is another one (an iPhone or iPad whose runner reports the keyboard state); the structured result carries `lookedMs`. back, on either platform: the runner's back answered that it saw the title (`titleChanged`) or the screen (`screenChanged`) change, as `smix press-key back` reads it | tab, return or shift+tab whose focus stayed on the same element, which `why` names with `after looking until the 3 s bound`; back whose runner settled another way (`the runner did not see the screen change after the back press: it settled by <word>`) or did not say (`the runner did not say what it saw after the back press`); every other key and every combination but shift+tab at once, with no wait and no `lookedMs`, and `why` naming the kind of key (`an arrow key has no read-back: it may move a caret, a selection or nothing`, and the same sentences as `smix press-key`). The arrow, delete, space, escape and combination sentences hold where the keyboard state was read before the key; the device-button sentence holds everywhere. Nothing was read around every key but a device button and back where the runner reports no keyboard state (as on an Apple TV): `why` is the reason below |

`smix_fill` takes optional `reads` for the value a formatter leaves in
the field. For example, use
`{"target":{"id":"phone"},"text":"5551234","reads":"555-1234"}`.
Set `secret: true` when entering confidential text into a plain field.
The call then reports lengths without returning the field's contents.
If the field settles on another value, the error's `data` contains
`code: "ASSERTION_FAILED"`, `cause: "app"` and `read`, which holds
the text or `{"chars": N}` for a masking field or a declared secret.
On a fill's result `lastReads` is at the top level. It appears only
when the field is still changing and gives the two reads, older first.
Read these keys. Do not take the value out of the message.

`focusJudged` on the result is `in` or `inBox` when the focus was seen
in the tapped element, under it, or drawn inside its bounds. If the
runner does not see the focus there, it refuses with
`ELEMENT_NOT_FOUND` before typing. It looks for the focus in the element
for up to 6 s; on iOS a fill first allows 2 s for any focus or keyboard
to appear, and stops there when neither does. The answer of a 26.16
runner leaves the key out, and the result is then not `verified: true`.
The key is also absent for a fill of the existing focus.

`forceKeyEvents: true` sends that one call's keys as key events, for a
field whose focus the accessibility tree cannot report. On iOS the keys
are then sent even when the runner's one look does not see the focus in
the field: 4 delete keys, then the text, to whichever element holds the
focus, which can be another field. The result is then not
`verified: true`, `focusJudged` is what the look saw (`elsewhere`,
`noFocusSeen` or `tappedNotSeen`), nothing is read after the keys, and
text the field already held may remain.

`smix_swipe`, `smix_drag` and `smix_press_key` give the reason `smix
swipe`, `smix drag` and `smix press-key` give on the command line.

`smix_press_key` takes a key name or a combination (`shift+tab`, `cmd+a`)
and adds `(sent as: hardware key)`, `software keyboard`, `device button`
or `runner key` to its text. On an iPhone or iPad simulator tab, escape,
the arrows and combinations are hardware keys: they need `smix sim
settings --device <udid> hardware-keyboard=on` first, and are refused
naming that setting without it. A key press never connects a keyboard.

`smix_tap` on an element every part of which that shows is under the
keyboard touches nothing and fails with `NOT_VISIBLE`, as `smix tap`
does: put the keyboard away first, with `smix_hide_keyboard`. On iOS the
keyboard counts as the keys and the row drawn above them; before 27 a
tap on a button between the two pressed a suggestion and answered
`verified: true`. A key, a suggestion and a point are touched as before.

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

`smix_double_tap` taps an element or a `point` twice, close enough together
to be one gesture; two calls of `smix_tap` are not. The command line has no
double tap, and a flow writes `doubleTapOn`.

`smix_hide_keyboard` takes no arguments. With no keyboard up it succeeds and
changes nothing. On iOS a form whose only ways out are its submit key or a
button is an error, since neither is pressed.

`smix_open_url { "url": "example://settings" }` opens a web address or an
app's own link, and the system picks the app that takes it. Look afterwards;
when another app came in front, call `smix_launch_app` for that one first. A
URL is not judged: an app may do anything on one of its own, emptying its data
included, and smix does not see that and asks nobody.

## Directions

`smix_scroll` and `smix_swipe` take `up` / `down` / `left` / `right` and read
them differently. For `smix_scroll` the word is **which way to look**: `down`
brings what is below into view. For `smix_swipe` it is **the way the finger
moves**: `up` brings what is below into view. The CLI and flows read each verb
the same way on iOS and Android, and so do these tools.

## What is deliberately absent

**The AI-assertion tier.** Whatever calls these tools is already a model, and
it can call `smix_screenshot` and look at the screen itself. Asking a tool to
ask another model about a screen the caller can already see is a detour. The
`assertCondition` verb exists for *yaml* flows, where nothing is watching.

**The rest of the SDK.** `smix-sdk` has dozens of methods. This is a driving
surface, not a mirror. What is not a tool is a `smix` command, or a step of a
flow that `smix run` runs:

| Not a tool | What does it |
|---|---|
| A pinch (`smix_pinch`), not yet | `smix pinch` |
| The system popups on screen (`smix_system_popups`), not yet | `smix system-popups` |
| A press of a system popup's button (`smix_system_popup_action`), not yet | `smix system-popup-action` |
| Emptying a field without typing, not yet | `smix clear` |
| A wait for an animation to end, not yet | `waitForAnimationToEnd` in a flow, run with `smix run` |
| A launch that waits until the app takes input, not yet | `launchApp` with `waitForInteractiveMs` in a flow, run with `smix run` |
| How long a target may move before a touch, and when a wait gives up on a still screen, not yet | `--settle-max-ms`, `--settle-frames` and `--give-up-when-still-ms` of `smix run` |
| `below`, `above`, `inside`, `nth` and the states beside a selector, not yet | the same words in a flow, run with `smix run` |
| Turning a watch's crown | `smix rotate-crown` |
| A mouse pointer and what it hovers over | `smix hover` |
| The size of an app's desktop window | `smix window-size` |
| An app's permissions | `smix sim permission` |
| The device's settings, light or dark appearance included | `smix sim settings` |
| The way the device is turned | `smix sim orientation` |
| A simulated location | `setLocation` in a flow, run with `smix run` |
| A push, and the notifications listed or tapped | `smix sim push`, `smix sim notification list`, `smix sim notification tap` |
| Installing and removing an app | `smix sim install`, `smix sim uninstall` |

The rows marked "not yet" drive the screen and are to become tools. The others
prepare a device or belong to one kind of it, and whoever calls these tools
has a terminal for them.

## See also

- [03-selectors.md](03-selectors.md) — the selector taxonomy in depth
- [07-errors.md](07-errors.md) — the failure format
- [10-ai-assertions.md](10-ai-assertions.md) — the fenced AI tier, for yaml
