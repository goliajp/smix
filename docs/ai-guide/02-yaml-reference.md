# 02 — YAML reference

> Every YAML verb smix supports, with a copy-pasteable example. smix reads maestro's YAML format. Most maestro flows run unchanged; a step smix does not support (`evalScript`, `runScript` with a script that runs) fails saying so, and `smix migrate` lists what to change.

## File layout

A smix YAML file has two parts: **header** (optional) and **flow** (a YAML list of steps).

```yaml
appId: com.example.app             # iOS bundle id OR Android package
# OR for cross-platform:
app: myapp                         # logical key resolved via --apps-config apps.yaml
---                                # YAML doc separator (header ends, flow begins)
- launchApp:
    clearState: true
- assertVisible: "Hello"
- tapOn: "Submit"
```

The `app:` form (cross-platform) needs `--apps-config <path>` flag. The `appId:` form picks a literal id (use this when you want a single platform).

## The verb set (organized by purpose)

### App lifecycle

```yaml
- launchApp                              # no args: foreground default app
- launchApp:
    appId: com.acme.app                  # override yaml-level appId
    clearState: true                     # wipe NSUserDefaults / shared prefs
    clearKeychain: true                  # iOS keychain wipe
    arguments: ["-env", "prod"]          # iOS: process arguments; Android: string extras, a name then its value, so an even number
    front: com.acme.home                 # the app expected in front after the launch, when the launched one hands over to it

- killApp                                # force-quit current app
- killApp: com.acme.other               # force-quit specific
- stopApp                                # stop the flow's app (stopApp: <appId> stops another, as killApp does)
- clearState                             # wipe state without restart
- clearKeychain                          # wipe keychain (iOS only)

# v1.0.27 — delete specific NSUserDefaults keys (iOS only). Surgical
# alternative to clearState when one persisted value poisons the next
# run (canonical case: expo-dev-launcher re-delivers its stored deep
# link after every JS bundle load — delete its key between stopApp
# and the next launch to neutralize the replay at the source).
# Contract: "ensure keys absent" — already-absent keys succeed.
# Terminate the app first; running processes cache defaults in-memory.
- clearUserDefaults:
    keys:
      - "expo.devlauncher.pendingDeepLink"
    bundleId: com.acme.app               # optional; default = flow appId
```

`launchApp` reads back which app is in front after the launch: the launched
app, or the one `front:` names. With `front:` the verdict is about that app
alone. With `stopApp: false` the app is brought to the front and read the
same way. `stopApp` and `killApp` read back whether the app is still running after the stop. A read
that differs fails the step with `ASSERTION_FAILED`, the cause the read
carries (`device` for another app in front or an app that still runs after
a stop, `app` for an app with no process after a launch), and `read`, the value read. A system alert over the app
does not take it out of front: on iOS the app under it still reads as in
front, and on Android a permission dialog in the app's own task is the app
in front. On iOS an app XCUITest sees in the background differs, with
`read: "running-background"`. The runner answers this read within 7 s.
Another client's request, a `smix tree` for one, that holds XCUITest for more
than 0.5 s after the launch is asked about takes its time from the look for the
app: an app seen in front is still read as in front, and any other answer
leaves the front unread. An app with no process on a simulator still fails. A step that could not be read
passes with `verified: false`, `readOutcome: "unread"` and `why` in its
entry of `timing.steps[]`, and a `<step> <app>: not verified: …` warning. A
step that read back as asked has `verified: true` and `readOutcome:
"matched"`.

On a physical iPhone or Android phone, `clearState`, `clearKeychain` (as steps
or under `launchApp`), `clearAppData`, `clearUserDefaults` and `resetAppData`
need `smix sim allow-destructive --device <device>` once, as do the steps that
change the phone's own state (`setClipboard`, `pasteText` with a text,
`copyTextFrom`, `setLocation`, `clearLocation`, `travel`, `addMedia`). A flow
with such a step is refused before its first step.

### Assertions (read-only checks; do not change app state)

`assertNotVisible` waits up to 5 s for the element to leave. It passes
on the first look that finds it absent on a screen that holds the app.
On Android a look whose tree has no window of the app (as for a moment
after a launch or an activity change) answers nothing; when the last
look did not read the app, the step fails with `SCREEN_NOT_READ`
([07-errors](07-errors.md#screen_not_read)). On iOS an absence check
fails with `APP_NOT_IN_FOREGROUND` or `APP_NOT_RUNNING` once the app has
been stopped or sent to the background: stop the app after the check, not
before it. An absence check can pass on a screen that has started and not
yet drawn its content; wait for something of the new screen first.

```yaml
- assertVisible: "Welcome"               # text literal
- assertVisible:
    id: "home-counter-label"             # accessibility identifier
- assertVisible:
    text: "Error"
    optional: true                       # if absent, step is "skipped" not "failed"

- assertNotVisible: "Error"              # element must NOT be on screen
- assertNotVisible:
    id: "modal-overlay"

- assertTrue: ${1 > 0}                   # ==, !=, <, <=, >, >=, &&, ||, !, .contains()

- assertScreenshot: "home.png"           # visual regression — full-frame 64-bit dhash
- assertScreenshot:
    path: "home.png"                     # baseline path, relative to the flow file
    threshold: 5                         # max hamming distance (default 5)
    mask:                                # left out of the comparison (0..1 shares)
      - { x: 0.0, y: 0.0, width: 1.0, height: 0.4 }
- assertScreenshot:
    path: "card.png"
    cropOn: { id: "summary-card" }       # compare only this element's region
    thresholdPercentage: 95              # maestro's measure: % of pixels that match

- rememberBounds:                        # keep where an element is, by name
    id: "btn-ptz-stop"
    as: "stop"
- assertBoundsUnchanged:                 # …and that it has not moved since
    id: "btn-ptz-stop"
    was: "stop"
    within: 1                            # device-independent pixels (default 0)

- neverVisible:                          # at no moment while these steps run
    id: "loading-overlay"
    during:
      - tapOn: { id: "row-alert-1" }
      - extendedWaitUntil:
          visible: { id: "player-surface" }
          timeout: 5000
```

`rememberBounds` / `assertBoundsUnchanged` are smix's own — maestro has
no way to say "nothing moved between these steps". Asserting `visible` in
each state passes whether or not the layout jumped 8 pixels between them;
this pair compares the element's box itself. Boxes are compared in
device-independent pixels (points on iOS; pixels divided by the display
density on Android), so `within: 1` means the same on every phone, and
every edge is compared — a control that grew without moving its corner
has changed. A failure prints both boxes and how far each edge moved.
The box compared is the one the element occupies, not the part that
shows: scrolling a row half out of view changes what shows without
moving anything.

```yaml
- assertVideoPlaying:                    # the picture in it changes…
    id: "player"
    within: 10s                          # …within this long (default 10s; ms or s)
- assertVideoFrozen:                     # the picture in it stays the same…
    id: "player"
    within: 2s                           # …for this long (default 2s)
```

`assertVideoPlaying` / `assertVideoFrozen` are smix's own. Each takes
screenshots one after another and compares only the element's box: playing
passes at the first frame that differs from the one before, and how long
that took is the step's `firstChange` phase in `--json`'s timing (a
video's time to first frame, when the step starts as the video is asked
for); frozen passes when no frame did. A simulator's frames of a still
screen are identical, so any change is the picture moving; one changed
sample in a 24×24 grid over the box is allowed. Frames come as fast as the
device takes screenshots — about two a second on an iOS simulator and an
Android emulator — so `firstChange` is good to about half a second, and a
picture that changes only once in a while can look frozen between two
frames.

`neverVisible` is smix's own too. `assertNotVisible` answers about one
instant, and a loading state that flashed for 200 ms between two steps is
gone by any instant after them. `neverVisible` runs the steps under
`during` as they would run anywhere else and, beside them, keeps asking
whether the element is on screen — the same question `assertNotVisible`
asks, as fast as the device answers, with no sleep between looks. It
looks at least once after every inner step before the next one starts.
One sighting fails it: the failure says how long after the span began the
element was seen, which inner step was running, and what was on screen
just after. A pass is reported with how many times it looked and the
longest stretch nobody was looking — including before the first look and
after the last — because "never seen" only means something if the looks
were close together. A watch whose every look failed is a failure, not a
pass: nothing is known about a screen nobody read. A failing inner step
is reported as itself. `optional: true` turns a sighting into a skip, as
it does on a `runFlow` block; `label:` is the element's accessibility
label here, as on every verb with a selector.

```yaml
# A floating button that docks itself at the screen's edge when idle: it
# stays visible the whole time, so only how much of it shows changes.
- stays:                                 # at every reading for the span…
    shown: { id: "btn-fab", atLeast: 0.9 }   # …at least 90% of its frame on screen
    for: 3.5s                            # or `during: [<steps>]`
- extendedWaitUntil:                     # …and then, within 1.5 s, docked
    shown: { id: "btn-fab", below: 0.7 }
    timeout: 1500
- stays:
    visible: { id: "btn-fab" }           # or `notVisible:`
    during:
      - longPressOn: { id: "row-1" }
```

`shown` is how much of an element is on screen, as a fraction of its
frame's area: on Android the part the accessibility reader says shows, on
iOS the frame cut to the screen. A button docked with 40% of itself past
the edge shows 0.6; one scrolled out of view shows 0. An element that is
not on the screen at all meets neither `atLeast` nor `below`: a screen
still loading must not pass for one on which it slid away. Give one of
the two, a number from 0 to 1.

`stays` is smix's own. The asserts answer about one instant, and a pause
between two of them asserts nothing about the time in between; `stays`
holds one condition — `visible`, `notVisible` or `shown` — at every
reading for `for: <duration>` (ms, or a number with `ms` or `s`) or while
the steps under `during` run, read as fast as the device answers with no
sleep between looks, and at least once after each inner step. The first
reading that breaks it fails the step, saying what it read and how long
into the span; a pass is reported with how many readings it took and the
longest stretch between two. It is the way to say "not before": put it
before an `extendedWaitUntil` for the change, and the pair tests a timer
from both sides. `optional:` and `label:` work as on a block. It refuses
`ocrText` and `anchorRelative`: it reads the accessibility tree at every
look, and an anchor plus a shift is a point.

`assertScreenshot` auto-records the baseline on the first run and diffs
against it afterwards. It compares one of two ways, and they measure
different things:

- `threshold` (the default, 5): a 64-bit perceptual hash of each frame;
  passes when at most that many bits differ. Tolerant of anti-aliasing
  and small shifts; blind to a change too small to move a brightness
  gradient.
- `thresholdPercentage`: maestro's comparison — the share of pixels
  whose colour is within 10% of the baseline's, passing when it is at
  least this many percent. A screenshot of a different size fails. It
  may be written as a number, a string, or `${…}`; a value that is not a
  number from 0 to 100 is refused.

Writing both is an error rather than a choice between them. Unlike
maestro, whose only comparison is pixels with a default of 95, a flow
that writes neither compares by hash as it always has.

`cropOn:` takes a selector, waits for it like any element verb, and
compares only that element's region; the baseline recorded on the first
run is the cropped image, and `takeScreenshot` takes `cropOn:` too, to
write one. An element with no area on screen is `NOT_VISIBLE`.

`mask:` regions — shares (0..1) of the image being compared, as
`{ x, y, width, height }`, the cropped image when there is a `cropOn` —
are left out of the comparison: a masked pixel counts neither as a match
nor as a difference. Masks that cover everything are refused: a
comparison of nothing would pass whatever was on the screen. maestro's
`label` and `optional` are refused by name rather than ignored.

`assertTrue` reads `${…}` with a small expression engine, not a JS
runtime — comparison, boolean operators, parentheses and `.contains()`,
and nothing else. It can read `output.*`, which is written by
`extractWithAI` and by `runFlow: {as: name}`; both store **strings**, so
`${output.total > "100"}` compares text, not numbers. Comparing a
string to a number is refused rather than converted, because an
assertion that answers on a reading you did not intend is worse than
one that stops.

#### A name that was never set

In every `${…}`, a name nobody set, `output.missing` or a bare `NAME` that
is not in an `env:`, not given with `--env` and not in the environment
`smix run` started with, reads as undefined, as it does in maestro:

- alone it is false, and `!` of it is true
- it equals no string, number or boolean, so `== 'yes'` is false and
  `!= 'yes'` is true; it equals `null` and another undefined value
- `<`, `<=`, `>` and `>=` against it are false
- `${NAME || 'default'}` gives the default, and `&&` stops at it
- `.contains()` of it, or with it, fails the step and names the variable

So a condition on it, `when: { true: … }` of `runFlow` and `runScript` or
`repeat: { while: … }`, is decided like any other, and `assertTrue` that
comes to false fails with `ASSERTION_FAILED`, cause `flow`, and names the
variable. A misspelt name in `while: "${output.stat != 'done'}"` holds for
ever: the loop runs all its `times`, or fails after 1000 passes and names
the variable. Text
beside the braces is read as maestro reads it: `true: x${output.missing}`
is the text `xundefined`, which holds.

Two things differ from maestro:

- **A text that comes to undefined fails the step** (`DRIVER_ERROR`) and
  names the variable, where maestro types the letters `undefined`. That is
  every `${…}` whose result is written, sent or compared as text:
  `inputText`, `pasteText`, `setClipboard`, `openLink`, `sendPush`, the
  values of an `env:`, `thresholdPercentage`. Give it a default with `||`.
- **The step says the name.** An expression that read a name never set, and
  went on, gives a warning that changes no result: ``step 2,
  runFlow.when.true: `output.skipOnboarding` was never set, so it reads as
  undefined``. It is printed on stderr as the step ends, and is in the
  `warnings` of `--json`, whether the run passes or fails. It is given once for its place in the flow file, however
  often a `repeat` or a `retry` comes back to it. A name that `||` had a default
  for, and one that `&&` or `||` never reached, give none.

### Tap / touch actions

A `tapOn` looks for a tree or `ocrText:` target for up to 5 s. An
anchored `tapOn` gives its anchor the same time to appear. An explicit
point is used directly.

`timeout: <ms>` changes that time on `tapOn`, `doubleTapOn`, `repeatTap`
and `longPressOn`, in every form that names an element, with `dispatch:`
and `optional:` too. On a `fallback:` chain it is the bound of the whole
chain. `timeout: 0` looks once. It covers finding the element only: the
wait for it to stop moving and the touch itself come after. A `point` has
nothing to look for and refuses the key. When the screen did not hold the
app, which happens on Android while it opens, the step looks again until 3 s
have gone by, `timeout: 0` too, for such a look says nothing of the element. After a tap, `within:` says how
long its effect may take.

```yaml
- tapOn: "Submit"                        # text literal
- tapOn:
    id: "home-increment-btn"
- tapOn:
    text: { regex: "^Item" }             # a regex is asked for by name; a bare string is a literal
    nth: 2                               # 0-indexed within matches
- tapOn:
    text: "Continue"
    optional: true                       # skipped when it cannot be touched, see below
- tapOn:
    id: "btn-back"
    optional: true
    timeout: 0                           # ms to look for it; 0 looks once, 5000 when not given
- tapOn:
    id: "tab-info"
    selected: false                      # also enabled: / checked: — true or false
- tapOn:
    point: "50%,80%"                     # fraction of the viewport, NOT pixels
                                         # `"0.5,0.8"` is the same point; `%` is optional
                                         # pixels are refused — a flow written in them
                                         # runs on one screen size

# Several taps on one element, spaced by a number you state.
#
# `repeat` around `tapOn` sends a request per tap, and each one costs a
# synthesised event round trip (~400 ms on iOS 26.5) — so the interval
# is whatever that cost, and a gesture gated on a short inter-tap window
# cannot be driven. This sends them in one request, and the runner keeps
# the interval. On iOS one touch takes about 280 ms to deliver, so an
# interval shorter than that arrives as ~280 ms; Android keeps it.
- repeatTap:
    id: "hidden-trigger"
    times: 10
    intervalMs: 80                       # optional; runner default
    holdMs: 50                           # optional; how long each touch stays down

# maestro's own spelling of the same thing: the target is found once and
# tapped `repeat` times, `delay` ms apart (100 when not given). `optional`,
# `dispatch` and `point` do not go with `repeat` and are refused by name.
# Either way the target is waited for to hold still, and the first touch
# is judged like a `tapOn`: delivered to something else, it fails TAP_MISSED.
- tapOn:
    id: "hidden-trigger"
    repeat: 10
    delay: 200

- doubleTapOn: "Reset"
- longPressOn:
    id: "list-row-3"
    duration: 1500                       # ms
    captureDuring: true                  # optional; write PNGs of the held state
                                         # needs duration >= 800 (see below)
- longPressOn:
    point: "50%,45%"                     # a place with nothing nameable, e.g. a home screen
    duration: 1000                       # (captureDuring needs an element, not a point)

```

`optional: true` on `tapOn`, `doubleTapOn` and `longPressOn` skips the
step when the screen was read and no touch was sent: the element is not
there, is off the screen, is covered, or was still moving when the time ran
out. The skip says which, and what covered it when that is known. The step
still fails when nothing is known of the element (`SCREEN_NOT_READ`, or
`APP_NOT_IN_FOREGROUND` when another app was on the screen), when
the runner or the device failed, and when the touch went in and missed
(`TAP_MISSED`). With `dispatch:` a tap that is not optional presses the
element at the end of its time even if it is moving, and even if it is
covered, except with `xcui` on iOS, where it fails `NOT_VISIBLE`; an
optional one does not. On a `fallback:` chain it is skipped when no layer could be
touched, with a reason for each.

### A tap or key with the effect it should have

```yaml
# Tap, then wait for what the tap brings; tap again only if it did not
# come and the button is still where it was.
- tapOn:
    id: "btn-open-menu"
    until: { visible: { id: "btn-close-menu" } }
    within: 2000                         # ms after each tap; default 2000
    retries: 2                           # taps again at most this often; default 1
- pressKey:
    key: enter
    until: { notVisible: { id: "input-email" } }
    retries: 1
```

- In place of a fixed wait and a second, optional tap "in case the first was
  swallowed" — which taps twice when the first only took a moment to show,
  and a second back goes one screen too far. A tap whose effect shows is
  never repeated.
- The action is done again only while the effect has not shown **and** the
  target stands where it stood (same id, same box; for a key, the same
  field still holds focus). A target that moved or left means the action
  landed, and it is not repeated: each retry left is spent waiting another
  `within` for an effect that is only slow, so the wait never ends earlier
  than `within × (retries + 1)` after the first tap.
- When the effect never shows, the step fails saying how often the action
  was done, how long it waited, and which case it was: the target stayed
  put and the screen did not change, or the target moved and the effect is
  late or different. The elements on screen go with it, and a screenshot
  is written to `.smix/timeouts/`.
- `until` takes `visible:` or `notVisible:` with any selector, as
  `extendedWaitUntil` does. A point or a repeated tap does not take one.

### Text input

```yaml
- inputText: "alice@example.com"         # types into focused field, appending
- inputText:
    id: "form-email-input"               # names a field, so it replaces
    text: "alice@example.com"
- inputText:
    id: "input-password"
    secret: E2E_PASSWORD                 # the value comes from --env or the environment, never the flow
- inputText: { text: "123456", forceKeyEvents: true }   # as key events, into whatever holds the focus

- eraseText: 5                           # backspace N chars (default 50)
- copyTextFrom:
    id: "form-result-label"              # copies result to clipboard env
- pasteText                              # paste clipboard into focused field
- setClipboard: "hello"                  # set clipboard programmatically — on a simulator this is also the Mac's clipboard
- hideKeyboard                           # dismiss soft keyboard
```

`copyTextFrom` waits up to 5 s for its source to appear. A secret
with an `ocrText:` target uses the same lookup and focus path as plain
`inputText`. If the look before the tap does not find an OCR or anchored
target, `inputText` fails as not found and sends no text. This includes
`inputText: { secret: NAME }` and `inputText` with `method: setText`.
Once the target is found, smix taps it once and looks for it once more;
when that second look fails or finds nothing, the point that was tapped is
the one checked. The text is typed only when the focused field's frame
holds that place, on Android a focused field that takes text; otherwise the
step fails and types nothing. On iOS `--force-key-events` sends the text
even then, into whatever holds the focus, appends it without clearing
anything, and the result is not verified. Otherwise a step aimed at such a
place replaces what the field holds: the field is emptied first, and only
when it passes the same check, so a field that fails it is neither cleared
nor written.

A typing step fails with `ASSERTION_FAILED` and cause `app` when the
field settles on other text. With `inputText` or Android `setText`, set
`reads:` to what the field should hold after the app reformats `text:`.
If the field is cleared first (a named field or a place), give its
expected replacement value. For the focused field, give the expected insertion. The runner
checks it against what the field held before typing. `reads:` expands
variables as `text:` does. With `inputText: { secret: NAME }`, use
`readsSecret:` to name the variable holding the expected value.
On iOS, `pasteText` also
takes `{text, reads}`. Its scalar and clipboard forms still work.

`forceKeyEvents: true` puts one typing step in key-events mode, as
`--force-key-events` puts every typing step of a run; a step gets the mode
when either asks for it. The mapping forms of `inputText`, with `text:` or
with `secret:`, and `pasteText` with a `text:` take it.

With no element named, `inputText: { text: "123456", forceKeyEvents: true }`,
the text goes to the field that holds the focus. That is the form for a
field the accessibility tree cannot report (a React Native hidden input is
the usual case), which no `id:` reaches: on iOS the keys go to whatever
holds the focus without asking the tree. With an element named, the step
looks for it and taps it first, and on iOS it then types even when the focus
was not seen there, and the result is not verified. On Android the key
changes only how the characters are sent: the focus is checked as without
it, and text past plain ASCII is refused. Beside `method: setText`, which
uses no keys, `forceKeyEvents` is a parse error.

`eraseText` has no `forceKeyEvents` key: it presses the Delete key, once per
character, and sends no fill request that could be put in key-events mode.

A field that does not mask its text is printed as read when it differs
unless you declare the input as a secret, in which case only lengths are
printed. Declare a secret with `inputText: { secret: NAME }`.
Typing steps take no `optional:` key. To let a mismatch skip the step, put it in a
`runFlow` or `repeat` with `optional: true`. The skipped block's result
also carries the reading.

A run's `failure.typed.read` gives the text on a mismatch, or
`{"chars": N}` for a masking field or declared secret. On a fill's
result `lastReads` is at the top level and appears only when the field
is still changing, with the older reading first. Read these keys. Do
not take the value out of the message. In the typed reading,
`focusJudged` is `in` or `inBox` when focus is where the tap went. A
named fill types only then, and otherwise fails the step. On iOS with
`forceKeyEvents: true` or `--force-key-events` it types anyway: the reading is then unread,
`focusJudged` is what the runner's one look saw (`elsewhere`,
`noFocusSeen` or `tappedNotSeen`), and text the field already held may
remain. The answer of a 26.16 runner leaves the key out, and the reading
is then unread. The key is also absent for a focused fill. On Android
`clearedBy` says how the field was emptied before the text:
`select-delete`, `set-text`, `key-events` or `already-empty` (see `fill`
in the [CLI guide](05-cli.md)).

See [an example with a phone field that inserts a separator](#check-a-formatted-phone-number).

A secret is named, not written: `secret:` takes the name of an environment
variable (`--env NAME=…` first, then the process environment), and the
value never enters the flow. Wherever smix writes anything — a failure, its
hint, the visible elements, `--json`, the files under
`--debug-output`, a saved tree — every secret the run typed is shown as
`***`, and so is any quoted piece of one (a field that held part of it, a
keyboard's suggestion strip). A secret shorter than four characters is
masked only where no letter or digit stands next to it. A secret that holds
a `"`, a `\` or a control character such as a line break can stay visible
inside an element's name, a piece of it or the whole in its escaped form, so
use a secret without them. A failure can quote an error page that
another server on the runner's port gave, and cuts it after 200 characters: if
the page repeats what smix sent, the beginning of a secret can stand at that
cut. For a step whose text is the secret itself, most of such an answer is
left out. When a run, `smix fill` or the MCP fill ends with a
failure of an action on the device, the message, hint and suggestions of that
failure hide two more spellings of a declared secret of four characters or
more: the whole of it written the way Rust's `{:?}` prints it (`"` as `\"`,
`\` as `\\`, a line break as `\n`), and its first three or more characters, as
they are, right before a `…`. A secret can still stay in part where the mask
of another secret has already taken some of it. The two are not hidden in the
`STEP` lines, in the `step-<N>-<verb>.json` files of `--debug-output` and the
`failure_message` of a step in its `run-summary.json`, or in some errors
about the flow or the command line itself, such as a value that is not a
number.
`method: setText` and a target work as with
`text:`. A variable that is not set fails the step naming the variable.

Keep the value off the command line too: every process on the machine can
read a command line, and smix's own ledgers record the one that holds a
device. Export the variable and pass `--env NAME` with no `=`, which takes
its value from the environment (`smix fill --text-env NAME` likewise);
with `--host` the variable is sent to the other machine with the command. A `--env NAME=value` still works, and smix
shows it as `NAME=…` in `smix status`, `smix lease` and its ledgers.

A password field is never written out with what it holds, marked or not:
iOS secure fields and Android password fields report bullets, and a
Compose field shown through `PasswordVisualTransformation` is recognised
and written out as one bullet per character. And what plain `inputText`
types into such a field is kept as a secret from then on: when the field
holding the focus after the step is a password field, the value is masked
as `***` everywhere the run writes, as if it had been named with `secret:`
— a keyboard that offers the typed word back in its suggestion strip would
otherwise put it in the next failure's saved tree.

### Scrolling

```yaml
- scroll                                 # one screen down; takes no value

- scrollUntilVisible:
    element:
      text: "Row #5000"
    direction: DOWN                      # which way to look: UP / DOWN / LEFT / RIGHT
    timeout: 30000                       # ms; default 20000
    visibilityPercentage: 100            # 1-100; default 100 = wholly on screen
    centerElement: false                 # stop once it is near the middle
    optional: false                      # not reached -> skip, not failure

- swipe:
    direction: LEFT                      # the way the finger moves: UP / DOWN / LEFT / RIGHT

- swipe:
    start: "10%,50%"                     # `from` / `to` are the same two keys
    end: "90%,50%"

# `over:` — swipe INSIDE one element, by shares of ITS box.
#
# The two forms above take shares of the SCREEN, which is what you reach
# for when there is nothing nameable to swipe between. When there is
# something nameable, `over:` names it and the numbers stop meaning
# anything about the display:
- swipe:
    over: { id: "view-timeline" }
    from: 0.3                            # three tenths DOWN, halfway across
    to: 0.8                              # four fifths down

- swipe:
    over: { id: "view-timeline" }
    from: { x: 0.1, y: 0.5 }             # both axes, when the drag is not along one
    to: { x: 0.9, y: 0.5 }

# `over:` takes any selector form, `fallback:` included — which is what a
# flow driving both platforms needs when the same element is named
# differently on each:
- swipe:
    over:
      fallback:
        - id: "view-timeline"            # iOS accessibilityIdentifier
        - id: "view_timeline"            # Android resource id
    from: { x: 0.3, y: 0.5 }
    to: { x: 0.8, y: 0.5 }
```

`scrollUntilVisible` with `timeout: 0` looks once and sends no swipe.
With the default visibility settings it succeeds only when the element
is already wholly in view.

A swipe is one fixed gesture and takes no `duration`; the slow, held move
is `drag`.

A bare number is the share along **y** — down the element — with `x`
centred: `from: 0.85, to: 0.15` drags upward through the middle of the
box, which is what scrolling a list looks like. A drag along a strip has
one interesting axis, and guessing the other as `0` would run along its
edge.

**A horizontal drag needs the `{x, y}` form.** `from: 0.1, to: 0.9`
would drag *down* the middle, not across — the same two numbers with a
different meaning, which is the kind of mistake that produces a swipe
that ran and did the wrong thing.

**Percent strings are refused here.** `"30%"` of an element and `"30%"`
of the screen are the two things this form exists to keep apart, and one
spelling meaning both is how a flow ends up measuring the display again.

A swipe with `over:` waits up to 5 s for that element. For an
`ocrText:` target, both ends use the box from the same OCR read. If the
element is absent at the end of the lookup, the step fails without a swipe.

Reported by a consumer who had a nameable timeline and still had to
measure it: 45.3–50.5% of screen height on Android, 47.7–53.2% on iOS,
49% taken as the overlap, and a note that a device of a different shape
would need measuring again.

### Pinch (two fingers)

smix's own verb; maestro has none. Two fingers side by side on a
horizontal line, moved apart (zoom in) or together (zoom out) in one
gesture.

```yaml
- pinch:
    over: { id: "player" }               # the fingers meet at this element's centre
    from: 1                              # zoom factor at the start
    to: 3                                # ...and at the end: 1 → 3 zooms in threefold
    duration: 500                        # ms, 50..10000; default 500

- pinch:
    at: "50%,50%"                        # a point on the screen, when nothing there has a name
    fromSpan: 0.6                        # finger distances as shares of the screen's shorter side
    toSpan: 0.2                          # 0.6 → 0.2 zooms out

# Zoom and then drag without lifting: both fingers move together by
# `pan` (shares of the screen's width and height) after the pinch.
- pinch:
    over: { id: "player" }
    from: 1
    to: 3
    pan: "0%,-20%"                       # a fifth of the screen up
    panDuration: 300                     # ms; default 300

# A recognizer that counts from the touch, or begins on any movement:
- pinch:
    over: { id: "player" }
    from: 1
    to: 3
    runUp: slide                         # spread (default) | slide | none
```

- Give exactly one of `over:` or `at:`, and exactly one pair of `from`/`to`
  or `fromSpan`/`toSpan`. With `over:`, the pinch waits up to 5 s for
  the named element.
- With `from`/`to`, the larger factor puts the fingers 0.6 of the
  screen's shorter side apart and the other end is scaled down from it:
  `from: 1, to: 3` is 0.2 → 0.6.
- An app's pinch recognizer counts from where it **begins**, and
  recognizers begin at different moments, so the same gesture reads as
  different zooms. `runUp:` says how the fingers reach the start before the
  counted pinch:
  - `spread` (the default): each finger comes down a few points inside its
    start and opens to it — for recognizers that begin once the span has
    changed (UIKit's, Android's `ScaleGestureDetector`).
  - `slide`: both fingers come down at the start's span a few points below
    it and slide to it together — for a recognizer that begins on any
    movement (Compose's transform detector) or counts from the touch (one
    Samsung build of `ScaleGestureDetector`).
  - `none`: the pinch begins where the fingers come down.

  Measured, 1 → 3 (1 → 2 for `ScaleGestureDetector`):

  | Recognizer | spread | slide | none |
  |---|---|---|---|
  | iOS `UIScrollView` | 3.04 | 2.59 | 2.32 |
  | iOS `UIPinchGestureRecognizer` | 3.07 | 2.72 | 2.72 |
  | Android Compose `detectTransformGestures` | 3.13 | 3.02 | 2.65 |
  | Android `ScaleGestureDetector` (emulator, from 27 mm) | 2.01 | 1.81 | 1.81 |
  | Android `ScaleGestureDetector` (Samsung S22, an app's report) | 3.8 | — | — |

  Read the zoom back from the app when the number matters.
- Android's `ScaleGestureDetector` does not begin at all until the fingers
  are about 27 mm apart (`config_minScalingSpan`; 470 px on a 440 dpi
  emulator). `from: 1, to: 3` starts at 0.2 of the shorter side, closer
  than that on a phone, and such an app zooms far less than asked. Start
  wider with `fromSpan`/`toSpan`, or pinch twice. A person's fingers meet
  the same limit.
- A finger that would leave the screen at any moment of the gesture is
  refused with the finger and the point named; nothing is clipped.
- `over:` reads the element from the accessibility tree; `ocrText:` and
  `anchorRelative:` are refused there — give the point with `at:` instead.
- Pinching and then a separate `swipe` also drags the zoomed content: the
  zoom stays in the app once the fingers lift.

### Drag (press, hold, move, lift)

smix's own verb; maestro has none. One finger pressed and held, moved,
rested, and lifted, as one touch — for a home screen, a launcher, a
reorderable list.

```yaml
- drag:
    from: { id: "weather_widget" }       # where the finger goes down: an element's centre…
    to: "50%,12%"                        # …or a point; either form at either end
    hold: 500                            # ms still before moving, 0..10000; default 500
    duration: 800                        # ms moving, 50..10000; default 800
    release: 300                         # ms still before lifting, 0..5000; default 300

- drag:
    from: { point: "62%,62%" }           # a point may also be written as `point:`
    to: { ocrText: "Remove" }            # ocrText and anchorRelative ends are read as points
```

- Both ends are required. An element end is waited for like any step's
  target; one that never appears fails the step and nothing is touched.
- On an iOS home screen keep `hold` under about 700 ms: held longer, the
  icon's menu opens first and the move picks a menu item instead of
  carrying the icon.
- More in [04 — Actions](04-actions.md#drag).

### Hover (a mouse pointer)

```yaml
# The pointer comes to rest on the element's centre: mouse events, so the
# app's hover style shows, as it does under a Chromebook's pointer.
- hoverOn: { id: "settings_row" }
- assertVisible: { id: "settings_row_hovered" }
# The pointer leaves the app; nothing in it stays hovered.
- hoverAway
```

- Android only (a Chromebook or Android desktop window, or any Android
  device: a mouse reaches a phone's views too). iOS refuses both steps by
  name: XCUITest on iOS has no pointer.
- `hoverOn` waits up to 5 s for the element, then reads its centre from the
  accessibility tree; `ocrText:` and `anchorRelative:` are refused there.
- Hovering something else moves the pointer there: the element it left sees
  the pointer leave. `hoverAway` is not a move to an empty spot, which is
  still inside some row or container whose hover would stay on. With
  nothing hovered it does nothing and passes.
- A `tapOn` after a hover is an ordinary touch and lands as usual; the hover
  ends with it, as it does when a person taps a touchscreen.

### Mouse buttons and wheel

```yaml
# A secondary (right) click on the element's centre: what opens a context menu.
- rightClickOn: { id: "file_row" }
# The wheel turned over the element; `ctrl: true` holds Ctrl, which apps read as zoom.
- mouseWheel: { on: { id: "file_list" }, direction: down, notches: 3 }
- mouseWheel: { on: { id: "map" }, direction: up, ctrl: true }
# The primary button pressed on one element and released on another, or a
# distance away in dp (x right, y down).
- mouseDrag: { from: { id: "card_3" }, to: { id: "done_column" } }
- mouseDrag: { from: { id: "split_divider" }, by: { x: 96, y: 0 } }
```

- Android only; iOS refuses each step by name. Mouse events, not touches:
  `rightClickOn` sends the secondary button, so a long press menu is not
  what opens.
- Each element is waited for up to 5 s and its centre read from the
  accessibility tree; `ocrText:` and `anchorRelative:` are refused there.
- `direction` is `up` (away from you: the content moves toward its start)
  or `down`; `notches` is 1 to 100 and defaults to 1.
- The Android desktop emulator image (Android 14, API 34) routes a wheel
  turn and a mouse button press to the view at the wrong height: its
  `ViewGroup` takes the event's y from its x. The events smix sends are the
  same as a mouse's, so the app sees what it would see from a real mouse on
  that build; Android 14 QPR3 and later route them correctly. Check these
  steps on an Android 15 or 16 device with desktop or freeform windows.

### Window size (a desktop window)

The caption bar's buttons are in the accessibility tree under their own
ids, so they are tapped like any element: `tapOn: { id: back_button }`
(the arrow, the app's back), `minimize_window`, `maximize_window`,
`close_window`.

`takeScreenshot: { window: true }` keeps only the app's desktop window,
its caption bar included, cut where the window manager says the window
sits; it and `cropOn` are not given together. An app that fills the
display has no window of its own and is refused by name; so is iOS, and
so is a window on another display than the main one. A window in front of
the app's is in the picture too. From the command line it is `smix sim
screenshot --window`.


```yaml
# Width by height in dp, the caption bar included; the window is read back
# after each, and a size it does not take fails naming the one it has.
- setWindowSize: { width: 1024, height: 768 }
- assertVisible: { id: "two_pane_layout" }
- setWindowSize: 839x768
- assertVisible: { id: "one_pane_layout" }
- setWindowSize: compact            # or medium, expanded
```

- Android only, and only for an app in a desktop window (a Chromebook, or
  Android's desktop mode). An app that fills the display has no window size
  to set and is refused by name; so is iOS.
- The window keeps its top-left corner unless the new size would leave the
  display's app area (the display less its taskbar); then it moves just far
  enough to fit. A size larger than that area, or below the system's
  smallest window (220 dp a side on the Android desktop image), is refused
  naming the limit, and the window keeps its size.
- The app resized is the one the flow last launched, its `appId` before any
  launch.
- Named sizes, one inside each width class an adaptive layout switches at
  (below 600 dp, below 840 dp, from 840 dp): `compact` is 412x800,
  `medium` 700x800, `expanded` 1024x768. These are smix's sizes, not the
  system's; write dp to land beside a breakpoint.

### Waiting for a line in a log (`expect: signal`)

```yaml
- openLink: "insight-native://dev-mutate?push=type:invoice"
- expect: { signal: { regex: "dev-mutate handled: push", timeoutMs: 5000 } }
```

The line is matched in the log sources the run reads, from the start of
the run (`window:` narrows it). `smix run` reads:

- `--app-log`: the app's own log on its device, live — the iOS unified log
  for the app's subsystem (its bundle id), Android's logcat for the app's
  uid. Live matters: a query of the iOS log after the fact lags the write
  by seconds. When the program that reads it ends in failure, the run
  says so on standard error with its exit status and what it said there.
  A physical iPhone or iPad is refused before the run: its log is read
  through simctl on a simulator only, and devicectl has no verb that
  reads one.
- `--log-file <path>` (repeatable): a file tailed from the start of the run,
  such as a dev server's log. It need not exist yet. A path that is there
  and is not a regular file, such as a fifo, is refused before the run.
- `--metro-log-url`: a Metro dev server, a file (`file://<path>`), or `-`,
  the lines piped into the command, from the pipe's first byte. A
  `file://` path that is there and is not a regular file is refused before
  the run, as with `--log-file`.

Every source feeds the same `expect: signal`, so one run can wait on the
app and on its server.

### Keyboard / hardware keys

```yaml
- pressKey: ENTER                        # ENTER / TAB / SPACE / DELETE / ESCAPE
- pressKey: HOME                         # iOS home button
- pressKey: VOLUME_UP                    # Android; iOS fails the step by name
- pressKey: Back                         # the same as `- back`
- pressKey: ctrl+s                       # a key with modifiers held (Android; an iPhone / iPad simulator with a hardware keyboard connected)
- pressKey: shift+tab
- back                                   # navigation back
- back:
    optional: true                       # skipped, not failed, if the screen never moved
    label: "close the detail"            # name reports use for the step
```

A `back` passes when the screen after it is not the screen before it. One
that went in and changed nothing fails with `TIMEOUT`; `optional: true`
turns that into a skip. A back whose outcome smix could not read fails
with `DRIVER_ERROR` either way.

Key names are read when the flow is read, and one table reads them for
the flow, `smix press-key` and the MCP tool alike: maestro's spellings
(`Enter`, `Backspace`, `Volume Up`), the wire names (`return`,
`volumeUp`), and shorthands (`esc`, `up`). Case, spaces, `_` and `-` do
not matter. maestro's TV remote keys are refused by name — smix drives
no TV — and `Power` points to `LOCK`.

On an iPhone or iPad, TAB, ESCAPE, the arrows and every combination are
hardware keys: they need the simulator's hardware keyboard connected
(`smix sim settings --device <udid> hardware-keyboard=on`, run before the
flow) and fail the step, naming that setting, without it. ENTER, SPACE and
DELETE are pressed either way. See
[04 — Actions](04-actions.md#press-hardware-key).

A key written with `+` is a combination: modifiers first (`ctrl`, `shift`,
`alt`, `meta`; `control`, `option`, `cmd` and `search` are read as those),
then one key — a letter, a digit, `enter`, `tab`, `space`, `escape`,
`backspace`, `delete`, an arrow (`up`, `down`, `left`, `right`) or `f1`–`f12`.
Case does not matter. Android sends the key's down and up with the
modifiers' meta state; iOS refuses a combination by name.

### System / device controls

```yaml
- setOrientation: LANDSCAPE_LEFT         # PORTRAIT / LANDSCAPE_LEFT / LANDSCAPE_RIGHT / PORTRAIT_UPSIDE_DOWN — simulators and emulators only
- setPosture: open                       # closed / halfOpen / open — foldable iOS simulators only
- rotateCrown: 1                         # Digital Crown turns (or { rotations, velocity }) — Apple Watch / Vision Pro only
- setLocation:
    latitude: 35.6812
    longitude: 139.7671
- travel:
    points:
      - { latitude: 35.0, longitude: 139.0 }
      - { latitude: 36.0, longitude: 140.0 }
    speedMps: 50                         # metres a second
- clearLocation                          # stop simulating; the way back from the two above
- setPermissions:                        # iOS / Android permission grants
    camera: allow
    location: allow
    notifications: allow
    storage: allow                       # Android's WRITE_EXTERNAL_STORAGE; a no-op on iOS
```

```yaml
- setEnvironment:                        # put back when the run ends, however it ends
    appearance: dark                     # light / dark
    textSize: extraLarge                 # extraSmall … large (the default) … accessibilityExtraExtraExtraLarge
    locale: ja-JP                        # a language tag
    timeZone: Asia/Tokyo                 # a zone id
    network: offline                     # online / offline / slow — Android emulators only
```

`setEnvironment` changes only the settings it names. Each device setting
is read first, set, and read back. The step's entry in the run's JSON
(`timing.steps[]` of `smix run --json` and of `run-summary.json`, and the
step's own file under `--debug-output`) has `readBack`, one object for each
setting named:

```json
"readBack": [
  { "setting": "appearance", "verified": true, "why": null, "readOutcome": "matched" },
  { "setting": "locale", "verified": false, "readOutcome": "unread",
    "why": "a launch argument cannot be read back: locale is handed to the app this launch starts (-AppleLanguages and -AppleLocale) and written nowhere on the simulator, so there is nothing to read" }
]
```

`verified` is true when the setting read back as the value asked for. A
setting that reads back as something else fails the step with
`ASSERTION_FAILED`, the cause of the read (`device` for a value the device
holds otherwise) and `read`, the value read; its row has `verified: false`,
`readOutcome: "differs"`, `read` and `why`. A setting that cannot be read
after it was set passes: its row has `verified: false`, `readOutcome:
"unread"` and `why`, and stderr has a `setEnvironment: not verified: …`
line. A setting that cannot be set at all fails the step. Either way the
step's entry, and the failure under `smix run --json`, keep the row of each
setting set before the step failed. When the run ends — passed, failed or timed out — every setting it changed is
put back to what it read before, newest first, and a setting that cannot
be put back fails the run, with the cause of the first one not put back
(`host` when adb could not be had or started, `device` when it reads back
as another value, `smix` when the read after it answers no value,
`unknown` when adb answered in failure). The values from before are also kept in the
device's ledger as they are changed, so a run that was killed leaves them
for `smix cleanup --owner` and `smix cleanup --orphans` to put back, and
`smix status` shows the device as changed, by whom, and from what.

What each platform can set differs. On an iOS simulator appearance and
text size are the device's own (`simctl ui`, that simulator only); a
language and a time zone are not — they are given to the app when it
launches (`-AppleLanguages`, `-AppleLocale`, `TZ`), so they go before
`launchApp`, and naming them after the app has launched is refused. A
simulator has no network conditions of its own, and `network` is refused
there. On an Android emulator the app's language is set for that app, and
appearance, text size (as a font scale), time zone and network are the
whole device's: `slow` is the emulator console's `edge` speed and delay,
`offline` is airplane mode. Network conditions are not set on a phone.

`setEnvironment` is not `smix sim settings` written in a flow. The command
changes the whole device and leaves it changed; the step changes what the
flow needs and puts it back, and for two settings on iOS it does not touch
the device at all:

| | flow `setEnvironment` | `smix sim settings` |
|---|---|---|
| language, iOS | `locale: ja-JP` is a launch argument for the app this flow launches; the simulator is unchanged, and `readBack` says `verified: false` | `language=ja region=JP` writes the simulator's own language, for every app on it |
| time zone, iOS | `timeZone: Asia/Tokyo` is `TZ` in the launched app's environment; `verified: false` | refused by name: a simulator keeps the Mac's time zone |
| language, Android | `locale` is that one app's language | `language=` is the device's |
| appearance, text size | the device's, put back when the run ends | the device's, left as set |

A language or time zone named after `launchApp` on iOS is refused, and the
refusal names the command for the whole simulator where there is one
(`smix sim settings --device <udid> language=ja region=JP`), spelled as
that command reads the tag: `JA-jp` is `language=ja region=JP`. A tag it
would refuse as a language is not offered as a command; the refusal says
`` `smix sim settings` takes no language "…" `` and what it expects.

A simulated location outlives the flow that set it, and on a phone it
outlives the cable — `clearLocation` is how smix puts it back. On an
Android emulator it stops a `travel` in progress and leaves the device
where it stands: the emulator console has no inverse of a position fix,
and there is no real position to return to.

`setPermissions` and `launchApp.permissions` name permissions the same
way, and the list is neither platform's — a name with no counterpart on
the device in front of you is a no-op there, not an error.

### Deep links

```yaml
- openLink: "myapp://home/details/42"
- openLink:
    link: "https://example.com"
```

### Notifications

```yaml
- sendPush:
    title: "Order shipped"
    body: "Your parcel is on its way"
    data: { route: "detail" }            # the app's own keys, beside `aps`
- tapOn: "Order shipped"                 # the banner, found by its title
- sendPush: { payload: "push/order.apns" }   # an APNs payload file, relative to the flow
```

- `sendPush` delivers a notification to the flow's app. `title` is
  required with the inline form; `payload:` takes a whole APNs payload
  instead and does not take `title`, `body` or `data` beside it.
- `via: fcm` asks for delivery through Firebase Cloud Messaging, which smix
  cannot make: the flow is refused when it is read, and the notification is
  not delivered the usual way in its place. Leave `via:` out.
- **iOS** hands the payload to `simctl push`, simulators only. The app
  must have asked for notification permission and been allowed; a
  simulator does not let smix grant it, so answer the prompt in the flow
  (`tapOn: "Allow"`).
- **A physical device**, iPhone or Android, is refused by name before
  anything is sent: it takes its pushes from Apple's or Google's service,
  and smix has no credentials for either.
- **An Android emulator** has no local push service. smix sends the app an explicit
  broadcast, `dev.smix.PUSH`, with the extras `title`, `body` and `data`
  (the payload's other keys as a JSON object in text), and the app posts
  the notification itself. Add a receiver to the app's **debug** build
  (`src/debug/AndroidManifest.xml`, exported, with that action) that
  posts on a channel of `IMPORTANCE_HIGH` so it shows as a heads-up:

  ```kotlin
  class SmixPushReceiver : BroadcastReceiver() {
      override fun onReceive(context: Context, intent: Intent) {
          val manager = context.getSystemService(NotificationManager::class.java)
          manager.createNotificationChannel(
              NotificationChannel("smix-push", "Pushes", NotificationManager.IMPORTANCE_HIGH))
          val open = PendingIntent.getActivity(context, 0,
              Intent(context, MainActivity::class.java)
                  .putExtra("data", intent.getStringExtra("data"))
                  .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
              PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
          manager.notify(1, Notification.Builder(context, "smix-push")
              .setSmallIcon(android.R.drawable.ic_dialog_info)
              .setContentTitle(intent.getStringExtra("title"))
              .setContentText(intent.getStringExtra("body"))
              .setContentIntent(open).setAutoCancel(true).build())
      }
  }
  ```

  Without the receiver the step fails saying the app has none. Grant
  `POST_NOTIFICATIONS` first (`setPermissions`, or install with `-g`).
  For about two minutes after an emulator boots, Android 16 shows no
  heads-up at all (it throttles them as a burst); the notification is
  still in the shade.
- **The banner** is tapped by its title. On iOS it is a SpringBoard
  banner, which `tapOn` reaches the way it reaches a permission prompt —
  after the app's own tree has no match, so the tap comes a few seconds
  in; the banner stays about seven. On Android the heads-up is in the
  screen's tree, and a tap into it waits until it has been on screen for
  0.7 s, since one that is still sliding in drops the touch. Tapping it
  brings the app forward with whatever the notification opens.
  For a title-only tap on a visible banner, use this `tapOn` form.
  The [CLI notification tap](05-cli.md#pushes-and-notifications-smix-sim-push-smix-sim-notification)
  waits for a delivery record for the specified app on iOS.
- **Asserting it**: `assertVisible: "Your parcel is on its way"` passes on
  the words of an iOS banner (title, body) when the app's tree has none,
  and says so in the run's warnings; on Android the heads-up's words are
  in the tree already. Like the tap, the look at the banner comes after
  the app's own wait, so assert it or tap it — doing both in a row can
  outlast the banner.

### Recording (video output)

```yaml
- startRecording: "trace.mp4"
- stopRecording                          # writes path passed to start
- takeScreenshot: "step5.png"
- takeScreenshot:
    path: "card.png"
    cropOn: { id: "summary-card" }       # only this element — a cropOn baseline
- takeScreenshot:
    path: "window.png"
    window: true                         # only the app's desktop window, caption bar included (Android)
```

### Control flow

```yaml
# Repeat fixed count
- repeat:
    times: 5
    commands:
      - tapOn: "Increment"

# Repeat while condition
- repeat:
    while:
      visible: "Loading..."
    commands:
      - waitForAnimationToEnd: 500

# Repeat while NOT visible (poll for appearance)
- repeat:
    while:
      notVisible:
        id: "home-result-label"
    commands:
      - waitForAnimationToEnd: 200

# `repeat.while` takes the same conditions as `runFlow.when` (below),
# and a block can be labelled and made optional
- repeat:
    while:
      platform: Android
      visible: "Load more"
    label: "drain the list"
    optional: true
    commands:
      - tapOn: "Load more"

# Both together: another pass needs the condition to hold AND the count
# to be unspent. Give neither and it is a parse error — nothing would
# say when the loop ends.
- repeat:
    times: 5
    while:
      visible: "Load more"
    commands:
      - tapOn: "Load more"

# Retry on failure
- retry:
    maxRetries: 3
    commands:
      - tapOn: "Flaky Button"
      - assertVisible: "Confirmed"

# Run a sub-flow (file include)
- runFlow: "../subflows/launch-fresh.yaml"

# Run a sub-flow conditionally (same `runFlow` verb + `when:` gate)
- runFlow:
    when:
      visible: "Need Login"           # enter only when this is visible
    file: "../subflows/login.yaml"

# Inverse gate (v1.0.24) — enter only when the selector is NOT visible.
# Idempotency pattern: skip a ceremony whose end state is already reached.
- runFlow:
    when:
      notVisible: { id: "qa-bubble" }
    file: "../subflows/enter-qa-mode.yaml"

# Inline body instead of a file (`commands:`); `when:` gates identically.
- runFlow:
    when:
      visible: "Open in"
    commands:
      - tapOn: "Open"
      - waitForAnimationToEnd

# Conditions combine: every one present must hold (AND), checked in
# maestro's order — platform, true, visible, notVisible — and the first
# that fails skips the block without checking the rest.
- runFlow:
    when:
      platform: Android                # Android | iOS | Web, any case
      visible: "Allow"
    commands:
      - tapOn: "Allow"

# `true:` is a template, expanded when the gate is checked. It is false
# when the result is blank, `false` (any case), `undefined`, `null` or a
# number equal to zero, and true otherwise.
- runFlow:
    when:
      true: ${output.skipOnboarding == 'yes'}
      label: "onboarding already done"   # names the skip in the log
    commands:
      - tapOn: "Skip"

# `env:` names values for the block only; each value is expanded in the
# caller's scope on entry. `optional: true` turns a failure inside the
# block into a skip with the failure's own words, and the flow goes on.
- runFlow:
    env:
      GREETING: "hello"
    label: "type the greeting"
    optional: true
    commands:
      - tapOn: "Message"
      - inputText: ${GREETING}

# Every key of `runFlow:`, `repeat:`, `when:` and `while:` is one smix
# acts on. A key it does not know — a typo, or `when.optional`, which
# maestro accepts and ignores — is a parse error naming the key.
# The gate selector supports the full selector table, including
# `fallback:` chains with `ocrText` (OCR fires for the check).

# smix has no JS runtime: `evalScript` and `runScript` parse, and a step
# that reaches one fails saying so. Boolean checks go in `assertTrue`;
# values between steps come from `extractWithAI` or `runFlow: {as: name}`.

# `runScript` also takes maestro's mapping form, `when:` included — so a
# script meant for one platform is skipped on the other rather than
# failing there. smix has no JS runtime, so one whose condition holds
# fails saying exactly that; what `when:` changes is whether it is
# reached at all.
- runScript:
    file: "../scripts/seed-android.js"
    when:
      platform: Android
    label: "seed the database"
```

### Wait / sync

```yaml
# Fixed sleep — NOT an XCTest quiescence wait. smix no-ops XCTest's
# internal idle-wait for performance (SmixQuiescenceSwizzle); this verb
# has always been a bounded pause at the runtime layer.
#
# On an Android emulator a run zeroes the three animation scales before
# it starts, so this verb has little left to wait for, and puts them
# back to exactly what they were when it ends — a scale the emulator
# never had is deleted, not set to 1. A run that is killed before it
# can put them back is made good by the next run on that emulator. A
# physical Android device is left as it is, and the run says so.
# `--animations` leaves every device's own settings alone, and with
# them the original reason for this verb.
#
# On iOS nothing is quietened — no host-side lever exists — so this
# verb keeps its full value there.
- waitForAnimationToEnd                  # bare form: ceiling 400 ms (maestro-compat)
- waitForAnimationToEnd: 500             # integer: ceiling 500 ms
- waitForAnimationToEnd:
    timeout: 5000                        # map form: ceiling 5000 ms (maestro-canonical)

# The number is a CEILING in all three forms, never a sleep. The verb
# samples the screen and returns as soon as two frames match, so a still
# screen costs two captures and not the number written here. It used to
# sleep, which charged for an animation whether or not one ran; this note
# said "sleep N ms" for longer than that was true, and a consumer wrote
# `waitForAnimationToEnd: 500` meaning "pause here" on the strength of it.
#
# There is no bare sleep verb, deliberately. To wait for something, name
# it: `extendedWaitUntil` for an element. The keyboard is an element —
# `extendedWaitUntil: { visible: { role: "keyboard" } }` — which is the
# wait people most often reach for a pause instead of, because the keys
# are not in the tree and `describe` leaves the keyboard out of its
# summary. See "role: keyboard" in the selectors guide.
#
# If the thing you are waiting for really is not in the tree, that is a
# gap worth reporting rather than routing around with a pause.
#
# A screen that never settles is a warning, not a failure — so is a window
# in which the device refused every capture (see CAPTURE_BACKPRESSURE in
# the errors guide). The verb waits refusals out inside its own ceiling.

- extendedWaitUntil:
    visible: "Loading complete"
    timeout: 30000

- extendedWaitUntil:
    notVisible: "Spinner"
    timeout: 10000

# `notVisible` waits for something on screen to go. When the element is
# not there as the wait begins, the step passes at once and the run warns
# that it waited for nothing — a `notVisible` on an id no screen carries
# is a pause that does not pause. Wait for the thing the pause was for:
# an element appearing, the screen settling (`waitForAnimationToEnd`), or
# a line in the app's log (`expect: { signal: ... }`).

- extendedWaitUntil:
    visible: "Rate this app"
    timeout: 3000
    optional: true                       # never came: skipped, not failed

# On timeout, extendedWaitUntil auto-captures a screenshot + tree JSON
# to `.smix/timeouts/` (or `--debug-output` dir when set) and appends
# the written paths to the failure hint — no flag needed.

# Inside a flow, this is the verb. Driving the runner from OUTSIDE one —
# a shell harness deciding whether the app is up before it starts —
# reach for `smix wait-for` instead (see 05-cli):
#
#     smix wait-for --device <d> --runner-port <p> --timeout-ms 30000 id:tab-device
#
# Same question, no yaml. A consumer wrote a one-step `ready.yaml` and
# ran `smix run` on it before finding `wait-for` in `--help`; the two
# belong beside each other because the choice is "am I in a flow or
# around one", not "which is better".
```

### Media (file upload simulators)

```yaml
- addMedia:                              # iOS Photos / Android Gallery seed
  - "/path/to/test-photo.jpg"
```

### WebView JS bridge

```yaml
- webViewEval: |
    document.getElementById('user-input').value = 'alice';
    submitForm();
    document.getElementById('form-result').textContent

# Returns the JS expression result (last-expression value). Async support via
# evaluating a Promise-returning expression — handled by the smix runner.
```

## Selector forms inside steps

Wherever a step takes a selector (tapOn, assertVisible, etc.), the selector may be:

- **String** literal → text match
  `tapOn: "Submit"`
- **Object** → typed selector with modifiers
  `tapOn: { id: "tab-home" }`
  `tapOn: { text: { regex: "^Sub" }, nth: 1 }`
  `tapOn: { ocrText: "Done" }` (Vision/ML Kit)
  `tapOn: { text: "Edit", below: { text: "Settings" } }` (spatial)
  `tapOn: { point: "50%,50%" }` (coords)
  `tapOn: { fallback: [ {id: "foo"}, {text: "Foo"} ] }` (first hit wins)

Full selector taxonomy is in [03-selectors.md](03-selectors.md).

A text or label over several lines is written with its line breaks: `\n`
between double quotes (`text: "First line\nSecond line"`), or a `|-`
block. Single quotes, no quotes and a `>` block do not carry a line
break, and a plain `|` block adds one at the end. A regex crosses lines
with `(?s)` or `[\s\S]`. See "Text over several lines" in
[03-selectors.md](03-selectors.md).

## Conditional + optional patterns

- `optional: true` on tapOn, doubleTapOn and longPressOn: a step that read the screen and sent no touch is reported as skipped, with what kept the touch off ([Tap / touch actions](#tap--touch-actions)).
- `optional: true` on assertVisible, assertNotVisible, extendedWaitUntil and expect: an absent element (or one still there) is reported as skipped, naming the element, instead of failing the flow — at the top of a flow and inside a `runFlow` or `repeat` alike. A skip inside a block is listed among the run's warnings. Used for cross-platform yamls where a step is iOS-only or Android-only. A check that could not tell whether the element is there, because the screen it read did not hold the app (`SCREEN_NOT_READ`), is neither absent nor still there: it fails the step, `optional` or not, as on `neverVisible` and `stays`.
- `runFlow` with `when: { visible: ... }`: include a sub-flow only when a condition holds at runtime (e.g., "if Need Login is shown, run the login subflow").
- `runFlow` with `when: { notVisible: ... }` (v1.0.24): inverse gate — enter only when the selector is NOT visible ("run the ceremony unless its end state is already on screen").
- `runFlow` with `when: { platform: Android }`: a block for one platform in a flow written for both. The platform is checked first, so a block for the other platform never looks at the screen.
- `when:` conditions combine with AND; `visible` and `notVisible` may appear together.
- On Android a `visible` or `notVisible` condition (in `when:` or a `repeat`'s `while:`) whose look read a screen without the app looks again for up to 3 s, then fails the step with `SCREEN_NOT_READ` ([07-errors](07-errors.md#screen_not_read)): no branch is taken and the loop neither runs nor ends. A look that read the app answers at once.
- `optional: true` on a `runFlow` or `repeat`: a failure on what the block checked (element not found, assertion failed, timeout, …) is reported as skipped with its own message. A failure of the machinery — the device or runner gone, a malformed flow — still fails the step, and so does a screen that did not hold the app (`SCREEN_NOT_READ`).
- Skipped conditionals emit `STEP N: … → SKIPPED: <reason>` to stderr with the checked selector + evaluation outcome, so batch logs show WHY a gate short-circuited.
- Step lines are printed as each step starts, so the last one in the log
  is the step that was in flight. A failure also names itself: the error
  reads `step N (verb): …`, and a `STEP N: verb → FAILED` line joins the
  skipped one. A subflow's inner step is named once — the `runFlow` that
  contains it does not claim the failure.

## OCR behavior in verbs

`ocrText:` parses anywhere a selector does, standalone or inside a
`fallback:` chain. Which verbs actually fire Vision (iOS) / ML Kit
(Android) for it is one table, in
[03-selectors](03-selectors.md#11-fallback-chain) — generated from the
one the code decides by. A verb that does not read it says so and says
what to write instead; none of them quietly matches nothing.

The verbs that fire OCR, and what they do with it:

- `extendedWaitUntil.visible` — polls tree + OCR per iteration until timeout.
- `tapOn` walks a [fallback chain](03-selectors.md#11-fallback-chain)
  within a single 5 s lookup bound, with or without `ocrText:`. Each
  pass looks at the layers in order and stops at the first present one.
  A point goes last and is used only after the bound expires with no
  other hit. At a zero bound it follows the first pass. A point before
  another layer is a parse error. The [run report](05-cli.md#output-formats)
  and console show `chainHit` on a hit, miss or failure.
- `scrollUntilVisible` — every look reads the tree first, then each `ocrText` the selector names, in the chain's order (off-screen items dropped from a degraded a11y tree are still found by OCR once scrolled into view).
- `runFlow.when.visible` / `when.notVisible` — the gate check fires OCR.

Cost note: one OCR call is ~500 ms on-sim. Order `fallback:` chains cheapest-first (`id` → `text` → `ocrText`) so tree hits pre-empt Vision cost.

### `SMIX_AUTO_OCR_FALLBACK=1` (env opt-in)

Auto-lifts every bare-string selector `visible: 'X'` to `fallback: [text: 'X', ocrText: 'X']` at parse time. Strings containing top-level `|` (regex OR) split per alternative for the OCR tiers: `'A|B'` → `fallback: [text: /A|B/i, ocrText: 'A', ocrText: 'B']`. Accepted truthy values: `1`, `true`, `TRUE`, `yes`.

## Output variables (between steps)

- `extractWithAI` and `runFlow: {as: name}` write to the `output.*` namespace (smix has no JS runtime, so `evalScript` / `runScript` write nothing).
- Subsequent steps read via `${output.foo}` interpolation. One that nothing wrote is [undefined](#a-name-that-was-never-set).
- Useful for chaining assertions on dynamic content (id from API, name from form input, etc).

## Cross-platform YAML conventions

When writing a YAML that should run on both iOS + Android via `--platform ios|android`:

1. Use `app: <logical-key>` (cross-platform) instead of a literal `appId:` (single-platform).
2. Add `--apps-config apps.yaml` (or your own resolver file).
3. Put platform-only steps in `runFlow: { when: { platform: iOS }, commands: [ … ] }`.
4. Use `id:` selectors (mirror via testTag) over `text:` (i18n drift) over `ocrText:` (slow).

## Every key a flow file takes

Every key in a flow file is one of three things: read, refused by name with
what to write instead, or refused as unknown with the keys that are read
there. Nothing is accepted and ignored. A key the tables below do not list
stops the flow before the first step runs. `smix migrate` prints the same
refusals, sentence included, for the header's keys, each verb's keys and the
`when` / `until` / `anchored` mappings while it converts a maestro flow,
then parses what it wrote and prints the parser's first complaint if there
is one.

### Header

| Key | What it is |
|---|---|
| `appId` | the app's bundle id / package name |
| `app` | a logical key resolved through `--apps-config` |
| `steps` | the step list, for a flow written as one document |

### Selector

A selector mapping takes these keys wherever a selector goes — as a verb's
value, or nested under `below:`, `visible:`, `element:` and the like.

| Keys | What they say |
|---|---|
| `text` `id` `label` `role` `name` | what the element is; several of them name the one element that is all of them (`name` goes beside `role` only) |
| `localizedText` `localized_text` | its text, per language — a way of finding, written without `text` / `id` / `label` / `role` |
| `ocrText` `locales` | text read off the screen, and the languages to read it in (`locales` goes beside `ocrText`) — a way of finding, written without `text` / `id` / `label` / `role` |
| `anchored` `anchorRelative` | a place at an offset from a named element; the only key of its mapping |
| `fallback` | a chain of selectors, tried in order; the only key of its mapping |
| `near` `below` `above` `leftOf` `rightOf` `inside` `ancestor` | where it stands relative to another element |
| `nth` `index` `first` `last` | which one of several (`nth` and `index` are one key; give one) |
| `enabled` `selected` `checked` | the state it is in |

### Verbs

One row per verb, under its maestro spelling; the smix spelling of a verb
(`tap` for `tapOn`) takes the same value. The value column says which forms
the verb takes: `nothing` (a bare `- verb`), `scalar` (a string or number),
`list`, `mapping` (exactly the keys in the last column), `selector` (the
selector keys above plus the keys in the last column), `open` (a mapping
whose keys are data: permission names, setting names). A form not listed is
refused, and so is a key whose value is not of the type its reader wants
(`clearState: "yes"`, `nth: one`).

Two smix spellings name two rows each. `scroll` bare is the `scroll` row;
with an `element` it is the `scrollUntilVisible` row. `terminate` is
`stopApp` and `killApp`, which take the same values: bare they stop the
flow's app, with an app id — `stopApp: com.other.app` or
`stopApp: { appId: com.other.app }` — they stop that app.

| Verb | Value | Keys |
|---|---|---|
| `addMedia` | scalar, list | — |
| `assertBoundsUnchanged` | selector | `was` `within` |
| `assertNotVisible` | scalar, selector | `optional` |
| `assertScreenshot` | scalar, mapping | `path` `threshold` `thresholdPercentage` `mask` `cropOn` |
| `assertTrue` | scalar | — |
| `assertVideoFrozen` | selector | `within` |
| `assertVideoPlaying` | selector | `within` |
| `assertVisible` | scalar, selector | `optional` |
| `assertWithAI` | scalar | — |
| `back` | nothing, mapping | `label` `optional` |
| `clearAppData` | nothing, mapping | `launchArgs` `args` `launchEnv` `env` |
| `clearKeychain` | nothing | — |
| `clearLocation` | nothing | — |
| `clearState` | nothing, mapping | `appId` |
| `clearUserDefaults` | mapping | `keys` `bundleId` |
| `copyTextFrom` | scalar, selector | — |
| `doubleTapOn` | scalar, selector | `optional` `timeout` |
| `drag` | mapping | `from` `to` `hold` `duration` `release` |
| `eraseText` | nothing, scalar | — |
| `evalScript` | scalar | — |
| `expect` | scalar, selector | `signal` `signals` `logClean` `visible` `notVisible` `shown` `timeoutMs` `window` `order` `optional` |
| `expectLogClean` | nothing | — |
| `extendedWaitUntil` | mapping | `visible` `notVisible` `shown` `timeout` `optional` |
| `extractTextWithAI` | mapping | `into` `fields` |
| `fixture` | scalar, mapping | `id` `timeoutMs` |
| `hideKeyboard` | nothing | — |
| `hoverAway` | nothing | — |
| `hoverOn` | scalar, selector | — |
| `inputText` | scalar, selector | `secret` `method` `reads` `readsSecret` `forceKeyEvents` |
| `killApp` | nothing, scalar, mapping | `appId` |
| `launchApp` | nothing, mapping | `appId` `clearState` `clearKeychain` `stopApp` `arguments` `permissions` `waitForInteractiveMs` `front` |
| `longPressOn` | scalar, selector | `point` `duration` `captureDuring` `optional` `timeout` |
| `mouseDrag` | mapping | `from` `to` `by` |
| `mouseWheel` | mapping | `on` `direction` `notches` `ctrl` |
| `neverVisible` | selector | `during` `optional` |
| `openLink` | scalar, mapping | `link` |
| `pasteText` | nothing, scalar, mapping | `text` `reads` `forceKeyEvents` |
| `pinch` | mapping | `over` `at` `from` `to` `fromSpan` `toSpan` `duration` `pan` `panDuration` `runUp` |
| `pressKey` | scalar, mapping | `key` `until` `within` `retries` |
| `rememberBounds` | selector | `as` |
| `repeat` | mapping | `times` `while` `commands` `label` `optional` |
| `repeatTap` | selector | `times` `intervalMs` `holdMs` `timeout` |
| `resetAppData` | scalar, mapping | `url` `waitFor` `timeoutMs` |
| `retry` | mapping | `maxRetries` `commands` |
| `rightClickOn` | scalar, selector | — |
| `rotateCrown` | scalar, mapping | `rotations` `velocity` |
| `runFlow` | scalar, mapping | `file` `commands` `when` `as` `env` `label` `optional` |
| `runScript` | scalar, mapping | `file` `env` `when` `label` `optional` |
| `scroll` | nothing | — |
| `scrollUntilVisible` | mapping | `element` `direction` `timeout` `visibilityPercentage` `centerElement` `label` `optional` |
| `sendPush` | mapping | `title` `body` `data` `payload` |
| `setClipboard` | scalar | — |
| `setEnvironment` | open | — |
| `setLocation` | mapping | `latitude` `longitude` |
| `setOrientation` | scalar | — |
| `setPermissions` | open | — |
| `setPosture` | scalar | — |
| `setWindowSize` | scalar, mapping | `width` `height` |
| `startRecording` | scalar | — |
| `stays` | mapping | `visible` `notVisible` `shown` `for` `during` `optional` `label` |
| `stopApp` | nothing, scalar, mapping | `appId` |
| `stopRecording` | nothing | — |
| `swipe` | mapping | `direction` `over` `from` `to` `start` `end` |
| `takeScreenshot` | nothing, scalar, mapping | `name` `path` `annotate` `cropOn` `window` |
| `tapOn` | scalar, selector | `point` `optional` `dispatch` `timeout` `repeat` `delay` `until` `within` `retries` |
| `travel` | mapping | `points` `speedMps` `speed_mps` |
| `waitForAnimationToEnd` | nothing, scalar, mapping | `timeout` |
| `webViewEval` | scalar, mapping | `js` `assert_eq` |
| `webviewEval` | scalar, mapping | `js` `assert_eq` |
| `webview_eval` | scalar, mapping | `js` `assert_eq` |

### Forms of expect

`expect` with none of the keys below takes a selector, as `assertVisible`
does. With one of them it reads that key and the ones listed beside it; a
key of another form is refused rather than dropped.

| Form | Keys | What it checks |
|---|---|---|
| `signal` | `signal` `timeoutMs` `window` | one log line matching a regex shows up within `timeoutMs` (default 8000) |
| `signals` | `signals` `order` `timeoutMs` `window` | several log lines show up, in `order: strict` (default) or `any` |
| `logClean` | `logClean` | `logClean: true` — no error line in the log of this run |
| `visible` | `visible` `timeoutMs` | the element is on screen; with `timeoutMs`, waits that long for it |
| `notVisible` | `notVisible` `timeoutMs` | the element is not on screen; with `timeoutMs`, waits that long for it to go |
| `shown` | `shown` `timeoutMs` | a share of the element is on screen (`atLeast` / `below`) within `timeoutMs`, which this form requires |

### Nested mappings

The mappings that sit inside a step's value. Each takes exactly its keys
(`selector`: the selector keys plus them); another key is refused where it
is written.

| Mapping | Value | Keys | Where it sits |
|---|---|---|---|
| `condition` | mapping | `platform` `visible` `notVisible` `true` `label` | `when:` of `runFlow` / `runScript`, `while:` of `repeat` |
| `until` | mapping | `visible` `notVisible` | `until:` of `tapOn` and `pressKey` |
| `shown` | selector | `atLeast` `below` | `shown:` of `extendedWaitUntil`, `expect` and `stays` |
| `anchored` | mapping | `anchor` `dx` `dy` | `anchored:` / `anchorRelative:` of a selector |
| `ocrText` | mapping | `text` `locales` | `ocrText:` of a selector, written as a mapping |
| `text` | mapping | `regex` `flags` | `text:` of a selector, written as a mapping |
| `xy` | mapping | `x` `y` | a point written as a mapping: `pan` of `pinch`, an end of `drag` or `swipe` |
| `mouseDrag.by` | mapping | `x` `y` | `by:` of `mouseDrag` |
| `expect.signal` | mapping | `regex` `level` `timeoutMs` `window` | `signal:` of `expect`, written as a mapping |
| `expect.signals[]` | mapping | `regex` `level` | an item of `signals:` of `expect`, written as a mapping |
| `expect.window` | mapping | `sinceRun` `sinceStep` `lastMs` | `window:` of `expect` (one key; or the string `sinceRun`) |
| `resetAppData.waitFor` | mapping | `logLinePattern` `sleepMs` | `waitFor:` of `resetAppData` (one of the two keys) |
| `travel.points[]` | mapping | `latitude` `longitude` | an item of `points:` of `travel` |
| `assertScreenshot.mask[]` | mapping | `x` `y` `width` `height` | an item of `mask:` of `assertScreenshot` |
| `annotate[]` | mapping | `circle` `arrow` `line` `text` `box` | an item of `annotate:` of `takeScreenshot` (one key, the shape to draw) |
| `annotate.circle` | mapping | `at` `color` `radius` `stroke` | `circle:` of an annotation |
| `annotate.arrow` | mapping | `from` `to` `color` `stroke` | `arrow:` of an annotation |
| `annotate.line` | mapping | `from` `to` `color` `stroke` | `line:` of an annotation |
| `annotate.text` | mapping | `at` `content` `color` `size` | `text:` of an annotation |
| `annotate.box` | mapping | `at` `width` `height` `color` `stroke` | `box:` of an annotation |
| `annotate.position` | mapping | `x` `y` `nx` `ny` | `at:` / `from:` / `to:` of an annotation: `x` and `y` in pixels, or `nx` and `ny` as shares |

### Keys refused by name

maestro keys smix does not act on, and keys that belong to one verb and are
written on another. The last column is the sentence the parser refuses the
key with. `any step` is a verb whose value is not a selector and whose row
does not list the key; where a selector goes, `label` is the element's
accessibility label (see the selector table) and `optional` is refused as a
selector key.

| Where | Key | The parser says |
|---|---|---|
| header | `name` | maestro's display name for the flow; smix names a flow by its file path. Drop the key |
| header | `tags` | maestro selects flows by tag; smix runs the files it is given — pass the paths (or a directory) to `smix run`. Drop the key |
| header | `env` | maestro's flow-wide variables; smix takes them from the command line — `smix run --env NAME=value` — or for one block with `runFlow: { env: { … } }` |
| header | `onFlowStart` | smix has no flow hooks; put these steps first in the step list, or run them with `- runFlow: <file>` as the first step |
| header | `onFlowComplete` | smix has no flow hooks, and steps after a failure do not run; put these steps last in the step list, and do device cleanup outside the flow (`smix cleanup`) |
| header | `jsEngine` | smix has no JS runtime, so there is no engine to choose. Drop the key |
| header | `ext` | maestro's extension block; smix reads no extensions. Drop the key |
| selector | `childOf` | maestro's parent filter; smix writes it `inside: <selector>` (the element sits in the named one's box) or `ancestor: <selector>` (it is anywhere in the named one's subtree) |
| selector | `containsChild` | smix selects an element by what it is, not by what it contains: name the child and narrow it with `inside:` or `ancestor:`, or give the container an id |
| selector | `containsDescendants` | smix selects an element by what it is, not by what it contains: name the descendant and narrow it with `ancestor:`, or give the container an id |
| selector | `traits` | smix does not classify elements by maestro's traits (`text`, `long-text`, `square`); name the element by `id`, `label`, `role` or `text` |
| selector | `width` | smix does not select by size; name the element by `id`, `label`, `role` or `text` and narrow it with `near` / `below` / `inside` / `nth` |
| selector | `height` | smix does not select by size; name the element by `id`, `label`, `role` or `text` and narrow it with `near` / `below` / `inside` / `nth` |
| selector | `tolerance` | it only goes with maestro's `width` / `height`, and smix does not select by size. Drop the key |
| selector | `css` | a CSS selector addresses a web page's DOM, and the flow language has no structural selectors (css, xpath); name the element by `id`, `label`, `role` or `text` |
| selector | `focused` | the focused field is not named in a flow: the scalar `inputText: <text>` types into it, and `pressKey` goes to it. Drop the key |
| selector | `point` | a point is a place, not an element; it goes in `tapOn`, `longPressOn`, an end of `drag`, or last in a `fallback:` chain |
| selector | `timeout` | a selector does not wait; to wait for the element write `extendedWaitUntil: { visible: <selector>, timeout: <ms> }` |
| selector | `timeoutMs` | a selector does not wait; to wait for the element write `extendedWaitUntil: { visible: <selector>, timeout: <ms> }` |
| selector | `optional` | this verb does not carry out `optional`; wrap the step — `runFlow: { optional: true, commands: [ … ] }` |
| selector | `dispatch` | the tap mechanism is `tapOn`'s to choose; it does not apply to this verb. Drop the key |
| selector | `duration` | the hold time is `longPressOn`'s; it does not apply to this verb. Drop the key |
| selector | `captureDuring` | frames during a hold are `longPressOn`'s; it does not apply to this verb. Drop the key |
| selector | `times` | a tap count is `repeatTap`'s (`repeatTap: { <selector>, times: N }`); it does not apply to this verb |
| selector | `intervalMs` | the gap between taps is `repeatTap`'s; it does not apply to this verb. Drop the key |
| selector | `holdMs` | the hold of each tap is `repeatTap`'s; it does not apply to this verb. Drop the key |
| selector | `recognition_level` | smix reads text off the screen at one recognition level and has none to choose. Drop the key |
| selector | `pattern` | a regex is written in the text itself — `text: { regex: "…" }`, or alternatives with `\|`. Drop the key |
| selector | `requireOnScreen` | every selector already requires the element to be on screen. Drop the key |
| selector | `retryTapIfNoChange` | maestro taps again when the screen did not change; smix names the effect to wait for — `tapOn: { <selector>, until: { visible: <selector> }, retries: N }` |
| selector | `waitToSettleTimeoutMs` | maestro's wait for the screen to settle after the action; smix waits for a named effect — `tapOn: { <selector>, until: { visible \| notVisible: <selector> }, within: <ms> }` — or use `waitForAnimationToEnd: <ms>` as the next step |
| any step | `label` | maestro's per-step label; this verb reports under its own name and does not take one. Drop the key |
| any step | `optional` | this verb does not carry out `optional`; wrap the step — `runFlow: { optional: true, commands: [ … ] }` |
| `tapOn` | `waitUntilVisible` | smix always waits for the target before it taps. Drop the key |
| `retry` | `max` | the count of retries is written `maxRetries` |
| `retry` | `file` | smix's retry takes its steps inline; to retry a file put `- runFlow: <file>` in `commands:` |
| `scrollUntilVisible` | `speed` | maestro's swipe duration; smix's single swipe is a fixed gesture on both runners and has no duration to set. Drop the key |
| `scrollUntilVisible` | `waitToSettleTimeoutMs` | maestro's wait for the screen to settle after each swipe; smix looks again after every swipe and has no settle wait to tune. Drop the key |
| `swipe` | `duration` | maestro's swipe duration; smix's swipe is a fixed gesture on both runners and has no duration to set — for a slow, held move write `drag`. Drop the key |
| `openLink` | `browser` | smix opens the link the way the device routes it and does not force a browser. Drop the key |
| `openLink` | `autoVerify` | smix does not change Android's verified-link settings. Drop the key |
| `travel` | `speed` | the speed is written `speedMps`, in metres a second |
| `expect` | `timeout` | on `expect` the wait is written `timeoutMs` — `expect: { visible: <selector>, timeoutMs: <ms> }` |
| `resetAppData` | `via` | a url scheme is the only way smix resets an app's data, so there is nothing to choose. Drop the key and keep `url` |
| `sendPush` | `via` | the one delivery it names is `fcm`, and smix has no way to send through Firebase Cloud Messaging; left out, a simulator is sent the payload through `simctl push` and an emulator's app is handed it as a broadcast |
| `condition` | `optional` | maestro accepts `when.optional` but never applies it (`YamlFluentCommand.toCondition` drops it); put `optional: true` on the `runFlow` / `repeat` itself |

## Exit codes (from `smix run`)

| Code | Meaning |
|---|---|
| 0 | success |
| 1 | the flow file, or a file it names, could not be read |
| 2 | usage error: the command line was refused before anything ran |
| 3 | a flow step failed at runtime |
| 4 | the flow file is invalid: YAML that does not parse, an unknown key, verb, value or direction, a `runFlow` cycle |
| 6 | no runner answered on the runner port |
| 7 | somebody else holds the device or its lease scope |

A non-zero exit code is paired with a structured JSON error written to stdout (see [07-errors.md](07-errors.md)).

## Check a formatted phone number

If the phone field inserts a separator as you type, specify the reading
that should verify the fill.

```yaml
- inputText: { id: phone, text: "5551234", reads: "555-1234" }
```
