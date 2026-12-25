# Wire format — smix v1.0.0

> The wire format between the smix client (`smix-runner-client`) and
> the smix runner (`SmixRunnerServer`) is frozen at v1.0. All shapes
> below are semver-major (breaking change = v2.0). Adding new
> optional fields is allowed within v1.x; renaming or removing
> existing fields is not.

## HTTP transport

Base URL: `http://127.0.0.1:<port>` — port default `22087`, overridable
via the registry's `runnerPort` or the `--runner-port` flag.

All requests use a JSON body; all responses return JSON.

A client may send a request again only when it cannot have arrived (the
connection was never made), or when it only reads. A `POST` taps, types or
presses, and a runner that took one and did not answer in time may already
have carried it out; sending it again is a second tap, or the text typed
twice. The Rust client fails such a request with `SentWithoutAnswer`
instead of repeating it; a `GET` is asked again.

## Request-context headers

Every route accepts these OPTIONAL headers; absent = default behavior
(runner-boot target, no activate, a11y-anchored dispatch):

| Header | Semantics |
|---|---|
| `App-Bundle-Id: <bundle>` | Per-request `XCUIApplication` rebind target. smix also uses it to ask a question: `GET /tree` with this header answers 200 when that app can be snapshotted and 500 `snapshot_unavailable` when it cannot, which is how `runner up` tells "the runner is answering" from "the app it was asked about is drivable". |
| `App-Activate: true` | Runner calls `.activate()` on the resolved target before the operation (main-actor hop) |
| `Input-Dispatch-Mode: a11y \| key-events` | Read on each request by iOS `/fill`, `/clear` and `/input-text` and Android `/input-text`. `a11y` (default); `key-events` sends the characters only as key events, for a field the tree cannot see, and never changes which field is looked for. On iOS a request with a target (`tapped`, or a selector that names a field) then sends its keys even when the focus was not seen there, to whatever holds it; the answer is then `unread` with `unreadBecause: "focus_not_judged"` (see `/fill`). On Android it changes only how the characters are sent: text past plain ASCII and `method: "setText"` are answered `400`. A value the runner does not know is answered `400 bad_request` naming the two; `auto` is gone. |


## Routes

`readOnce: true` on a successful answer says the state it reports was
read so at one look and not required to stay. A runner older than 27
does not send it. The host does not read the field: its own result says
the same from its table of read-backs (see [the CLI guide](05-cli.md)),
and the runner and the host are built from sources held to agree.

### `POST /tap`

Body: `{ selector: { text | id | label: string }, mode?: "resolve" | "resolveAndTap" | "daemonProxySynthesize" }`

Exactly one selector key. `text` matches label or identifier (the historical
behaviour); `id` matches identifier only; `label` matches label only. Regex
patterns, roles and spatial/index modifiers are not accepted here — they need
the full tree and resolve host-side, which is what the default tap path does.
(scope via `?include=` query, same mechanism as `GET /tree`; `mode` defaults to `resolveAndTap`)

Response on success (`TapResult` in `smix-runner-wire`; all fields beyond `ok` optional):

```json
{
  "ok": true,
  "matchedLabel": "Sign In",
  "frame":    { "x": 20.0, "y": 118.5, "w": 353.0, "h": 44.0 },
  "appFrame": { "x": 0.0,  "y": 0.0,   "w": 393.0, "h": 852.0 },
  "stages":   { "resolveMs": 12.5, "tapCallMs": 870.0, "totalMs": 882.5 }
}
```

`frame`/`appFrame` are returned by `mode: "resolve"` so the caller can
inject the tap at the resolved coordinate; `resolveAndTap` performs the
tap in-process and omits them. Miss → `404 { ok: false, error: "not_found", selector, visible: [] }`.
From 27 a runner that failed says so: `503 { ok: false, error:
"look_failed", selector }` when XCUITest raised or the touch could not be
made, and none was sent, and `409 { ok: false, error: "touch_failed",
selector }` when the touch was handed over and failed. The host asks again
after a 404 or that 503 until the bound, and after nothing else: the touch
may have gone in.

### `GET /tree?include=<scope>&hollow=<package>`

Response: `A11yNode` tree.

`hollow` (Android): every application window of that package is reported
as the window itself — its bounds, its place in the stack, whether it has
the focus — with no children. The host asks for it when the app carries
the semantics probe, whose view of the app replaces that window anyway;
the windows the probe cannot see (the keyboard, the system bars, another
app's dialog) are walked as always. A runner that predates the parameter
ignores it and walks everything.

`hollow=@probe` (Android, 26.16+): the runner picks the app the way
`/probe` does (the app named in `App-Bundle-Id`, else the window holding
the focus), asks that app's probe whether it is there, and leaves the
app's windows hollow only when it is. The `X-Smix-Probe` header says
which: `present <package> <probe library version>`, or `absent`, in which
case the tree is the whole screen. From 27, anything after the version is
the probe's own words for what is on the screen and not in its tree on this
device (on Android 13, the elements a View draws itself); `/probe` gives the
same words as `unread`. Both leave it out when there is nothing to say. The
host prints it once a run. The host asks this beside
`/probe/tree`, so one round trip replaces `/probe` followed by `/tree`. A
runner that sends no `X-Smix-Probe` (iOS, an older Android runner) has
walked the whole screen.

Node fields of note:

- `rawType` — element type name. iOS: camelCase `XCUIElement.ElementType` name (`"button"`, `"staticText"`, …); Android: full a11y class name (`"android.widget.Button"`, …).
- `elementTypeRaw` (v1.0.22+) — the numeric `XCUIElement.ElementType.rawValue`. **iOS-only signal**; Android payloads omit it and deserialize to the default `1` (`.other`). Triage rule on iOS: `elementTypeRaw != 1 && identifier == "" && label == ""` ⇒ the OS typed the element but the app's a11y bridge dropped its name (app-side issue, not smix).
- `role` — curated semantic role. Android emits it directly (derived from class name); iOS consumers derive it client-side from `rawType`.
- `value` — what an element reports as its value. iOS: the element's accessibility value. Android (27+): the `stateDescription` of a node that is not a text field, left out when it has none; a text field, an empty or disabled one too, does not carry its state here. The exception, without the probe: a read-only or disabled Compose field with a role of its own (a drop-down is `android.widget.Spinner`) is no field to accessibility, and its `value` is "Empty" while it holds nothing and has no label, description or placeholder text. In the semantics probe's tree a node sends `stateDescription` beside `editableText` and `inputText`, and the host makes `value` of the text a Compose field holds, else of the state.
- `window` (Android, on each child of the root) — whose window the subtree is: `{ kind, package?, focused, layer, touchable, touchableRects }`, `kind` one of `application` / `inputMethod` / `system` / `other`. `layer` is the window's place in the stack, higher drawn over lower; the children are not listed in screen order. `touchable` (`{x, y, w, h}`, screen pixels) is where the window takes touches, which is not its bounds: the keyboard's window spans the screen below the status bar and takes touches only on the keys. `touchable` is the one rectangle around that area; `touchableRects` lists each rectangle of it, because the area can be in pieces — the keyboard in handwriting mode takes touches on a toolbar beside the field and on a strip at the bottom, and a touch between them goes to the app. A host reads `touchableRects` when it is there and `touchable` from a runner that sends only that. A host aims a touch at the part of an element that no higher window takes touches over — an app drawn edge to edge has content under the status bar, and a touch there goes to the bar.

- `windowFrame` (Android, 27+, on each root of the semantics probe's tree) — the frame of the window the root is drawn in, in the units of `bounds`: where the window's root View is drawn, at its size. While the keyboard pans the window up, the frame moves up with it as the nodes' `bounds` do, so a node keeps its place relative to the frame; without a pan it is the window's own frame. A root can be one Compose view among several in a window, one row of a list or a view below an app bar; every root of one window carries the same frame. The probe sends it as `[left, top, right, bottom]` beside `modal` on each root of `/probe/tree`, and `smix tree --json` shows it as `{x, y, w, h}`. An older probe sends none, and the host then carries none.

- `drawingOrder` (Android, 27+) — the node's place among the children of its parent as drawn, from 1, the highest on top and offered a touch first. It is `AccessibilityNodeInfo.getDrawingOrder()`, so it counts elevation, which the place in `children` does not. A group that draws its children in an order of its own (`getChildDrawingOrder`) can make it differ from what is on top: Android works the number out from the child's index where that function takes a position, and nothing in the answer says so. It compares children of one parent only. Two siblings can carry the same number, and then neither is over the other. Left out where Android gives none (`0`: a node a View describes only to accessibility, a View not laid out yet). The semantics probe's tree (27+) carries the same field on the nodes below each root, whose `children` are listed bottom first. It is left out there on a View that Compose hosts and on each node the View is listed under, because which node holds it is worked out from rectangles and what Compose draws before or after it is not known; and on a node a View describes only to accessibility.
- `takesTouches` (Android, 27+) — `true` on a node that says it acts on a touch (clickable, long-clickable or checkable), left out on the rest: a View whose own code keeps a touch cannot be told from one that lets it through. In the semantics probe's tree it is read from each node's `touch`: `takes` is `true`, `through` is `false`, and `maybe` or a probe that sends none leaves it out.

A host reads the two together before it sends a touch. On the way from a window down to the target, each node is compared with its own siblings; whatever takes touches inside a sibling with a higher `drawingOrder` covers the part of the target under it. What the rule for a landed touch calls the target itself covers nothing: the same `identifier`, else the same `label`, else two unnamed nodes in one place; nor does anything inside such a node. The touch goes to a part that shows, and when there is none nothing is sent (`NOT_VISIBLE`). The tap of a fill is sent all the same, to the field's centre, and the check of the focus decides; for a fill named by a wrapper the field is the one inside it, or the wrapper where that field has no part on the screen. A runner older than 27 sends neither field, an app's probe older than 27 sends no `drawingOrder`, and the host then finds no such cover.

Response headers (metadata only — body shape unchanged; all additive):

| Header | Since | Meaning |
|---|---|---|
| `X-Tree-Size-Bytes` | v1.2 | Serialized payload size |
| `X-Tree-Node-Count` | v1.2 | Total node count |
| `X-Tree-Snapshot-Refresh-Count` | v1.0.23 (iOS) / v1.0.26 (Android) | Monotonic count of successful `/tree` serves since runner boot — a flat value across polls indicates a stalled snapshot pipeline |
| `X-Tree-Snapshot-Wall-Ms` | v1.0.23 (iOS) / v1.0.26 (Android) | Wall time of this snapshot walk — trending upward across a batch indicates the OS a11y pipeline is bogging down |
| `X-Smix-Probe` | 26.16 (Android) | With `hollow=@probe` only: `present <package> <library>`, then what the probe could not read (27), or `absent` |

### `POST /find`

Body: `{ selector: { text: string }, requireOnScreen?: bool }`

**Text only.** This is the fast path for a simple text lookup; the
runner decodes `selector.text` and nothing else, and refuses any other
selector with `400 bad_request` / `missingText`. Send id, label, role or
any compound selector to `POST /tree` and match there — that is what the
first-party SDKs do. `include` is not read here either.

Response: `{ ok: true, found: bool }`. On `found:false` the runner may
add `diagnostics: { appState, candidates, rebound }` — advisory only,
and absent on the happy path so a client parsing the two-field shape
never meets a new field when the query worked.

`exists` is a **historical alias that no current runner emits**. The
first-party client still accepts it on input for old runners; do not
read it from a response, and do not OR-merge the two — a response has
`found` and only `found`.

`requireOnScreen: true` (v1.0.27) — `found` additionally requires the LIVE element frame to intersect the app frame. Snapshot frames drift on iOS 26.5 + RN Fabric for below-the-fold elements; the live query re-resolves current layout. The driver's visibility-semantic paths (`wait_for` / `find` / scroll probes) use this so `extendedWaitUntil` / `scrollUntilVisible` / `tapOn` agree on "visible". Deliberately checks frame∩viewport rather than `isHittable` — hittability is false under floating overlays, which are genuinely visible and assertable. `isHittable` is the only z-order-aware signal XCUITest offers, and that false-under-overlay behaviour is exactly why it stays rejected here.

### `POST /fill`

Body: `{ selector: Selector | "_focused_", text: string, clearFirst?: bool, typingFrequency?: 1..200, include?: IncludeScope, reads?: string, secret?: bool, readIntervalMs?: int, readBoundMs?: int, clearBoundMs?: int, tapped?: {identifier?: string, label?: string, point?: [nx, ny]}, focusBoundMs?: int (required with tapped) }`
Header: `Input-Dispatch-Mode`
Response, one of these bodies, all `200`:

- `readOutcome: "matched"` — `{ ok: true, readOutcome: "matched", masked, identifiedBy: "identifier" | "typeAndFrame", typedLength, beforeLength?, heldLength, focusJudged?, focused?, stages: { daemon_send_ms, focus_ms } }`: the field read what was asked at two reads in a row, 100 ms apart; `beforeLength` when the field had a value before the keys
- `readOutcome: "unread"` — `{ ok: true, readOutcome: "unread", unreadBecause, saw, masked, identifiedBy, typedLength, beforeLength?, heldLength?, focusJudged?, focused? }`, `unreadBecause` one of `no_value` (the focused element gives no value), `field_left` (no element holds the keyboard focus), `focus_moved` (another element holds it), `read_failed`, `still_changing` (the value still changed when `readBoundMs` had passed; also `previousLength`, and `heldText` and `previousText`), `same_as_placeholder` (the field reads its placeholder's own text; the runner cannot tell this value from the placeholder)
- `text_did_not_land` — `{ ok: false, error: "text_did_not_land", readOutcome: "differs", masked, identifiedBy, typedLength, beforeLength?, heldLength, heldText?, saw, focusJudged? }`: the field read other text at two reads in a row; while it holds nothing of the expected text (`reads`, else `text`) yet, or only its beginning, the runner goes on reading until `readBoundMs` (3000 by default) has passed; `beforeLength` when the field had a value before the keys
- `field_not_empty` — `{ ok: false, error: "field_not_empty", masked, beforeLength, remainsLength, remainsText?, clears, saw, focusJudged? }`: the field still held text `clearBoundMs` after the first clear ended, after one or more clears (`clears`); nothing was typed. With `unreadBecause: "read_failed"` and no `remainsLength`: the field held text before the clear, and the last read, `clearBoundMs` after the first clear ended, was of another element, of none, or of a field that gave no value and was not read so twice in a row as a text input; nothing was typed. A field whose identifier changes when it empties ends here
- `focus_not_in_target` — `{ ok: false, error: "focus_not_in_target", focused: { identifier, type, frame: [x, y, width, height] }, tappedTakesText, tappedSeen?: false, sharedName?: true, waitedMs, saw }`: an element held the keyboard focus outside the target for `focusBoundMs`; nothing was cleared or typed. `tappedSeen: false` says the runner found no element carrying what `tapped` names; the key is absent otherwise. `sharedName: true` says that more than one element goes by that name, so the place of the tap decided, and that the focused element does not hold that place or the request sent none; `saw` says how many; the key is absent otherwise, and an older host ignores it
- `focus_not_seen` — `{ ok: false, error: "focus_not_seen", waitedMs, saw }`: no element held the keyboard focus, or the look for it could not be made, for `focusBoundMs`; `saw` says which. Nothing was cleared or typed
- `unread` with `unreadBecause: "focus_not_judged"` — `{ ok: true, readOutcome: "unread", unreadBecause: "focus_not_judged", saw, focusJudged, focused?, typedLength, clears? }`: only with `Input-Dispatch-Mode: key-events`, below
- `field_not_read` — `{ ok: false, error: "field_not_read", selector, saw }`: a selector that names a field matched one whose snapshot could not be taken, so it was not focused and nothing was sent

A clear sends backward delete keys, as many as the field holds plus four. When the same field still holds text half a second after that clear, it is cleared once more with as many backward delete keys as it still holds plus four. When the request has `tapped.point` (a field the selector names has the centre of its frame) and the field reads shorter than before the clear but not empty, the caret stood inside its text: before those keys the runner taps again at the same place in the field, placed in the frame the field has at that read, only while the focus is still in that field and only inside that frame. A tap and a clear repeat, each half a second after the clear before, while each clear leaves the field shorter and `clearBoundMs` has not passed since the first clear; a request without `tapped.point` is never cleared a third time. The runner log's `fill-clear-end` line counts these taps as `retaps=`. After a clear, the same field is the one with the first read's identifier; without an identifier it is any focused element without one and of the same type, so two such fields are not told apart. On iOS 27.0 an emptied field gives no value; two such reads in a row of a text input are taken as empty. If the field kept text it did not give: a fill answers `matched` though nothing was typed when the kept text equals the text wanted, and a secure fill answers `matched` when only the lengths agree, so its content can be wrong.

`readOutcome` is the runner's own judgement of the field it typed into; `heldText`, `previousText` and `remainsText` are present only for a field that does not mask when `secret` is not set. Lengths are counted in characters. `reads` is what the field is to read when it differs from `text`; `readIntervalMs`, `readBoundMs` and `clearBoundMs` default to 100, 3000 and 2000. `readIntervalMs` is a whole number from 1 to 1000 on `/fill`, `/clear` and `/input-text`; anything else but `null` is answered `400 { ok: false, error: "bad_request", reason: "readIntervalMs not a whole number of milliseconds from 1 to 1000" }`.

`tapped` names the element the caller tapped, by its `identifier`, its `label`, the `point` the touch went to, or more than one of them: the runner looks for the keyboard focus before any key. It types only when a look says the focus is in that element, under it or drawn inside it (`in`), or, when no element carries the names sent or none were sent, in an element whose own frame holds `point` (`inBox`). Every other look is made again every `readIntervalMs` until `focusBoundMs` has passed, and the request is then refused before any key: `focus_not_in_target` when an element held the focus, `focus_not_seen` when none did or the look could not be made. With an identifier the element is found by the identifier alone, and label is compared only when no identifier is sent. A name that several elements share does not say which of them was tapped, so the place does: when two or more fields carry the name or lie in an element that does (a field around another counts once), or two or more elements carry it and the focus is under none of them, the focus is in the target only when the focused element's own frame holds `point` (`inBox`), and without a `point` it never is. `point` is `[nx, ny]`, shares of the app's frame as `/tap-at-norm-coord` takes them. `focusJudged` says what the last look judged: `in`, `inBox`, `elsewhere` (another element held the focus), `noFocusSeen` (no element held it, or the look could not be made), `tappedNotSeen` (the original identifier or label was not found and the focused element's frame does not hold `point`). For `/fill` and `/clear`, a selector that names a field supplies the target when `tapped` is omitted. Without `tapped`, an identifier that several fields on screen carry is judged by place, and is refused when the place does not agree. With either kind of target, a `matched` answer carries `focusJudged` `in` or `inBox`. With neither, the runner skips the check of the target and leaves `focusJudged` out. Beside `in` and `inBox`, a `matched` or `unread` answer to `/fill` and `/input-text` (27+) says in `focused` which element that was when the keys began: `{ identifier, type, frame }`, never its text.

With `Input-Dispatch-Mode: key-events` and a target, the runner looks once. `in` or `inBox`: everything is as without the header. Any other look: it sends the keys without reading a field (4 delete keys when it clears first, then the text), reads nothing after them, and answers `unread` with `unreadBecause: "focus_not_judged"`, `focusJudged` the look's word, `saw`, `clears: 1` when the delete keys went, and `focused` (identifier, type and frame; never its text) when an element held the focus. 4 delete keys are not the field's length: text the field already held may remain.

`tapped` without `focusBoundMs` is answered `400 { ok: false, error: "bad_request", reason: "focusBoundMs is required with tapped" }`, and a `focusBoundMs` that is not a whole number 0 or more with the reason `focusBoundMs not a whole number of milliseconds, 0 or more`. A `tapped` that names none of its keys is answered with the reason `tapped names no identifier, no label and no point`, one with an empty `identifier` or `label` with `tapped.identifier is empty` or `tapped.label is empty`, and a `point` that is neither `null` nor two numbers from 0 to 1 with `tapped.point not two numbers from 0 to 1`. In `tapped`, in the keys inside it and in `reads`, `secret`, `readIntervalMs`, `readBoundMs`, `clearBoundMs` and `focusBoundMs`, `null` is the same as leaving the key out.

POST /input-text on iOS types into the focused element without clearing and answers with the same bodies (no `stages`); it takes the same `reads`, `secret`, `readIntervalMs`, `readBoundMs`, `tapped`, `focusBoundMs` and header, and with `tapped` types only as `/fill` does.

`clearFirst` empties the field before typing, and is **true when
absent** — typing appends, so a route named `fill` that did not clear
concatenated old and new values. A runner too old to know the field
appends, which is what it did before, so the field is additive on the
wire.

`typingFrequency` is the most keystrokes a second the daemon types
the text at, 200 when absent. The host sends the whole text in one
request at 10 a second: a React Native field typed at full speed keeps
its first two or three keys. A runner too old to know the field types
at full speed. The route's longest wait is set by the request — every
key at that pace, after one automation stall and the wait for focus.

With the `_focused_` selector the runner types only once an element
holds keyboard focus or a keyboard is in the tree (`key-events` skips
the question). Seeing neither, it looks again every 0.1 s until a look
begun 2 s in still sees neither, then answers `404 { ok: false, error:
"not_found", selector, saw }`, `saw` being what the looks found: `nothing
took keyboard focus and no keyboard came up in 14 looks over 2.1 s`.
With `tapped` this wait comes first, and the check of the target then
has the whole of `focusBoundMs` to itself.

A selector that names a field focuses the typable element it matches
and takes it as the target, as if it had been sent as `tapped`: its
identifier, its label and the centre of its frame, with a `focusBoundMs`
of 2000 when the request sent no `tapped`. When nothing typable matches,
the runner answers `404 { ok: false, error: "not_found", selector }` and
types nothing; it does not focus some other field in its place. The host looks for a named
field in the tree and taps it before it sends `/fill` (when the words
match a field and something else, such as a heading, the field), so the
body it sends is `{ "selector": { "focused": true }, … }` with `tapped`
naming what it tapped and where, and a missing field fails on the host first.

`key-events` is for RN apps whose hidden `<TextInput>` defeats
a11y-focus lookup. It never changes which field is looked for and tapped:
a named field is looked for first in both modes, and one the screen does
not hold fails as not found with nothing typed. With `_focused_` and no
`tapped` the runner then types without asking the tree for evidence of a
focus; with a target it looks once, as above, and the keys go to whatever
holds the focus when it is not seen there. On iOS a
field that shows no focus can also be tapped (or what sits over it) and,
while a keyboard is up, typed into with no selector, the scalar
`inputText: "…"`: this types after what the field holds and clears
nothing. On Android, typing with no selector needs a focused field that
takes text too.

### `POST /clear`

Body: `{ selector: Selector | "_focused_", include?: IncludeScope, secret?: bool, readIntervalMs?: int, clearBoundMs?: int, tapped?: {identifier?: string, label?: string, point?: [nx, ny]}, focusBoundMs?: int (required with tapped) }`
Header: `Input-Dispatch-Mode`
Response, one of these bodies, all `200`:

- `readOutcome: "matched"` — `{ ok: true, readOutcome: "matched", masked, identifiedBy, beforeLength, heldLength: 0, clears, focusJudged?, stages }`: the field was read empty; `clears` is the number of clears sent, 0 when it already read `""`. Empty is `""`, the placeholder's text, or, on a text input that gave text before the deletes, no value at two reads in a row. The last form rests on those two reads alone: a field that gives no value while it still holds text is reported cleared
- `readOutcome: "unread"` — `{ ok: true, readOutcome: "unread", unreadBecause: "no_value" | "field_left" | "read_failed", saw, masked?, clears, beforeLength?, focusJudged? }`: the field was not read empty. `no_value`: it gave no value before the keys and 4 deletes were sent. `field_left`: no element held the focus. `read_failed`: when the bound passed the read was of another element, or of a field that gave no value and was not read so twice in a row as a text input. `masked` and `beforeLength` are present when the field gave a value before the clear
- `field_not_empty` — as for `/fill`: the field still held text `clearBoundMs` after the first clear ended, after one or more clears (`clears`)
- `focus_not_in_target`, `focus_not_seen` — as for `/fill`: nothing was deleted
- `unread` with `unreadBecause: "focus_not_judged"` — as for `/fill`, without `typedLength`
- `field_not_read` — as for `/fill`

`tapped`, `focusBoundMs` and the header are what they are for `/fill`: the runner deletes only when a look says the keyboard focus is `in` or `inBox`, and otherwise answers `focus_not_in_target` or `focus_not_seen` at `focusBoundMs`, before any delete key. With `key-events` and a look that says neither, it sends 4 delete keys and answers `unread` / `focus_not_judged`. A selector that names a field supplies the target when `tapped` is omitted. Without `tapped`, an identifier that several fields on screen carry is judged by place, and is refused when the place does not agree. With either kind of target, a `matched` answer carries `focusJudged` `in` or `inBox`. With neither, the runner skips the check of the target and leaves `focusJudged` out.

A selector that names a field clears the typable element it matches,
taken as the target as `/fill` takes it;
when nothing typable matches, the runner answers `404 { ok: false,
error: "not_found", selector }` and clears nothing. `_focused_` clears
the field that holds focus.

iOS only. The Android runner has `/clear-text` instead, because the
work is different: there is no selector to resolve runner-side, and
the host has already tapped the field to focus it.

### `GET /windows` (Android)

Response: `{ status: "ok", count: int, windows: [ { index, type, layer,
active, focused, rootReadable, package } ] }`

`/tree` answers what is on screen; this answers why something is not.
A window whose root cannot be read is skipped by the tree walk, and a
window that was never attached is skipped too — different problems,
identical symptom, and until this route there was no way to look. The
tree's root object also carries `unreadableWindows`, a count of the
first kind.

```bash
curl -s http://localhost:28080/windows | jq '.windows[] | {package, active, rootReadable}'
```

If the app you are driving has no row at all, its window is not
attached for accessibility. If it has a row with `rootReadable: false`,
it is attached and smix cannot read it. The two want different fixes.

### `POST /clear-text` (Android)

Body: `{ focusRect?: [nx, ny, nw, nh], tapped?: {…}, focusBoundMs?: int, fieldNote?: int, secret?: bool, clearBoundMs?: int, setFirst?: bool }`
— the focused field is the target (the one inside `focusRect` when given);
the host focuses it first. `tapped` and `focusBoundMs` are as for
`/input-text` below. `secret: true` keeps the field's text out of the
answer. `clearBoundMs` is how long the field is watched after the first
clear; it is held to at most 2000. `setFirst: true` asks for a clear that
sends no key, no select-all and no Delete, for a caller whose text goes in
without the keyboard too. A field that then refuses the set keeps its text
and is `field_not_empty`, with `method: "set-text"`.

Responses, status 200:

- `clear-text-ok`: `{ ok: true, status: "ok", method, deletes: int, held: 0, masked: bool, beforeLength?: int, clears: int, readOnce: true, focusJudged? }`
- `field_not_empty`: `{ ok: false, status: "field_not_empty", error: "field_not_empty", method, deletes, held: int, masked, beforeLength?: int, clears, remainsLength: int, remainsText?: string, focusJudged?, saw }`
  — `remainsText` only for a field that does not mask, with no `secret`;
  `saw` gives lengths only
- `focus_left`: `{ ok: false, status: "focus_left", method, deletes, masked, beforeLength, clears, focusJudged?, saw }`
  — the field lost the focus before a set, a Delete or a batch of delete
  keys, and nothing more was sent. With `method: "select-delete"` the text
  was deleted by keys, some of it was read again, and the focus was gone
  when it was to be cleared once more
- `field_left`: `{ ok: false, status: "field_left", method, deletes, masked, beforeLength, clears, focusJudged?, saw }`
  — after the clear the field could not be read back with the focus in it
- `{ ok: false, status: "no_focused_field", deletes: 0, clears: 0, held: -1, saw }` when no field that takes text held the focus for `focusBoundMs`: nothing was sent
- `focus_not_in_target`, as for `/input-text`
- `route_limit_spent`: `{ ok: false, status: "route_limit_spent", method, deletes: int, saw }`
  — the route's own limit ran out before it could read the field back;
  `saw` says which stage it stopped before and what each one
  took. `method` is `"none"` and `deletes` 0 when the limit ran out
  before the focus was looked for, and nothing was sent

`beforeLength` is present when the runner reads a focused field before the clear.

`clearedRect: [nx, ny, nw, nh]` is where the field is once the clear is
over, as shares of the screen like `focusRect`: emptying a field can move
it. It is in each of the answers given after the runner went to the field
(`clear-text-ok`, `field_not_empty`, `focus_left`, `field_left` and
`route_limit_spent`), and left out when the field could not be read again or
has no area. The frame can lie outside the screen. Without the key the host
keeps the place it had.
When two or more fields carry the name that was tapped or lie under an element
that does (a field around another one is not counted), or the tapped element is no field, holds none and has its name in
common with another element, the host sends this frame as the
`focusRect` of the `/input-text` that follows, and its middle as
`tapped.point` when the frame no longer holds the point that was tapped.
An older host ignores the key.

`method` is `"select-delete" | "set-text" | "key-events" | "already-empty"`,
or `"none"` in a `focus_left` answer whose field had lost the focus before
anything that deletes was sent (the text can then be left selected), and in
a `route_limit_spent` answer that came before the focus was looked for. `held` is the
count of characters the field still holds, as it has always been, and -1
when no focused field was found — `no_focused_field`, which
is not the same answer as a field with something left in it.

The field is read again every 100 ms after the first clear. When it
still holds text half a second after that clear, or at once when its
Delete was read to have changed nothing, it is cleared once more, never by
`select-delete`; it is never cleared a third time. `clears` is how many clears were
sent (0 for a field that was already empty). A field that still holds
text when `clearBoundMs` has passed since the first clear returned is
`field_not_empty`, whether or not its last two reads agree.

`method` is not decoration; it is the way the last clear that was sent
went. `select-delete` is the first way tried: select all (`Ctrl+A`, as
`/press-key-combo` sends it), and, only when the field's node then reads all
its text selected, one Delete. Each key goes out only while the field holds
the focus and its window the input focus. It is not tried when `setFirst` was
sent, before Android 14 (API 34), where the runner cannot read past its cached
window list, for a field whose node lists `androidx.compose.ui.semantics.id` in its
extra data, which every Compose node does, or for one whose extra data could
not be read.
`deletes` does not count that Delete. `set-text` empties the field through the
focused node's `ACTION_SET_TEXT` and is exact at any length: for a Compose
field, any field before Android 14, a selection that did not come out whole,
a window without the input focus, and the second clear.
`key-events` is for a focused field that refuses `ACTION_SET_TEXT`, never with
`setFirst`: it sends at most 64 deletes, in batches of 16, each only while the field
still holds the focus, so a longer field survives it partly filled, and
a caller that cannot tell the two apart cannot know which answer it got.
One run of delete keys stops after 2.5 s.

After a `set-text` a View's keyboard starts its input again, and one that
has itself just started can do so late: until then the app refuses the keys
typed. No key is lost that way
after `select-delete`. By what happened:

| what happened | answer | what the keys typed next risk |
|---|---|---|
| the keys emptied the field | `select-delete`, `clears: 1` | nothing |
| Android 13, or all the text was not selected, or the window had no input focus | `set-text`, `clears: 1` | the first ones, on a keyboard that has just started |
| Delete changed nothing, or left text, or the app put text back | `set-text`, `clears: 2` | the same |
| the keys left text, or the app put text back, and the bound ended before a second clear began | `field_not_empty`, `select-delete`, `clears: 1` | nothing is typed |
| the field still held text after the second clear, or the app put text back again, and the bound ended | `field_not_empty`, `set-text`, `clears: 2` | nothing is typed |
| the keys left text and the focus was gone before the second clear | `focus_left`, `select-delete` | nothing is typed |
| the keys emptied the field and the app then set the empty text itself | `select-delete`, `clears: 1` | the first ones: the app's own set starts the input again, and no answer tells |

`tapped: { identifier?, label?, text?, point?, shared? }` names what the host tapped to
focus the field, by the words its tree gave the element: `identifier` in
the short form `/tree` gives (`email`, not `com.app:id/email`), `label`
the content description, `text` the words of an element that is no
field. At least one of the three; `tapped: {}` is a 400 `bad_request`,
and a key inside it the runner does not know is ignored. `point` is
`[nx, ny]`, where the host touched, or for a shared name where it found
the field after the tap, as shares of the screen; `null` is the same as
leaving it out, any other `point` that is not two numbers is a 400
`bad_request`, and a runner that does
not know the key goes by `focusRect`. `shared: true` says the host's tree
gives the name to more than one element; `false`, `null` and leaving it out
say not, and any other value is a 400 `bad_request`. It changes only the
word a field kept by the place of the tap, or by the note of the tap
(`fieldNote`), is answered with (`inBox`), and
makes the runner count in every window when the windows it counts in first
show fewer than two fields by the name. With an
identifier, label and text are compared only when no element on screen has that identifier.
A caller sends text only for an element its tree shows as no field; a field its tree gives a non-field role and no hint (an AutoCompleteTextView without one) is the known exception, and the runner never takes a field's own text for a name.

With `tapped`, the runner clears a focused field only when it is the element
named, inside it or drawn inside it, or, when no element on screen carries
what `tapped` names, when it overlaps `focusRect`. Otherwise nothing is
sent: no field that takes text holding the focus is `no_focused_field`, and
any other focused field is `focus_not_in_target`. Without `tapped`, the
focused field is cleared only when it overlaps `focusRect`, or when no
`focusRect` was sent; otherwise the answer is `focus_not_in_target`.

A name that several elements share does not say which of them was tapped.
When two or more fields carry it or lie in an element that does (a field
around another counts once), or two or more elements carry it and the focus
is under none of them, the focused field is the target only when its own
bounds hold the place of the tap: `tapped.point`, or the centre of
`focusRect` without one. With neither, the answer is `focus_not_in_target`.

`fieldNote: int` is the number the fill's `/tap-at-norm-coord` answered.
When the runner holds that note and the focused field is the node the tap
noted, the field is the target wherever the keyboard or the app has moved
it, as long as it still has the identifier, label, class, hint and text it
had at the tap (after this runner's own clear, the text the clear left)
and, for a field of a View, the same row and column of the list it is in
(only the nearest list's row and column are compared, not those of a list around it).
It is kept as `in` when the field or an element around it carries what
`tapped` names, as `inBox` with `tapped.shared` or with no `tapped`; a
field that carries none of the names is judged as without the note. A
field of a View under a list that reports no row and column for it, a
negative row or column, or another row or column is not kept this way. A
Compose field is told by its own node, whose id changes when its slot is
reused. A number the runner does not hold is ignored, and so is the key by
an older runner. What this cannot tell apart: a list that scrolls in
neither direction gives every row the row and column `(0, 0)`, a container
of the app's own that reuses its views and reports no list gives no row and
column at all, a row given other data at the same position keeps its place
in the list, and a Compose field whose content the app replaces in place
keeps its node; in each, a
field that also moved off the place of the tap and reads as it did is kept,
and the text goes into the row that is there now.

`focusBoundMs: int` is how long the runner waits for the focus to be seen
in what was tapped, from 0 to 6000. It is required with `tapped`; a
request without the key waits 6000. A value outside that range, or
`tapped` without the key, is answered 400
`{ error: "bad_request", message }` with a message that names
`focusBoundMs`.

When the focused field is not one these rules take for the whole bound,
nothing is cleared and the answer is 200:

```
{ ok: false, error: "focus_not_in_target",
  focused: { identifier: "<short resource id or empty>", type: "<class name>", frame: [x, y, width, height] },
  tappedTakesText: bool, tappedSeen?: false, sharedName?: true, waitedMs: int, saw: "<where the focus is; never any text it holds>" }
```

`tappedSeen: false` says that no element on screen carries what `tapped`
names; the key is absent otherwise. `sharedName: true` says that more than
one element goes by that name, and that the focused field does not hold
the place of the tap or the request sent no place; `saw` says how many. It is absent
otherwise, and an older host ignores it.

`frame` is in pixels: the node's screen bounds as
`[left, top, right - left, bottom - top]`.

The response carries `focusJudged` when `tapped` or `focusRect` led
to a judgment about a focused field:

| `focusJudged` | means |
|---|---|
| `in` | the focused field is the element `tapped` names, inside it or drawn inside it; a field that carries the name, itself or through an element around it, and holds the place of the tap is `in` unless `tapped.shared` is sent |
| `inBox` | no element on screen carries what `tapped` names, or no `tapped` was sent, and the focused field overlaps `focusRect`; or the name is shared and the focused field holds the place of the tap; or the focused field is the node that was under the tap (`fieldNote`), with `tapped.shared` or no `tapped` |

The answer of a 26.16 runner has no `focusJudged`, and the host reads it as
not verified.

This replaced fifty `/press-key delete` posts from the host — fifty
sequential round trips over the adb forward, on every fill once fill
began clearing first, and still wrong past fifty characters.

The first empty reading confirms the clear and carries `readOnce: true`.

### `POST /input-text` (Android)

Body: `{ text: string, method?: "type" | "setText", focusRect?: [nx, ny, nw, nh], budgetMs?: number, reads?: string, secret?: bool, readIntervalMs?: int, readBoundMs?: int, tapped?: {…}, focusBoundMs?: int, fieldNote?: int }`

Every answer about the field says, in `readOutcome`, what the reads
after the keys found: `matched` (the field holds what it held before
with the text put in once, at two reads in a row, one `readIntervalMs`
apart (100 by default)),
`differs` (two reads in a row agree on other text), or `unread` (no
judgeable reading; `unreadBecause` says why: `field_left`,
`focus_moved`, `still_changing`). What was typed is in no key; counts end
in `Length`. In the reads after the last chunk and after a set, a field
that holds nothing of the expected text (`reads`, else `text`) yet, or
only its beginning, is read on until the read bound below has passed
before two equal reads of it are `differs`. After a chunk that did not
land, two equal reads are `differs` at once, also of a beginning. These
keys changed from 26.16.0:

| 26.16.0 key (Android `/input-text`) | 27 |
|---|---|
| `text` (the typed text, echoed; plain field) | gone; `typedLength` |
| `textLength` (masking field only) | `typedLength`, always there |
| `before` (string; plain field) | `beforeLength`, always there; the text is not sent |
| `held` (string; plain field) | `heldLength`, always there; `heldText` only in a `differs` or a `still_changing` on a field that does not mask, with no `secret` |
| `lastRead` (string; `field_left` body) | `lastReadLength`, always there |
| `status:"text_did_not_land"` with no `error` (200) | the same `status`, plus `error:"text_did_not_land"` and `readOutcome:"differs"` |

Responses:

- `matched`, 200: `{ ok: true, status: "ok", method: "type" | "setText", chunks, retyped, readOutcome: "matched", masked: bool, identifiedBy: "node", typedLength, beforeLength, heldLength }`
- `unread`, 200: `{ ok: true, status: "ok", …, readOutcome: "unread", unreadBecause, saw, masked, identifiedBy, typedLength, beforeLength, heldLength? }`;
  for `still_changing` also `previousLength`, and `heldText` / `previousText` for a field that does not mask, with no `secret`
- `differs`, 200, after the last chunk: `{ ok: false, status: "text_did_not_land", error: "text_did_not_land", readOutcome: "differs", masked, identifiedBy, typedLength, beforeLength, heldLength, heldText?, saw }`
- `differs`, 500, a chunk that did not land or a set that did not land: `{ error: "text_did_not_land", message, readOutcome: "differs", … }` with the keys above
- `stopped`, 500, a chunk that did not land on a field still changing when the read bound passed: as the 500 `differs` with `readOutcome: "unread", unreadBecause: "still_changing"`. Both 500s stay failures: not all the text was sent
- `left-part-way`, 500: `{ error: "field_left" | "focus_left", message, readOutcome: "unread", unreadBecause: "field_left" | "focus_left", masked, identifiedBy, typedLength, beforeLength, chunksSent, focusJudged?, saw }`, `chunksSent` counting the chunks that went out
- `focus_not_in_target`, 200, below

`heldText` is sent only for a field that does not mask and a request with
no `secret`; `saw` gives lengths only. With `secret: true`, or a masking
field, no key and no `message` holds the field's text or the typed text.
Without `secret`, the `message` of a 500 for a plain field still quotes
both.

`reads` is what the caller says the field will read once the text is
in (a field that formats a phone number, a field that capitalises). It
is what the field is judged against in place of `text`. With reads, no chunk is checked: keys lost on the way are not typed again and show as a field that differs. A field read without the focus before the last chunk still stops the typing with `focus_left`.

`readIntervalMs` (default 100) is the pause between the reads after the
keys: a whole number from 1 to 1000, and anything else is answered 400
`{ error: "bad_request", message }` with a message that names
`readIntervalMs`. `readBoundMs` (default 3000) is how long the reads go
on. The bound is cut to what is left of `budgetMs`, and is never under
one `readIntervalMs`: one read is no verdict on the text, so `matched`,
`differs` and `still_changing` always rest on two reads, and a request
whose budget is spent when the keys are done is answered one pause
later. A field that has left the screen is said so (`field_left`) at
the read that finds it. In the reads after the last chunk and after a
set, so is a field that has lost the focus with the text still on its
way (`focus_moved`). The reads after a chunk that did not land report
only `differs`, `still_changing` or `field_left`. All three keep to the
same bound.

`tapped: { identifier?, label?, text?, point?, shared? }` names what the host tapped to
focus the field, by the words its tree gave the element: `identifier` in
the short form `/tree` gives (`email`, not `com.app:id/email`), `label`
the content description, `text` the words of an element that is no
field. At least one of the three; `tapped: {}` is a 400 `bad_request`,
and a key inside it the runner does not know is ignored. `point` is
`[nx, ny]`, where the host touched, or for a shared name where it found
the field after the tap, as shares of the screen; `null` is the same as
leaving it out, any other `point` that is not two numbers is a 400
`bad_request`, and a runner that does
not know the key goes by `focusRect`. `shared: true` says the host's tree
gives the name to more than one element; `false`, `null` and leaving it out
say not, and any other value is a 400 `bad_request`. It changes only the
word a field kept by the place of the tap, or by the note of the tap
(`fieldNote`), is answered with (`inBox`), and
makes the runner count in every window when the windows it counts in first
show fewer than two fields by the name. With an
identifier, label and text are compared only when no element on screen has that identifier.
A caller sends text only for an element its tree shows as no field; a field its tree gives a non-field role and no hint (an AutoCompleteTextView without one) is the known exception, and the runner never takes a field's own text for a name.

With `tapped`, the runner types only into a focused field that is the
element named, inside it or drawn inside it, or, when no element on screen
carries what `tapped` names, one that overlaps `focusRect`. Otherwise
nothing is typed: no field that takes text holding the focus is answered
500 `{ error: "no_focused_field", message, windows }`, and any other
focused field `focus_not_in_target`. Without `tapped`, the focused field
is typed into only when it overlaps `focusRect`, or when no `focusRect`
was sent; otherwise the answer is `focus_not_in_target`.

A name that several elements share does not say which of them was tapped.
When two or more fields carry it or lie in an element that does (a field
around another counts once), or two or more elements carry it and the focus
is under none of them, the focused field is the target only when its own
bounds hold the place of the tap: `tapped.point`, or the centre of
`focusRect` without one. With neither, the answer is `focus_not_in_target`.

`fieldNote: int` is the number the fill's `/tap-at-norm-coord` answered.
When the runner holds that note and the focused field is the node the tap
noted, the field is the target wherever the keyboard or the app has moved
it, as long as it still has the identifier, label, class, hint and text it
had at the tap (after this runner's own clear, the text the clear left)
and, for a field of a View, the same row and column of the list it is in
(only the nearest list's row and column are compared, not those of a list around it).
It is kept as `in` when the field or an element around it carries what
`tapped` names, as `inBox` with `tapped.shared` or with no `tapped`; a
field that carries none of the names is judged as without the note. A
field of a View under a list that reports no row and column for it, a
negative row or column, or another row or column is not kept this way. A
Compose field is told by its own node, whose id changes when its slot is
reused. A number the runner does not hold is ignored, and so is the key by
an older runner. What this cannot tell apart: a list that scrolls in
neither direction gives every row the row and column `(0, 0)`, a container
of the app's own that reuses its views and reports no list gives no row and
column at all, a row given other data at the same position keeps its place
in the list, and a Compose field whose content the app replaces in place
keeps its node; in each, a
field that also moved off the place of the tap and reads as it did is kept,
and the text goes into the row that is there now.

`focusBoundMs: int` is how long the runner waits for the focus to be seen
in what was tapped, from 0 to 6000. It is required with `tapped`; a
request without the key waits 6000. A value outside that range, or
`tapped` without the key, is answered 400
`{ error: "bad_request", message }` with a message that names
`focusBoundMs`.

When the focused field is not one these rules take for the whole bound,
nothing is cleared or typed and the answer is 200:

```
{ ok: false, error: "focus_not_in_target",
  focused: { identifier: "<short resource id or empty>", type: "<class name>", frame: [x, y, width, height] },
  tappedTakesText: bool, tappedSeen?: false, sharedName?: true, waitedMs: int, saw: "<where the focus is; never any text it holds>" }
```

`tappedSeen: false` says that no element on screen carries what `tapped`
names; the key is absent otherwise. `sharedName: true` says that more than
one element goes by that name, and that the focused field does not hold
the place of the tap or the request sent no place; `saw` says how many. It is absent
otherwise, and an older host ignores it.

`frame` is in pixels: the node's screen bounds as
`[left, top, right - left, bottom - top]`.

The response carries `focusJudged` when `tapped` or `focusRect` led
to a judgment about a focused field:

| `focusJudged` | means |
|---|---|
| `in` | the focused field is the element `tapped` names, inside it or drawn inside it; a field that carries the name, itself or through an element around it, and holds the place of the tap is `in` unless `tapped.shared` is sent |
| `inBox` | no element on screen carries what `tapped` names, or no `tapped` was sent, and the focused field overlaps `focusRect`; or the name is shared and the focused field holds the place of the tap; or the focused field is the node that was under the tap (`fieldNote`), with `tapped.shared` or no `tapped` |

Beside `focusJudged`, an answer to typing with a `readOutcome` of `matched` or
`unread` (27+) has `focused: { identifier, type, frame }`, the field the text
went into, as it was when the typing began and never with its text. A host
uses it to say which input of a container took the text.

The answer of a 26.16 runner has no `focusJudged`, and the host reads it as
not verified.

Types into the focused field (the one inside `focusRect` when given) and
reads it back. With `Input-Dispatch-Mode: key-events` the characters go
only as `input text` key events: `method: "setText"`, or text `input text`
cannot type, is answered `400 bad_request` and nothing is entered. A field holding characters this request did
not type is not `matched`, and neither is one missing some. A masked field
cannot be read, so its length is the whole of the judgement, and its
content never goes on the wire.

The text goes in 32 characters at a time, each chunk read back before
the next: one long `input text` drops characters under load. A chunk
whose end did not arrive has only its missing part typed again, up to
three times; `chunks` is how many there were and `retyped` how many of
those repairs it took. A chunk missing characters from its middle, or
holding one nobody typed, is not repaired — the failure names the
chunk and, without `secret`, what the field held.

Typing costs time per character, so the host waits longer for a longer
text and tells the runner how long in `budgetMs`. The runner checks it
before each `input text` it sends; once it is spent it types nothing
more and answers `{ error: "text_budget_spent", message }`, the message
naming the chunk it stopped before and how many characters the field
holds. Without `budgetMs` the typing is not bounded.

`input text` goes wherever focus is, not to a node, so the field is read
back as the node that was typed into, and a repair or a next chunk is
typed only while that node still has focus. A field can leave the screen
as it fills — a code field that submits itself when full. When that happens after the
last chunk was sent, the answer is `{ ok: true, status: "field_left",
readBack: "unread", readOutcome: "unread", unreadBecause: "field_left",
saw, masked, identifiedBy, typedLength, beforeLength, lastReadLength,
chunks }`: the app took the text and moved on, and there is nothing left
to read. `readBack: "unread"` stays beside `readOutcome`. The keys of
this body changed from 26.16.0:

| 26.16.0 key (Android `/input-text`) | 27 |
|---|---|
| `text` (the typed text, echoed; plain field) | gone; `typedLength` |
| `textLength` (masking field only) | `typedLength`, always there |
| `before` (string; plain field) | `beforeLength`, always there; the text is not sent |
| `held` (string; plain field) | `heldLength`, always there; `heldText` only in a `differs` or a `still_changing` on a field that does not mask, with no `secret` |
| `lastRead` (string; `field_left` body) | `lastReadLength`, always there |
| `status:"text_did_not_land"` with no `error` (200) | the same `status`, plus `error:"text_did_not_land"` and `readOutcome:"differs"` |

When it happens with text still to send, the runner types nothing more
and answers the 500 `{ error: "field_left", … }`. A field that is still there and
has lost the focus stops the typing with the 500 `{ error: "focus_left", … }` at
the read after a chunk that finds the field without focus. The missing
part of a chunk that came up short is not typed again, and the message
says the chunk was short. After a chunk that landed whole, and with
`reads`, where no chunk is checked, the next chunk is not typed; the
last chunk has none after it, and stops nothing. The message names the
chunk and what the field held when last read (lengths only with
`secret` or a masking field).

`method: "setText"` (absent means `"type"`) gives the focused field
what it held with `text` after it through `ACTION_SET_TEXT`, which no
keyboard sees, and reads it back the same way; text `input text` cannot
type (past ASCII) is set this way whatever `method` says, and the
response's `method` says which way it went in. A set is answered by
the reads alone, whether or not the node took the action: `matched` and
`unread` are the 200s above, and a field that differs is the 500
`differs` above, the message saying whether the node took the action and
what the field held. Any other `method` is a 400 `bad_request`.

When typed ASCII leaves characters past ASCII in the field, the
`text_did_not_land` message says the keyboard composed them, names the
input method's package, and points at `method: setText`.

### `POST /press-key`

Body: `{ key: KeyName }` — the wire names: `return`, `delete`, `tab`,
`space`, `escape`, `arrowUp`, `arrowDown`, `arrowLeft`, `arrowRight`,
`home`, `lock`, `volumeUp`, `volumeDown`.
Response: `{ ok: bool }`

A key the device has no button for is refused by name:
`{ ok: false, error: "no_such_button", saw: "<why, and what to do instead>" }`,
with status 200. The iOS runner answers this for `lock`, `volumeUp` and
`volumeDown`; the Android runner presses all three.

`back` is a `KeyName` too, and never reaches this route: a client sends
it to `POST /back`, which answers whether anything went back. A key
press answers only that the event went in.

### `POST /tap-at-norm-coord`

Body: `{ nx, ny, times?, intervalMs?, holdMs?, doubleTap?, aimedBy? }` —
a point as shares of the app frame, and optionally a burst (`times`
touches `intervalMs` apart) or a held touch (`holdMs`). A tap, a double
tap (`times: 2, doubleTap: true`) and a long press (`holdMs: duration`)
are all this route. On iOS the touches of a burst are delivered one at
a time on their schedule, no closer than one delivery (about 280 ms);
`doubleTap` sends both in one event instead, close enough together to be
one gesture. The Android runner does not read `doubleTap` (its double
tap is `/double-tap-at-norm-coord`).
`aimedBy` is the tree the point was aimed from, `accessibility` or
`semantics`; absent means `accessibility`.
`noteField: [nx, ny, nw, nh]` (Android) is sent by a fill's focus tap: the
box of the field the tap is for, as shares of the screen like `focusRect`,
and of no size for a fill at a place. Before the touch the runner takes,
in the topmost window that takes touches at the point, the innermost node
that takes text and whose bounds hold the point, and notes it when its
bounds lie in that box (within one device-independent point) or, for a box
of no size, hold the point. With two such nodes and neither inside the
other, none, or one whose bounds are outside that box, it notes no field,
and the `/clear-text` and `/input-text` that follow wait for the focus as
without a note. `noteRoot: [nx, ny, nw, nh]` goes with it when the field was read from the
accessibility tree: the box of the window node the field lay in, the node
right below the screen root, from the same tree read. For a field read
through the semantics probe it is the `windowFrame` the probe gives the
root the field lay in, never that root's own `bounds`: the probe's roots
include its Compose views, which can be single rows of a list or sit below
an app bar, and every root of one window carries that window's frame. A
field read through a probe that gives no `windowFrame` has none. With it, the node and the box are compared relative to their roots: the runner's root is the
outermost node over the node, in its own read, with the size of
`noteRoot` (within one device-independent point), and with none of that
size it notes no field. A window still sliding in, whose every frame the
accessibility reader gives the same offset, then still has its field noted,
and a field that moved inside its window still does not. Without
`noteRoot` the node is compared with the box on the screen.
It keeps one note, and answers its number as `fieldNote`,
which the `/clear-text` and `/input-text` that follow send back. A
`noteField` or `noteRoot` that is not four numbers is a 400 `bad_request`;
an older runner ignores the keys and answers no `fieldNote`. The device log
line `fieldNote=<n> note=kept` or `fieldNote=<n> note=empty why=<why>` says
what the tap noted: `noWindow`, `noField`, `noRoot` or `outside`.

Response: `{ ok, chain: [{ identifier, label, frame }], complete?,
reader?, readerError?, uncertain?, several?, x?, y?, latestDownOffsetMs?,
earliestUpOffsetMs?, handlerWallMs?, fieldNote? }`. `chain` is what was under the point, innermost first,
read from the tree `aimedBy` named — `reader` says which. A runner that
cannot read that tree answers with no chain and `readerError`, and never
with the other tree's chain in its place: the host judges the tap
against the tree it aimed from, and a chain from another is a verdict on
some other aim. A runner with one tree (iOS) sends no `reader`, and its
chain is its accessibility tree's. `uncertain` says why the touch may have
gone elsewhere than `chain` says. `several` has a list for each View that
draws more than one element at the point itself,
`[[{ identifier, label, text, frame }]]`: which of them was touched is the
app's to decide. An element with no identifier, label or text is not listed,
nor is one with no identifier that has exactly the View's rectangle, and one
that holds a listed element gives way to it. It is absent when there is no such View, and whenever
`reader` is not `semantics`. `x`/`y` are the point in the
display's pixels. The three offsets come with a single touch and bound
when it was down, measured from the handler's entry — bounds, not
instants.

The Android runner reads `times`, `intervalMs` and `holdMs` on this route
as the iOS runner does: the point is resolved once and touched `times`
times. The Android runner's `/double-tap-at-norm-coord` and
`/long-press-at-norm-coord` take `aimedBy` and answer `reader` /
`readerError` the same way.

### `POST /tap-by-id`

Body: `{ id: string, lookBoundMs?: number }` — the accessibility
identifier (iOS) or resource id (Android) to tap, and how long new looks
for it go on being made, in whole milliseconds. A look that begins at or
after the bound is the last, so `0` is one look. Without `lookBoundMs` the
iOS runner waits 2 s for a button and then 3 s for any element of the id;
the Android runner looks for 1.5 s. A `lookBoundMs` that is not a whole
number from 0 up is a 400 `bad_request`.

On iOS an element the look finds and no touch reaches is looked for again
within the bound, like one that is not there yet: it can be sliding in, or
covered until an animation ends. When it is off the screen in a scroll
view, the runner swipes it into view first, for at most 8 rounds and
8682 ms counted over the whole request. Once a request has swiped, it
touches the element only after the screen has come to rest, at whichever
look the element became reachable, and only where a touch still reaches it;
an element still moving after one try has waited 2000 ms is looked for again
within the bound. A request without `lookBoundMs`
tries once. The runner never touches an element no touch reaches.

With `lookBoundMs` the iOS runner goes on for at most 14098 ms past the
bound before it presses. It reads the time left between every two
XCUITest calls (each look, each match of a look, each try, each swipe, the
reads before the press) and once more directly before the press; the four
reads of the screen's layout before the press (the app's frame, its
interface orientation, the device's orientation and the screens) are one
run it does not read the time inside. Past that time it presses
nothing and answers with `timeRanOut: true`, and `seen` says what the last
look that was read saw: `not-hittable` when it found the element, `nothing`
when it found none, and absent when no look was read. A press that was
sent is never cut, and its answer is always sent. The press has no limit
the runner can read: the host's wait keeps one stall of the automation,
36 s, for it beyond the 14098 ms, and its usual 15 s margin on top.

Response (`TapByIdAnswer` in `smix-runner-wire`): `{ ok, lookedMs?, scroll?,
settleMs?, seen?, failed?, stillMoving?, timeRanOut? }` with status 200. `ok` says the element was touched.
`lookedMs` is how long the runner looked, to the end of its last try.
`scroll: { rounds, swipes, ms }` is present when the runner had to try
bringing the element onto the screen, and `settleMs` is how long it waited
for the screen to come to rest after the swipes, over all its tries. `seen` comes with
`ok: false` from an iOS runner of 27 or later, and from the Android runner
of 27 or later with `timeRanOut`, or when the element has no click action
and nothing to touch, and says what the last look saw:

| `seen` | the last look |
|---|---|
| `nothing` | was read and found no element of the id |
| `not-hittable` | found the element and no touch reached it, also after the swipes, or it was still moving from them |
| absent | the runner did not say what the last look saw: it failed, which `failed` then says, or a request without `lookBoundMs` found nothing; with `timeRanOut`, no look was read |

`failed`, from 27, comes with `ok: false` when the runner itself failed, and
the host reads it as `DRIVER_ERROR`:

| `failed` | what failed |
|---|---|
| `look` | XCUITest raised out of the last look, so nothing is known of the element |
| `place` | the element was found and where to press it could not be worked out; nothing was pressed |
| `press` | the press was sent and failed, or on Android the view refused its click and nothing else was pressed: it may have gone in |

`stillMoving: true` stands beside `not-hittable` when the last two reads of
the element's place found it moving from the runner's swipes as the looks
ended. The host then says `tap_by_id: saw id="<id>", nothing pressed: it was
still moving after <ms> ms, from <n> scroll rounds`. Without the key, as from
an earlier runner, the host says the element was not hittable: it was not read
moving, which does not say that it was still. The Android runner swipes
nothing for this route and never sends it.

Every host reads `not-hittable` as `NOT_VISIBLE`. With `timeRanOut` the
message says the time ran out, `tap_by_id: saw id="<id>", nothing pressed:
the time past the bound ran out after <ms> ms`, and an `ELEMENT_NOT_FOUND`
message ends with `; the time past the bound ran out after <ms> ms`; the
hint of both says to give the tap a longer timeout. `timeRanOut` without
`seen` is `SCREEN_NOT_READ` on every host, with the message
`tap_by_id: could not tell whether id="<id>" is there, nothing pressed: the
time past the bound ran out after <ms> ms before a look was read`, and the
bindings fail with it too. The CLI and the Rust drivers read every other
`ok: false` as `ELEMENT_NOT_FOUND`; the bindings
(`BindingDriver::tap_by_id`, the Swift and Kotlin `tapById`, the Node
`SmixNodeDriver.tapById`) answer `false` for it: the last look found
nothing, or the answer says none of `seen`, `failed` and `timeRanOut`; with
`failed` they fail as `DRIVER_ERROR` too. A runner
older than 27 answers that way whatever it saw, so it keeps the reading it had.

The Android runner reads the time left against its own limit for the
route directly before its accessibility click and before its touch. Past
it it presses nothing and answers `ok: false`, `seen: "not-hittable"` and
`timeRanOut: true`: it found the element and pressed nothing. A click the
view had refused before that is `failed: "press"` instead. Without
`timeRanOut` it sends `seen` only for an element with no click action and
nothing to touch; its answer carries `path` (`a11y`, `touch` or `none`),
`saw_node` and `saw_action_click` instead.

### `POST /swipe`

Body: `{ direction: SwipeDirection }` — variants: `up`, `down`, `left`, `right`.
Response: `{ ok: bool }`

The direction is which way to look for content: `down` moves the finger up.
Scrolling to an element sends this route. A `swipe` with a direction is
sent as `/swipe-at-norm-coord`, with the finger travelling the way the word
says, and a flow's bare `scroll` as `/scroll-screen`.

### `POST /scroll-screen`

Body: `{ direction: SwipeDirection, fromNx, fromNy, toNx, toNy }` — the four
numbers are shares of the screen in `[0, 1]`.
Response: `{ ok: bool }`

One step of a flow's bare `scroll`. `direction` is which way to look for
content, and the four numbers are the finger path that brings it into view;
the host computes them, and for `down` they are `0.5, 0.7` to `0.5, 0.3`.
The iOS, watchOS and Android runners make that path with the function
behind `/swipe-at-norm-coord`, so the gesture is the one that route makes
of the same numbers. The tvOS runner has no finger to move: it presses the
remote's arrow toward `direction` (`down` is the down arrow) and answers
`ok`. A `direction` that is none of the four, or a coordinate that is
missing, is a 400 that says which. No swipe goes out on this route; a swipe
on tvOS is still refused on `/swipe-at-norm-coord`.

A runner built from a smix before 27 does not serve it. The Apple runner
answers a path it does not know with a 404 and an empty body, the Android
runner with a 501 whose body is `{"error":"not_implemented", …}`; the host
reads either as a runner older than itself and says so (see "this runner
has no … route" in [07-errors.md](07-errors.md)).

### `POST /scroll` — retired

Gone as of 10.2. Scrolling to an element is one loop on the host: it
reads the tree, decides whether enough of the target can be seen and
whether it has stopped moving, and sends `/swipe-once` until it has.
The runner-side loop this route drove was a second implementation of
the same thing, with its own idea of "visible", and nothing had called
it since the host's three loops were unified — a route that exists and
that nobody walks reads, to anyone writing a client, like a path.

### `POST /hide-keyboard`

Body: `{ budgetMs?: number }`
Response: `{ ok: bool, error?: string, saw?: string }`

`budgetMs` is how long the host will wait. The iOS runner starts no
dismissal strategy once it is spent and answers with what it has; the
host sends 20000 and waits that long plus a margin. Without it the
dismissal is not bounded. `ok:false` carries `error`:
`keyboard_did_not_close` (the keyboard was there and is still there —
`saw` lists the strategies tried, and says so when the budget ran out
first), `keyboard_text_changed` (what was done to take it down changed the
text of the field that had the focus; `saw` says what, and whether the
keyboard is gone) or `keyboard_state_unknown` (looking failed; not evidence the
keyboard is up). On iOS an `ok:true` that took a keyboard down carries
`saw: "dismissed by <strategy>"` naming the strategy.

The Android runner ignores `budgetMs`, presses the back key, and answers
`{ ok: bool, status: string, saw: string }` with no `error`. Every answer
carries `saw`, a sentence for a reader, not a word to compare: whether
the key was pressed and what was read. It is one of

- `no keyboard was up at the first look, so no key was pressed` (`ok:true`;
  a keyboard still coming up reads the same)
- `dismissed by the back key` (`ok:true`)
- `the back key was pressed and the keyboard was still up at the last look`
  (`ok:false`)
- `the back key was pressed and the route's time ran out before the
  keyboard was looked at again` (`ok:false`)

Every `ok:true`, on both runners, carries `readOnce: true`: the keyboard
was read gone at one look and not watched after, and a field that takes
the focus back can bring it up again. On Android, hidden right after the
tap that raised it, the keyboard was up at the first read after the
answer in 10 of 10 rounds.

### `POST /back`

Body: `{}` — empty.
Response: `{ ok: bool, settledBy?: string, saw?: string }`

`ok:false` here means the runner tapped, gestured, and did not observe
the screen change within its budget. It is a statement about what was
observed, not a proof that nothing moved — treat it as a refusal to
confirm rather than as evidence of a stuck screen.

`settledBy` names which branch decided: `titleChanged` (the navigation
bar's identifier moved), `sustainedAbsence` (no bar for long enough to
mean the destination has none), `noIdentity` (there was no title to
watch, so a fixed settle was used and nothing was verified), or
`gaveUp`. `saw` accompanies a refusal and carries the readings behind
it — whether a back button was there, the title before, the last title
read, and how many consecutive frames had no bar. Both fields are
diagnostic: an implementation may ignore them, and neither changes `ok`.

### `GET /screenshot`

Response: raw PNG bytes (`Content-Type: image/png`). A 503 means
`XCUIScreen` produced nothing, which is not the same as a blank screen —
it carries `error` and `reason`, and callers are expected to say so
rather than hand back an empty image.

Both platforms serve it, and `tap --then-screenshot` takes its frame
from it on both: the picture comes from the process that just acted.
The Android runner served no such route until 10.2, so a runner older
than that answers `501 not_implemented` — which callers are expected to
report as "this runner predates the route, bring it up again" rather
than quietly photographing the screen with something else.

### `POST /foreground`

Body: `{ bundle: string }` — sends to system `XCUIApplication(bundleId).activate()`.
Response: `{ ok: bool }`

On Android an `ok: true` carries `readOnce: true`: the package was read
in front at one look and not watched after.

### `POST /window-size` (Android)

Body: `{ widthDp: number, heightDp: number, package?: string }`
Response: `{ ok: bool, widthDp, heightDp, package, previous? }`

`ok` is whether the app's window reads back at the size asked for; the
size given is the one it reads back at. An `ok: true` carries
`readOnce: true`: the window was read at that size at one look and not
watched after. `previous` is the window at the look before the last,
`{ widthDp, heightDp, sameBounds }`, `sameBounds` saying whether its pixel
bounds were the last look's; it is absent where that look read no window.
The host judges a window that did not stay by these two looks, and from a
runner that sends no `previous` it cannot: the result is `unread`.

### `POST /set-orientation`

Body: `{ orientation: "portrait" | "portraitUpsideDown" | "landscapeLeft" | "landscapeRight" }`
Response (iOS): `{ ok: bool, orientation?: string, read?: string, previousRead?: string }`

The iOS runner sets `XCUIDevice.shared.orientation` and reads it back until
it is the one asked for, for up to 3 s; the last read started after that
time is the answer. `orientation` is what was asked and `read` what the
device reported, in the same names (plus `faceUp`, `faceDown`, `unknown`);
`ok` is whether they are equal. This is the device's orientation, the
value the route has just set, not the app's layout. When nothing was read
(XCUITest raised, or the platform has no orientation) both `orientation`
and `read` are absent and the answer is `{ ok: false }`. A runner older
than 27.0.0 sends neither; the host requires neither. `previousRead` is
what the device reported at the read before the last, absent where the
last read was the only one.

The Android runner answers `{ ok, status, orientation, rotation,
previousRotation? }`, and on `ok: false` `error: "rotation_did_not_take"`
and `saw`. `rotation` is the display's rotation at the last look, in
quarter turns from its natural axis, and `previousRotation` the one at
the look before, absent where there was none.

### `GET /system-popups`

Response: `{ popups: [{ id, type, source, title, body, buttons: [{ id,
label, role, dangerous, outcomeHint? }] }] }`. `source` is who owns the
window — a bundle id on iOS, a package name on Android.

A popup is a window that **belongs to somebody other than the app under
test, took the focus, and carries something a caller can press**. All
three matter, and each was learned from a window that broke one of
them:

- The navigation bar carries four clickable, named buttons (Back, Home,
  Overview, Switch input method) and is over every app at all times. It
  never takes the focus, and it is not a popup.
- The keyboard is never a popup whatever is drawn on it. Its verb is
  `hideKeyboard`.
- An app's own dialog is answered by `/tree`, where the flow's own
  selectors can name its buttons.

Which app is "the app under test" comes from the `App-Bundle-Id` header
every smix client sends, or `?app=<pkg>`. **A caller who sends neither
gets every focused window carrying buttons, their own dialogs
included** — the alternative was guessing, and the guess that was tried
first ("the focused application window") took the permission dialog for
the app and reported nothing at all.

### `GET /health`

Response: `{ ok: true, version: string, uptime_ms: u64, startedAtMs: u64 }`

`startedAtMs` is when the runner's HTTP service began serving, in
milliseconds since the epoch. A restart of the service inside the same
process gives another value, where the uptime goes on counting; `smix
runner cycle` reads it back by this field. A runner older than 27.0.0
sends none.

## Error envelope

Failures return HTTP 4xx/5xx with:

```json
{
  "ok": false,
  "error": "<code>",
  "message": "<human-readable>"
}
```

Codes: `not_found`, `snapshot_unavailable`, `app_unavailable`,
`invalid_request`, `runner_error`.

`no_focused_field` carries two more fields, from one walk of the window
stack: the `message` names any foreign window holding the focus, and
`windows` is the whole stack as `[{ package, type, kind, layer }]`. A
fill that finds no field is most often a fill with something else on
top, and the sentence that used to come back described only the focus.
When the app under test has no window in the stack at all, the message
says that too.

## Wire selector schema

```json
// text-family
{ "text": "Sign In", "modifiers": {...}? }
// id-family
{ "id": "qa-submit", "modifiers": {...}? }
// label / role / anchor / focused
{ "label": "..." }
{ "role": "button", "name": "..." }
{ "anchor": { "text": "..." }, "below": {...} }
{ "focused": true }
```

## Modifier schema (extended selectors)

`{ near, below, above, leftOf, rightOf, inside, ancestor, nth,
first, last }` — see the `smix-selector` crate.

## Include scope

Optional query param `?include=all-windows` extends element resolution
to see-through modal overlays.

## Compatibility promise

- v1.0 client + v1.x runner: compatible
- v1.x client + v1.0 runner: compatible
- v1.0 client + v2.0 runner: not guaranteed

Any breaking change bumps the major version.
