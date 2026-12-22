# smix verb parity — cross-platform + tier

> What each smix YAML verb does on the iOS Simulator and on the Android
> emulator. `smix_verbs::VERB_TABLE` lists the verbs; this page says what
> they do, and each row was checked against the code that runs it.

## Tier legend

- ✅ — supported
- ⚠️ — supported, with the caveat stated on the row
- ❌ — not supported; the row says what to do instead

A verb marked ❌ on a platform **returns an error there**. None of them
succeed quietly: a flow that clears the keychain does it so the next step
meets a signed-out app, and reporting success without doing it hands that
step a signed-in one and blames the step.

### Where the two platforms differ underneath

Selectors resolve in different places. On iOS the runner resolves them and
acts in one call (`/find`, `/tap`, `/fill`). On Android the host resolves
against the tree and acts by coordinate (`/tap-at-norm-coord`,
`/input-text`). The verbs behave the same; the route lists do not match, and
that is why.

## Tap family

| verb | iOS | Android | notes |
|---|---|---|---|
| `tapOn` / `tap` | ✅ | ✅ | Selectors resolved via a11y tree; native tap dispatch; `fallback:` chains are walked within one 5 s bound, first present layer wins each pass, including with OCR. A last-layer point waits for the bound to expire on a miss. Walked chains report `chainHit` |
| `doubleTapOn` / `doubleTap` | ✅ | ✅ | Resolved on the host and judged like `tapOn`: a double tap delivered to something else fails `TAP_MISSED`. iOS sends both touches in one synthesised event, 80 ms apart; Android two clicks 150 ms apart |
| `repeatTap` / `tapOn: { repeat }` | ✅ | ✅ | Found once and held still, then every touch goes in one request, so the interval is the number you state (on iOS no shorter than one touch takes to deliver, about 280 ms). The first touch is judged like `tapOn` (a miss fails `TAP_MISSED`); the later ones are not, since the screen may change after the first |
| `longPressOn` / `longPress` | ✅ | ✅ | 500 ms by default (maestro's documented 0.5s); `{ duration: N }` sets it. Resolved on the host and judged like `tapOn` on both platforms |
| `tapOn: { point: "X%,Y%" }` | ✅ | ✅ | Normalized [0, 1] coordinates; the escape hatch for screens with no a11y semantics. Not a verb of its own — there is no `tapByCoord` |

## Input family

| verb | iOS | Android | notes |
|---|---|---|---|
| `inputText` / `fill` | ✅ | ✅ | Fails if the field settles on other text. To accept reformatted text, give `reads:` or `--reads`. For a named field the runner looks for the keyboard focus in the tapped field for up to 6 s and refuses before typing if it does not see it there. `--force-key-events` sends only key events for RN hidden inputs and still looks up a named field first; on iOS it also sends the keys when the focus was not seen there, and the result is then not verified and old text may remain |
| `inputText` `method: setText` / `fill --set-text` | ❌ | ✅ | Puts the text in without the keyboard (`ACTION_SET_TEXT`) and uses the same expected-value check. iOS refuses it because XCUITest enters text by typing |
| `eraseText` / `clear` | ✅ | ✅ | iOS deletes proportionally to the field's own length; Android selects all the text and deletes it by keys, or for a Compose field, before Android 14, or where that did not empty it, sets it to nothing (`ACTION_SET_TEXT`), falling back to bounded deletes for a focused field that refuses it, and deletes nothing when no field holds the focus |
| `pasteText` | ✅ | ❌ | On iOS, use `{text, reads}` to accept reformatted text. Since Android 10 the clipboard serves only the focused app, and the runner cannot be focused while driving yours. Use `inputText` |
| `setClipboard` | ✅ | ❌ | Same clipboard restriction as `pasteText`. On a registered physical iPhone it needs Xcode 27 (`devicectl device pasteboard`) |
| `copyTextFrom` | ✅ | ❌ | Same clipboard restriction as `pasteText`. Assert on what the app renders instead |

## Assert family

| verb | iOS | Android | notes |
|---|---|---|---|
| `assertVisible` / `expect` | ✅ | ✅ | Visibility check via a11y tree bounds + visible flag |
| `assertNotVisible` / `expectNotVisible` | ✅ | ✅ | |
| `extendedWaitUntil` | ✅ | ✅ | `timeout` field; `visible`, `notVisible`, or `shown: { <selector>, atLeast | below: <fraction> }` (how much of the element is on screen — smix's own); polls at 250 ms; `ocrText` in `fallback:` fires OCR per iteration; auto-captures screenshot + tree JSON to `.smix/timeouts/` on timeout |
| `expect: { signal }` | ✅ | ✅ | Metro log signal; its source is `--metro-log-url` or `metroLog.url` in `.smix/config.yaml` |
| `expect: { signals }` | ✅ | ✅ | Ordered / any-order variants |
| `expectLogClean` | ✅ | ✅ | Allowlist multi-source merge |
| `assertTrue` | ✅ | ✅ | Expression engine — `${output.name}`, `${env.NAME}`, arithmetic |
| `assertScreenshot` | ✅ | ✅ | Two comparisons, the same on both: `threshold` (default 5) is a 64-bit dhash distance; `thresholdPercentage` is maestro's share of matching pixels (RGB within 10%), and a size mismatch fails. Writing both is an error. **Differs from maestro**: a flow that writes neither compares by hash, where maestro compares pixels at 95. `cropOn` compares one element's region and the baseline is the cropped image. `mask:` regions count neither way; masks covering everything are refused. `label` / `optional` refused by name |
| `rememberBounds` | ✅ | ✅ | smix's own — maestro has no verb for it. Keeps where an element is, under a name, in device-independent pixels (points on iOS; pixels ÷ density on Android). Takes any selector except `ocrText` and `anchorRelative`, which name no box to measure |
| `assertVideoPlaying` | ✅ | ✅ | smix's own. Screenshots compared inside the element's box until one differs from the one before, within `within` (default 10s); how long that took is the step's `firstChange` phase |
| `assertVideoFrozen` | ✅ | ✅ | smix's own. The same comparison; passes when no frame differs for `within` (default 2s), fails naming when one did |
| `assertBoundsUnchanged` | ✅ | ✅ | smix's own — maestro has no verb for it. The element's box now matches the one `rememberBounds` kept under `was`, every edge within `within` device-independent pixels (default 0). A failure prints both boxes and how far each edge moved |
| `neverVisible` | ✅ | ✅ | smix's own — maestro has no verb for it. Runs the steps under `during` and, beside them, keeps asking the question `assertNotVisible` asks, as fast as the device answers; one sighting fails it, with the time since the span began and the inner step that was running. A pass says how many times it looked and the longest stretch nobody was looking. Refuses `ocrText` and `anchorRelative` for the same reason `assertNotVisible` does |
| `stays` | ✅ | ✅ | smix's own — maestro has no verb for it. One condition on one element (`visible`, `notVisible`, or `shown: { <selector>, atLeast \| below }`) held at every reading for `for: <duration>` or while the steps under `during` run, read as fast as the device answers; the first reading that breaks it fails the step with what it read and when. Refuses `ocrText` and `anchorRelative` |

## Control flow

| verb | iOS | Android | notes |
|---|---|---|---|
| `runFlow` | ✅ | ✅ | Path resolution: cwd → `std/` catalogue |
| `runFlow: { when, commands }` | ✅ | ✅ | Inline conditional; `when` takes `platform` / `true` / `visible` / `notVisible` / `label`, combined with AND in maestro's order; OCR fires when a gate selector contains `ocrText`; `env` / `label` / `optional` on the block; unknown keys are parse errors; skips emit `SKIPPED: <reason>` to stderr |
| `retry` | ✅ | ✅ | `maxRetries` field; default 3 |
| `repeat` | ✅ | ✅ | `while:` takes the same conditions as `runFlow.when`; `label` / `optional` on the block |
| `pressKey` | ✅ | ✅ | One key table for the flow, `smix press-key` and MCP, read when the flow is read: maestro's spellings, the wire names, shorthands. enter/return, delete, tab, space, escape, and the four arrows on both; on an iPhone or iPad tab, escape and the arrows are hardware keys and need the simulator's hardware keyboard connected (`smix sim settings --device <udid> hardware-keyboard=on`), failing by name without it. `back` is the `back` verb below. lock / volumeUp / volumeDown are pressed on Android (`KEYCODE_POWER` and the volume keys); on iOS the step fails with `no_such_button` and the reason — no lock button in XCUIDevice, no volume buttons on the simulator. maestro's TV remote keys are refused by name; `Power` points to `lock`. A key written with `+` (`ctrl+s`, `ctrl+shift+z`) is a combination: Android presses it with the modifiers held; an iPhone or iPad simulator presses it as a hardware key when its hardware keyboard is connected and refuses it, naming the setting, when not |
| `back` | ✅ | ✅ | Navigation back — iOS nav-bar back / edge swipe, Android KEYCODE_BACK. `pressKey: back` and `smix press-key back` are this, not a keystroke. Closes a system share sheet under gesture navigation, where there is no back button to tap. Both platforms answer whether the screen changed, not whether the key was delivered, and both report which reading decided (`settledBy`); a back an app swallows is a failure |

## Lifecycle

On a physical device of either platform, the steps here that clear something
need `smix sim allow-destructive --device <device>` once; see
[05 — CLI](05-cli.md).

| verb | iOS | Android | notes |
|---|---|---|---|
| `launchApp` | ✅ | ✅ | `clearState`, `clearKeychain`, `arguments`, `permissions` |
| `stopApp` / `terminate` | ✅ | ✅ | Bare, the flow's app; with `<appId>` or `{ appId }`, that app. On a registered physical iPhone the runner ends the app its session was opened for and reads its state back: still running fails, not read passes with a warning; another app is refused by name, since devicectl cannot end an app by its bundle id |
| `killApp` / `terminate` | ✅ | ✅ | The same values and the same stop as `stopApp`, on a physical iPhone too |
| `clearState` / `reset` | ✅ | ⚠️ | Android clears via `pm clear`, which also reverts the app's runtime permissions — app data is app-private, so the host has no way to wipe one without the other. iOS clears the sandbox and privacy separately |
| `clearKeychain` / `resetKeychain` | ✅ | ❌ | Credentials live in each app's own KeyStore, out of the host's reach. Use `clearState` (a full `pm clear`), or have the app expose a sign-out path — `clearAppData` also errors on Android |
| `clearUserDefaults` | ✅ | ❌ | v1.0.27 — per-key NSUserDefaults deletion via `simctl spawn defaults delete`; Android SharedPreferences has no host-side per-key path (explicit error; use `clearState` for a full wipe — `clearAppData` is iOS-only) |

## Media

| verb | iOS | Android | notes |
|---|---|---|---|
| `takeScreenshot` | ✅ | ✅ | Long form with `annotate: [...]` (5 primitives) + auto-mkdir + PNG ext inference; `cropOn:` writes only that element (a baseline for `assertScreenshot` `cropOn`). Other keys, `label` / `optional` included, are refused by name |
| `startRecording` | ✅ | ⚠️ | Android records on the device with `screenrecord`, whose `--time-limit` help calls 180 s the maximum, not a default to raise. iOS has no such cap |
| `stopRecording` | ✅ | ✅ | Android interrupts `screenrecord` rather than killing it — the mp4's moov atom is written on interrupt, and without it the file will not play — then pulls the file |
| `addMedia` | ✅ | ✅ | Android pushes to `/sdcard/Pictures/` and fires a media-scan broadcast. Landing the bytes is not enough: a file MediaStore has not indexed is invisible to the app |

## Gesture

| verb | iOS | Android | notes |
|---|---|---|---|
| `scroll` | ✅ | ✅ | One screen down. Takes no value; a value is refused — a direction is `swipe: { direction }`, whose word is the finger's (`UP` scrolls down) |
| `scrollUntilVisible` | ✅ | ✅ | One host-side loop on both: swipe, look (tree, then each `ocrText`), stop when the element is wholly on screen and has stopped moving. `visibilityPercentage` / `centerElement` / `timeout` / `label` / `optional` read; `speed` / `waitToSettleTimeoutMs` refused by name |
| `swipe` (`direction:` or `start:`/`end:` or `from:`/`to:`) | ✅ | ✅ | Absolute + relative coord shapes. maestro's `duration` is refused by name: a swipe is a fixed gesture, the slow held move is `drag` |
| `pinch` (`over:` or `at:`, `from`/`to` or `fromSpan`/`toSpan`, optional `pan:`) | ✅ | ✅ | smix's own verb (maestro has none). Two fingers in one gesture about an element's centre or a point; the iOS runner synthesises two touch paths in one event record, the Android runner injects two-pointer motion events. A finger that would leave the screen is refused by name, never clipped |
| `drag` (`from:`, `to:`, optional `hold:` / `duration:` / `release:`) | ✅ | ✅ | smix's own verb (maestro has none). One touch: pressed at `from`, held, moved to `to`, rested, lifted — what a home screen or launcher needs before an item comes loose and before a drop target notices it. Each end is an element's centre or a point. Refused on an Apple TV, which has no touch screen |
| `hoverOn` / `hover` | ❌ | ✅ | smix's own verb. A mouse pointer comes to rest on the element's centre: mouse events, not a touch, so a desktop window's hover styles answer it (Chromebook, Android's desktop mode). The element is waited for up to 5 s. iOS refuses by name: XCUITest on iOS has no pointer |
| `hoverAway` | ❌ | ✅ | The pointer leaves the app, so nothing in it stays hovered. Not a move to an empty spot, which is still inside some row or container. iOS refuses by name |
| `rightClickOn` | ❌ | ✅ | smix's own verb. A secondary-button click on the element's centre, what opens a context menu. iOS refuses by name. The Android 14 desktop emulator image routes it to the view at the wrong height |
| `mouseWheel` (`on:`, `direction:`, `notches:`, `ctrl:`) | ❌ | ✅ | smix's own verb. The wheel turned over the element, with Ctrl held when asked. iOS refuses by name; the Android 14 desktop image routes it as it does a right click |
| `mouseDrag` (`from:` and `to:` or `by:`) | ❌ | ✅ | smix's own verb. The primary mouse button pressed on one element and released on another, or a distance away in dp. iOS refuses by name |
| `hideKeyboard` | ✅ | ✅ | |

## Device

| verb | iOS | Android | notes |
|---|---|---|---|
| `openLink` / `openUrl` | ✅ | ✅ | System URL handler |
| `sendPush` | ✅ | ⚠️ | smix's own verb (maestro has none). iOS: `simctl push` on a simulator; a physical device, iPhone or Android, refuses by name. An Android emulator has no local push service: smix sends the app the broadcast `dev.smix.PUSH` and a receiver in the app's debug build posts the notification — without one the step says so. See "Notifications" in the YAML reference |
| `setLocation` | ✅ | ✅ | Android sends `geo fix` on the emulator console. The fix persists and replays when an app starts listening, so setting it early is not a race. On a registered physical iPhone it needs Xcode 27, and the location stays until `xcrun devicectl device simulate location clear --device <UDID>` |
| `travel` | ✅ | ⚠️ | iOS hands the route to CoreSimulator. Android has no route primitive — the emulator console takes one position at a time — so smix walks it from the host, one `geo fix` a second. Both return immediately and travel in the background. A registered physical iPhone takes the route through `devicectl` (Xcode 27), with the same caveat as `setLocation` |
| `setPermissions` | ✅ | ✅ | `pm grant` / `pm revoke` per permission on Android; `simctl privacy` on iOS |
| `setOrientation` | ✅ | ⚠️ | An app that has locked its orientation stays where it is; neither platform reports that as a failure. An iPhone or iPad reads the device's orientation back for up to 3 s and fails naming the orientation it reported when that is not the one asked for; it is the device's orientation, not the app's layout. Android reads the display's rotation back before answering, so a rotation that does not arrive is a failure rather than a silent no-op. A foldable iOS simulator ignores the system call, so it is turned the way Device Hub turns it and read back; a facing its posture cannot reach is refused. A physical device is refused by name before anything is sent |
| `setWindowSize` | ❌ | ✅ | smix's own verb. An app's desktop window (Chromebook, Android's desktop mode) resized to a width and height in dp, caption bar included, then read back; another size read back fails naming it. A fullscreen app, a size below the system's smallest window or larger than the display are refused by name, and so is iOS |
| `setEnvironment` | ✅ | ✅ | smix's own. `appearance`, `textSize`, `locale`, `timeZone`, `network`, each device setting read back after it is set (the step's `readBack` says `verified` for each; a launch argument on iOS is `verified: false`) and put back when the run ends; a killed run's values are kept in the device's ledger for `smix cleanup`. iOS: appearance and text size on the simulator, language and time zone on the app's next launch, `network` refused. Android: all five, `network` on emulators only |
| `setPosture` | ✅ | ❌ | Foldable iOS simulators (iPhone Duo): `closed` / `halfOpen` / `open`, read back from which screen is lit. A one-screen device is refused, a physical iPhone or iPad is refused as one, and Android refuses by name: nothing drives an emulator's hinge yet |
| `rotateCrown` | ✅ | ❌ | Apple Watch and Apple Vision Pro simulators only: `rotateCrown: <turns>` or `{ rotations, velocity }`, through `XCUIDevice.rotateDigitalCrown`. A positive turn scrolls a list on; XCTest takes about 5 s for any turn. Every other device, and Android, refuses by name |

## smix-native extensions

These are verbs — write them in a flow.

| verb | iOS | Android | notes |
|---|---|---|---|
| `fixture` | ✅ | ✅ | JSON registry OR TS registry |
| `webview_eval` / `webviewEval` / `webViewEval` | ✅ | ✅ | RN WebView / native WebView bridge |
| `clearLocation` | ✅ | ⚠️ | The way back from `setLocation` / `travel`, which outlive the flow that ran them — maestro has no verb for it. iOS clears through `simctl location clear`, a registered iPhone through `devicectl device simulate location clear`. On Android it stops the route smix is walking and leaves the device where it stands: the emulator console has no inverse of `geo fix`, and an emulator has no real position to be given back |

### Coordinates and OCR are not verbs

Coordinate taps, coordinate swipes and OCR are capabilities, reached
through the verbs and selectors that already exist. They were listed
here as verbs once; a flow that wrote `tapById:` or `tapAtCoord:` got
`unsupported command`.

| capability | iOS | Android | how you write it |
|---|---|---|---|
| tap by id | ✅ | ✅ | `tapOn: { id: "btn" }` — the id path skips OCR and the a11y walk |
| tap at a coordinate | ✅ | ✅ | `tapOn: { point: "50%,80%" }` — normalized 0..1 |
| swipe between coordinates | ✅ | ✅ | `swipe: { from: …, to: … }`; on the CLI `smix swipe --from 50%,80% --to 50%,20%`, and `swipe_from` / `swipe_to` through MCP |
| find text by OCR | ✅ | ✅ | the `ocrText` selector, below — the `find_text_by_ocr` wire route has no verb of its own |

### Selector forms

Written inside a selector, not as a step.

| form | iOS | Android | notes |
|---|---|---|---|
| `ocrText` | ✅ | ✅ | Vision framework (iOS) / ML Kit (Android) |
| `anchored` (alias `anchorRelative`) | ✅ | ✅ | Selector-relative anchoring |

## Utility

| verb | iOS | Android | notes |
|---|---|---|---|
| `waitForAnimationToEnd` | ✅ | ✅ | Bare form compares frames until the screen holds still. A screen that never settles — a spinner, a caret — is not a failure; the wait just ends at its ceiling. `: N` / `{ timeout: N }` sets that ceiling. On a registered physical iPhone the frames are taken by the runner on the device, compared by the same rule; each look takes longer than on a simulator |
| `evalScript` | ❌ | ❌ | Errors unconditionally on both platforms ("a complete JS runtime is not supported") with an `assertTrue` pointer. No debug-bridge path exists |
| `runScript` | ❌ | ❌ | Sibling of `evalScript`; same unconditional error |
| `clearAppData` | ✅ | ❌ | iOS session-scoped in-place wipe (cooperative terminate → sandbox rm → relaunch). Android errors — use `clearState` |
| `resetAppData` | ✅ | ✅ | App-owned URL-scheme wipe via `openurl` / `am start VIEW`; `waitFor.logLinePattern` needs `--metro-log` on both |
| `assertCondition` | ✅ | ✅ | Host-side AI judge over a screenshot (local `claude` CLI); platform-independent |
| `extractWithAI` | ✅ | ✅ | Same host-side AI lane, writes into `output.*` |

## Names in the table that are not verbs

There are none. Eleven rows in `VERB_TABLE` once named things the parser
never dispatched, and every one is settled: ten were deleted — `ocrText` and
`anchorRelative` are selector fields, `tapAtCoord` is `tapOn: {point}`,
`tapById` is `tapOn: {id}`, `toggleAirplaneMode` was implemented nowhere —
and `back` now parses directly.

Deleting those rows is what made `doubleTap` and `longPress` start working:
a row whose maestro and smix names are identical shadows the alias when the
parser normalizes a verb, so the name never reached the lookup that would
have mapped it onto `doubleTapOn`. The row promising the verb was what
stopped it.

A test in the adapter reads the parser's dispatch out of the source and
compares it with the table in both directions, so neither can drift from the
other in silence.

## Not supported

- maestro arguments smix does not act on are **refused by name**, each with
  what to write instead, rather than accepted and ignored: the header's
  `name` / `tags` / `env` / `onFlowStart` / `onFlowComplete` / `jsEngine` /
  `ext`, the selector keys `childOf` / `containsChild` /
  `containsDescendants` / `traits` / `width` / `height` / `tolerance` /
  `css`, and `tapOn`'s `retryTapIfNoChange` / `waitToSettleTimeoutMs`. The
  full list, with every key each verb reads, is
  [02 — YAML reference](02-yaml-reference.md#every-key-a-flow-file-takes).
- `fillAtCoord` — a flow never aims typing by coordinates; it gives
  coordinates only as a `point:` target and `pinch: { at: }`
- One log-signal syntax across platforms — each platform's log tail is read
  on its own terms. Outside a flow, `smix sim log` reads the logcat of an Android
  emulator or a registered physical Android device, and refuses an iOS
  Simulator and a physical iPhone or iPad by name
