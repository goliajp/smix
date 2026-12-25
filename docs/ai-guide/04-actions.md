# 04 — Actions

> Every action verb (tap / fill / swipe / scroll / press-key / etc.), the route it takes under the hood, and when a tap needs a different one.

## Action mental model

```
yaml verb (tapOn) → smix-adapter (translation) → Driver trait method
                                                  ├─ IosDriver     → host resolve → /tap-at-norm-coord
                                                  │                  dispatch: xcui        → /tap-by-id
                                                  │                  dispatch: daemonProxy → /tap
                                                  └─ AndroidDriver → host resolve → /tap-at-norm-coord
                                                                     /tap-by-id (view-id anchored)
```

The YAML is platform-agnostic. The driver picks the right strategy for the target platform.

## Tap

### Default tap

```yaml
- tapOn:
    id: "home-increment-btn"
```

**iOS dispatch**: the host fetches the a11y tree, resolves the selector
against it, and sends the element's centre to `/tap-at-norm-coord`,
which taps via `coordinate(withNormalizedOffset:).tap()` — the Apple
native UI event chain. This is the only route a `tapOn` without
`dispatch:` takes; there is no fallback to another one, and having an
`accessibilityIdentifier` does not change it.

**Android dispatch**: the same host-side resolve, then the Kotlin
runner's `/tap-at-norm-coord`. A view-id anchored tap
(`findAccessibilityNodeInfosByViewId` → centre → native synthesize) is
what `dispatch: xcui` reaches, mirroring the iOS route of that name.

The two other routes exist because two specific runtimes need them, and
both are opt-in — see the next section.

**A `tapOn` waits for its target to stop moving.** The point to touch is
worked out from a reading of the screen, and on a screen still coming in
that reading is out of date by the time the touch lands. So after
finding the element, smix reads it again every 100 ms until two readings
in a row put it in the same place (every edge within one point, or one
dp on Android), for up to 3 seconds — the same wait maestro's `tapOn`
does. A target still moving after 3 seconds fails the step with
`TIMEOUT`, naming its last two positions; it is not tapped where it
used to be. `doubleTapOn` and `longPressOn` aim the same way. On a
still screen this costs one extra reading.

**What a successful `tapOn` means.** The runner reports every named
element containing the point it aimed at, and the step fails with
`TAP_MISSED` if the element you named is not among them. So success
means **the aim was inside your target**, judged against the
accessibility snapshot — a stronger statement than "a touch was
synthesised somewhere", and a weaker one than "your element was
touched".

The two runners report slightly different lists. The sentence above is
the iOS one — iOS lists the *named* elements under the point. Android lists *every* element under the
point, read from the window on top before the touch goes in — so on
Android an element with no id and no description is judged by its
frame, and a touch that reaches no window at all is a miss. The same
applies to `doubleTapOn` and `longPressOn` on Android. A runner that
reports nothing about where a touch went fails the step and says so
(until 11.0, every Android tap reported nothing and was printed as
`not verified` — and passed).

On Android the runner also reads, before a `tapOn` goes in, what a touch at
the point would reach. When something drawn over your element — a toast, a
banner, a sheet's scrim — would take it there, the touch goes to the part of
your element that shows instead; when none of it shows, nothing is touched
and the step fails `NOT_VISIBLE`, naming what is over it (after up to 5 s of
aiming again, since a toast often goes away by itself).

The gap between those two is not hypothetical. The comparison happens
entirely in the coordinate space the snapshot describes; the
synthesised event is read in whatever space it is stamped with, and
on a landscape screen those are not the same space —
every tap reports the button it aimed at and the screen does not
change. `smix` refuses the tap outright when it can see the two
disagree, but the general shape of the limit stands: this line is
evidence about aim.

On Android the tree says from 27, before any touch, in what order the views
of a window are drawn and which of them act on a touch. So `doubleTapOn` and
`longPressOn` keep to the same rule, but for a View that Compose hosts
(`AndroidView`) in an app with the probe, whose place is not known. The tap a fill makes goes to a part of
the field that shows, and to its centre when none does: an app may lay a
layer over its field and pass the focus on, so the focus after the tap
decides the fill.
Only a view that says it acts on a touch counts as being over your element.
One that lets touches through, or whose own code decides, does not.
A layer that is your element by the rule above for where a touch landed (the
same id, else the same description, else both unnamed in one place) is not
over it either.

On iOS it does **not** mean the target received the touch. Something drawn
over your element contains the same point, and the a11y snapshot there
carries no z-order, so smix cannot tell which one is on top. This is a
limit of the platform, not an omission: the snapshot is a dead frame
with no frontmost or occlusion field on it, and the only z-order-aware
signal XCUITest offers is `isHittable`, which reports false under
floating overlays that are genuinely visible and assertable. If a tap
reports success and nothing happens, see `07-errors.md` →
"tap returns `ok: true` but state doesn't change".

**A control that goes away on its own.** `tapOn` waits for its target
itself — it keeps reading the screen until the element resolves (up to
5 s), then taps. So a control that shows for a few seconds and hides
(a player's buttons after the picture is touched) is tapped by writing
`tapOn` directly; there is no need to wait for it first. Measured on the
repository's fixture, from the moment the control appeared to the moment
the app counted the press, on the app's own clock: about 0.8 s on an
Android emulator and 0.35 s on an iOS simulator with `tapOn` alone, and
about 0.05–0.08 s more with an `extendedWaitUntil` in front of it. Most
of that time is the previous step finishing — the tap that revealed the
control — not the tap on it. A screen whose accessibility tree is much
larger than the fixture's takes longer to read, so measure on your own
screen before assuming a margin.

### Tap with explicit dispatch (v1.0.26)

The default tap path (host-resolve → IOHID native-event synthesize) fires SwiftUI `onTap` and RN Pressable `onPress` reliably. Two runtime-specific cases need a different mechanism — declare it per tap:

```yaml
# SwiftUI .sheet / .alert / .confirmationDialog / .fullScreenCover
# dismiss BINDINGS don't flip from coord-based taps on iOS 17+; the
# XCUIElement-anchored path is the one that fires them. Requires `id:`.
- tapOn:
    id: "modal-sheet-dismiss-btn"
    dispatch: xcui

# XCTRunnerDaemonSession synthesize — bypasses the XCUIElement gesture-
# recognizer chain so RN RCTTouchHandler receives the raw touch. Use
# when a Pressable swallows the default path on an older RN.
- tapOn:
    id: "btn-login"
    dispatch: daemonProxy
```

- Omit `dispatch:` for the default routing — it is right for almost every tap.
- Both routes wait before they touch: for the element to appear, for anything covering it (a sheet still going away, one still coming) to leave, and for it to stand still — the default route always did; `dispatch: xcui` does since 22.1.0. Over a screen that never stops moving, a tap through `xcui` on a sheet still sliding in answered ok and landed where the button had been.
- `dispatch: xcui` requires an `id:` selector (resolution is by accessibilityIdentifier). Cross-platform: on Android it routes through the runner's id-anchored tap (`/tap-by-id`), same semantics.
- `dispatch: daemonProxy` is an iOS-runner mechanism; on Android it errors with an explicit unsupported message (native synthesize is already the Android default — the override is never needed there).
- On Android, `dispatch: xcui` first asks the view for its accessibility click (`ACTION_CLICK`), and touches the view only when, for 1.5 seconds, it offers no such action or refuses it. The runner's answer says which: `"path": "a11y"` or `"path": "touch"`. **`path: a11y` means the view accepted the accessibility action, not that the screen changed.** A view that advertises a click but reacts only in `onTouchEvent` accepts the action and does nothing, and the step still passes. So follow a `dispatch: xcui` tap with the assertion that proves it worked (`assertVisible` on what the tap should bring up), and if a view does nothing on `xcui` but works on a plain `tapOn`, route its click through `performClick()` in the app.

### Tap a button on a system popup

```yaml
- tapOn: "Ask notifications"
- tapOn: "Allow"          # SpringBoard's "… Would Like to Send You Notifications"
```

- A permission prompt belongs to the system (SpringBoard on iOS, the permission controller on Android), so the app's tree has no "Allow" in it. When a `text:` or `label:` tap finds nothing in the app, smix looks at the system popups on screen and presses the button with that name. The run prints which popup it answered: `WARN: tapOn { text="Allow" }: not in the app's tree; pressed "Allow" on com.apple.springboard's popup "…"`.
- Only a bare `text:` / `label:` is looked up there: an `id:` belongs to the app, and spatial or index modifiers place the target in the app's layout. Matching is as for text in the app (case does not matter for `text:`), and a straight apostrophe matches the popup's typographic one, so `tapOn: "Don't Allow"` finds "Don’t Allow".
- When two popup buttons answer to the name (a regex matching both "Allow" and "Don’t Allow"), none is pressed and the failure lists them.
- The app is looked at first, for the tap's usual wait, so a popup button costs that wait plus one popup read. From the shell, `smix system-popups` lists popups and `smix system-popup-action <popup> <button>` presses one.

### How many times a tap reads the screen

Each read of the screen is a round trip to the runner and a walk of the
app's accessibility tree, so on a busy machine they are what a step's
time goes on. Counted from the runner's log on an iOS simulator, one
step each:

| step | tree reads | then |
|---|---|---|
| `tapOn: { id: … }` (default) | 2 — one to find the target, one to see it has stopped moving | one `/tap-at-norm-coord`; where it landed is judged by the runner inside that request, with no further read |
| `tapOn: { id: …, dispatch: xcui }` | 0 | one `/tap-by-id`; the runner finds the element itself |
| `inputText: { id: …, text: … }` | 2 | one tap to focus, then one `/fill` |

A target still coming in takes one more read for every 100 ms it keeps
moving (see above). Android runs the same host-side steps, and each of
its tree reads is the probe's semantics tree and the accessibility tree
together, so a read costs more there, and more again on a loaded
emulator. A control that disappears on its own a few seconds after it
appears is best pressed with `dispatch: xcui`, which reads nothing
before it acts.

### Tap by coord

```yaml
- tapOn:
    point: "50%,80%"    # fraction of the viewport, not pixels ("0.5,0.8" is the same)
```

- nx, ny in viewport normalized [0, 1].
- Bypasses element resolution — direct touch dispatch at coord.
- Waits first, as a selector tap does: for the app to have a frame (a
  touch straight after `launchApp` waits for the first screen), then for
  two screenshots in a row to agree, for up to 3 s (`--settle-max-ms`;
  `--settle-frames 1` turns the wait off). A part of the screen away from
  the point that keeps changing for over a second — a video, a looping
  animation — is left out of the comparison, and the step's warnings name
  where it was. Motion near the point always counts: a screen still moving
  there is touched when the limit comes, and the warnings say it was still
  moving. A screen that is still arriving but
  draws nothing new until it has arrived cannot be seen to be arriving:
  wait for something on it by selector instead.
- Brittle; only use when no element identifier is reliable.

### Tap with OCR fallback

```yaml
- tapOn:
    fallback:
      - id: "btn-skip"            # tier 1 — a11y identifier (cheap)
      - text: "Skip"              # tier 2 — a11y text
      - ocrText: "Skip"           # tier 3 — Vision (iOS) / ML Kit (Android)
```

Each pass tries the layers in order and stops at its first hit, even
when the chain has only tree selectors. The whole `tapOn` chain has
one 5 s lookup bound, or the step's `timeout:`. A layer that is covered, off the
screen or still moving counts as absent in that pass. An OCR hit
uses the centre of the recognized text's box. A layer that uses the
iOS `tap_xcui` route can also wait inside the runner, up to about 7 s
in a pass. Put a point last. It is used only when the lookup ends with
no other hit, or after the first pass at a zero bound. The flow parser
refuses a point before any other layer.

The [run report](05-cli.md#output-formats) records every walked chain
as `chainHit` with a zero-based `layer`, the displayed `selector`, a
one-based `pass` and an `outcome`:

- A hit names the layer, such as `chainHit: fallback[1] { id="b" }, pass 3`
- A miss has null `layer` and `selector`, including on an optional skip.
  The console says `chainHit: no layer after N passes`. The failure hint
  gives the last pass's per-layer trace, such as `fallback[0] …: MISS`
- A layer failure, such as a runner error, a touch that misses or a
  failed last-resort touch, names the layer on the console:
  `chainHit: failed at fallback[0] { id="a" }, pass 1`

### Double tap

```yaml
- doubleTapOn:
    id: "photo-1"
```

- Over MCP it is `smix_double_tap`; the command line has none.
- Two touches, 80ms apart on iOS, ~150ms on Android — inside every
  platform's double-tap window.
- Resolved on the host and judged like `tapOn`: the step fails with
  `TAP_MISSED` when the touch went to something other than the element
  (a dialog over it, a row that moved), instead of passing because a
  touch was sent.
- iOS: one synthesised event carrying both touches. Android: the
  runner's coordinate double tap.

### Long press

```yaml
- longPressOn:
    id: "list-row-3"
    duration: 1500     # ms
```

- iOS: a synthesised touch held on the element's centre for `duration`.
  `XCUIElement.press(forDuration:)` is not used — it was measured taking
  a constant ~2.6s for every hold from 500ms to 6000ms on iOS 26.5, so
  the duration it performed was not the one it was given.
- Android: one finger down on the element's centre, held for `duration`,
  and lifted in place, with no moves in between. Before 26.8 the runner
  held the press with a move event every 5 ms, so the press the app
  received lasted several times `duration` (a 1500 ms press took about
  10 s), and an app slow to process those moves could fail it.
- Releasing the press counts as a click when the element has no
  long-press handler, on both platforms. To test what happens when a
  control is rebuilt while it is pressed, long-press it and check
  whether the release clicked it.
- Judged like `tapOn` on both platforms: a press delivered to something
  other than the element fails with `TAP_MISSED`.

A place with nothing nameable — an empty spot on a home screen, which a
long press puts into edit mode — is pressed by point:

```yaml
- longPressOn:
    point: "50%,45%"
    duration: 1000
```

The same from the command line and MCP:
`smix long-press point:50%,45% --duration-ms 1000`,
`smix_long_press { target: { point: "50%,45%" }, durationMs: 1000 }`.

#### Capturing the held state

Verifying a pressed appearance — a highlight, a scale-down, a ghost
background — means seeing the screen *while* the touch is down.

```yaml
- longPressOn:
    id: "hdr-back-btn"
    duration: 1500
    captureDuring: true
```

Frames are written to `--debug-output` when given, else `.smix/press/`,
one PNG per capture, named for where it sits relative to the press:

| suffix | meaning |
|---|---|
| `-during` | the touch was provably down for the whole capture |
| `-unplaced` | the capture straddles a boundary; its pixels could be from either side |
| `-outside` | the touch was provably not down for part of it |

The step **fails** when no frame can be placed inside the press, rather
than handing back frames that might be of the resting screen. That
failure is the one this exists to prevent: screenshotting alongside a
press and reading a resting screen as "the animation never fired".

`duration` must be at least **800ms**. The gesture call carries
290-342ms of overhead and a capture takes 190-350ms, so a shorter hold
leaves no stretch a frame provably sits inside. 800ms yields one placed
frame; 1500ms yields three.

Android does not support `captureDuring`: `UiDevice.swipe` reports
nothing about when the touch was down, so no frame could be placed.

## Text input

### Fill

```yaml
- inputText:
    id: "form-email-input"
    text: "alice@example.com"    # replaces what the field holds
- inputText: "alice@example.com" # types into the focused field, appending
```

**You can only replace a field you named.** The mapping form above
empties the field first, so returning to a screen and filling it again
leaves the second value rather than both concatenated — which is
invisible in a password field and surfaces as a login that fails with
the right password typed. The scalar form has no field to empty: it
types wherever focus already is, at the caret, which is also what
maestro's `inputText` and `pasteText` do. smix never moves the caret,
so the text lands after the old text only when the caret stands at its
end; a tap in the middle of a field's text puts the caret there, and the
new text goes in there, on both platforms. A named field's mapping form,
`smix fill`, MCP `smix_fill` and the SDK's `fill` replace the whole text, and
so does the mapping form aimed at words read off the screen (`ocrText:`) or
an anchored place.

To append to a named field, clear nothing and type into the focus you
already have: `tapOn` it, then the scalar form.

- iOS: XCUI `typeText` after explicit field tap (focus + type).
- A named field is looked for the way `tapOn` looks for its target, for
  as long as `tapOn` looks, on both platforms. When it is not on screen
  the step fails as `ELEMENT_NOT_FOUND` with the elements on screen and
  nothing is typed anywhere. `smix fill`, MCP `smix_fill` and the SDK's
  `fill` / `clear` with a selector do the same.
- `inputText: { secret: NAME }` with an `ocrText:` target uses the same
  lookup and focus path as plain `inputText`. If the look before the tap
  does not find the OCR or anchored target, both forms fail before typing,
  including with `method: setText`. `copyTextFrom` waits up to 5 s
  for the source element.
- `inputText` into words found by OCR or into an anchored place: smix taps
  the place once and looks for it once more. When that second look fails or
  finds nothing, the point that was tapped is the one checked. The text is
  typed only when the focused field's frame holds that place, on Android a
  focused field that takes text. Otherwise the step fails with
  `ELEMENT_NOT_FOUND` and types nothing. On iOS `--force-key-events` sends
  the text even then, into whatever holds the focus, adds it to what that
  field holds without clearing anything, and the result is not verified.
  Otherwise the step replaces what the field holds, as one aimed at a named
  field does: the field is emptied first, and the clear goes only where the
  text would, so a field that fails the check is neither cleared nor
  written. To add to what the
  field holds, tap the place, then use the scalar form. With
  `method: setText` the same holds, on Android only.
- iOS, typing into the existing focus: the runner types once some element holds
  keyboard focus or a keyboard is up. Focus can follow a tap late (the
  first field after a cold launch), so when it sees neither it looks
  again every 0.1 s for up to 2 s before the step fails as nothing to
  type into. Focus already there costs one look.
- A fill or clear that names a field types or deletes only when the
  runner saw the keyboard focus in the field it tapped: in the element,
  inside it or drawn inside it, or, when the runner finds no element with
  the element's identifier, label or (Android) words, in a field at the
  place that was tapped.
  Otherwise it looks again for up to 6 s and then
  fails with `ELEMENT_NOT_FOUND`, saying where the focus was or that no
  element held it; nothing was sent in that request. On Android a field
  needs a focused node that takes text, and a fill whose clear went out
  before the refusal says what that clear did to the field. Give each field
  its own identifier, and do not give a frame the identifier of another field; when fields share a name smix goes by the place of the
  tap, and text can still reach another row, with the step passing, if the app
  moves the rows between the tap and the typing (on iOS; on Android see the
  next sentences). On Android smix follows the field the fill's tap reached by its node wherever it moves, so text can also reach another row when the app gives that field another row's data while it holds the focus: in a `RecyclerView` whose layout manager scrolls in neither direction (every row reports row and column 0), in a container of the app's own that reuses its views and does not report itself as a list, when a row's data is replaced at the same position of a list, or when a Compose field's content is replaced in place; in these cases the text lands in the field that now shows the other row and the fill reports success (ok). A field a list moved to another row (only the row and column of the nearest list around the field are compared), a field in a staggered grid or in a list that reports itself as one but numbers no rows, and a field whose text changed between the tap and the typing are refused as before. That includes a row the app inserts above the tapped one while the fill runs: the focused field keeps showing the item that was tapped, now one position further down the list, so the text would go to the right item, and the fill can still be refused with `ELEMENT_NOT_FOUND` (the runner answers `focus_not_in_target`) because the field is no longer at the row it was tapped at. Swift, Kotlin and
  TypeScript `fill`, and their `inputText` given the id that was tapped, send only the
  identifier: when the runner still sees several fields with it as the wait for
  the focus ends, it refuses the request. These SDKs' `fill` is refused before
  the tap when, of what the selector matched, nothing with the identifier it
  would send is or holds what smix reads as a text field, and another element
  carries that identifier; when the runner sees two or more text fields with
  it, the runner refuses instead. Give the field an identifier that nothing else carries and
  fill by it: one that a caption, a button or a frame carries too can be
  refused, also when the selector is that identifier.
  On Android a tap that lands on a frame, a caption or an icon rather than
  on a field, and makes the app focus a field that then moves away from the
  place of the tap, is refused as well: smix does not take a field for the
  one the tap was for only because the app focused it. Name the field itself.
- iOS, `--force-key-events`, or `forceKeyEvents: true` on the one step: the
  runner looks for the focus once and, when
  it does not see it in the field, sends the keys anyway: 4 delete keys
  when the step clears first, then the text. A fill by id clears blind
  this way: the 4 backward deletes go into whatever field holds the focus,
  which can be another field than the one named, and the text follows them
  there. The result is then not
  verified, `focusJudged` says what the look saw, and a warning says that
  text the field already held may remain. On Android the characters are
  then sent only as key events: text past plain ASCII and `method:
  setText` are refused, and whether the focus is checked does not change.
- iOS: a field that shows no focus can also be tapped and then typed into
  by `inputText` with no selector, while a keyboard is up. This types after
  what the field holds and clears nothing. On Android there is no such way:
  `inputText` with no selector needs a focused field that takes text too.
- When neither a focus nor a keyboard is seen, tap the field and type with
  `inputText: { text: "…", forceKeyEvents: true }`: on iOS the keys then go
  to whatever holds the focus.
- Android: Kotlin `/input-text` → `am instrument` shell input (UiAutomation.executeShellCommand wraps `input text`).
- Android, no field named: nothing is tapped. The text goes to the field
  that holds input focus, read back afterwards; with no such field the
  step fails as nothing to type into. `tapOn` the field first.
- Android, with a named field: the tree read that finds the field also
  supplies the tap point and the bounds used to check focus; a field with
  no identifier or label is looked for once more after the tap, for its
  bounds; so is a target whose name two or more fields carry or lie under,
  and one that is no field and holds none when another element has its name.
  Key-events dispatch changes how the characters
  are sent after that lookup.
- On both platforms, two consecutive reads of the expected value verify
  the fill. The runner uses length for a masking field. A fill
  fails with `ASSERTION_FAILED` and cause `app` when two reads in a row
  agree on other text. While the field shows nothing of the expected text
  yet, or only its beginning, smix first keeps reading, for up to 3 s by
  default. Use `reads:` when the app formats the value and `readsSecret:`
  when the expected value is a secret. On Android, supplying the expected
  value turns off the per-chunk checks and repairs. Missing keys show up
  in the field's reading.
- On Android, `inputText` and `setText` choose a field first from the
  selector matches, as do `fill`, `fill --set-text` and SDK clear.
- Special chars: spaces and backslashes are escaped internally. On
  Android, `input text` cannot type anything past ASCII (it throws), so
  text with such characters — Japanese, emoji, accented letters — is set
  on the focused field as a whole (`ACTION_SET_TEXT`: what it held, then
  the new text) and read back the same way. No key goes through the
  keyboard, and the app's text listeners still hear the change. A masked
  field that already holds text cannot be read back to keep, so such text
  is refused there; clear the field first.
- Important Android quirk: UiAutomation.executeShellCommand does NOT use `sh -c`, so quote-wrapping the text causes literal quotes. The runner handles this; do not pre-quote yourself.

### Set without the keyboard

```yaml
- inputText:
    id: "form-email-input"
    text: "probe@example.test"
    method: setText              # replaces what the field holds
- inputText:
    text: "probe@example.test"
    method: setText              # the focused field, appending
```

`input text` presses keys, and the keys go through whatever keyboard
the device has up. A keyboard in a Chinese, Japanese or Korean input
mode composes Latin keys into its own script: on a Samsung S22 in
Chinese mode, `probe@example.test` landed as `probe@买票了.`. The read-back
catches it and fails the step with `ASSERTION_FAILED` and cause `app`.
Use `method: setText` when you want to put the original text in the
field without passing through the keyboard.

`method: setText` puts the text in without the keyboard: the field is
given what it held with the new text after it (`ACTION_SET_TEXT`), so no
input method sees a key. The field is read back as a typed one is, and
the app's text listeners still hear the change. `method: type` is the
default spelled out. From the command line it is `smix fill --set-text`.

- Android can choose `ACTION_SET_TEXT` before sending keys when the
  requested characters cannot be typed. Once it has sent keys, a
  typing mismatch fails and leaves what the field read. The runner
  does not switch to `ACTION_SET_TEXT` to retry it.
- A named field is emptied first, by a set as well: no key reaches the
  app, and a field that refuses the set keeps its text and fails the step.
  From Android 14 on, `method: type` empties a field that is no Compose one
  by select all (`Ctrl+A`) and Delete, which an app can act on itself (a
  list that selects all its rows, a field of chips that removes the last
  one). Use `method: setText` for an app that this upsets.
- No pasteboard: the device's clipboard is shared with the user's Mac
  and their other devices.
- Android only. iOS refuses the step by name: XCUITest enters text by
  typing it.
- A masked field that already holds text is refused, as it is for text
  past ASCII: its content cannot be read back to keep. Clear it first,
  or name it — a named field is emptied before the set.
- If the app reformats or limits what is set, give the expected value
  in `reads:` to accept that result.

### Clear

```yaml
- eraseText: 5     # backspace 5 times (default 50 if omitted)
- eraseText        # default depth
```

- iOS: XCUI `typeText(XCUIKeyboardKeyDelete)` × N.
- Android: dispatched as N "BACK" key events (or N input shell calls if BACK not available).

The Rust SDK's `App::clear` clears a named field or the existing focus
and returns what it read in `Cleared`. After tapping a named field it
refuses with `ELEMENT_NOT_FOUND` and deletes nothing if the runner does
not see the keyboard focus in it for 6 s. If the field still holds text after the
clear's 2 s read bound, the clear fails.

### Hide keyboard

```yaml
- hideKeyboard
```

- iOS: the keyboard's Return or Done key, an iPad keyboard's Hide keyboard
  key (the keyboard goes and the field keeps its focus), a drag of the
  field's scroll view into the keyboard, then one from inside a text view,
  then a touch on an empty spot above the keyboard — until the keyboard is gone and no field holds focus.
  An iPad popover's dismiss region counts as something that acts, so the
  touch never lands outside a card and closes it. In a multi-line text view
  Return and Done come last, since they write a new line there unless the
  app takes them; a text view whose text changed answers
  `keyboard_text_changed`. `smix hide-keyboard`
  says which of these put the keyboard away; over MCP it is
  `smix_hide_keyboard`. A
  return key named for an action (Go, Search, Continue, Next) is never
  pressed: it is the field's submit. The touch lands above the bar drawn over the keys (suggestions,
  Passwords) and never on a button, field, link or other control, so it
  cannot submit a form. A form whose only ways out are its return key or
  a button answers `keyboard_did_not_close` instead of pressing one, and
  names the field's return key when it is one of those (`return key:
  Search, the field's own submit, not pressed`). If submitting is what
  the flow wants, `pressKey: enter` presses it. A field that already
  holds focus with no keyboard in the tree yet (the first keyboard on a
  simulator just booted comes up slowly) is given up to 2 s for the
  keyboard to arrive before the answer is "no keyboard".
- Android: the Kotlin runner's `/hide-keyboard` presses back when a
  keyboard is up, and presses nothing when none is.

**It answers about the keyboard, not about itself.** No keyboard present
is success (there is nothing to hide). A keyboard still up after every
strategy ran — read once more after the last of them, so a dismissal
that finishes late still counts — is `keyboard_did_not_close`, and a runner that raised while
looking is `keyboard_state_unknown` — see
[07 — Error codes](07-errors.md). Until 9.0.0 all four cases answered
`ok: true`.

## Pinch

```yaml
- pinch: { over: { id: "player" }, from: 1, to: 3 }
```

- iOS: two touch paths in one synthesized event record — two fingers on the
  screen at once.
- Android: two-pointer touchscreen motion events (`ACTION_POINTER_DOWN`
  … `ACTION_POINTER_UP`) injected through UiAutomation.
- `ok` means every touch of both fingers went in; whether the app zoomed is
  the next step's question (read its zoom label, or assert on what the
  zoom reveals).
- Full shape and limits: [02 — YAML reference](02-yaml-reference.md#pinch-two-fingers).

## Drag

```yaml
- drag:
    from: { id: "weather_widget" }   # an element's centre, or a point "50%,80%"
    to: "50%,12%"                    # same forms
    hold: 500       # ms the finger stays still before moving (default 500)
    duration: 800   # ms the move takes (default 800)
    release: 300    # ms it rests at the end before lifting (default 300)
```

One touch: the finger goes down at `from`, stays still for `hold`, moves to
`to` over `duration`, rests for `release`, and lifts. What a home screen, a
launcher or a reorderable list needs: the hold lets the item come loose
before the finger moves, and the rest lets a drop target such as Android's
**Remove** see the finger over it before it lets go. A `swipe` moves at
once and lifts on arrival, so it does neither.

Each end is an element (`id` / `text` / `label` / `role`, its centre),
`ocrText` (the middle of the text read), `anchorRelative`, or a point.
An element end is waited for like any other step's target.

- iOS: one touch path in one synthesized event record.
- Apple TV: refused by name; a television has no touch screen. The remote's
  arrow keys move the focus.
- Android: touchscreen motion events injected through UiAutomation — a
  down, a move every 10 ms while travelling, an up.
- `ok` means the whole touch went in; whether the item moved is the next
  step's question.

The hold matters on an iOS home screen: held 500 ms and then moved, an icon
is carried to where the finger lifts; held 700 ms or more, the icon's menu
opens first and the move picks the menu item it ends over. On an Android
launcher (Pixel), the defaults dragged a widget from the widget list onto
the home screen, a resize handle to a new size, and the widget onto
**Remove**.

From the command line: `smix drag id:weather_widget point:50%,12%`
(`--hold-ms`, `--duration-ms`, `--release-ms`). Through MCP: `smix_drag`
with `from`, `to` and `holdMs` / `durationMs` / `releaseMs`.

## Hover

```yaml
- hoverOn: { id: "settings_row" }
- hoverAway
```

- Android: mouse motion events (`SOURCE_MOUSE`, `ACTION_HOVER_MOVE`, then
  `ACTION_HOVER_EXIT` to leave) injected through UiAutomation, the events a
  Chromebook's pointer sends. `adb shell input` has no hover, which is why a
  desktop window's hover styles could not be reached before.
- iOS: refused by name.
- `ok` means every mouse event went in; whether the app drew its hover state
  is the next step's question.
- Full shape: [02 — YAML reference](02-yaml-reference.md#hover-a-mouse-pointer).

## Mouse buttons and wheel

```yaml
- rightClickOn: { id: "file_row" }
- mouseWheel: { on: { id: "file_list" }, direction: down, notches: 3, ctrl: false }
- mouseDrag: { from: { id: "card_3" }, to: { id: "done_column" } }
- mouseDrag: { from: { id: "split_divider" }, by: { x: 96, y: 0 } }
```

- Android: `SOURCE_MOUSE` events through UiAutomation — a secondary-button
  press and release, an `ACTION_SCROLL` on the vertical axis (Ctrl in the
  meta state), or a primary-button drag moved in small steps. A drag
  `by:` dp is turned into pixels at the display's density on the device.
- iOS: refused by name.
- `ok` means every event went in; whether the app opened its menu,
  scrolled or moved is the next step's question.
- The Android 14 desktop emulator image sends wheel turns and button
  presses to the view at the wrong height (see
  [02 — YAML reference](02-yaml-reference.md#mouse-buttons-and-wheel)).

## Key combinations

```yaml
- pressKey: ctrl+s
- pressKey: ctrl+shift+z
```

- Android: the key's down and up through UiAutomation with the modifiers'
  meta state, which is what `KeyEvent.isCtrlPressed()` and an app's
  shortcut handling read.
- iPhone / iPad simulator: a hardware key pressed from the Mac, when the
  simulator's hardware keyboard was set on through smix (`smix sim settings
  --device <udid> hardware-keyboard=on`) and the device reports it
  connected; `shift+tab`, `cmd+a` and the rest. Otherwise the step fails
  and names that setting. On a physical
  iPhone or iPad a combination is refused: not measured there.
- In a combination `delete` is forward delete and `backspace` is the key
  that deletes backwards (`ctrl+backspace`), on every platform, while
  `pressKey: DELETE` alone deletes backwards. `smix sim keyboard` has its
  own older words: there `ctrl+delete` is Ctrl-Backspace.
- `smix press-key` and `smix_press_key` name a refused combination as it
  was typed (`cmd+a`); a flow's refused step names it in the one
  spelling smix keeps (`meta+a`).
- Apple TV, Apple Watch, Apple Vision Pro: refused by name.

## Window size

```yaml
- setWindowSize: { width: 1024, height: 768 }
- setWindowSize: 839x768
```

- Android: the app's task is found with `am stack list` and resized with
  `am task resize`, in pixels at the display's density; the size is then
  read back from the window manager. That command takes any bounds and
  answers as if it worked, so the reading back is what the step's `ok`
  means.
- iOS: refused by name.
- `takeScreenshot: { window: true }` reads the window's bounds the same way
  and cuts the screenshot to them.
- Full shape: [02 — YAML reference](02-yaml-reference.md#window-size-a-desktop-window).

## Scroll

### One-shot scroll

```yaml
- scroll
```

- Scrolls the screen down once. It takes no value: a value is refused, not
  ignored.
- For another direction write a `swipe`, whose direction is the finger's:
  `swipe: { direction: DOWN }` scrolls up. To scroll until an element shows,
  `scrollUntilVisible` below.

### Scroll until visible

```yaml
- scrollUntilVisible:
    element:
      text: "Row #5000"
    direction: DOWN
    timeout: 30000              # ms; default 20000

# Stop earlier, or stop with the element near the middle of the screen.
- scrollUntilVisible:
    element:
      id: "row-line_crossing"
    visibilityPercentage: 60    # 1-100; default 100, the whole element
    centerElement: true         # default false

# OCR tier — for virtualized lists whose off-screen items are dropped
# from the a11y tree (RN Fabric LazyColumn/LazyRow etc.). Every look
# reads the tree first, then each ocrText in the chain's order.
- scrollUntilVisible:
    element:
      fallback:
        - id: "btn-target"
        - ocrText: "Target label"
    direction: DOWN
```

- Swipes until the element is reached, then stops.
- `direction` is which way to look for the element: `DOWN` brings what is
  below into view, and the finger moves up.
- **Reached means wholly on screen** (`visibilityPercentage: 100`, maestro's
  default). An element that merely overlaps the screen is not reached: its
  middle can be past the edge, and the `tapOn` after it would aim there.
- `centerElement: true` stops once the element's middle has come past the
  centre of the screen, from the side the content is arriving from. It gives
  up centring after four swipes — the last row of a list cannot be centred —
  and the visibility rule decides from there.
- The scroll also waits for the content to stop: a list is still gliding
  after a swipe, and a tap sent into the glide is spent stopping it.
- `timeout` (default 20 s) is the only limit. There is no swipe count.
  With `timeout: 0` the step looks once without a swipe. With the default
  visibility settings it succeeds only if the element is wholly in view.
- Failure says how much of the element the last look saw, and what was asked
  for — or that it never appeared.
- `speed` and `waitToSettleTimeoutMs` (maestro) are **refused by name**: one
  swipe is a fixed gesture on both runners, so there is no duration to set,
  and the settling above is not a number to tune.
- `label` and `optional` work as they do on other steps: `optional: true`
  turns "not reached" into a skip and the flow goes on.

### Swipe in a direction

```yaml
- swipe:
    direction: UP
```

- `direction` is the way the finger moves: `UP` takes it from 70% to 30% of
  the screen's height, the content follows, and what is below comes into
  view. `smix swipe --direction`, `smix_swipe` and the SDKs read the word
  the same way.
- This is the opposite of a `scrollUntilVisible` direction, which names
  where to look.

### Custom swipe (explicit start/end)

```yaml
- swipe:
    start: "10%,50%"
    end: "90%,50%"
```

- nx, ny normalized 0–1. `from` / `to` are the same two keys.
- A swipe is a fixed gesture and has no `duration`; a slow, held move is `drag`.
- Useful for horizontal tab bars, carousels, gesture-driven menus.

## Press hardware key

```yaml
- pressKey: ENTER
- pressKey: HOME
- pressKey: VOLUME_UP
- pressKey: LOCK
```

- Available keys: ENTER / TAB / SPACE / DELETE / ESCAPE / HOME / LOCK / VOLUME_UP / VOLUME_DOWN / ARROW_UP / ARROW_DOWN / ARROW_LEFT / ARROW_RIGHT / BACK.
- maestro's spellings (`Enter`, `Backspace`, `Volume Up`) read too; case, spaces, `_` and `-` do not matter; a name that is no key fails when the flow is read.
- **Back.** `- back`, `pressKey: BACK` and `smix press-key back` are one
  thing: on Android the system back key, on iOS the navigation bar's
  back button, and the step fails when nothing went back. It is not a
  keystroke that nobody checks — an earlier alias mapped `BACK` to
  Delete, which turned every back step into a silent backspace that
  reported success.
- **Under gesture navigation there is no back button to tap.**
  `tapOn: { id: back }` finds the three-button navigation bar's button,
  which gesture navigation — the default on current phones — does not
  have. Use `- back`: it closes a system sheet (share, permission) the
  same way in either mode.
- **`LOCK` / `VOLUME_UP` / `VOLUME_DOWN` are pressed on Android** —
  `KEYCODE_POWER` and the two volume keys, through the runner like any
  other key. `LOCK` turns the display off; the step does not unlock it
  again, so a flow that goes on driving the app has to wake the device
  first.
- **On iOS the three fail the step, naming why** (`no_such_button`):
  XCUIDevice has no lock button on any iOS target, the simulator has no
  volume buttons, and on a physical iPhone this runner has never been
  measured pressing them. A flow that runs on both platforms presses
  them inside `runFlow` with `when: { platform: Android }`. Earlier
  releases reported the three as skipped on every platform, Android
  included, and a flow passed with a step that did nothing.
- There is no `POWER` key; `Power` reads as `LOCK`.
- **On an iPhone or iPad a keyboard key goes where the device's keyboard
  state says.** Whether a hardware keyboard is connected is a setting of
  the simulator (`smix sim settings --device <udid> hardware-keyboard=on`
  or `off`), never a side effect of a key. "Connected" below means set on
  with that command on this machine and reported connected by the device;
  a keyboard the device reports that was not set through smix counts as
  not connected, and one set on that the device no longer reports fails
  every keyboard key with a sentence saying so:
  - connected: ENTER, DELETE, TAB, SPACE, ESCAPE and the four arrows are
    hardware keys pressed from the Mac. Tab and Shift-Tab move focus
    between groups of controls, the arrows inside a group, and Return and
    Escape reach the app's key commands; in a field being edited Tab
    leaves the field and types nothing.
  - not connected: ENTER, SPACE and DELETE are the software keyboard's
    keys, as before. TAB, ESCAPE and the arrows fail the step, and the
    failure names the setting: the software keyboard has no such key.
  - a physical iPhone or iPad is treated as not connected; hardware keys
    are not measured there.
  - HOME is a device button and does not depend on the keyboard.
  `smix press-key` prints how the key was sent and which element had
  focus before and after it (see [05 — CLI](05-cli.md)).
- Android: maps to KeyEvent constants via runner `/press-key`.

## App lifecycle

```yaml
- launchApp:
    appId: com.example.app
    clearState: true
    clearKeychain: true
    arguments: { debugMode: "true" }

- killApp                  # current
- killApp: com.acme.other  # named

- stopApp                  # same as killApp
```

- iOS: `simctl terminate / launch` with clearState wiping `~/Library/Caches` and defaults.
- Physical iPhone or iPad: `killApp` and `stopApp` end the app the runner session was opened for, through the runner, which reads its state back. Read in any state other than not running, the step fails with `ASSERTION_FAILED`, its `read` naming the state; not read (the runner gave no state), the step passes with a warning that the stop was not read back. Another app is refused by name: devicectl cannot end an app by its bundle id. `launchApp` stops the app first the same way; with no session for the app it launches it as it is and warns.
- Android: `am force-stop` + `pm clear` (clearState).
- `arguments` is a list of strings, or a mapping whose names and values are written out in turn; in a mapping an unquoted `true` or `false` becomes `YES` or `NO`, so quote it to send the word. On iOS they are the process's arguments (`ProcessInfo.processInfo.arguments`; a `-name value` pair is also read by `UserDefaults`). On Android each two are a string extra of the intent that starts the activity, the first its name exactly as written: `["mode", "fast"]` is `intent.getStringExtra("mode")`. An odd number is refused by name on Android, before the app is stopped or cleared. A value may hold spaces, quotes and anything else a shell would read; the string arrives as it is.
- `launchApp` (also with `clearState`, `clearKeychain` or an environment) reads back the stop it makes before the start. On a simulator, an emulator or an Android phone, an app that still has a process after the stop, such as one the system starts again, fails the step with `ASSERTION_FAILED` and `read: true`, the message naming the process, and the start is not made. A stop that could not be read goes on with a warning.
- On a physical device every step that clears something needs
  `smix sim allow-destructive --device <device>` once. Without it the run is
  refused before its first step, and a step only the run can decide on is
  refused before the app is stopped (see [05 — CLI](05-cli.md)).

## Orientation

```yaml
- setOrientation: LANDSCAPE_LEFT
- setOrientation: PORTRAIT
```

- iOS: the runner sets `XCUIDevice.shared.orientation` and reads it back for up to 3 s. On an iPhone or iPad that does not fold, a step that passed says the device reported the orientation asked for; a step whose device reported another one fails and names it. What is read is the device's orientation, the value the runner has just set, not the app's layout: an app that only lays out portrait stays portrait and the step still passes. `smix sim orientation` reports whether the app turned as `after.appTurned`.
- iOS foldable simulator (iPhone Duo): it ignores `XCUIDevice.orientation`, folded or not, so smix turns it the way Device Hub's orientation picker does and waits until the device reads the new orientation back. The orientation is measured against the lit screen. Folded, `PORTRAIT_UPSIDE_DOWN` cannot be reached; unfolded, `LANDSCAPE_LEFT` cannot. Either one is refused by name rather than ignored.
- A physical iPhone, iPad or Android device: refused by name before anything is sent, by the step and by `smix sim orientation` alike — smix has not checked a turn on one.
- visionOS (Vision Pro simulator): refused — a headset has no device orientation.
- Android: the runner freezes the display's rotation and reads it back; a step that does not arrive fails with `rotation_did_not_take`. Rotation is counted from the display's natural axis, so `PORTRAIT` on a tablet whose screen is landscape at rest turns it to portrait.
- Android emulator: its gravity sensor is laid for the same side first, so an activity that follows the sensor rather than the user's rotation (`sensorLandscape`, `fullSensor`) turns too.
- The CLI does the same turn outside a flow: `smix sim orientation --device <device> portrait`.
- Some apps lock orientation in Info.plist / manifest → setOrientation no-op; assert with `assertVisible` against orientation-dependent label to verify.

## Folding (foldable simulators)

```yaml
- setPosture: open        # closed / halfOpen / open
```

- iOS simulators with two screens (iPhone Duo). Folds the device the way Device Hub's hinge control does, with no window on screen and no permission needed, and returns once the screen the posture lights is the lit one: the outer screen when `closed`, the inner one when `halfOpen` or `open`. A fold takes about 1–5 s.
- A device with one screen is refused ("it has one screen, so it does not fold"); Android emulators and phones are refused by name.
- Taps, swipes, screenshots and OCR follow the lit screen in either posture, including an app laid out landscape on the inner screen.
- From the shell: `smix sim posture --device <device> closed|half-open|open`.

## Digital Crown (Apple Watch, Vision Pro)

```yaml
- rotateCrown: 1                            # one full turn; negative turns back
- rotateCrown: { rotations: -0.5, velocity: 2 }   # velocity: turns a second
```

- An Apple Watch or Apple Vision Pro simulator: the runner turns the crown with
  `XCUIDevice.rotateDigitalCrown`. A positive turn scrolls a list on towards its later rows; on a
  watch's Settings list one full turn moved it about three rows.
- XCTest takes about 5 s for a turn of any size, before the time the turn itself takes at the speed
  given (three turns at half a turn a second: about 11 s).
- Any other device refuses by name, an Android one included: "only an Apple Watch or an Apple Vision
  Pro has a Digital Crown", and to scroll with `scroll` or `scrollUntilVisible` instead.

## Vision Pro (visionOS simulators)

The iOS runner also drives an Apple Vision Pro simulator: `smix runner up --device <udid> --platform ios --app <bundle-id>`.
`tree`, `describe`, `tap`, `fill`, `sim screenshot`, `smix system-popups` / `system-popup-action`, and
flows with `launchApp`, `tapOn`, `inputText`, `extendedWaitUntil` and `assertVisible` work there.

- A tap is XCUI's tap on the element under the point, by its identifier; a point with no identified
  element under it is tapped as a coordinate. The event synthesis the iOS runner uses elsewhere is
  refused on visionOS.
- A window keeps the shape it has: there is no interface orientation to turn it by.
- System alerts (a permission prompt among them) are hosted by RealityNotifications. They are listed
  as `type: alert`; their buttons are `b-0`, `b-1`, … in order.
- Swipes, scrolls and `back` have not been verified there.

## Apple Watch (watchOS simulators)

The iOS runner has a watchOS build: `smix runner up --device <udid> --app <watch app>` picks it from the
device. `tree`, `describe`, `tap` (by selector or at a point), `swipe`, `scrollUntilVisible`,
`long-press`, `rotateCrown` and flows with `assertVisible` work there.

- The top of a watch screen is the status bar with the clock. A row partly under it takes no tap,
  even on the part that shows, so a scroll stops only once its target is clear of it, and a tap on
  something wholly under it is refused by name.
- `pressKey home` presses the Digital Crown in; every other key is refused by name (a watch has no
  keyboard). Scroll with `rotateCrown` or `swipe`.
- `ocrText:` selectors are refused by name: watchOS has no text recognition.

## Apple TV (tvOS simulators)

The runner builds for tvOS too. A television takes no touch: every act goes through the remote.

- A tap — by selector or at a point — moves the focus onto the element, one arrow press at a time
  toward it, then presses select. A focus that stops moving or never arrives is a failed step, not a
  tap somewhere else. A double tap presses select twice; a long press holds it.
- `pressKey` takes the remote's buttons: `arrowUp` / `arrowDown` / `arrowLeft` / `arrowRight` move
  the focus, `return` selects, `escape` or `back` is Menu, `space` is play/pause, `home` is home.
  Any other key is refused by name. `back` presses Menu; `scrollUntilVisible` presses arrows toward
  what it looks for.
- `swipe` is refused by name, in every form (`direction`, `from` / `to`, `over`): a television has
  no touch screen, and nothing is sent in the swipe's place. The refusal names the arrow to press
  instead, the one that goes where the swipe would have looked: for `swipe: { direction: UP }`,
  which on a phone brings what is below into view, write `- pressKey: arrowDown`
  (`smix press-key arrowDown`; `smix_press_key` with `"key": "arrowDown"`).
- `drag` is refused by name for the same reason: there is no finger to hold down.
- A bare `scroll` names no finger, only that the flow wants to see what is further down, and a
  remote can do that: it presses the down arrow once, the same press as `- pressKey: arrowDown`.
- The tree marks the element holding the focus (`hasFocus`).
- An Apple TV simulator runs alone on its machine (`smix sim budget --need tv` says whether there is
  room).

## System permissions

```yaml
- setPermissions:
    camera: allow
    location: allow
    notifications: allow
    photos: deny
```

- iOS: `simctl privacy grant/deny`.
- iOS `notifications`: iOS 27 simulators refuse it (`simctl privacy` says "Operation not permitted" for grant, revoke and reset, because notification authorization is not a TCC record), and the step fails saying so. Let the app ask and answer the prompt with `tapOn: "Allow"` or `tapOn: "Don't Allow"` (see [Tap a button on a system popup](#tap-a-button-on-a-system-popup)). A reinstall forgets the answer. Between runs, with no runner up, `smix sim permission --device <DEVICE> --app <BUNDLE> notifications allow` sets it without a prompt.
- Android: `adb shell pm grant <pkg> android.permission.<NAME>` or revoke.
- Available keys: camera / microphone / location / contacts / photos / calendar / notifications / motion / faceid / siri / health.
- iOS `bluetooth`, `health`, `faceid` and `homekit` cannot be set on a simulator: `simctl privacy` has no service for them. A flow's `setPermissions`, or a `launchApp`'s `permissions`, naming one is refused by name before anything is sent, as `smix sim permission` refuses it: the step fails (`smix run` exits 3) with `cause: flow` and `<name> cannot be set on a simulator: the simulator's privacy tool (`simctl privacy`) has no service for <name>, and smix has no other way to change it there. Nothing was sent`.

## Deep links / openLink

```yaml
- openLink: "myapp://home/details/42"
- openLink:
    link: "https://example.com"
```

- iOS: `xcrun simctl openurl`.
- Android: `adb shell am start -W -a android.intent.action.VIEW -d '<url>' <pkg>`.

## Recording

```yaml
- startRecording: "trace.mp4"
- stopRecording
- takeScreenshot: "step5.png"
```

- iOS: `simctl io recordVideo` (background process).
- Android: `screenrecord` shell command (background process).

## Output destinations

`smix run --debug-output <DIR>` writes each step's JSON, a screenshot and tree when a step fails, and `run-summary.json` into `<DIR>`; without it a run writes no step files. See `05-cli.md`.

## See also

- [02-yaml-reference.md](02-yaml-reference.md) — full step grammar
- [03-selectors.md](03-selectors.md) — how to identify the element to act on
- [05-cli.md](05-cli.md) — when you want to invoke actions one-shot via CLI (not YAML)
