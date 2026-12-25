# 03 — Selectors

> How to target an element on screen. smix supports 12 base selector forms + spatial / index / state modifiers. Pick by **specificity**: testid > role > text > spatial > coord.

## Specificity order (use the first one that works for your case)

```
strongest (production-ready, stable across rebuild / i18n / screen size)
  1. Id          — accessibility identifier (testTag) — PREFERRED
  2. Role        — semantic role + optional name pattern
  3. Label       — accessibility label (often = display text)
weaker (display text — can break under i18n / rename)
  4. Text        — literal or regex
  5. LocalizedText — per-locale text table
  6. OcrText     — Vision (iOS) / ML Kit (Android) — also handles non-accessibility text (PDFs, video labels, hardware tests)
spatial (when target lacks own id but a sibling does)
  7. Anchor      — anchor-only ("the button below Header")
  8. AnchorRelative — anchor + (dx, dy) normalized offset
worst (escape hatch — fragile, breaks on layout change)
  9. Focused     — current focus only
  10. Point      — direct viewport coordinate
  11. Fallback   — chain of any above; first hit wins
```

**Rule of thumb**: a yaml that uses `Id:` is durable; one that uses `Point:` is brittle. Reach for spatial / OCR only when the upstream component genuinely lacks an accessibility identifier you can fix.

## The same selector in three places

A selector is one idea written three ways, and the three are easy to
confuse when you move between them in one session:

| where | how it is written |
|---|---|
| flow yaml | `tapOn:`<br>`    id: "submit-button"` |
| CLI | `smix tap "id:submit-button"` |
| MCP tool | `{"id": "submit-button"}` |

The CLI's form is `field:value`, one colon, no spaces — `id=` is not
accepted, and the error says so with the right form in it. Every field
name is the same across all three; only the punctuation differs.

## Naming two things at once

A selector map may carry more than one base key. It means **and** — the
one element that satisfies both:

```yaml
# the element whose id is home-counter-label AND whose text is "1"
- assertVisible:
    id: "home-counter-label"
    text: "1"
```

The more specific key becomes the form (`id` > `label` > `text`, the
same order as the specificity list above); the rest narrow it. Any verb
that takes a selector reads it the same way. `role` joins the same way:
`{ id: save, role: button }` is the element with that id that is also a
button.

The other forms are each a way of *finding* an element, not something it
is, and one of them is the whole selector: `ocrText`, `localizedText`,
`anchored`, `fallback`. Beside `id` / `label` / `text` / `role`, or beside
each other, the second would be read by nobody, so the map is refused; to
try one and then the other write a `fallback:` chain. `anchored` and
`fallback` take no other key at all beside them — the modifiers go on the
selectors inside.

**What this is not.** The spatial keys (`near`, `below`, `inside`, …)
constrain a candidate by *another* node's geometry, and `ancestor`
constrains it by its parent chain. This constrains the candidate
itself.

`role` + `name` is one form spelled with two keys, not a conjunction —
`name` has only ever been role's optional qualifier, and without `role`
it is refused.

> Before 3.0 the second key was read by nobody: `{ id: X, text: Y }`
> parsed to `Text { Y }` and the id was dropped, so it matched any
> element reading Y. The form was already written in these guides, and
> in flows; what it meant is what it says now.

## The 12 selector forms

### 1. Id (preferred, stable)

```yaml
- tapOn:
    id: "home-increment-btn"
```

- Matches `accessibilityIdentifier` (iOS). On Android it matches the
  **resource id**: `android:id` on a View, or a Compose `testTag` exposed
  through `testTagsAsResourceId`.
- **It never matches `contentDescription`.** A hand-written View layer
  that names its elements with `contentDescription` and no `android:id`
  is reachable by `text:` or `label:` and not by `id:` — which reads as
  "the element is not there" rather than "you asked by the wrong name".
  A consumer lost an afternoon to this, and the line above named only
  the Compose half, so nothing they read said otherwise.
- Strict equality on id string.
- Use this whenever you can add a testid to the app under test. Where you
  cannot, `fallback: [{ id: … }, { text: … }]` covers both shapes in one
  flow — the first form that resolves wins.

### 2. Text (literal or regex)

```yaml
# Literal
- tapOn:
    text: "Submit"

# Regex — say so. A plain string is matched literally unless it
# contains `|`, which is the one character that promotes it.
- tapOn:
    text: { regex: "Row #[0-9]+" }

# Common pattern: anchored ^...$
- tapOn:
    text: { regex: "^Help$" }   # exclude "Help Center" etc
```

- Matches displayed text (label, attributed string, button title, accessible label).
- Also matches an element's `value`. On iOS that is what a control or a
  field reports. On Android (27+) it is what a Compose text field holds, or
  the `stateDescription` of an element that is not a text field: `On`,
  `3 of 5`. When a state's word matches more than you meant, name the
  element by `id:` or narrow the selector. An app that carries the probe has
  the state only where it is set on the element, so three are read in an app
  without the probe and not in one with it: the "On" that Compose works out
  for TalkBack from a `toggleable` or its `Switch`; the percentage a progress
  bar tells accessibility alone; and the "Empty" of an empty Compose field
  that is read-only or disabled, has a role of its own, as a drop-down does,
  and has no label, description or placeholder text. `checked:` reads the same in both.
- Regex syntax is the Rust `regex` crate's on both platforms: the pattern
  is matched on the host, against the tree the runner returned. It has
  inline flags (`(?s)`, `(?m)`), and no look-around or back-references.
- A regex is a search: `Row #[0-9]+` matches an element whose text merely
  contains it. `^` and `$` pin it to the ends of the text.
- `flags` defaults to `"i"`; matching is case-insensitive either way.
- Curly and straight quotes are the same character to a match: `text:
  "Don't allow"` finds a button that reads `Don’t allow`, which is how both
  Android's permission dialog and iOS's alerts typeset it, and a selector
  copied from the screen still finds a straight one.
- A bare string is **not** scanned for metacharacters. `Delete?` and
  `3.5` are ordinary labels, and treating them as patterns would
  silently widen what they match — the failure that does not announce
  itself. The one exception is `|`, which has meant alternation here
  since before the explicit form existed.
- A row that reads its title and its value as one element — a settings
  row whose label is `"Time Zone, JST"` — does not match its title
  alone: matching is on the whole text. Match the title with
  `text: { regex: "^Time Zone\\b" }`; a miss on the title alone offers
  exactly that as its first suggestion.

#### Text over several lines

A label that runs over several lines holds a line break where each line
ends, and the break is a character like any other: it is never folded
into a space, and nothing is trimmed from either end of the text.

```yaml
# The whole text. `\n` is a line break only between double quotes.
- assertVisible:
    text: "Clockwise: In (+1)\nCounter-clockwise: Out (-1)"

# The same, typed as lines. `|-`, not `|`: a plain `|` block ends with one
# more line break, which the label does not have.
- assertNotVisible:
    text: |-
      Clockwise: In (+1)
      Counter-clockwise: Out (-1)

# One line of it. A regex is a search, so the first line alone matches.
- assertVisible:
    text: { regex: "^Clockwise: In" }

# Across the lines. `.` stops at a line break unless the pattern starts
# with `(?s)`; `[\s\S]` crosses one anywhere.
- assertVisible:
    text: { regex: "(?s)^Clockwise.*Out \\(-1\\)$" }
```

- `text: "Clockwise: In (+1)"` alone does not match: a literal is the
  whole text, as with the settings row above.
- Between single quotes, or with no quotes, `\n` is a backslash and an
  `n`, and a folded block (`>`) turns each break into a space. Neither
  matches. A text carried over from a report or a log with `\n` in it
  needs the double quotes.
- `^` and `$` are the ends of the whole text. `(?m)` makes them the ends
  of each line: `{ regex: "(?m)^Counter-clockwise" }`.
- Text built on Windows may end its lines with a carriage return and a
  line feed. A literal has to carry both (`"\r\n"`); in a regex `\s+`
  takes either.
- `label:` follows the same rules as a literal `text:`, and both work in
  `assertNotVisible`, `extendedWaitUntil` and every other verb that takes
  a selector.
- On the command line the shell has to produce the break:
  `smix find $'text:Clockwise: In (+1)\nCounter-clockwise: Out (-1)'`.
  Inside ordinary quotes `\n` stays two characters.
- To see what a label really holds, read it from `smix tree --json`,
  where a break is written `\n`.

### 3. Label (accessibility label)

```yaml
- tapOn:
    label: "Settings"
```

- Strictly matches `accessibilityLabel` (iOS) or `contentDescription` (Android).
- Differs from Text: an icon button often has `text:""` but `label:"Settings"`.

### 4. Role (semantic)

```yaml
- tapOn:
    role: button
    name: "OK"     # optional name pattern (text or regex)

- assertVisible:
    role: heading
    name: "Welcome"
```

- Supported roles (docs-friendly lowercase and camelCase both accepted; wire is camelCase): button, link, textField, secureTextField, searchField, switch, toggle, checkBox, radio, image, staticText (accepts `heading` as an alias), tab, tabBar, navigationBar, cell, alert, dialog, slider, progressBar, picker, menu, menuItem, scrollView, segmentedControl, table, collectionView, webView, keyboard.
- `textField` covers one-line and multi-line fields on both platforms (an iOS `UITextView` / `TextEditor`, an Android multi-line `EditText`).
- iOS: derived from XCUIElement type + traits. Android: from AccessibilityNodeInfo class name + roleDescription.
- `role:` and its optional `name:` work anywhere a selector map does — `tapOn:`, `assertVisible:`, `extendedWaitUntil.visible:`, `scrollUntilVisible:`, etc.

#### `role: keyboard` — waiting for the software keyboard

The last entry in that list is the one people ask for without finding.
The software keyboard is an element, so it can be waited for like any
other — which is what you want when a field is focused by a tap and the
keyboard slides in over the button the next step means to press:

```yaml
- assertNotVisible: { role: "keyboard" }
- tapOn: { id: "email" }
- extendedWaitUntil:
    visible: { role: "keyboard" }
    timeout: 5000
- hideKeyboard
- extendedWaitUntil:
    notVisible: { role: "keyboard" }
    timeout: 5000
```

Both platforms answer, and it is asked of both on every release —
`keyboard-comes-and-goes.yaml` in the portable corpus and A12 in the
Android behaviour gate. On Android it was unanswerable until 7.1: the
runner knew (an input-method window is the keyboard, which is what
`hideKeyboard` has always decided on) and the tree did not carry it, so
the same flow that passed on iOS timed out there.

Two things about it are worth knowing, because both have sent people
looking for a pause instead:

- **The keys are not in the tree, and the keyboard is.** Do not wait for
  `text: "A"`; wait for the keyboard.
- **`smix describe` leaves the keyboard out of its summary**, so it is
  invisible in exactly the place you would look for it. `smix find
  "role:keyboard"` answers regardless, and so does `/tree`.

### 5. Focused

```yaml
- inputText: "hello"      # the scalar form types into the focused field, appending

- pressKey: ENTER     # often used after focused: true to submit
```

- Targets whichever element currently has keyboard focus.
- No modifiers (no `nth`, no spatial — there's only one focused element).

### 6. Anchor (spatial — anchor-only)

```yaml
- tapOn:
    text: "Edit"
    below: { text: "Settings" }   # the Edit below the Settings row

# Offset form — anchor plus a dx/dy nudge, all three required. dx and dy
# are fractions of the screen's width and height, not pixels:
- tapOn:
    anchored:
      anchor: { text: "Settings" }
      dx: 0.0
      dy: 0.05      # 5% of the screen's height below the anchor's centre
```

A point that lands off the screen fails the step (`NOT_VISIBLE`) instead of
being moved to the edge.

- `anchor` finds a stable reference element by text or id.
- Then a spatial key selects what to tap relative to it.
- Spatial keys: `near` / `below` / `above` / `leftOf` / `rightOf` / `inside` / `ancestor`.

### 7. AnchorRelative (anchor + offset)

```yaml
- tapOn:
    anchorRelative:
      anchor: "Header bar"
      dx: 0.4         # +0.4 viewport width to the right
      dy: -0.05       # -0.05 viewport height above
```

- Useful for elements that are visually adjacent but lack any accessibility relationship.
- dx/dy are viewport-normalized (so layout-tolerant).

### 8. LocalizedText (per-locale tables)

```yaml
- tapOn:
    localizedText:
      en: "Submit"
      ja: "送信"
      es: "Enviar"
```

- Detects current locale at runtime (iOS Locale.current / Android LocalConfiguration).
- Picks the matching string from the table.
- Fails if current locale has no entry.

### 9. OcrText (Vision / ML Kit)

```yaml
- tapOn:
    ocrText: "Done"

- tapOn:
    ocrText: "Confirm"
    locales: ["en", "ja"]         # optional recognition language list
```

- iOS: Apple Vision VNRecognizeTextRequest.
- Android: ML Kit Latin TextRecognition.
- Slow (~150-300ms per call) — use only when target has no testid AND text-based selectors miss (e.g., text rendered as image, PDF viewer, video frame label).
- Lines that read exactly the text count before lines that only contain it, letter case aside: "Allow" is not "Don't Allow". Text read in two or more places is on the screen, so `assertVisible`, `when: { visible: … }`, a wait and `smix find` see it. A step that needs one place (`tapOn`, `longPressOn`, `drag`, `inputText` into it) looks until its bound ends and then fails with [`AMBIGUOUS`](07-errors.md#ambiguous), naming how many places and the middle of each; it touches none of them. Write more of the line, or name the element by `id`, `text` or `label`. In a `fallback:` chain such a layer is passed over, and the chain fails with `AMBIGUOUS` when no other layer is there. `scrollUntilVisible` ends at the topmost.
- On iOS the recogniser corrects what it reads toward real words, so a code, an order number or a made-up word can be read as something else (`keep-me-zq` as `keep-me-zą`) and not be found although it is on screen. For such text prefer `id` or `text` over `ocrText`.
- Text an app keeps from accessibility is in no tree, and only `ocrText` sees it. On iOS two common ways: a view at alpha 0 is not accessible, and `UIView.animate(withDuration:delay:)` sets the end values the moment it is called — a toast that schedules its fade-out as it appears is at alpha 0 for as long as it shows, so it is on screen and missing from `smix tree`; start the fade-out when the delay is over (`DispatchQueue.main.asyncAfter`) instead. And a view that sets its own `accessibilityElements` leaves out every subview added to it later. Until the app changes, wait for such text with `ocrText`.

### 10. Point (direct coordinate)

```yaml
- tapOn:
    point: "50%,80%"        # X%,Y% of viewport
```

- nx/ny are normalized [0, 1] of viewport.
- Brittle: fails any time layout shifts.
- Use only when the target has no other identifier AND you control the layout (e.g., dev menu coord targets, OCR-derived coord).

### 11. Fallback (chain)

```yaml
- tapOn:
    fallback:
      - id: "home-cta-btn"              # try first
      - text: "Get Started"             # if id absent
      - ocrText: "Get Started"          # if text absent (rendered as image)
      - point: "50%,75%"                # last resort
```

- An entry can be a selector such as `label` or a named `role`, with
  modifiers such as `below:`. YAML refuses a chain inside a chain.
- A `tapOn` uses one 5 s lookup bound for its whole chain, whether or
  not it includes `ocrText:`. Each pass tries the layers in order and
  stops at the first hit. When two layers are present on that pass,
  the earlier one wins. No layer gets its own wait. A covered target
  counts as absent on that pass.
- A `point` can only be the last layer. The parser rejects a point
  followed by another layer. When the bound expires with no other
  hit, the tap uses the point. With a zero bound this happens after
  one pass, and a chain of only a point taps it immediately.
- A walked tap chain reports `chainHit` in the [run report](05-cli.md#output-formats)
  and on the console. The outcome is `hit`, `missed` or `failed`.
- Selector positions on both platforms accept chains, subject to the
  per-verb selector rules below.
- Where a verb returns every match rather than one, a chain gives you
  the first layer that matched, not the union of the layers.
- A layer whose pattern cannot compile is skipped; the layers after it
  still get their turn.
- Handy for production code where the same logical button might have testid in dev builds but not release builds.
- `ocrText`, `localizedText` and `anchorRelative` describe something the
  accessibility tree cannot show, so each verb reads them above the
  resolver or refuses them by name. Which verb does which is the table
  below — generated from the one the code decides by, so the two cannot
  drift apart. A refusal always says what to write instead.

<!-- BEGIN selector-matrix (generated by scripts/dev/gen-selector-matrix.py) -->

| verb | `ocrText:` | `localizedText:` | `anchored:` |
|---|---|---|---|
| `tapOn` | reads it | reads it | reads it |
| `doubleTapOn` | reads it | reads it | reads it |
| `longPressOn` | reads it | reads it | reads it |
| `repeatTap` | refuses, and says why | reads it | refuses, and says why |
| `inputText: { <target>, text }` | reads it | reads it | reads it |
| `copyTextFrom` | refuses, and says why | reads it | refuses, and says why |
| `assertVisible` | reads it | reads it | refuses, and says why |
| `assertNotVisible` | refuses, and says why | reads it | refuses, and says why |
| `extendedWaitUntil.visible` | reads it | reads it | refuses, and says why |
| `extendedWaitUntil.notVisible` | refuses, and says why | reads it | refuses, and says why |
| `scrollUntilVisible` | reads it | reads it | refuses, and says why |
| `runFlow.when.visible` / `.notVisible` | reads it | reads it | refuses, and says why |
| `takeScreenshot` annotation `at:` | refuses, and says why | refuses, and says why | refuses, and says why |

<!-- END selector-matrix -->

### 12. (Implicit shortcut) String

```yaml
- tapOn: "Submit"     # equivalent to: tapOn: { text: "Submit" }
```

- Convenience shorthand for `text:` only.

## One control, two phones

A control with no words on it — an icon button, an icon-only tab — has
one name, given for accessibility: `contentDescription` on Android,
`accessibilityLabel` on iOS. smix reads both into `label`, and `text:`
checks `label` among the fields it matches, so either form reaches it.
Measured on both platforms with the fixture's icon-only controls, each
pressed once per row and the press read from the app's own count:

| platform | control | name lands in | `text:` finds / presses | `label:` finds / presses | `fallback: [text, label]` presses |
|---|---|---|---|---|---|
| Android | Compose, `semantics { contentDescription }` | `label` (both readers) | yes / yes | yes / yes | yes |
| Android | `ImageButton` hosted by `AndroidView`, `contentDescription` | `label` (both readers) | yes / yes | yes / yes | yes |
| iOS | SwiftUI `Button` with an image, `.accessibilityLabel` | `label` | yes / yes | yes / yes | yes |

So for an icon-only control, `label:` is the precise form and `text:`
also works. Write a chain when the two phones name the control
differently — an Android build describing it "Pause", an iOS build
labelling it "Pause recording":

```yaml
- tapOn:
    fallback:
      - label: "Pause"
      - label: "Pause recording"
```

A control hosted by `AndroidView` inside Compose is visible to flows
since 11.0 — before it, the semantics probe did not walk into it, and a
flow on an app carrying the probe could not see it under any name.

On Android, in an app that carries the probe, the page inside a `WebView`
is not part of the tree a selector is resolved on: a field of the page
cannot be found or filled by its id or name there. `smix tree --reader
a11y` shows the page, but `tapOn`, `inputText` and `fill` do not use that
reader.

## Modifiers

### Spatial (works on Text / Id / Label / Role / Anchor selectors)

```yaml
- tapOn:
    text: "Cancel"
    near: "Login"            # closest visible "Cancel" to "Login" anchor

- tapOn:
    role: button
    below: "Header"          # button below the Header element

- tapOn:
    role: textfield
    rightOf: "Email"         # textfield to the right of "Email" label

- tapOn:
    id: "list-row-content"
    inside: "modal-list"     # row that is descendant of modal-list

- tapOn:
    role: button
    ancestor: "modal-overlay"  # button anywhere in the modal subtree
```

### Index (nth / first / last)

```yaml
- tapOn:
    text: "Item.*"
    nth: 2          # 0-indexed: 3rd match

- tapOn:
    text: "Card.*"
    first: true     # equivalent to nth: 0

- tapOn:
    text: "Page.*"
    last: true      # last in document order
```

When a selector matches several elements and some of them are under
something drawn over them — a form sheet or popover card on an iPad, an
alert, the keyboard — or have their centre off the screen, the ones a touch
reaches are taken first, so `tapOn: { id: row }`
presses the row on the card rather than the one behind it with the same
id. When every match is covered, the step fails `NOT_VISIBLE` rather than
touching the cover. `smix tree` marks a covered element `(covered — a touch
does not reach it)`.

### State (enabled / selected / checked)

Keep only the matches in a given state. Each takes `true` or `false`;
anything else is refused when the flow is read.

```yaml
- assertVisible:
    id: "tab-info"
    selected: true      # the Info tab is the selected one

- assertVisible:
    text: "Wi-Fi"
    checked: false      # the Wi-Fi switch is off

- tapOn:
    text: "Continue"
    enabled: true       # the button that takes input, not the greyed copy
```

- `selected` — the selected one of its group: a tab, a segment, a picked
  row.
- `checked` — a switch, checkbox or radio that is on. An element that
  cannot be checked reads as not checked, so `checked: false` also keeps
  plain buttons and text.
- `enabled` — `false` keeps only disabled elements.

Where the state comes from: on iOS, `selected` and `enabled` are what
XCUITest reports, and a switch, checkbox or radio counts as checked when
its value is `1`. On Android, all three come from the accessibility node;
in an app that carries smix-probe they come from the View (`isSelected`,
`Checkable.isChecked`) or from Compose semantics, mapped the way Compose
maps them for TalkBack: a `selectable` with `Role.Tab` is selected, any
other `selectable` (a radio row) is checked, a `toggleable` is checked
when on, and an indeterminate tri-state box is not checked. `smix tree --json` shows `selected` on every node and `checked`
on the Android nodes that can be checked; an iOS switch shows its `value`.

### Combining modifiers

Spatial + index = picky:

```yaml
- tapOn:
    text: "Edit"
    inside: "modal"
    nth: 1            # 2nd "Edit" within modal subtree
```

## Selector resolution diagnostics

If a selector matches zero elements, the failure message includes:
- The selector you used (full canonicalized form)
- `on screen:` the windows the screen held, whose they are, which holds the focus
- `visible elements (N of M, …):` the first N of M elements a reader could name, the focused app's first
- `suggestions:` text strings of nearby elements that *could* have been what you meant

Read the suggestions block carefully — it's tuned to surface i18n drift and missing testid issues.

```
ELEMENT_NOT_FOUND: tap_by_id: element not found — id="home-incremnt-btn"
  on screen: com.example.app (application, focused)
  visible elements (3 of 3, the focused app's first):
    - id="home-counter-label" text="0"
    - id="home-increment-btn" text="+1"   ← typo in your selector!
    - id="home-reset-btn" text="Reset"
  suggestions:
    - "home-increment-btn" (id, exact match to a sibling)
```

## Common pitfalls

- **Compose modal hosts in separate window.** `testTagsAsResourceId` on a root screen does NOT propagate into BottomSheet / AlertDialog. Each modal content + dialog button must add its own `.semantics { testTagsAsResourceId = true }`. See [08-cookbook.md](08-cookbook.md) §modal-testtags.
- **AlertDialog buttons need PER-BUTTON testTagsAsResourceId**, not just on content level.
- **LazyRow / LazyColumn lazy-render**: off-screen items don't generate AccessibilityNodeInfo. Scroll first (`scrollUntilVisible` or `adb shell input swipe`) then select. Tree dump only shows currently-visible items.
- **iOS Map (MapKit) and Camera (AVPreviewView) sub-widgets** are heavy native views — XCUI sees them as opaque `Other` elements with no children. Use accessibilityIdentifier on the wrapping View, not internal sub-widgets.
- **Vision OCR returns frame in (nx, ny, w, h) tuple**, not (nx_center, ny_center) — adjust if you compute tap point from OCR.

## See also

- [02-yaml-reference.md](02-yaml-reference.md) §selectors inside steps
- [06-fixtures.md](06-fixtures.md) — a testTag layout example you can mirror in your own app
