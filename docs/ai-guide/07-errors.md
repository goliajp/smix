# 07 — Error codes + remediation

> Every error smix can surface, what triggered it, and exactly what to do. Optimized for "I just saw error X, what's next?"

## Failure shape

smix errors come back as structured JSON:

```json
{
  "ok": false,
  "cause": "flow",
  "code": "ELEMENT_NOT_FOUND",
  "message": "tap_by_id: element not found — id=\"home-incremnt-btn\"",
  "hint": "runner XCUIQuery returned no match; check id spelling or wait for screen to settle",
  "step": "tapOn",
  "stepIndex": 3,
  "windows": [
    { "package": "com.example.app", "kind": "application", "focused": true },
    { "package": "com.android.systemui", "kind": "system" },
    { "package": "com.android.systemui", "kind": "system" }
  ],
  "visibleTotal": 57,
  "visibleElements": [
    { "id": "home-counter-label", "text": "0" },
    { "id": "home-increment-btn", "text": "+1" },
    { "id": "home-reset-btn",     "text": "Reset" }
  ],
  "suggestions": [
    "home-increment-btn (id, exact match to a sibling — likely typo in your selector)"
  ]
}
```

Read **`code`** first to triage, and **`cause`** for whose failure it is. Read **`hint`** + **`suggestions`** to know the fix.

**`visibleElements` is a sample, not the screen.** It holds the first ten of
`visibleTotal`, the focused app's window first, then any other app's, then the
keyboard, then system chrome (status bar, navigation bar). To ask "is the app on
screen at all" or "did the device stop serving it", read **`windows`** — every
window the screen held, whose it is, and which holds the focus — and
**`unreadableWindows`**, the number of windows the reader could not read. A
screen whose app window is present and one whose app window could not be read
are different failures, and only one of them is the app's. The rendered form
says the same in one line:

```
  on screen: com.example.app (application, focused) · com.android.systemui (system) ×2
  visible elements (10 of 57, the focused app's first):
  …
  the rest of the screen's text: "Storage", "1.2 GB", "Log out", …
```

Ten elements are described in full; every other one on the screen that
carries words follows on one line, so text the selector missed is in the
failure even when it is far down the screen. `suggestions` are drawn from
the whole screen too, not from the ten.

On iOS the tree is the app you named, so `windows` holds that one app; the
status bar belongs to SpringBoard and is not in it. All three fields are
omitted when there is nothing to say, so an older reader sees the shape it
always did.

## A verdict, or smix unable to look

Codes fall into two kinds, and `smix run --json` says which in
`failure.judgesTheScreen`:

| judges the screen (`true`) | smix could not look (`false`) |
|---|---|
| `ELEMENT_NOT_FOUND` `NOT_VISIBLE` `NOT_ENABLED` `AMBIGUOUS` `TIMEOUT` `ASSERTION_FAILED` `TAP_MISSED` `COORDINATE_SPACE_MISMATCH` | `DRIVER_ERROR` `APP_NOT_RUNNING` `APP_NOT_IN_FOREGROUND` `SIMULATOR_NOT_BOOTED` `CAPTURE_BACKPRESSURE` `SCREEN_NOT_READ` |

The first kind is an answer about the app; the second is about the
machinery between you and it. One `ASSERTION_FAILED` is neither: a change
read back as another value. It carries the value it read in `read` and
says `judgesTheScreen: false`, since it is about the device or the app's
process, not the screen. These failures are of that kind:

- a `setEnvironment` setting read back as another value;
- the app's process after `launchApp`, `stopApp` or `killApp`, or after
  the stop `launchApp` makes first, read back other than asked;
- `setOrientation` whose device reported another orientation.

Two failures carry `read` and still judge the screen: `TAP_MISSED`, and a
typing step whose field reads other text than was typed (its reading is
also in `typed`). A flow treats the kinds differently:

- **`optional: true`** tolerates only the first kind. A block that failed
  because the runner went away still fails the step, and so does one
  whose change read back as another value. On a `tapOn`, `doubleTapOn` or
  `longPressOn` it is narrower: only a touch that was never sent is
  skipped, so `TAP_MISSED` fails it, and `AMBIGUOUS` and
  `COORDINATE_SPACE_MISMATCH` do too.
- **`when: { visible: … }` / `notVisible:`** — a look that failed on the
  second kind fails the step under its own code. It used to read as
  "not visible", so a runner answering garbage quietly skipped the block
  and the run went green.
- **A wait** (`extendedWaitUntil`, a fallback chain with `ocrText`) keeps
  waiting through `CAPTURE_BACKPRESSURE` — it means *not now* — and fails
  at once on any other failure of the second kind, instead of spending
  its whole budget "missing" and then reporting a `TIMEOUT`.
- **A live on-screen check** (the one that guards against stale tree
  frames on iOS) that could not be asked is a `DRIVER_ERROR`, not a
  confirmation. Only a runner too old to have the route leaves the tree's
  answer standing.

If you judge a run by its exit status in a script, judge it by this
field (or the `FAIL [CODE]` line) too: a non-zero exit with `DRIVER_ERROR`
is not a verdict on whatever your script was checking.

## Whose failure it is

Every failure carries **`cause`**: one of seven words saying whose failure
it is. Each code has a cause it usually falls under; a failure that knows
better carries the more precise one, so read `cause` from the failure, not
from this table. A command's own failure that no driver built (a command
line that was refused, a device nobody registered, a host tool that
failed) carries `DRIVER_ERROR` as its code with the cause judged where it
is built, so `DRIVER_ERROR` with `cause: "flow"` or `"host"` is not a
defect in smix. A result a command builds itself that ends `ok: false`
(a `migrate` with a file it could not migrate, a `status` with a ledger
it could not read, a `runner up` that left a runner behind) has `cause`
beside `ok` too, with no `code`: its sentence is the result's `why`, or
the `message` of each item it lists.

A command that checks the screen against something the caller supplied fails when it does not match; a command that looks for something answers what it found. So `wait-for` that ran out of time and `authoring diff-tree` with a difference are failures with a `cause`, and `find` or `authoring suggest` that found nothing exit 0 with `ok: true`.

| `cause` | what it means | codes that usually fall under it |
|---|---|---|
| `smix` | smix's own judgement or execution went wrong: a wrong decision, a crash, a mis-read of the screen | `COORDINATE_SPACE_MISMATCH` `DRIVER_ERROR` |
| `app` | the app did not behave as the flow expects: an element is missing, disabled, covered, or the app is not running | `NOT_VISIBLE` `NOT_ENABLED` `ASSERTION_FAILED` `APP_NOT_RUNNING` `TAP_MISSED` |
| `server` | the app's backend answered wrong, late, or without the data | none |
| `host` | the machine running the device: load, disk, adb or ssh stuck, a file that could not be read or written | `CAPTURE_BACKPRESSURE` |
| `device` | the simulator or emulator itself: locked, SystemUI dead, a system popup or keyboard over the app, not booted | `APP_NOT_IN_FOREGROUND` `SIMULATOR_NOT_BOOTED` `SCREEN_NOT_READ` |
| `flow` | the flow is written wrong: a selector that never exists, steps in an order the app does not allow | `ELEMENT_NOT_FOUND` `AMBIGUOUS` |
| `unknown` | smix did not establish which of the above it is. It does not mean nobody is at fault: one of them is, and neither the error nor the command that raised it says which. Outside a step, a command says `unknown` only where another program or the system ended in failure and gave words with nothing to branch on (a tool that exited non-zero, a runner's status with no reason) | `TIMEOUT` |

## Error codes

### ELEMENT_NOT_FOUND

**Trigger**: a selector matched zero elements after implicit-wait timeout.
From `smix tap` the message ends with how long it looked, `(looked once)`
or `(looked for up to <ms> ms)`. The CLI puts `lookedMs` and
`lookedOnce` in `--json`. Bounded MCP selector tools put the same
fields in error `data` when the target lookup ends without a match.
A flow's fallback chain reports `chainHit` and its pass count in the
[run report](05-cli.md#output-formats). A chain miss also says how long
it was looked for.

A named fill or clear also fails with this code if the runner found and
tapped the target and did not see the keyboard focus in it: the focus
was in another field, or no element held it. The runner looks for the
focus in the target for up to 6 s. An iOS fill first allows 2 s for any
focus or keyboard to appear, and stops there when neither does. Nothing
was sent in that request. Check the focus named in the error and select
the input field itself. Give each field its own identifier, and do
not give a frame the identifier of another field; when fields
share a name smix goes by the place of the tap, and text can still reach
another row if the app moves the rows between the tap and the typing. On Android smix follows the field the fill's tap reached by its node wherever it moves, so text can also reach another row when the app gives that field another row's data while it holds the focus: in a `RecyclerView` whose layout manager scrolls in neither direction (every row reports row and column 0), in a container of the app's own that reuses its views and does not report itself as a list, when a row's data is replaced at the same position of a list, or when a Compose field's content is replaced in place; in these cases the text lands in the field that now shows the other row and the fill reports success (ok). A field a list moved to another row (only the row and column of the nearest list around the field are compared), a field in a staggered grid or in a list that reports itself as one but numbers no rows, and a field whose text changed between the tap and the typing are refused as before. Swift, Kotlin and
TypeScript `fill`, and their `inputText` given the id that was tapped, send only the
identifier: when the runner still sees several fields with it as the wait for
the focus ends, it refuses the request. A
fill refused because the focused field does not hold that place, or the
request sent none, says `that name does not identify a single target`; one
whose request left the name out, because what matched is no field, says
`smix does not read what matched as a field`. On Android a fill fails with this code whether
the clear or the typing after it was refused; when the clear went
through, the failure says what it did to the field. On iOS
`--force-key-events` sends the keys anyway: the result is then not
verified, and text the field already held may remain. On Android the
flag does not change the check, and a field needs a focused node that
takes text.

**Common causes**:
1. Typo in the testid/text
2. Element off-screen (LazyRow / LazyColumn / scrollable tab bar)
3. Element in a separate window (Compose modal / iOS sheet) without testTagsAsResourceId properly enabled
4. Screen has not finished rendering (need `waitForAnimationToEnd` before)
5. Wrong screen — you forgot to navigate first

**Fix**:
- Check `suggestions` block — often shows the typo or close match
- For off-screen: prepend `scrollUntilVisible` or `swipe` step
- For modal: see [03-selectors.md](03-selectors.md) Compose modal pitfalls
- For timing: add `waitForAnimationToEnd` or `extendedWaitUntil`
- For wrong screen: dump `smix tree | head -30` to see what's actually showing

### NOT_VISIBLE

**Trigger**: element exists in tree but is occluded / off-screen / has 0 width-height / `isHidden=true`.
From `smix tap`, when the element was found and something was still drawn
over it at the last touch, the message ends with how long it looked, `(looked
once)` or `(looked for up to <ms> ms)`, and `lookedMs` and `lookedOnce` say the
same in `--json`; `--timeout-ms` changes how long.

A tap by identifier (a flow's `tapOn` with `dispatch: xcui`, the SDKs'
`tap` and `fill`, the Rust SDK's `tap_xcui`) on iOS looks again while the
element is there and no touch reaches it yet: still sliding in, or covered
until an animation ends. When the last look of its timeout still finds it
so, nothing is touched and the message reads `tap_by_id: saw id="<id>", not
hittable after <ms> ms`. When the runner had to swipe to bring the element
onto the screen and it was still off the screen or covered after its scroll
rounds, the message adds `, still off the screen or covered after <n> scroll
rounds`. When the screen still moved from those swipes as the timeout ended,
nothing is touched either, since a touch then only stops the movement: the
message reads `tap_by_id: saw id="<id>", nothing pressed: it was still moving
after <ms> ms, from <n> scroll rounds`. Before 27 the runner gave up at once and the tap failed with
`ELEMENT_NOT_FOUND`. A runner older than 27 does not say what it saw, and
such a tap still fails with `ELEMENT_NOT_FOUND`.

The runner goes on for at most 14098 ms past the timeout before it
presses. On a loaded machine, where each look is slow, that time can run
out first: nothing is pressed, and the message reads `tap_by_id: saw
id="<id>", nothing pressed: the time past the bound ran out after <ms> ms`
(`NOT_VISIBLE`) when the last look found the element. When it found
nothing, the `ELEMENT_NOT_FOUND` message ends with `; the time past the
bound ran out after <ms> ms`. When the time ran out before any look was
read, on iOS or Android, it is not known whether the element is there, and
the tap fails with [`SCREEN_NOT_READ`](#screen_not_read). In each case, give
the tap a longer timeout.

When the keyboard covers every part of the element that shows, the
message reads `<selector> is under the keyboard (x,y w×h) wherever it
shows, so a touch on it would go there instead; nothing was touched`,
the rectangle being the part covered, and the hint names `hideKeyboard`.
On iOS the keyboard is the keys and the row above them (suggestions, the
Passwords key): before 27 a tap on a button between the two pressed a
suggestion and answered `verified: true`; now nothing is touched.

**Fix**:
- Under the keyboard → `hideKeyboard` (CLI `smix hide-keyboard`) first
- Still moving at the end of a tap by identifier → give the tap a longer
  timeout, or bring the element into view in a step before it
- Seen and not hittable by a tap by identifier → give the tap a timeout that
  covers the animation, or wait for what covers the element to go
- Element may be covered by a system popup → `smix system-popups` to check
- May be below fold → `scrollUntilVisible`
- May be hidden by overlay → check `assertNotVisible: { id: "modal-overlay" }` first
- On iOS, may be under a page sheet or another presented layer → close it
  first, or aim at an element on the sheet

### NOT_ENABLED

**Trigger**: element matched but `isEnabled=false` (button disabled, text field readonly, etc.).

**Fix**:
- The app has a guard. Satisfy the precondition first (e.g., fill the form before clicking Submit).
- Check app state — `smix describe` shows enabled state of visible interactives.

### AMBIGUOUS

**Trigger**: a selector requiring uniqueness (e.g., `tapOn: { text: "Edit" }`) matched multiple elements. An `ocrText:` read in more than one place when a step needs one:

```
OCR read "Continue" in 2 places on screen, centred at (0.200, 0.075), (0.500, 0.725), and this needs one
```

The places are fractions of the screen, top first. Nothing was touched.

**Fix**:
- For `ocrText:`, write more of the line, name the element by `id`, `text` or `label`, or tap one of the places as a `point:`.
- Use a more specific selector: add `id:`, `nth:`, or spatial modifier (`inside:`, `near:`).
- Example: `tapOn: { text: "Edit", inside: "modal" }`.

### TIMEOUT

**Trigger**: an `extendedWaitUntil` or implicit-wait exceeded its budget.

**Fix**:
- Increase the timeout if the operation is genuinely slow (cold app launch, network call).
- If something's stuck, dump `smix tree` to see what's actually happening.
- If a system popup is blocking, `smix system-popups` + `smix system-popup-action` to dismiss.

### ASSERTION_FAILED

**Trigger**: an `assertTrue` JavaScript expression was falsy, a fill or
typing step read the same unexpected value twice in a row, or the
field still contained text at the end of a clear's read bound. A typing
mismatch or a clear that leaves text has cause `app`. Use the expected
reading option when the app formats the input.

A field that does not mask its text is printed as read when it differs
unless you declare the input as a secret, in which case only lengths are
printed. Use `inputText: { secret: NAME }` in YAML, `--text-env` in the
CLI, or `secret: true` in MCP or an SDK. A long reading is cut to its
first characters and includes the original length
as `… (truncated, N characters in total)`. The count is in Unicode code
points, so a joined emoji or a letter with a separate accent counts as
several. The cut can back up to keep joined emoji and combining
accents together.

**Fix**:
- Print the eval'd context: in your `evalScript`, log `output.*` values to see what was actually computed.
- Often: an earlier `runScript` set a different field than you expected.

### APP_NOT_RUNNING

**Trigger**: target app process exited or never launched.

**Fix**:
- Check app's crash log: `smix sim exec --device <udid> spawn ~/Library/Logs/CoreSimulator/<udid>/system.log | tail -50`.
- For iOS, also `xcrun simctl spawn <udid> log show --last 5m --predicate 'eventMessage contains "<bundle-id>"'`.
- Verify `launchApp` step ran (or that the app is installed: `smix sim list-apps <udid>`).
- On Android, a message that says the device "is locked" means a PIN,
  pattern or password is set and has not been entered since the device
  booted: until it is, no app that is not direct-boot aware can start.
  Unlock the device and run again. It is said only of a device that has
  booted (`sys.boot_completed` is 1), whose user is `RUNNING_LOCKED` and
  whose `dumpsys lock_settings` names a credential. A user without one is
  `RUNNING_LOCKED` too for a while on every boot. When `dumpsys
  lock_settings` does not say (Android 10 has no `CredentialType:` line,
  and a system still starting may not answer), the message says that the
  user is not unlocked yet and that whether a credential is set was not
  read: run the command again, and if it stays so, look at the screen.
  A message that the package declares no
  launcher means the app has neither a `LAUNCHER` nor a `LEANBACK_LAUNCHER`
  entry; name one with `activity:` in the apps config. It is said only
  when `dumpsys package` described the package and its dump has an
  `Activity Resolver Table:` section. A dump that describes the package
  without that section is said as that: whether the app has a launcher
  was not read, and the failure carries `cause: "unknown"`. A dump cut short by a package manager that did not finish
  its answer looks like this, and so may the dump of an app with no
  activities; run the command again, and if the section stays absent,
  name the activity with `activity:`. One the package manager does not
  have is reported as not installed. These messages end with
  `What was read:`, each query with its exit and answer. A `DEAD_OBJECT`
  on the stderr of `dumpsys package` points at a package manager that did
  not finish its answer rather than at the app: run the command again
  once the device has booted.
- On Android, a message that the device "has not finished starting" means
  the queries that say how the app is started did not answer about it: the
  package service is not registered yet (`Can't find service: package`),
  the answers were empty, or the user is still `BOOTING`,
  `RUNNING_UNLOCKING`, or `RUNNING_LOCKED` before `sys.boot_completed` is
  1 or with no credential to enter. The message lists each query with what it answered. These answers
  come from a device still booting or from one whose system is restarting
  after it had booted; which of the two was not read. Run the command
  again once it is up. `smix sim boot --device <device>` waits for
  an emulator adb lists and returns when it has booted. Until 27.0 the
  same answers were reported as an app with no launcher activity, or as a
  locked device.

### APP_NOT_IN_FOREGROUND

**Trigger**: the app has no window in front — another app, or the home
screen, is there — and the step needs the app's own elements.

On iOS the message names the app's state (`running-background`, or
`running-background-suspended`) and the app SpringBoard shows in front;
it comes back at once, where until 23.1 the same query waited 30 s or
more while XCUITest looked for the app's window and then failed as a
driver error. On Android it names the app windows on screen instead, and
cannot tell an app in the background from one that is not running. A
step that waits keeps looking for three seconds first, so a notification
just sent has time to show before a tap on it is refused (it took up to
two seconds on an Android emulator).

**Fix**:
- Bring it back: `launchApp` (it relaunches by default; `stopApp: false`
  only brings it forward), or tap the notification that opens it.
- A notification banner is not the app's: `tapOn` and `assertVisible`
  find it among the system windows.

### SCREEN_NOT_READ

**Trigger**: a check whether something is on screen could not be
answered, because the screen it read did not hold the app. It comes from
`assertNotVisible`, `extendedWaitUntil: { notVisible }`, `neverVisible`,
`stays` (`visible`, `notVisible` and `shown`), a `when:` or `while:`
condition with `visible` or `notVisible`, an `until: { notVisible }` after
an action, a tap, double tap or long press whose last look did not find
its element, `smix wait-for --absent`, `smix find`, the MCP absence tools
and `smix_find`, `toHaveCount(0)` in the SDKs, and the Rust SDK's
`App::find`, `find_one`, `find_all`, `find_norm_coord` and
`assert_enabled`.

On Android the tree is every window on screen. For a moment after an app
starts or changes activity the window list can hold no window of the app
at all, only the status bar; a tree read then has none of the app's
elements in it, and until 27.0 an absence check passed on it while the
element was on screen. Now a look whose tree has no application window,
or an application window the runner could not read, is no answer: the
check looks again, and fails with this code when the screen was still
not read at its end. The message says which: `no application window is
in this tree: only <windows>` or `<n> application window(s) could not be
read`; a runner older than 27.0 does not say which kind of window it
could not read, and then every unreadable window counts as possibly the
app's. A failure of an absence wait carries `unreadLooks`, how many of
its looks were not read; a timeout of `smix wait-for --absent --json`
carries it too.

An absence check reads the accessibility tree, and it passes on a read
screen that does not show the element yet. A Compose screen that has
started but has not drawn its content is such a screen: its window is
there and holds nothing. So an absence check can pass just before the new
content is drawn; to check that something is gone from a screen you have
just opened, first wait for something of that screen (`assertVisible`,
`smix wait-for`).

`when: { visible }` and `when: { notVisible }`, `repeat: { while: ... }`
with either, `runScript` with `when:`, `smix find` and `smix_find` look
again for up to three seconds and then fail: no branch is taken, the
script is neither run nor skipped, and `find` prints no `exists=false`.
A look that read the app answers at once, as before. `neverVisible` and
`stays` do not count a look that was not read, and fail with this code
when none of their looks was read. An action with `until: { notVisible }`
whose last look was not read fails with this code, and its sentence says
the screen was not read.
`optional: true` does not skip it: it is not a verdict on the screen.

On iOS the tree is one app's own tree and is always read; an absence
check there fails with `APP_NOT_IN_FOREGROUND` or `APP_NOT_RUNNING` once
the app has been stopped or sent to the background, never with this code.

A tap by identifier (see `NOT_VISIBLE`) on iOS or Android also fails with
this code when its time past the timeout ran out before any look was read:
the runner answered `timeRanOut` without `seen`. Nothing was pressed, and the
message reads `tap_by_id: could not tell whether id="<id>" is there, nothing
pressed: the time past the bound ran out after <ms> ms before a look was
read`.

**Fix**:
- Usually it clears on its own: the app's window comes back within a
  second. If it does not, the device is locked or showing only system
  windows; `smix tree` says so on its first line.
- Wait for something of the screen you expect before checking that
  something else is gone.
- A tap by identifier whose time ran out → give the tap a longer timeout.

### SIMULATOR_NOT_BOOTED

**Trigger**: simulator UDID exists but is shutdown.

**Fix**: `smix sim boot --device <udid>` then retry.

### TAP_MISSED

**Trigger**: the touch was synthesised, and the point it landed on was
not inside the element the selector matched.

`tapOn` resolves a selector against the a11y tree, takes the matched
element's centre, and synthesises a touch there. Between those two
steps the screen can move — a list settles, a banner appears, a sheet
finishes presenting — and the coordinate then belongs to something
else. The tap still happened; it happened somewhere you did not mean.

The message names both sides: what was aimed at, and what the point
turned out to be inside. On Android it can also say the touch was
**delivered outside every window the runner can read** — the point
fell where no readable window reaches, which is what a tap aimed at a
dialog's button looked like when the tap was computed against the wrong
rectangle (fixed in 11.0; the dialog was dismissed and the step used to
pass).

A different failure, `DRIVER_ERROR` saying *the runner reported nothing
about what it was delivered to*, is not a miss: it is a runner older than
the field that carries that list. `smix runner down --device <device>`, then
`smix runner up --device <device> --app <bundle-id>` (with `--platform android`
for an Android device that is not registered) brings up the one this smix
ships.

**Fixes**:
- Wait for the screen before tapping (`extendedWaitUntil`, or
  `waitForAnimationToEnd` if you are running with `--animations` or on
  a physical Android device, whose animation settings a run leaves
  as they are)
- If it reproduces on a still screen, the element's frame is wrong
  rather than stale — capture `smix tree --json` and check the frame

**Escape hatch**: `SMIX_TAP_HIT_MISMATCH=warn` downgrades this to a
warning for a whole run. It exists so an existing suite can be moved
over gradually; a run under it reports success for taps that missed.

**What this does NOT catch**: an element covered by something
transparent to the a11y tree. A scrim over your button contains the
tapped point too, so the check passes and the touch still may not reach
the button. Nothing recovers this, public or private: a scrim that is
transparent to accessibility leaves no trace in the tree, so every
signal derived from that tree — snapshot fields and live hit-tests
alike — is blind to it in the same way. See "tap returns `ok: true`
but state doesn't change".

### COORDINATE_SPACE_MISMATCH

**Trigger**: the screen is described in one coordinate space and a touch
would be delivered in another, so smix refused to tap rather than aim
into the gap.

A point is worked out against the app's own frame — the same frame
`/tree` reports — and the synthesised event carries an interface
orientation that decides which space those numbers are read in. When an
app rotates its own layout without the device rotating (a
`.fullScreen` controller declaring `landscapeRight`, for instance), the
app is laid out 874×402 while the event is still stamped portrait, and
`x = 437` is read against a 402-wide screen.

**What it looks like without this check**: every tap reports the element
it aimed at and nothing on screen moves. The element resolves, the aim
is inside it, the app is fine — three signals all pointing at your
selector.

**Fixes**:
- Drive the screen in portrait. It is not a workaround for one
  selector, it is the axis that works.
- There is no coordinate that gets around it. Whatever `point:` you
  pass is recomputed against the app's frame before the stamp is
  applied, so flipping or rotating the numbers moves the point inside
  the same wrong space. Six mappings were tried before this was
  diagnosed; none of them could have worked.

**Not a `TAP_MISSED`**: a miss means the element was there and the touch
went elsewhere, which invites a better point. Here there is no better
point, which is why it has its own code.

### DRIVER_ERROR

**Trigger**: catch-all for runner-side / IO / unexpected failures. Read the `message` for specifics.

**Common subtypes**:
- `runner unreachable`: runner crashed or wrong port — re-run `smix runner up
  --device <device> --app <bundle-id>` (with `--platform android` for an
  Android device that is not registered).
  A command given `--device` ends the error with the whole command for that
  device — `start it with: smix runner up --device emulator-5554 --platform android
  --app com.example.app` — the app taken from the last runner the device's
  ledger records, or `<your-app>` when it records none
- `runner /health returned status <status>: <body>`: a runner is on the port and
  answered its health check with an error. It answered, so the exit code is 1
  and not 6, with `cause: "smix"`, and starting another runner on the port is
  not the fix: read the body (whole when it is the runner's own
  `{"error", "message"}`, its first 200 characters otherwise, with `…` after them when more than white space was left off), then `smix runner cycle` or `smix down` and up
- `socket timeout`: runner alive but slow (XCUITest hung) — `smix down` then re-up
- `webview-bridge unreachable`: WebView-hosting screen never visited; navigate first OR `adb forward tcp:28081`
- `JSON decode failed`: runner version mismatch — rebuild runner

### A fill with nothing focused

`no_focused_field` means the characters had nowhere to go: `input text`
types into whatever holds focus, and nothing did. The usual cause is
not the field — it is something else on top of it.

So the failure names it. The message ends with the foreign window
holding the focus (`Above <your app>, and holding the focus:
com.android.permissioncontroller (an app window)`), and says when your
app has no window in the stack at all. The whole stack comes back
beside it as `windows`.

A consumer lost six seconds and a screenshot to the version that said
only "no editable field had focus": their keyboard had opened its own
promotion dialog over the field. `smix system-popups` lists such a
window with its buttons, and `smix system-popup-action` presses one.

### A refused `back`

`back` fails when the screen it was on is still the screen it is on. The
runner presses the key, then watches what is on screen for up to two
seconds, and the message names which reading decided:

| `settledBy` | what it means |
|---|---|
| `screenChanged` | what is on screen is not what was on screen — the ordinary success, and what leaving the app looks like too |
| `couldNotSee` | nothing on screen could be read before the key, so there is nothing to compare against |
| `gaveUp` | the key went in and nothing changed for two seconds |
| `notInjected` | the key event never went in |

`gaveUp` usually means the app consumed the key: a screen with its own
back handling, a modal that ignores it, a root screen in a task the app
does not leave. The reply's `saw` carries the readings behind the
verdict, and `injected` says whether the key itself was delivered —
"the key never went in" and "it went in and nothing moved" are
different problems and used to arrive as the same sentence.

What the runner compares is **which nodes are on screen**, not what they
say. A clock, a spinner or a countdown changes text on every frame
without anything having gone back, and taking that for navigation is
the error the old answer made.

### CAPTURE_BACKPRESSURE

**Trigger**: the simulator's capture path is under load and is refusing
frames for a stated window. `xcrun simctl io … screenshot` at high
frequency can crash `SimRenderServer`, so smix paces those calls; when
recent captures run long, or one fails, the pacer opens a circuit for a
few seconds and refuses rather than pushing a degraded render server
further.

**Not a `DRIVER_ERROR`**: nothing is broken. It means *not now, shortly* —
the `hint` carries the window. Before 7.1 it arrived as a driver error and
a consumer's release gate could not tell the two apart.

**What to do**:
- **A verb that waits already handles it.** `waitForAnimationToEnd` keeps
  waiting inside its own ceiling and only gives up when the ceiling does,
  reporting that it could not observe the screen — not the pacer's state.
  `extendedWaitUntil` and a fallback chain's `ocrText` layers do the same.
- **Anywhere else**: retry after the window in the hint. A run that meets
  this repeatedly is telling you about the simulator, not about the flow —
  the usual cause is a long-lived simulator under accumulated load, and a
  clean restart clears it.
- It cannot be turned off, and that is deliberate: the alternative it
  replaced was a crashed simulator mid-flow.

## Device access errors

These fire before any flow step runs — they are about whether smix may
talk to the device at all.

### "… is not a device smix may address"

The identifier is neither registered nor claimed by its platform (a
simulator `simctl` lists, or an `emulator-<port>` serial). For a phone
this is the intended first contact: registration is the deliberate act
that makes it addressable.

```
smix sim register <name> --device <UDID> --kind physical-ios
```

### "… is a physical device and destructive actions are not allowed on it"

Erasing, uninstalling, clearing an app's data and resetting a keychain are
refused on a phone until allowed once, recorded per device and not confirmed
per command, whether a `smix sim` command, a flow step (`clearState`,
`launchApp` with `clearState`, `resetAppData`) or the SDK asks. So are the
steps that change the phone's own state: setting its clipboard or location,
adding to its photos, quieting its animations ("… would change <device>'s own
state"). An MCP tool (`smix_clear_app_data`) is refused the same way.

Whether to allow it is for the phone's owner to decide, and the refusal says so
before it names the command: whoever acts for them, an agent included, asks
them first. No MCP tool records an opt-in.

The last lines name what was refused; for `smix run` that is every such step
of the flows, and none of them was started:

```
smix sim allow-destructive --device <alias>
```

`cause` is `flow`. "whether <device> allows destructive actions could not be
read from the device registry" is `cause: "host"`: the registry on this
machine did not open, the sentence says why, and the phone was left alone.
"the device registry <file> could not be read, so whether <device> is
registered … is not known" is the same failure met while looking the device up.

In the Rust SDK the question is asked by `App`, which puts its device
control behind `smix_sdk::user_state::UserStateGuard`. A program that uses
`AndroidDeviceControl` or `smix_sdk::devicectl_device::DevicectlClient`
without an `App`, or the `smix_adb` client itself, is not asked and
clears the phone when told to: put the control behind a `UserStateGuard`
to be asked.

It stays allowed until it is taken back, which the refusal says too. Once
the app is off the phone, close it again:

```
smix sim revoke-destructive --device <alias>
```

`smix sim list --registered` shows `allowed` or `refused` for each phone.

When a last paragraph follows, it says why an opt-in you may have given does not
count:

- `… and they disagree: <aliases> allowed, <aliases> not`: an older smix recorded
  the opt-in under one name of the phone only. Run the command it names; it
  records the answer under every name.
- `… this device is recorded only in <book>`: only a checkout's old book has the
  phone. Record it on this machine with `smix lease migrate` or
  `smix sim register`, then allow it: neither brings an opt-in along.
- `This machine's registry allows them, and a checkout's old books refuse them:
  <book> (as <alias>) …`: the checkout you are in stops them, for every name of
  the phone. Run the command elsewhere, or take the name out of every book the
  refusal names, the `sims.json` first, as it says.
- `<file> says allowed, which does not count`: the `sims.json` beside the
  registry in use allows the phone and the registry does not. An opt-in is not
  taken over from that file.
- `… could not be read`: this machine's registry did not load, so whether it
  allows them is not known. Mend it first.

### "no runner is answering on port …, and this device has no other way to be seen"

A phone's screenshot has two routes, and the phone says which. Under
Xcode 27, `devicectl` has `device capture screenshot` and a connected
iPhone lists the capability — smix asks it directly and no runner is
needed. Under Xcode <= 26, or for a phone `devicectl` cannot reach, the
picture comes from the runner (`XCUIScreen`), and this is what you see
when it is not up. Bring it up first: `smix runner up --device <alias> --app <id>`.
The whole line begins `SmixRunner never answered at http://127.0.0.1:<port>: `,
the sentence every command says for a runner that never answered, and
`smix sim screenshot` exits 6 for it with `cause: "host"`.

### A runner that never answered, and one that answered and went away

Exit 6 means no runner is there to answer. Either the command read
nothing from the runner port, ever: nothing listens there, or something
took the connection and closed it. Start a runner. Or a runner answered
and then went away: it hung up on a request, or it refused the connection
with `/health` not answering healthy (2xx) within a second, below; its `cause` can be `"host"` too, so the
message, not `cause`, says which of the two it was. When the command was an action that is not
sent twice (a tap, typed text), its message ends `the request was sent
once and not sent again`: no answer was read, and that does not show the
action did not happen. A runner that answered once (its `/health`
included) and then took a request and closed or reset the connection
without answering it stopped mid-request: that is exit 6 too, and the
message says `the request was sent and no answer came back`. `cause` is
`"host"` for a reset and `"unknown"` for a close, and a `smix run`
stopped opening its iOS session says `"host"`. `smix run` exits 6 for
it wherever the request was: reaching the runner, opening the session,
bringing the app to the front before the first step, or in a step. A
runner that answered once and then refused the connection at every try,
with its `/health` not answering healthy (2xx) within a second, is gone: exit 6 with `cause: "host"`, and
the message says `runner died mid-session`. `smix run`
exits 6 for it wherever the request was, as for a runner that hung up.
One refusal is not exit 6: a connection refused at every try while
`/health` still answers healthy. The runner is there and refused this request:
`cause: "host"`, a command exits 1, `smix run` exits as for any other
failure at that point, and the message is `runner <route> fetch failed: …`
naming the refusal. A runner still there that closed the connection
on a read it is allowed to send again, at every try, is exit 1 with
`cause: "smix"`. Whether the connection was refused, reset or closed is
read from the error the system gave, not from the words.

Exit 6 does not mean the action did not happen. On an Android emulator,
`smix tap` was run 12 times and the runner was killed 0 to 550 ms after
the tap started, the delay raised by 50 ms each run. In 10 runs the runner answered before it
died: the tap landed in the app and the command exited 0. In the other 2
(killed at 0 ms and at 500 ms) no answer came back, the command failed
with `the request was sent and no answer came back`, and the tap had not
reached the app. Twelve runs do not show that a runner can never act and then die
before it answers: look at the screen before sending the action again. The code comes from what was read from the port, not
from the words of the message: a selector that holds the no-runner
sentence does not turn a `TIMEOUT` into exit 6.

A runner that took a read and did not answer it within any of its tries
fails a command that needed the read: exit 1 with `cause: "host"`, as this
machine stopped waiting. `sim orientation` and `sim settings
hardware-keyboard` read after they have acted: they exit 0 with
`verified: false`, the same sentence in `why` and no `cause`. The sentence
is `the runner took the <route> request and did not answer within <N> s
(<k> tries of <m> s)`, where `could not be reached` would mean nothing
ever answered on the port. The runner may be waiting on the app under
test, for example on a main thread kept busy: look at the screen with
`smix sim screenshot --device <device> <out.png>` and at the app's own
log before reading again.

A `why` that ends `after looking until the 3 s bound` is not a failure
either: the command did what was asked, read the device again for 3 s and
never read what was asked. The sentence names the bound; how long the
reads took is in `lookedMs`, which can be more than 3000 when one read was
slow itself. Look at the screen before acting again.

A `press-key` (or `smix_press_key`) of any key but tab, return, shift+tab and back answers
`verified: false` at once with a `why` such as `an arrow key has no
read-back: it may move a caret, a selection or nothing`: the key was
pressed, and nothing the device shows says what it did. That is not a
failure either; read the screen to see the key's effect. A letter or a
digit alone is not a key: `smix press-key a` exits 1 with `cause: flow`
and ``invalid selector `key:a`: unknown key "a"; the keys are …``, before
anything is pressed. Type text with `smix fill`; a letter with modifiers
held is a combination (`cmd+a`).

`wait-for` whose look at the screen the runner answered with an error
fails with that `DRIVER_ERROR` at once; it does not wait out its timeout
and report `TIMEOUT`.

### "device … is in use by pid …"

Another *live* smix process holds the device — two concurrent runs are
contention, and the refusal names the process so you can decide. A
runner left behind by a **finished** `runner up` does not produce this:
the next command adopts that lease and drives through the runner, which
is the normal `runner up` → `run` pairing.

### "port … answers /health, but its session is not usable"

The runner's HTTP server is alive and the session behind it is not. The
usual cause is that the app was reinstalled or terminated out from under
the runner, which leaves its `XCUIApplication` bound to something that no
longer exists — `/health` cannot see that, because it never touches the
app.

**Fix**: `smix runner cycle` rebinds in place, in seconds, without
restarting `xcodebuild`. `smix runner up … --force` does the same thing
from the bring-up command. Neither reaches a runner recorded for another
device, or one the device ledger has no record of; those still need
`runner down --include-unrecorded`.

`smix_use` reports the same condition, with the same fix — the MCP server
has no `--force` because it is not a flag surface.

### "the runner's server came up … and its session never did"

The bring-up ran out of time with `/health` answering the whole way. That
is a different failure from "the runner never started", and it says so:
the HTTP server was up and the app binding never became drivable.

smix has already retried by this point — once, with the app foregrounded
and the runner attaching to it rather than launching it. The message says
which ways were tried. If it says the retry did not happen, it names the
reason: a physical device (no `simctl launch`), no `--app`, or an
attempt that was already `--no-launch`.

**Fix**: the log tail is in the message; start there. A cold rebuild
after a version bump can genuinely need more than the default 300 s —
`SMIX_RUNNER_UP_TIMEOUT_SECS` raises it. On Android the same variable
sets the wait (default 180 s).

### "likely: UI Automation is off on …" (physical iPhone)

`xcodebuild` for a physical iPhone ended after the test runner wrote `The
test runner failed to initialize for UI testing. (Underlying Error: Timed
out while enabling automation mode.)`. A phone does that when Enable UI
Automation is off in its developer settings, so the message names that
switch as the likely reason; it does not know the switch's state. The
message keeps `xcodebuild`'s line after `xcodebuild said:` and ends with
the log tail. `cause` is `device`, as for a phone that is locked or does
not trust this Mac. A simulator's log with the same line is not read this
way.

**Fix**: on the phone, Settings → Developer → Enable UI Automation, keep
the phone unlocked, and run the same `smix runner up` again. If the switch
is already on, the log tail is where to look next.

### "the runner's instrumentation ended … before it answered /health" (Android)

The instrumentation that serves the runner exited during bring-up, so
waiting longer cannot help and `runner up` stops at once with the log
tail. When the log says another client already holds the device's
UiAutomation connection, the message says that in words: Android allows
one at a time, and `uiautomator events`, a second instrumentation or
another tool's runner takes it.

**Fix**: stop the other client and bring the runner up again.

When the log says the process *failed to attach*, Android gave up starting
it: the system allows a starting process a fixed time, and a heavily
loaded machine or device can exceed it. Nothing is wrong with the runner;
bring it up again once the load has come down.

An instrumentation can end so soon that smix finds it gone when it goes to
record it in the device ledger. The message is then the same, from the
same log, with one line added: "Its process ended before it could be
recorded in the device ledger". `cause` is the same as for the same log
without that line.

### "runner did not become healthy within …" (Android)

The instrumentation is still running and its server did not answer
`/health` in the time given (`SMIX_RUNNER_UP_TIMEOUT_SECS`, default 180 s
on Android). The message carries the cause the log names, as above:
another UiAutomation client (`cause: host`) or a process Android gave up
starting (`cause: device`). A log that names neither leaves `cause:
unknown`, because nothing smix reads tells whether the device, the runner
or this machine held it up; the log tail is in the message.

In both sections, when the log itself could not be read the message says
"The instrumentation's log could not be read:" with the system's words,
and `cause` is `unknown`. The log is `.smix/runner/runner-<serial>.log`
in the workspace.

### "a window of … holds the focus" (Android)

`runner up` found no application window it could read, and a window of
another package — not system UI — holds the focus: a system dialog such
as a password manager's "save password?" prompt, or an input method's own
screen such as a stylus introduction. The message names the package, the
platform's focused window, and every window the runner can see, including
the ones whose contents it cannot read.

smix does not dismiss it. A BACK key would answer the dialog for whoever
uses the device, and on a physical device it could close something its
owner opened.

**Fix**: close it on the device and bring the runner up again. If it
comes back on every run, turn the feature off in the device's own
settings as part of preparing it.

### "nothing is listening for … any more"

The runner answered earlier in this run and then stopped answering. That
is a different failure from "the runner never started", and until 9.0.0
both arrived as the same bare connection error, so the message told a
reader to start a runner they had already started.

On Android the usual cause is the system killing the instrumentation
under memory pressure — `adb logcat` shows `binderDied` around the time
the flow stopped, and the emulator's RAM is the thing to raise.

**Fix**: `smix runner up --device <device> --app <bundle-id>` (with
`--platform android` for an Android device that is not registered). Every step
after this one reports the same thing until you do, so the first occurrence
is the one to read.

### "… was tapped and did not take keyboard focus"

A fill or clear of a named field taps the field and then waits to see
the keyboard focus in it. The tap was delivered and the focus did not
follow. No keys were sent in the refused request. On Android, a fill may
already have emptied the field in a separate clear request. The failure
says what that clear did. The message ends with what the runner saw: on
iOS, `nothing took keyboard focus and no keyboard came up in 14 looks
over 2.1 s` when a fill saw neither for 2 s, and `no element held the
keyboard focus for 6 s` when no element held the focus for the whole
wait (`the keyboard focus could not be looked for (…)` when the look
itself failed); on either platform, where the focus was when the tapped
element takes text and the focus was in another field for 6 s; on
Android, what the runner saw when no field that takes text held the
focus for 6 s. The failure lists the elements on screen at that moment.

**Fix**: look in that list for something over the field, or a field that
is not editable yet; a screen still loading is worth one more run. On
iOS, a field whose focus the accessibility tree cannot report (a React
Native hidden input) can be filled by the same named step with
`forceKeyEvents: true`, or in a run with `--force-key-events`: the field is looked for and tapped as without the
flag, and when the runner does not see the focus in it the keys are sent
anyway. The result is then not verified, and text the field already
held may remain. On Android the flag does not change whether the focus
is checked. On iOS such a field can also be tapped and, while a keyboard
is up, typed into with no selector on the typing step, `inputText: "…"`:
this types after what the field holds and clears nothing. On Android,
typing with no selector needs a focused field that takes text too.

### "runner … refused: keyboard_did_not_close"

The keyboard was on screen, every dismiss strategy ran, and it was still
there at one more read afterwards. The `saw` field names what was tried and which element
still holds focus.

Before 9.0.0 this answered `ok: true`, because the handler returned a
`Bool` that meant "I ran" rather than "it closed".

**Fix**: tapping the next control often works when a field will not give
focus up. On a form that offers no way to put the keyboard away but its
return key or a submit button — nothing to drag, nothing that ends
editing on a touch elsewhere — there is nothing `hideKeyboard` can do
without acting on the form: submit with `pressKey: enter`, or tap the
button directly. Do not guard the call — `hideKeyboard` is already a
no-op when no keyboard is present, which is a *different* answer from
this one.

### "runner … refused: keyboard_text_changed"

On iOS `hideKeyboard` drags from the field's scroll view, or from inside a
text view, into the keyboard, and in a text view presses Return last. Here
the text of the field was another one afterwards: the drag lifted on a key,
Return wrote a new line, or the keyboard corrected the last word as it left.
The `saw` field says what was done last, names the field, and says whether
the keyboard is gone. Only the text is compared; XCUITest does not tell
where the caret or the selection is.

**Fix**: read the field and type it again where the change matters, and take
the keyboard down by tapping a control of the app instead.

### "runner … refused: keyboard_state_unknown"

The runner raised while looking at the keyboard, so nothing was
established either way. **This is not evidence the keyboard is still
up.**

**Fix**: retry the step. If it repeats, the runner is the thing to look
at rather than the screen.

### "swipe is refused on an Apple TV (tvOS)"

A television has no touch screen, so the tvOS runner refuses a swipe
instead of doing something else under its name; nothing was sent. A flow's
`swipe` in any form, `smix swipe`, `smix_swipe` and the SDKs' swipes all
read this. A flow's bare `scroll` does not: it is no swipe, and on a
television it presses the remote's down arrow.

**Fix**: press the remote's arrow. The hint names it in the caller's own
spelling: `- pressKey: arrowDown` in a flow, `smix press-key arrowDown` on
the command line, `smix_press_key` with `"key": "arrowDown"` over MCP,
`app.press_key(KeyName::ArrowDown)` in Rust, `app.pressKey(.arrowDown)` in
Swift, `app.pressKey(KeyName.ARROW_DOWN)` in Kotlin and
`app.pressKey('arrowDown')` in TypeScript. The
arrow is the one that goes where the swipe would have looked: a swipe up
brings what is below into view, so its arrow is down. To look for an
element, `scrollUntilVisible` still works there: it presses arrows itself.

### "the runner answered that it has no `/…` route"

smix asked the runner for something it does not serve. Each runner's
server answers a path, or a method on a path, that it does not serve in
its own way: the Apple runner with a 404 and an empty body, the Android
runner with a 501 `not_implemented`. Neither answer says why. So the
driver reads the runner's `/health` once and the hint goes on with what
that read found. Nothing was done on the device, and the route is not
asked again: a wait, a read of the tree and a tap by selector that meet
this answer fail at once, not at their timeout.

- ``Its `/health` says it is runner X; this smix is Y`` — the runner was
  brought up by another smix. A flow's bare `scroll` meets this first:
  since 27 it goes out on `/scroll-screen`, which a runner brought up
  before 27 does not have. **Fix**: bring up the runner this smix ships:
  `smix runner down --device <device>`, then
  `smix runner up --device <device> --app <bundle-id>` (with
  `--platform android` for an Android device that is not registered), and run
  the step again.

- ``Its `/health` says it is the Android runner (`smix-android-runner`),
  and this command is driving it as an Apple device`` — the port is an
  Android runner's and the command drove it with the driver for iOS,
  tvOS and watchOS devices. For instance, a port given with
  `--runner-port` or `SMIX_RUNNER_PORT`, with no device named and no
  `--platform`, is taken for an iOS device's unless a registered device
  has it as its `runnerPort`.
  **Fix**: name the device with `--device <serial>`, or pass `--platform
  android`.

- ``Its `/health` does not name it `smix-android-runner` ... and this
  command is driving it as an Android device`` — the command drove the
  port with the Android driver, and what `/health` answered does not
  carry the name the Android runner gives itself. That is all that was
  read: an iOS, tvOS or watchOS runner answers this way, and so does
  anything else on the port whose `/health` is not the Android runner's.
  **Fix**: if the port is an Apple runner's, name the device with
  `--device <udid>`, or pass `--platform ios`.

- ``Its `/health` says it is runner X, the same version as this smix:
  this runner build does not serve `/…` `` — same version, same platform,
  and the route is still missing. The hint gives no cause because none
  was established.

- ``Asking its `/health` what it is failed (…)``, ``Its `/health` gives no
  version`` or ``What the runner is was not read here`` — the cause is
  not known. The hint names the two it may be, another version's runner
  or the other platform's runner on this port, and what to check for
  each: `smix status`, the `runner down` / `runner up` pair above,
  `--device` and `--platform`.

On Android the message keeps its `AndroidDriver::<method>:` prefix and the
code stays `DRIVER_ERROR`; the hint is the same on both platforms.

### "… has no notification titled …; it has none" right after `sim push`

`sim notification tap` waited for the notification to appear in the
app's delivered list. The notification and popup commands look every
100 ms for up to 5 s by default. Use `--timeout-ms` to set the wait your
script needs. On iOS a banner with the requested title can appear while
the list has no delivery for the app. If the list still has no matching
delivery at the deadline, the command fails without a touch, even if the
banner disappeared. To tap the visible banner by title, use
[YAML `tapOn`](02-yaml-reference.md#notifications).

```bash
smix sim notification tap --device <device> --app <bundle> --title "Order shipped" --timeout-ms 3000
smix system-popup-action <popup-id> <button-id> --timeout-ms 2000
```

### "find looks once and takes no --timeout-ms"

`smix find` answers what one look at the screen read, `exists=false`
included (on Android a look at a screen without the app is made again for
up to 3 s, then fails `SCREEN_NOT_READ`), and exits 2 without asking the
runner anything when it is given
`--timeout-ms`. **Fix**: to wait for an element, use `smix wait-for
<selector> --timeout-ms <ms>`, which exits 1 when the time runs out; to
look once, drop the flag.

`smix_find` and YAML `runFlow.when` also make a single check.
`smix_find` refuses `timeoutMs` and points to `smix_assert_visible`.
For a YAML wait, use `extendedWaitUntil` before evaluating the condition.

## Common failure patterns + fixes

### "Cannot find 'FooScreen' in scope" (iOS build)

You added a Swift file to your Xcode project's sources folder but did not add it to `<YourApp>.xcodeproj/project.pbxproj`.

**Fix**: add 4 entries (use canonical alpha-sort order):

```text
1. PBXBuildFile section:   <UUID> /* FooScreen.swift in Sources */ = ...
2. PBXFileReference:        <UUID> /* FooScreen.swift */ = ...
3. PBXGroup:                <UUID> /* FooScreen.swift */,
4. PBXSourcesBuildPhase:    <UUID> /* FooScreen.swift in Sources */,
```

Generate UUIDs via `openssl rand -hex 12 | tr a-f A-F`.

### tap returns `ok: true` but state doesn't change

First check whether you got `TAP_MISSED` — since v2.0.0 a tap that
lands outside the element it aimed at says so. If the tap is reported
as landing correctly and the app still did nothing, the cause is one of
these:

**The screen and the touch are in different coordinate spaces.** This
one is not in your app. An app that rotates its own layout while the
device stays put is laid out in a space the synthesised touch is not
read in, and every tap reports success while nothing moves. smix now
refuses these with `COORDINATE_SPACE_MISMATCH` rather than reporting
them as landed — if you are on a build old enough not to, check
whether the screen is landscape while `xcrun simctl io <udid>
screenshot` still comes out portrait-shaped.

**The element is covered.** On iOS, smix sees a layer the window draws
after your element — a page sheet, or any other presented container — and
refuses the tap with `NOT_VISIBLE` unless XCUITest says a touch there
reaches the element. It cannot see a scrim inside the same layer: the
a11y snapshot carries no z-order there, so a scrim over your button
contains the tapped point exactly as the button does. `smix tree --json`
shows both; the one drawn later wins and the tree does not say which
that is.

**The element is not a touch responder.** An image or a label inside a
button is in the tree and takes no touches. Aim at the ancestor that
handles the gesture.

**Compose interop.** Some Compose `Button` `onClick` lambdas don't fire
reliably when a heavy `AndroidView` interop component (MapView,
PreviewView) is in the same composition. The engine dispatches but the
lambda is not invoked.

**Workaround**: extract heavy `AndroidView` into a separate Composable holder.

### WebView eval flakes on first invocation

Known flake when the WebView shim hasn't been initialized yet.

**Workaround**: navigate to the WebView-hosting screen at least once before exercising `webViewEval` to warm up the bridge. Re-running the flow usually passes the second time.

### Tap on tab bar misses (Android LazyRow)

Tab is in a `LazyRow` that lazy-renders off-screen items. The tap-by-id dispatcher won't find an off-screen testid.

**Fix**:
```yaml
# Swipe the tab bar before tapping the far-right tab
- swipe:
    start: "95%,8%"   # right edge of tab bar
    end: "5%,8%"
- tapOn: { id: "tab-wizard" }   # now visible
```

### Android emulator dropping after long-running test

The emulator can go offline (`adb: device offline`) under load. Re-check:
```bash
adb -s emulator-5554 reconnect
adb -s emulator-5554 shell getprop sys.boot_completed
```

### YAML works in maestro but fails in `smix run`

Either:
1. Verb not supported (uncommon — only `assertScreenshot` is currently deferred).
2. Selector form not yet implemented (rare — file an issue).
3. Default direction differs — explicitly set `direction: DOWN` if you relied on maestro's default.

### "permission denied" mid-flow

Permission dialog appeared and was not dismissed. Answer it in the flow with `tapOn: "Allow"` (a `text:` tap the app has no match for presses the system popup button of that name), or grant beforehand with `setPermissions` where the platform allows it (not iOS `notifications` on iOS 27 simulators). From the shell: `smix system-popups` + `smix system-popup-action`.

## Debug recipes

### Capture full trace for a failing step

```bash
RUST_LOG=info smix run ... 2>&1 | tee /tmp/trace.log
```

### Snapshot the screen at point of failure

```bash
# In a separate terminal during the run, OR right after failure:
smix sim exec --device <udid> io screenshot /tmp/fail.png && open /tmp/fail.png
```

### Get full a11y tree at failure point

```bash
smix tree --json > /tmp/tree.json
jq . /tmp/tree.json | less
```

### See what the runner has been doing

```bash
# iOS runner stdout/stderr goes to:
ls -la ~/Library/Logs/smix-runner/<udid>/

# Android runner log (from instrumentation start):
cat /tmp/smix-runner-instrument.log
```

### Sanity check the testid you expect exists

```bash
smix find id:home-increment-btn && echo "yes" || echo "no"
```

### Verify the YAML schema independently

```bash
smix run --dry-run flow.yaml   # if supported (else parse with yamllint)
```

## See also

- [01-quickstart.md](01-quickstart.md) §common first-run errors — table of install/boot issues
- [08-cookbook.md](08-cookbook.md) — patterns that avoid common errors
