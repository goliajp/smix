use crate::*;

/// One parsed yaml step. See the maestro-compat command table in the
/// module docs above for the yaml shapes each variant corresponds to.
///
/// `#[non_exhaustive]`, so a new verb is not a major for matches outside
/// this crate; inside it they stay exhaustive, where "you forgot the new
/// verb" is worth having from the compiler.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum Step {
    /// Tap an element by selector. Maps to `App::tap`.
    TapOn(TapOnArgs),
    /// A `tapOn` or `pressKey` with an effect to wait for — smix's own
    /// keys `until`, `within`, `retries`. The action is done, then `until`
    /// is waited for `within` ms; while it has not shown and the target is
    /// still where it was, the action is done again, at most `retries`
    /// more times. A failure says the action landed and the screen did not
    /// change.
    UntilEffect(UntilEffectArgs),
    /// Tap at a normalized coordinate point (escape hatch for yaml
    /// `tapOn: { point: "X%,Y%" }`). Maps to `App::tap_at_coord(nx,
    /// ny)`: `nx`/`ny` ∈ \[0.0, 1.0\].
    TapAtPoint(TapAtPointArgs),
    /// Eval JS against the fixture-side WKWebView bridge. yaml shape:
    ///   `- webview_eval: "<js expression>"`  (short form)
    ///   `- webview_eval: { js: "...", assert_eq: <expected JSON value> }` (full form)
    /// Adapter dispatches to `App::webview_eval(js)`; on `assert_eq`
    /// presence, compares result and raises NotMatching on mismatch.
    WebViewEval(WebViewEvalArgs),
    /// Wait for the screen to stop moving.
    ///
    /// Returns as soon as two sampled frames are still, so a flow pays
    /// only for the animation that actually ran. The number is a
    /// ceiling:
    /// - `- waitForAnimationToEnd` — up to 400 ms (maestro's default)
    /// - `- waitForAnimationToEnd: 500` — up to 500 ms
    /// - `- waitForAnimationToEnd: { timeout: 5000 }` — maestro's form
    ///
    /// Reaching the ceiling is not a failure: the step warns and moves
    /// on, because a screen that never settles is usually a spinner the
    /// flow does not care about.
    ///
    /// Not XCTest's idle wait, which the runner turns off; stillness is
    /// measured by comparing screenshots.
    WaitForAnimationToEnd(WaitForAnimationToEndArgs),
    /// Extended wait until a selector matches the expected visibility.
    /// `expect_visible=true` waits for visible (maestro yaml `visible:` arm);
    /// `expect_visible=false` waits for not visible (maestro yaml
    /// `notVisible:` arm). Which arm applies is decided at parse time,
    /// so the runtime has no branch.
    ExtendedWaitUntil(ExtendedWaitUntilArgs),
    /// Assert a selector is currently visible on screen. Maps to a
    /// non-waiting `App::find` + raise on miss.
    AssertVisible(AssertVisibleArgs),
    /// A check written with `optional: true` (`assertVisible`,
    /// `assertNotVisible`, `extendedWaitUntil`, `expect`): a failure on
    /// what it checked is a skip, as on a block.
    Optional(Box<Step>),
    /// Type literal text into the focused field. Maps to `App::fill` (chunked).
    InputText(String),
    /// Type into a specific field: yaml `inputText: { id, text }`.
    /// Maps to `App::fill(selector, text, look_for)` with the usual 5 s
    /// bound — targeted where [`Step::InputText`] types into whatever holds focus.
    InputTextInto(InputTextIntoArgs),
    /// Put text in a field without the keyboard: yaml
    /// `inputText: { text, method: setText }`, with a target beside them
    /// or none for the focused field. Maps to `App::set_text`. An input
    /// method that composes typed keys into another script cannot change
    /// text entered this way; iOS refuses it.
    SetText(SetTextArgs),
    /// Type (or set) a secret read from an environment variable when the
    /// step runs: yaml `inputText: { secret: E2E_PASSWORD }`, with a
    /// target beside it or none for the focused field. The value never
    /// enters the flow, a report or a failure; failures show it as `***`.
    InputSecret(InputSecretArgs),
    /// Press a hardware / IME key. Maps to `App::press_key`. The name is
    /// read when the flow is, through [`smix_sdk::KeyName::from_name`].
    PressKey(smix_sdk::KeyName),
    /// A key pressed with modifiers held — `pressKey: ctrl+s`, smix's own
    /// spelling. Android only; iOS refuses by name.
    PressKeyCombo(smix_input::KeyCombo),
    /// Navigation back (maestro `back`): iOS navbar-back / edge swipe,
    /// Android KEYCODE_BACK. Not a keyboard key. `optional` turns a back
    /// the screen never answered into a skip, as it does on a block.
    Back(BlockOptions),
    /// Recursively run a referenced yaml. The parser keeps the raw
    /// (potentially relative) path string here; [`parse_flow_file`]
    /// resolves it against the invoking yaml's directory and expands
    /// unconditional invocations inline. Conditional invocations stay
    /// as [`Step::RunFlowConditional`] (runtime evaluation belongs to
    /// the adapter `Adapter::run`, not the parser).
    RunFlow(String),
    /// `runFlow: { file, when?, env?, as?, label?, optional? }`. Parser
    /// stores the path verbatim; `Adapter::run` evaluates `when` before
    /// invoking the inner flow and captures the outputs alias.
    RunFlowConditional(RunFlowConditionalArgs),
    /// maestro `runFlow: { when?, commands: [...] }` inline form. The
    /// body is a literal list of steps held in-place; no child yaml file
    /// is referenced. `file` and `commands` are mutually exclusive at
    /// parse time.
    RunFlowInline(RunFlowInlineArgs),
    /// Scroll the screen until a selector becomes visible.
    /// Maps to a `swipe` loop + `find` polling.
    ScrollUntilVisible(ScrollUntilVisibleArgs),
    /// Erase N characters from the focused field. Maps to `App::press_key` × N delete.
    EraseText(u32),
    /// Swipe between two points. Maps to `App::swipe`.
    Swipe(SwipeArgs),
    /// Swipe inside one element's box, by proportion of that box.
    ///
    /// The opposite of the coordinate escape hatch rather than more of
    /// it. `swipe --from/--to` takes a share of the *screen*, which is
    /// what a caller reaches for when there is nothing nameable to
    /// swipe between; a consumer with a nameable timeline still had to
    /// measure it, getting 45.3–50.5% of screen height on Android and
    /// 47.7–53.2% on iOS, taking 49% as the overlap and knowing it would
    /// have to be measured again on a device of a different shape.
    ///
    /// `over:` names the element and the numbers are shares of *its*
    /// box, so the flow stops depending on the geometry. §9 #3 forbids
    /// xpath and coordinates on the selector surface; this puts a
    /// selector where the coordinates used to be.
    SwipeOver(SwipeOverArgs),
    /// Two fingers moved apart or together about a point — smix's own
    /// verb; maestro has no pinch. The point is an element's centre or a
    /// share of the screen, the distances are zoom factors or shares of
    /// the screen's shorter side, and `pan` drags both fingers before
    /// they lift.
    Pinch(PinchArgs),
    /// A mouse pointer comes to rest on the element's centre — smix's own
    /// verb. Mouse events, not a touch: a desktop window's hover styles
    /// answer it. Android only; iOS refuses by name.
    HoverOn(HoverOnArgs),
    /// The mouse pointer leaves the app, so nothing in it stays hovered.
    HoverAway,
    /// A secondary-button (right) click on the element's centre — smix's
    /// own verb, what opens a context menu. Android only.
    RightClickOn(RightClickOnArgs),
    /// The mouse wheel turned over the element's centre — smix's own verb.
    /// Android only.
    MouseWheel(MouseWheelArgs),
    /// The primary mouse button pressed on an element, moved, released —
    /// smix's own verb. Android only.
    MouseDrag(MouseDragArgs),
    /// The app's desktop window resized, then read back — smix's own
    /// verb. Android only; iOS refuses by name.
    SetWindowSize(SetWindowSizeArgs),
    /// One finger pressed at `from`, held, moved to `to`, rested, lifted —
    /// smix's own verb. Each end is an element's centre or a point
    /// (`Selector::Point`).
    Drag(DragArgs),
    /// Launch / relaunch the app under test. Supports the full maestro
    /// yaml sub-parameter set: appId / clearState / clearKeychain /
    /// permissions / arguments / stopApp.
    /// `stopApp=true` (default) → terminate + (optional wipe) + launch_with_args;
    /// `stopApp=false` → foreground (resume already-running app).
    LaunchApp(LaunchAppArgs),
    /// Clear the current session's app data IN PLACE without
    /// launching. Maps to [`smix_sdk::App::clear_app_data`] (the
    /// `_with_launch_options` variant when the yaml supplies args or
    /// env). Pairs with an optional trailing `launchApp: {}` when the
    /// caller wants a fresh instance.
    ///
    /// `launchApp: { clearState: true }` expands to this plus a launch, with
    /// a deprecation warning.
    ///
    /// Accepts optional `launchArgs` / `launchEnv` to steer
    /// scaffolding shown at cold launch: the Expo dev-launcher server
    /// picker on SDK 57 stopped auto-navigating on a URL scheme, so
    /// launch args are how the metro target reaches it. Bare
    /// `- clearAppData` remains valid and equivalent to empty vec +
    /// empty map.
    ClearAppData(ClearAppDataArgs),
    /// URL-scheme-driven app-owned reset.
    /// Distinct from [`Step::ClearAppData`] (which wipes the whole
    /// container including dev-fixture state). resetAppData fires the
    /// supplied URL via `simctl openurl`, then optionally tails the
    /// external metro log for a completion pattern before returning.
    ///
    /// The app handles the URL and logs its own completion line; what
    /// "reset" means is the app's. `resetAppData: <url>`, or a mapping
    /// with `via: url-scheme`, `url` and `waitFor: { logLinePattern,
    /// timeoutMs }`.
    ResetAppData(ResetAppDataArgs),
    /// Delete keys from the target app's persisted
    /// user-defaults store (iOS NSUserDefaults via `simctl spawn
    /// defaults delete`; Android unsupported). yaml shape:
    /// `clearUserDefaults: { keys: [k1, k2], bundleId?: <id> }`.
    /// `bundleId` absent ⇒ the flow's resolved app id. Contract is
    /// "ensure keys absent" — already-absent keys succeed. Terminate
    /// the app first (running processes cache defaults in-memory).
    ///
    /// Motivating case: neutralizing expo-dev-launcher's persisted
    /// deep-link replay between terminate and relaunch.
    ClearUserDefaults(ClearUserDefaultsArgs),
    /// Open a URL / deep link in the OS handler. Maps to
    /// `simctl openurl`.
    OpenLink(String),
    /// Deliver a notification to the app under test. See [`send_push`].
    SendPush(send_push::PushPayload),
    /// Terminate the foreground app. Maps to `simctl terminate`.
    StopApp,
    /// Viewport scroll one swipe (default direction = down).
    /// maestro `scroll:` (bare, no args). Maps to `App::scroll_screen`.
    Scroll,
    /// Dismiss the on-screen keyboard. maestro `hideKeyboard`.
    /// Maps to `App::hide_keyboard`.
    HideKeyboard,
    /// Assert selector is NOT visible. maestro `assertNotVisible`.
    /// Maps to `App::wait_for_not_visible` with the 5 s bound.
    AssertNotVisible(AssertNotVisibleArgs),
    /// Terminate an explicitly-specified app by bundle id.
    /// maestro `killApp: "com.x"` (independent from launchApp). Maps to
    /// `App::terminate`.
    KillApp(KillAppArgs),
    /// Wipe an app's MMKV / NSUserDefaults / file storage
    /// independent of launchApp. maestro `clearState: { appId }`.
    /// Maps to `App::launch_fresh(_, clear_state: true, clear_keychain: false, _)`.
    ClearState(ClearStateArgs),
    /// Wipe the Keychain entries for the last launched app
    /// (or top-of-flow appId). maestro `clearKeychain` (bare, no args).
    /// Maps to `App::launch_fresh(_, false, true, _)` with last_bundle.
    ClearKeychain,
    /// Capture a screenshot with optional
    /// annotations. maestro `takeScreenshot: "name"` (string) or bare
    /// `- takeScreenshot` (None). smix-native long form:
    /// ```yaml
    /// - takeScreenshot:
    ///     name: hub-form
    ///     annotate:
    ///       - circle: { at: { id: submit }, color: red, radius: 40 }
    ///       - text: { at: { x: 20, y: 20 }, content: "step 1", color: green, size: 20 }
    ///       - arrow: { from: { x: 100, y: 100 }, to: { x: 200, y: 200 }, color: blue }
    /// ```
    TakeScreenshot(TakeScreenshotArgs),
    /// Write a literal to the device pasteboard. maestro yaml
    /// `setClipboard: "literal"`.
    SetClipboard(String),
    /// Paste into focused field. `text: Some(literal)` =
    /// `pasteText: "literal"` (writes clipboard then fills);
    /// `text: None` = bare `- pasteText` (reads current clipboard then fills).
    PasteText(PasteTextArgs),
    /// Copy element text content into the device pasteboard.
    /// maestro yaml `copyTextFrom: <selector>`. Field priority value→text→label.
    CopyTextFrom(CopyTextFromArgs),
    /// Double-tap on element. maestro `doubleTapOn: <selector>`.
    /// XCUIElement.doubleTap() public API path.
    DoubleTapOn(DoubleTapOnArgs),
    /// Tap one element several times, spaced on the event timeline.
    ///
    /// `repeat` around `tapOn` sends a request per tap; at ~400 ms per
    /// synthesise that cannot drive a gesture gated on a short
    /// inter-tap window, and the spacing is whatever the round trip
    /// cost rather than a number the flow states.
    RepeatTap(RepeatTapArgs),
    /// Long-press on element with optional duration (ms,
    /// default 500). maestro `longPressOn: <selector>` (scalar) or
    /// `longPressOn: { ..., duration: N }`. XCUIElement.press(forDuration:).
    LongPressOn(LongPressOnArgs),
    /// Assert a yaml expression evaluates truthy. maestro
    /// `assertTrue: ${expression}`. The expression source is held raw
    /// (either `${...}`-wrapped or a bare literal); the runtime
    /// applies expand_template and the expression engine together.
    /// Unsupported patterns raise an explicit `DriverError` rather
    /// than silently passing.
    AssertTrue(AssertTrueArgs),
    /// Looped subflow. maestro yaml `repeat: { ... }`.
    ///
    /// A count, a condition, or both — and with both, the loop runs
    /// while the condition holds AND the count is not spent, which is
    /// what maestro's `while (checkCondition() && counter < maxRuns)`
    /// does. They were mutually exclusive here until 10.2, so "up to
    /// five times, while the spinner is up" could not be written.
    ///
    /// Neither is refused at parse time: a loop that says nothing about
    /// when to stop has not been written yet.
    Repeat(RepeatArgs),
    /// Retry body on failure up to `max_retries` extra attempts.
    /// Initial + max_retries = max attempts total. Last attempt's
    /// `RunError` propagates if all attempts fail.
    Retry(RetryArgs),
    /// maestro `runScript: <source>` (inline literal or file path
    /// verbatim). The parser accepts it so yaml files stay portable
    /// with maestro, but there is no JS runtime behind it: the adapter
    /// runtime raises an explicit `DriverError` rather than silently
    /// treating the script as a no-op.
    RunScript(RunScriptArgs),
    /// maestro `evalScript: <expr>`. Same graceful unsupported
    /// semantics as [`Step::RunScript`].
    EvalScript(EvalScriptArgs),
    /// maestro `setLocation: { latitude, longitude }`.
    /// Walks `App::set_location` → simctl location set.
    SetLocation(SetLocationArgs),
    /// `clearLocation` — stop simulating a location. A smix verb, not a
    /// maestro one: maestro can set a location and cannot put it back.
    ClearLocation,
    /// maestro `travel: { points: [...], speed_mps?: <m/s> }`.
    /// Fire-and-return — downstream Step does not block on playback.
    Travel(TravelArgs),
    /// maestro `setPermissions: { camera: allow, ... }` (top-level
    /// command, distinct from the `launchApp.permissions`
    /// sub-parameter). `app_id` is None at parse time — runtime resolves from
    /// `last_bundle`; empty `last_bundle` → explicit DriverError.
    SetPermissions(SetPermissionsArgs),
    /// maestro `addMedia: <path>` (scalar) or `addMedia: [paths]`
    /// (array). Adapter flattens both into `Vec<String>`.
    AddMedia(AddMediaArgs),
    /// maestro `setOrientation: <variant>`. Walks
    /// `App::set_orientation` → driver `/set-orientation` route →
    /// swift `XCUIDevice.shared.orientation`.
    SetOrientation(SetOrientationArgs),
    /// `setPosture: closed | halfOpen | open` — smix's own step, not
    /// maestro's: fold or unfold a foldable iOS simulator and wait until
    /// the panel the posture lights is lit.
    ///
    /// Since smix 20.1.0.
    SetPosture(SetPostureArgs),
    /// `rotateCrown: <turns>` or `{ rotations, velocity }` — smix's own
    /// step: turn the Digital Crown of an Apple Watch or Apple Vision Pro.
    /// One is a full turn; a positive turn scrolls a list on.
    RotateCrown(RotateCrownArgs),
    /// `setEnvironment: { appearance?, textSize?, locale?, timeZone?,
    /// network? }` — smix's own; put back when the run ends.
    SetEnvironment(SetEnvironmentArgs),
    /// `assertVideoPlaying` / `assertVideoFrozen: { <selector>, within? }` —
    /// smix's own: whether the picture in the element changes within
    /// `within_ms` (`playing`), or stays the same for all of it.
    AssertVideo(AssertVideoArgs),
    /// maestro `startRecording: <output-path>`. Spawns
    /// `xcrun simctl io recordVideo` as a long-running child via SDK::App.
    /// Pair with `stopRecording` for clean SIGINT-and-wait shutdown.
    StartRecording(StartRecordingArgs),
    /// maestro `stopRecording` (bare). SIGINT-and-wait the
    /// child started by previous `startRecording`. No prior start →
    /// DriverError.
    StopRecording,
    /// Visual regression assertion against a baseline PNG. maestro
    /// `assertScreenshot: "path/to/baseline.png"` (scalar) OR mapping
    /// form `{ path, threshold?, mask? }`. Baseline path is resolved relative
    /// to the invoking yaml's base_dir; first run auto-records (writes the
    /// captured screenshot to baseline_path + warns the adapter RunReport),
    /// subsequent runs compute a 64-bit dhash on both and assert hamming
    /// distance ≤ `max_hamming` (None = 5 default). Set env
    /// `SMIX_ASSERT_SCREENSHOT_NO_AUTORECORD=1` to force strict mode.
    ///
    /// The mapping form reads `path`, `threshold` (the dhash hamming cap)
    /// and `mask` (regions both frames read as one flat value before
    /// hashing, so what changes inside them cannot count). maestro's
    /// `cropOn` / `thresholdPercentage` / `label` / `optional` are
    /// refused by name at parse time.
    AssertScreenshot(AssertScreenshotArgs),
    /// `rememberBounds: { <selector>, as: name }` — keep where an element
    /// is, under a name, for `assertBoundsUnchanged` to compare against.
    ///
    /// A smix verb; maestro has none. The rectangle is kept as a value to
    /// compare, never as something a flow can aim at — the flow surface
    /// addresses elements by selector, never by coordinates.
    RememberBounds(RememberBoundsArgs),
    /// `assertBoundsUnchanged: { <selector>, was: name, within: dp }` —
    /// the element's rectangle now matches the one remembered under
    /// `was`, every edge within `within` device-independent pixels.
    ///
    /// A smix verb; maestro has none. Asserting "visible" in each state
    /// passes whether or not the layout jumped between them.
    AssertBoundsUnchanged(AssertBoundsUnchangedArgs),
    /// `neverVisible: { <selector>, during: [<steps>] }` — the element is
    /// not on screen at any moment while the inner steps run.
    ///
    /// A smix verb; maestro has none. `assertNotVisible` answers about one
    /// instant, and a loading state that flashed for 200 ms between two
    /// steps is gone by the time any instant after them is asked about.
    /// The inner steps run as they would anywhere else; beside them a
    /// watch asks the same question `assertNotVisible` asks, as fast as
    /// the device answers, and says how often it managed to.
    NeverVisible(NeverVisibleArgs),
    /// `stays: { <condition>, for: <duration> | during: [<steps>] }` — a
    /// condition on one element holds at every reading of the screen for
    /// a length of time, or while the inner steps run. A smix verb. The
    /// first reading that breaks it fails the step, saying when and what
    /// it read; the inner steps still run to their end.
    Stays(StaysArgs),
    /// `extendedWaitUntil: { shown: { <selector>, atLeast | below }, timeout }`
    /// — wait until that much of the element is on screen.
    ExtendedWaitUntilShown(ExtendedWaitUntilShownArgs),
    /// Ask the AI judge whether a plain-language condition holds on the
    /// current screen.
    ///
    /// Unlike every other assert, this one is a judgement rather than a
    /// measurement: the verdict comes from a local `claude` CLI reading a
    /// screenshot, and the same screen may not produce the same answer
    /// twice. Opt-in, and the runtime marks the result as non-deterministic.
    AssertCondition(AssertConditionArgs),
    /// Have the AI judge read structured fields off the screen into the
    /// output store, for later `assertTrue` expressions.
    ///
    /// Non-deterministic, on the same terms as [`Step::AssertCondition`].
    ExtractWithAI(ExtractWithAIArgs),
    /// Await a single log signal matching `regex` (optionally
    /// constrained by `level`) within `timeout_ms`, over the specified
    /// `window`.
    ///
    /// yaml surface:
    /// ```yaml
    /// - expect:
    ///     signal:
    ///       regex: "env=qa-mode"
    ///       timeoutMs: 8000
    ///       window:
    ///         sinceStep: 2              # optional; default = SinceRun
    /// ```
    ExpectSignal(ExpectSignalArgs),
    /// Ordered / unordered multi-signal await. See
    /// [`Step::ExpectSignal`] for surface details.
    ///
    /// ```yaml
    /// - expect:
    ///     signals:
    ///       - regex: "launchOverrideConsumed"
    ///       - regex: "autoLoginValidated"
    ///     order: strict            # or "any" (default)
    ///     timeoutMs: 30000
    /// ```
    ExpectSignals(ExpectSignalsArgs),
    /// Post-run log-hygiene assertion. Verifies that
    /// no log entries outside the configured allowlist have been
    /// emitted at level >= warn during the flow. Populated by the CLI
    /// flag `--expect-log-clean` or the yaml verb `expectLogClean: true`.
    ExpectLogClean,
    /// Look up `id` in the fixture registry to find
    /// `{testID, signal, timeoutMs}`, open the QA overlay, tap the
    /// chip, and await the declared signal.
    ///
    /// yaml surface (short + long forms):
    /// ```yaml
    /// - fixture: prime-search-history
    /// - fixture:
    ///     id: prime-search-history
    ///     timeoutMs: 12000        # optional override
    /// ```
    Fixture(FixtureArgs),
}
