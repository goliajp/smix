import FlyingFox
import Foundation

extension SmixRunnerServer {
  public enum TapOutcome: Sendable {
    // `frame` / `appFrame` are populated by the UITest handler so
    // the SDK can host-HID-inject at coord when `mode == .resolve`. Both
    // stay optional so plain `resolveAndTap` outcomes keep serializing
    // without them.
    case matched(
      label: String,
      stages: TapRoute.TapStages? = nil,
      frame: CGRect? = nil,
      appFrame: CGRect? = nil
    )
    case notFound
    /// The touch was handed over and did not end well: it may have gone in,
    /// so it is not answered as an element that is not there, which would be
    /// touched again.
    case touchFailed
    /// XCUITest raised, or the touch could not be made, before any was sent:
    /// it says nothing of the element, and the host may ask again.
    case lookFailed
  }
  // `scope` carries the `?include=` query value (nil when absent),
  // identical to SnapshotHandler. nil ⇒ the default element-resolution
  // source (the SDK runner-client posts /tap WITHOUT a query).
  // "all-windows" ⇒ the UITest target resolves the candidate element from the SAME
  // see-through capture (`buildAllWindowsSnapshot`'s per-window +
  // flat-descendants set) that `/tree?include=all-windows` already uses,
  // so an element the SDK can SEE through a native modal is also tappable.
  public typealias TapHandler = @Sendable (
    TapRoute.TapRequest, _ scope: String?
  ) async -> TapOutcome

  // Runner-side XCUIElement.typeText path. The smix
  // SDK side delegates to these routes for fill / clear / pressKey because
  // host-HID keyboard injection requires per-key code mapping + modifier
  // handling that is materially larger work than digitizer; runner
  // typeText is the practical path. Each handler returns KeyboardOutcome
  // (success carries per-stage timing; notFound when element resolution
  // fails or — for pressKey — the key string is unsupported).
  //
  // Handlers carry sub-stage timing so the SDK side can record
  // hot-spot data alongside TapStages (focus_ms = resolve + focus tap;
  // daemon_send_ms = `_XCT_sendString:` round-trip).
  public enum KeyboardOutcome: Sendable {
    case success(focusMs: UInt32, daemonSendMs: UInt32)
    case notFound
    /// A fill that names no field, and nothing to type into: what the
    /// looks saw, for the not-found answer to carry.
    case nothingFocused(saw: String)
    /// A fill or a clear whose named field matched and could not be read:
    /// refused before any key, with what the runner saw.
    case fieldNotRead(saw: String)
    /// A fill or a clear that read the field: what it found, and the timing.
    case answered(FillSequence.Answer, focusMs: UInt32, daemonSendMs: UInt32)
  }

  // `scope` mirrors TapHandler: nil ⇒ the default focus-tap element
  // source; "all-windows" ⇒ the see-through capture (so a typable field
  // masked by a native modal is still focus-tappable). Same `?include=`
  // query mechanism as /tree.
  public typealias FillHandler = @Sendable (
    _ request: KeyboardRoute.FillRequest, _ scope: String?, _ dispatch: InputDispatchMode
  ) async -> KeyboardOutcome

  /// How `/fill` puts text into the app.
  ///
  /// It exists for RN apps whose hidden `<TextInput>` defeats a11y-focus
  /// lookup. Neither mode changes which field is looked for: a named field
  /// is looked for and a miss types nothing.
  public enum InputDispatchMode: String, Sendable, CaseIterable {
    /// Ask the tree for evidence that something holds focus before
    /// typing into it, and with a target wait for the focus in it. The default.
    case a11y
    /// Type into the focus without asking the tree for evidence of it;
    /// with a target, look once and send the keys even when the focus is
    /// not in it, unread. For fields the a11y tree cannot see.
    case keyEvents = "key-events"

    /// Parse the header; nil for a value this runner does not know. No
    /// header is `a11y`. An unknown value is refused rather than read as
    /// one of these: a caller who misspelt `key-events` used to get the
    /// default with no word said.
    public static func parse(_ raw: String?) -> InputDispatchMode? {
      guard let raw, !raw.isEmpty else { return .a11y }
      return InputDispatchMode(rawValue: raw)
    }

    /// The refusal of a value `parse` does not know, naming the ones it does.
    public static func unknown(_ raw: String) -> String {
      let known = allCases.map { "`\($0.rawValue)`" }.joined(separator: ", ")
      return "Input-Dispatch-Mode `\(raw)` is not a mode this runner has; "
        + "send one of \(known), or no header for `a11y`"
    }
  }
  public typealias ClearHandler =
    @Sendable (_ request: KeyboardRoute.ClearRequest, _ scope: String?) async -> KeyboardOutcome
  public typealias PressKeyHandler = @Sendable (
    _ key: String
  ) async -> KeyboardOutcome

  // /find handler. Returns boolean: true = element exists in
  // current XCUIElement query, false = not found. No `.notFound` case
  // because /find is a query, not an action — false IS a valid result.
  //
  // `scope` mirrors TapHandler: nil ⇒ the default `app.descendants(.any)`
  // query (the SDK runner-client posts /find WITHOUT a query);
  // "all-windows" ⇒ the see-through element set so `expect.toBeVisible()`
  // of content behind a native modal returns the truthful answer instead
  // of a masked false.
  //
  // `requireOnScreen`: when true, the handler additionally requires the
  // LIVE element frame to intersect the app frame. Snapshot frames drift
  // on iOS 26.5 + RN Fabric for below-the-fold elements — they report
  // in-viewport coords — so the live query is needed to re-resolve
  // current layout. Exists-only callers pass false.
  /// What `/find` answered, and — when it answered no — what it saw.
  ///
  /// The handler returned a bare `Bool`, so a refusal could not carry
  /// its own explanation and the one case that needed one (a request
  /// naming a bundle other than the runner's, where `/tree` returns
  /// that app's nodes and this returns nothing) had nowhere to put it.
  public struct FindOutcome: Sendable {
    public let found: Bool
    /// Only ever filled on the `false` path: it costs a second query,
    /// and there is nothing to explain about a match.
    public let diagnostics: FindRoute.Diagnostics?
    public init(found: Bool, diagnostics: FindRoute.Diagnostics? = nil) {
      self.found = found
      self.diagnostics = diagnostics
    }
  }

  public typealias FindHandler = @Sendable (
    _ selectorText: String, _ scope: String?, _ requireOnScreen: Bool
  ) async -> FindOutcome

  /// XCUI snapshot is constructed inside the UITest target closure
  /// (XCUIApplication.snapshot() is a throwing, blocking API) and returned
  /// as a POCO so SmixRunnerCore stays free of XCTest/XCUI imports.
  /// nil indicates the snapshot is unavailable (app not launched / crashed) —
  /// the server responds with 500 + snapshot_unavailable in that case.
  public typealias SnapshotResult = (root: TreeRoute.A11ySnapshotData, appFrame: CGRect)
  // `scope` carries the `?include=` query value (absent ⇒ nil). nil ⇒ a
  // single `app.snapshot()` root. "all-windows" ⇒ per-window snapshots
  // plus a flat-descendants fallback, merged into a synthetic root, so
  // /tree can see through any opaque native modal overlay and reach the
  // AX-reachable content beneath it. The handler owns interpretation of
  // `scope`; the server forwards the raw signal verbatim.
  public typealias SnapshotHandler = @Sendable (_ scope: String?) async -> SnapshotResult?

  // System popup sense handler. Popup sense is a core flat capability
  // (peer of /tree / /find / /tap), not something buried in a driver.
  // `scope` carries the `?include=` query value with
  // the same semantics as SnapshotHandler. The handler enumerates
  // SpringBoard alerts / sheets / dialogs and returns POCOs the server
  // serializes via `SystemPopupsRoute.success(popups:)`.
  public typealias SystemPopupsHandler = @Sendable (_ scope: String?) async -> [SystemPopupsRoute.Popup]

  // POST /foreground handler. App-level act capability (no
  // selector / no scope / no loop) — instantiates XCUIApplication
  // (bundleIdentifier:) and calls .activate(). XCUIApplication.activate
  // is documented idempotent: repeated call on frontmost app is no-op.
  // No `?include=` query (foreground is app-level not element-level).
  // Returns `ok:true` on "activate request dispatched" (XCUITest didn't
  // throw mid-call), `ok:false` when the smixGuarded trampoline caught
  // an NSException (vanished bundle / sim mid-crash / etc.).
  public typealias ForegroundHandler = @Sendable (_ bundleId: String) async -> Bool

  /// Result of the `POST /soft-cycle` app rebind. `rebound` is whether
  /// the runner-bound app was re-driven; `mode` names how ("relaunch" =
  /// terminate+launch fresh app, matching what the hard cycle's `up()`
  /// gives). The server bounce that follows is the runner's concern, not
  /// the handler's.
  public struct SoftCycleOutcome: Sendable {
    public let rebound: Bool
    public let mode: String
    public init(rebound: Bool, mode: String) {
      self.rebound = rebound
      self.mode = mode
    }
  }

  // POST /soft-cycle handler — the app-rebind half of the in-process
  // cycle. Runs while the server is still up (before the FlyingFox
  // bounce), so it drives XCUITest through the surviving host exactly
  // like every other route. Returns how the app was rebound.
  public typealias SoftCycleHandler = @Sendable () async -> SoftCycleOutcome

  // POST /back handler. App-level navigation pop capability —
  // queries `XCUIApplication.navigationBars.buttons.firstMatch` and calls
  // `.tap()`. The standard XCUITest path is i18n-safe (firstMatch is
  // positional, not label-based). No selector / no scope / no bundleId
  // (back operates on the runner-bound app — caller chose the bound app
  // at runForever() time). Returns `ok:true` when the tap dispatched,
  // `ok:false` when there's no navbar back button on the current screen
  // (top-level / root screens) or smixGuarded caught an NSException.
  /// `ok`, plus which branch decided — see `BackRoute.SettledBy`.
  public struct BackOutcome: Sendable {
    public let ok: Bool
    public let settledBy: BackRoute.SettledBy?
    /// The readings behind the verdict. See `BackRoute.success`.
    public let saw: String?
    public init(
      ok: Bool,
      settledBy: BackRoute.SettledBy? = nil,
      saw: String? = nil
    ) {
      self.ok = ok
      self.settledBy = settledBy
      self.saw = saw
    }
  }
  public typealias BackHandler = @Sendable () async -> BackOutcome

  /// Single-swipe gesture handler. Caller (driver host-side loop)
  /// passes direction; handler triggers XCUITest swipe gesture (`app.swipeUp()`
  /// for content direction "down", symmetric for "up") with no probe / no
  /// selector. Returns true on swipe completed, false on swizzler / XCUITest
  /// internal NSException (vanished-element / app terminated mid-gesture).
  public typealias SwipeOnceHandler = @Sendable (_ direction: String, _ scope: String?) async -> Bool

  /// GET /coordinate-space handler. Reports the two spaces and the
  /// orientation stamped on synthesised events, having moved nothing.
  /// Returns the app frame, the snapshot root frame, the interface
  /// orientation, the orientation the event record is built with, and
  /// where a given normalised offset resolves to.
  public typealias CoordinateSpaceHandler = @Sendable (_ nx: Double, _ ny: Double) async -> (
    appFrame: CGRect, snapshotRootFrame: CGRect,
    deviceOrientation: String, eventRecordOrientation: String,
    stampStrategy: String,
    resolvedPoint: CGPoint
  )

  /// POST /tap-at-norm-coord handler. Coord-based tap via
  /// `app.coordinate(withNormalizedOffset: CGVector(dx:nx, dy:ny)).tap()`.
  /// The Apple native UI event chain fires RN Pressable React events,
  /// whereas host-HID-synthesized touches do not fire inside an RN modal.
  /// It also sidesteps Apple's element-query ordering ambiguity: the host
  /// supplies concrete coords and the runner never re-queries. Returns
  /// true on tap dispatched, false on smixGuarded NSException.
  /// Returns whether the touch was synthesised, and every named
  /// element containing the point afterwards, innermost first.
  ///
  /// The chain is the answer to "what did the tap land on", which this
  /// route could not previously give: it reported that a touch was
  /// synthesised and callers read that as the element being tapped.
  ///
  /// `press` is when a single touch was held, for a long press; nil for
  /// a burst or when it could not be timed.
  public typealias TapAtCoordHandler =
    @Sendable (
      _ nx: Double, _ ny: Double, _ times: Int, _ intervalMs: Int, _ holdMs: Int,
      _ doubleTap: Bool, _ aimedAt: TapAtCoordRoute.AimTarget?
    ) async -> (
      ok: Bool, chain: [HitChainEntry], press: TapAtCoordRoute.PressTimings?,
      refused: TapAtCoordRoute.Refusal?
    )

  /// POST /tap-by-id handler. Resolves an element by accessibility
  /// identifier and invokes `XCUIElement.tap()` (the XCTest gesture-recognizer
  /// chain). Lets the SDK opt into the path that drives SwiftUI .sheet /
  /// .alert / .confirmationDialog / .fullScreenCover binding actions —
  /// the default host-HID-at-coord tap lands on the frame but doesn't fire
  /// SwiftUI's onTap closure for modal dismiss buttons.
  /// New looks for it go on being made for `lookBoundMs`; nil is the
  /// handler's own waits. The answer's `ok` is true when the element was
  /// found and tapped, false when not found (no element matching the
  /// identifier) or when a smixGuarded NSException surfaces.
  public typealias TapByIdHandler =
    @Sendable (_ identifier: String, _ lookBoundMs: Int?) async -> TapByIdRoute.Answer
  public typealias HittableHandler = @Sendable (_ identifier: String) async -> HittableRoute.Answer

  /// POST /find-text-by-ocr handler. Apple Vision OCR (VNRecognize
  /// TextRequest) over the current XCUIScreen screenshot. Returns the
  /// bounding box of every text observation that matches, UIKit-normalized
  /// `(nx, ny, w, h)` (top-left origin, y-down, [0,1]); none when no match.
  /// Sense-layer fallback for a11y-less and i18n cases — covers roughly
  /// 40-50% of "third-party lib without testID but with visible text"
  /// scenarios.
  public typealias FindTextByOcrHandler = @Sendable (
    _ text: String, _ locales: [String], _ recognitionLevel: String
  ) async -> [(Double, Double, Double, Double)]

  /// GET /screenshot handler. PNG bytes of the whole screen, from
  /// `XCUIScreen.main.screenshot()` — the same call the OCR handler
  /// already makes, differing only in what it hands back.
  ///
  /// `nil` when the host could not produce pixels. It is not "no screen";
  /// it is "this runner could not photograph one", and the route turns it
  /// into a refusal rather than an empty success.
  public typealias ScreenshotHandler = @Sendable () async -> Data?

  /// POST /swipe-at-norm-coord handler. Coord-based swipe gesture
  /// via Apple native event chain `XCSynthesizedEventRecord` +
  /// `XCPointerEventPath` (`initForTouchAtPoint:` → `moveToPoint:atOffset:`
  /// → `liftUpAtOffset:`). Companion to `TapAtCoordHandler` on the
  /// normalized-coordinate escape-hatch path. Returns true on swipe
  /// dispatched, false on smixGuarded NSException / synthesize error.
  public typealias SwipeAtCoordHandler = @Sendable (
    _ fromNx: Double, _ fromNy: Double, _ toNx: Double, _ toNy: Double
  ) async -> Bool

  /// POST /pinch-at-norm-coord handler: two fingers in one synthesized
  /// event record. Plans with `PinchRoute.plan` against the app's frame.
  public typealias PinchHandler = @Sendable (PinchRoute.PinchRequest) async -> PinchRoute.Outcome

  /// POST /drag-at-norm-coord handler: one finger held, moved, rested,
  /// lifted, in one synthesized event record. True when it was dispatched.
  public typealias DragHandler = @Sendable (DragRoute.DragRequest) async -> Bool

  /// POST /set-orientation handler. XCUIDevice.shared.orientation is a
  /// framework-documented public XCUI property, so the rule requiring
  /// private symbols to be resolved via dlsym does not apply here.
  /// Nil where nothing was read: XCUITest raised, or no orientation.
  public typealias SetOrientationHandler = @Sendable (
    _ orientation: String
  ) async -> SetOrientationRoute.Outcome?

  /// POST /rotate-crown handler: an Apple Watch's Digital Crown turned.
  public typealias CrownHandler = @Sendable (CrownRoute.Request) async -> CrownRoute.Outcome

  // POST /hide-keyboard handler. App-level keyboard dismiss
  // capability — queries `XCUIApplication.shared.keyboards.firstMatch` and
  // calls `.swipeDown()` (XCUITest standard portable API; no private API).
  // Idempotent: if no keyboard is on screen, returns `ok:true` (no-op).
  // No selector / no scope / no bundleId — keyboard is frontmost-app scope.
  //
  // Returns an `Outcome` rather than a Bool. The Bool had three ways to be
  // false — the strategies ran and the keyboard stayed, smixGuarded caught
  // an NSException, and the context guard tripped — and the doc that used to
  // sit here named only the second, while the handler had a path to the
  // first. A caller met `ok:false` with the keyboard unmistakably on screen
  // and could not tell it from the answer for no keyboard at all.
  //
  // `deadline` is when the host stops listening, less nothing: the handler
  // starts no strategy after it and answers with what it has. `nil` when
  // an older host sent no budget.
  public typealias HideKeyboardHandler =
    @Sendable (_ deadline: Date?) async -> HideKeyboardRoute.Outcome

  // POST /input-text handler: types into the CURRENTLY FOCUSED element (no
  // selector, no focus-tap: FFI App.fill taps, then posts /input-text), as
  // the Android runner's /input-text does, and returns what the field read
  // after the keys; a send that failed is answered `ok:false`.
  public typealias InputTextHandler =
    @Sendable (_ request: InputTextRoute.InputTextRequest) async -> FillSequence.Answer

  // POST /system-popup-action {popupId, buttonId} — the act side.
  // Companion to SystemPopupsHandler (sense side). The handler walks the
  // same enumerate scan order — SpringBoard alerts → SpringBoard sheets
  // → bound-app alerts/sheets/dialogs/popovers — matches popup + button
  // by the id derivation `collectSystemPopups` uses
  // (container.identifier fallback "popup-N"; b.identifier fallback
  // "b-N"), and taps the matched button via the EventSynthesizer +
  // daemonProxySynthesize dlsym chain. .found ⇒ 200 ok envelope;
  // .notFound (popup or button id missed, or synthesize raised) ⇒ 404
  // not_found envelope echoing the input ids.
  public enum SystemPopupActionOutcome: Sendable {
    case found
    case notFound
  }
  public typealias SystemPopupActionHandler = @Sendable (
    _ popupId: String, _ buttonId: String
  ) async -> SystemPopupActionOutcome

  // SelectResolve handler dispatches the 3 /select/resolve*
  // endpoints. Single closure receives the Request + Action discriminator
  // and returns a Result variant matching the action. In production
  // SmixRunnerUITests injects a closure that calls
  // SmixCoreFFIBindings.resolveSelector / resolveSelectorCount /
  // resolveSelectorLabels. Throws → 500 ffiError envelope.
  public typealias SelectResolveHandler = @Sendable (
    _ request: SelectResolveRoute.Request,
    _ action: SelectResolveRoute.Action
  ) async throws -> SelectResolveRoute.Result

  // Record route handlers triple. /record/start enables the
  // EventRecorder capture buffer (swizzle already installed in UITest
  // setUp gated by SMIX_RECORD_ENABLED). /record/stop drains + disables;
  // /record/poll drains without disabling for streaming reads. Triple
  // bundled together (vs three independent typealiases) because the three
  // share lifecycle state in the UITest target's recorder — `start` /
  // `stop` / `poll` are not independently composable: a poll without a
  // prior start returns []; a start without a stop leaks buffer.
  public struct RecordHandlers: Sendable {
    public let start: @Sendable () async -> Void
    public let stop: @Sendable () async -> [RecordedEvent]
    public let poll: @Sendable () async -> [RecordedEvent]
    public init(
      start: @escaping @Sendable () async -> Void,
      stop: @escaping @Sendable () async -> [RecordedEvent],
      poll: @escaping @Sendable () async -> [RecordedEvent]
    ) {
      self.start = start
      self.stop = stop
      self.poll = poll
    }
  }
}
