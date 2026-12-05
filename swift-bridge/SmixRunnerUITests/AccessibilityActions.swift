import XCTest
import SmixRunnerCore

// Element-resolution source selector (`?include=all-windows`).
//
// When a native modal overlay sits in front of the bound app, iOS
// accessibility MASKS the content beneath it out of the single-app element
// tree that `app.descendants(matching: .any).matching(predicate)` walks,
// so /find and /tap return 404. That masked content is still reachable at
// XCUITest's lower flat-enumeration layer
// (`descendants(.any).allElementsBoundByAccessibilityElement` plus
// per-window descendants) — which is exactly the element set
// `buildAllWindowsSnapshot` collects. This resolver enumerates that
// see-through set and returns the first element satisfying
// `label == text OR identifier == text`, giving /find and /tap the same
// reach through an overlay that `/tree?include=all-windows` already has.
//
// nil scope (no `?include=`) ⇒ the caller keeps its default
// `app.descendants(.any)` query. The SDK runner-client posts /find & /tap
// WITHOUT a query, so every existing flow resolves through that path.
//
// Why a flat probe and not `.matching(predicate)` over the see-through
// set: an XCUIElementQuery's `.matching` re-runs against the live single
// app-element tree (the very tree the modal masks). The see-through
// reach only exists at the per-element `allElementsBoundByAccessibility
// Element` / per-window-`descendants` enumeration layer, so we must
// enumerate THERE and test each element's `label` / `identifier`
// in-process. Each `.label` / `.identifier` read is wrapped by the
// caller's `smixGuarded` span (the main-thread ObjC trampoline) so a
// vanished element during enumeration maps to the existing not-found wire
// shape, never a runner kill.
/// `selector` rather than a bare string: the flat enumeration has to
/// apply the same form-to-match rule as the NSPredicate path, or the
/// all-windows scope would answer a different question than the default
/// one for the same request.
func firstSeeThroughMatch(
  app: XCUIApplication, selector: RouteSelector
) -> XCUIElement? {
  func matches(_ el: XCUIElement) -> Bool {
    // `.exists` is required before `.label`/`.identifier`; a stale handle
    // from a prior enumeration frame can otherwise throw. Mirrors the
    // `guard el.exists` in buildAllWindowsSnapshot.
    guard el.exists else { return false }
    switch selector {
    case .text(let v): return el.label == v || el.identifier == v
    case .id(let v): return el.identifier == v
    case .label(let v): return el.label == v
    }
  }
  // 1. Flat fallback first: the layer that reaches content masked out of
  //    BOTH the app snapshot AND the per-window snapshots (content behind
  //    any opaque native modal overlay). Same enumeration as
  //    buildAllWindowsSnapshot's `flat`.
  let flat = app.descendants(matching: .any)
    .allElementsBoundByAccessibilityElement
  for el in flat where matches(el) { return el }
  // 2. Per-window descendants: a modal often lives in its own window;
  //    sibling windows still expose the underlying content tree. Same
  //    windows enumeration as buildAllWindowsSnapshot.
  for window in app.windows.allElementsBoundByIndex where window.exists {
    let wdesc = window.descendants(matching: .any)
      .allElementsBoundByAccessibilityElement
    for el in wdesc where matches(el) { return el }
  }
  // 3. SpringBoard: an `xcrun simctl openurl` confirm alert ("Open in…?")
  //    lives in com.apple.springboard, NOT the runner-bound app — neither
  //    `app.descendants` nor `app.windows` reach it. The see-through path
  //    here lets `/tap?include=all-windows` resolve and hit a SpringBoard
  //    alert button — acting on a system popup is a core flat capability,
  //    not driver-specific. Same `label == text OR identifier == text` matcher; same
  //    `smixGuarded` span at the caller guards mid-enumeration vanish.
  let springboard = smixSystemUI()
  let sbDesc = springboard.descendants(matching: .any)
    .allElementsBoundByAccessibilityElement
  for el in sbDesc where matches(el) { return el }
  return nil
}

extension SmixRunnerUITests {
  static func tapElement(
    on app: XCUIApplication, request req: TapRoute.TapRequest, scope: String?, cachedAppFrame: CGRect
  ) -> SmixRunnerServer.TapOutcome {
    // C2 selector subset: text → match by label OR identifier.
    // Settings rows are XCUIElementTypeCell, not button; using `.any` covers both.
    // 3 stage timers around resolve / tap call / total. SMIX_STAGE_LOG
    // env on the SDK side decides whether stages reach disk; runner always returns
    // them (cheap) so default opt-in path collects data.
    // `.resolve` mode returns the element frame + cached app frame
    // (so SDK can host-HID-inject at coord) and skips element.tap() AND the
    // isHittable check. Rationale: HID injection at coord doesn't need
    // XCUITest's hittable semantic (which forces a redundant snapshot per
    // call); waitForExistence already proves the element is in the AX tree.
    // If the element is in-tree but visually offscreen, the tap will simply
    // miss and the caller's next expect/waitFor will surface it.
    // `.resolveAndTap` keeps isHittable + the legacy synchronous tap.
    // Sub-stage timers within resolve (wait_existence_ms /
    // frame_read_ms) emitted only for .resolve mode to attribute the
    // measured P50 gap from the theoretical floor.
    let t0 = Date()
    let predicate = Self.predicate(for: req.selector)
    // nil scope: default resolution (`query.firstMatch`, resolved
    // OUTSIDE the guard; the SDK posts /tap with no `?include=`).
    // "all-windows": defer resolution INTO the guard via
    // `firstSeeThroughMatch` — the flat enumeration reads
    // `.label`/`.identifier` on possibly-vanishing handles, so it must
    // run inside the main-thread ObjC trampoline span.
    let seeThrough = (scope == "all-windows")
    let query = app.descendants(matching: .any).matching(predicate)
    let element0: XCUIElement? = seeThrough ? nil : query.firstMatch
    let tBeforeWait = Date()
    // Short-circuit on cached-snapshot exists. Instrumentation
    // attributed ~1072 ms (99.98%) of resolve_ms to
    // waitForExistence — XCUITest's polling cycle has a
    // ~1s minimum even when the element is already in the live tree
    // (Settings → "General" row). Try the synchronous `.exists`
    // (single snapshot read) first; only fall back to the slow
    // waitForExistence path when the element is genuinely not yet
    // rendered (e.g., mid-navigation, animation still landing).
    //
    // Every XCUITest access is wrapped in the ObjC trampoline span
    // (`smixGuarded`). Any state transition — an overlay rendering or
    // dismissing, a reload, an animation settling — can make an
    // already-resolved element vanish mid-flight, at which point
    // XCUITest throws an NSException from inside `.tap()` / `.frame` /
    // `.isHittable`. The trampoline maps that throw to `.notFound`,
    // the existing not-found wire shape, so the runner survives.
    let outcome: SmixRunnerServer.TapOutcome? = smixGuarded("tap") {
      let element: XCUIElement
      if seeThrough {
        // See-through: resolve from the masked-content-reaching flat /
        // per-window enumeration (same set buildAllWindowsSnapshot
        // uses). Already proven existing during enumeration, so no
        // waitForExistence cycle is needed (and none would help — the
        // masked element never enters the live single-app tree
        // waitForExistence polls).
        guard let m = firstSeeThroughMatch(app: app, selector: req.selector)
        else { return SmixRunnerServer.TapOutcome.notFound }
        element = m
      } else {
        // Legacy: byte-identical to before this fix.
        guard let legacy = element0 else {
          return SmixRunnerServer.TapOutcome.notFound
        }
        element = legacy
        if !element.exists {
          guard element.waitForExistence(timeout: 3) else {
            return SmixRunnerServer.TapOutcome.notFound
          }
        }
      }
      let tAfterWait = Date()
      // `.isHittable` does not gate the see-through path. For an
      // element resolved through a native modal — reachable in the AX
      // tree but visually covered — it always reports false. The
      // read-through semantics are explicit ("AX reachable, and the
      // intent is THROUGH the overlay"), so hittability is skipped in
      // favour of a `coordinate.tap()` at the element's AX centre; a
      // coordinate tap is not hittability-gated.
      //
      // Note the limit: iOS hit-testing still routes the actual touch
      // by z-order, so if the overlay intercepts the touch the
      // underlying onPress will NOT fire. Reading through is a sense
      // capability; acting is still bound by iOS hit-testing.
      //
      // nil scope keeps the `.isHittable` + `element.tap()` path. The
      // main-thread trampoline backstops a vanished element on both.
      if req.mode == .resolveAndTap && !seeThrough {
        guard element.isHittable else {
          return SmixRunnerServer.TapOutcome.notFound
        }
      }
      let tResolveEnd = Date()
      let elementFrame = element.frame
      let tAfterFrameRead = Date()
      let tapCallMs: Double
      switch req.mode {
      case .resolve:
        tapCallMs = 0
      case .resolveAndTap:
        // The intervening
        // synchronous `element.exists` recheck that used to sit here
        // disrupted XCUITest's internal main-thread marshaling of the
        // synthesized touch dispatch (it added a second snapshot read
        // between resolve and tap, off-main). It is removed: the
        // entire `smixGuarded` body now runs ON the main thread (see
        // SmixExceptionTrampoline) and the ObjC trampoline already
        // catches the vanished-element NSException, mapping it to
        // `.notFound` — the recheck added no coverage the trampoline
        // does not already provide, and was the regression's trigger.
        #if os(tvOS)
        // a television has no touch: focus the element, then select
        _ = seeThrough
        smixActivate(element)
        #else
        if seeThrough {
          // Occlusion-tolerant: tap the resolved element's AX center
          // coordinate (not hittability-gated). nil scope is
          // unaffected — this branch only runs for ?include=
          // all-windows, the SDK posts /tap with no query.
          element.coordinate(
            withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5)
          ).tap()
        } else {
          element.tap()
        }
        #endif
        tapCallMs = Date().timeIntervalSince(tAfterFrameRead) * 1000
      case .daemonProxySynthesize:
        // RN Pressable JS-thread onPress unreliable
        // through XCUIElement.tap()'s Apple gesture recognizer chain
        // (RN `RCTTouchHandler` UIGestureRecognizer gets that synthesised
        // gesture cancelled or routed past it). Alternative dispatch
        // emits a raw IOKit-level touch event in the resolved element
        // frame centre via `XCTRunnerDaemonSession.daemonProxy._XCT_
        // synthesizeEvent:completion:` (no XCUIElement-owner metadata),
        // which UIKit's standard hit-test routes through RN's gesture
        // chain → Pressable onPress fires. Same daemonProxy path as
        // tapAtCoordHandler and EventSynthesizer.swift.
        let center = CGPoint(
          x: elementFrame.origin.x + elementFrame.size.width / 2,
          y: elementFrame.origin.y + elementFrame.size.height / 2
        )
        let rnDelivery = smixDelivery(of: center, layout: smixLayout(of: app))
        guard let record = SmixEventRecord(orientation: rnDelivery.orientation, displayID: rnDelivery.displayID),
              record.addPointerTouchEvent(at: rnDelivery.point) else {
          return SmixRunnerServer.TapOutcome.notFound
        }
        // smixGuarded body is sync (ObjC trampoline contract);
        // daemonProxy.synthesize is async. Bridge with a sema, same
        // pattern as DaemonKeyboard sync wrappers elsewhere in the
        // runner.
        let sema = DispatchSemaphore(value: 0)
        var synthesizeOk = false
        Task {
          do {
            try await SmixRunnerDaemonProxy.shared.synthesize(record: record)
            synthesizeOk = true
          } catch {
            FileHandle.standardError.write(
              Data("smix-runner: tap daemonProxySynthesize error: \(error)\n".utf8))
          }
          sema.signal()
        }
        sema.wait()
        tapCallMs = Date().timeIntervalSince(tAfterFrameRead) * 1000
        guard synthesizeOk else { return SmixRunnerServer.TapOutcome.notFound }
      }
      let tEnd = Date()
      let label = element.label
      let stages = TapRoute.TapStages(
        resolveMs: tResolveEnd.timeIntervalSince(t0) * 1000,
        tapCallMs: tapCallMs,
        totalMs: tEnd.timeIntervalSince(t0) * 1000,
        waitExistenceMs: tAfterWait.timeIntervalSince(tBeforeWait) * 1000,
        frameReadMs: tAfterFrameRead.timeIntervalSince(tResolveEnd) * 1000
      )
      return SmixRunnerServer.TapOutcome.matched(
        label: label.isEmpty ? req.selector.raw : label,
        stages: stages,
        frame: elementFrame,
        appFrame: smixShaped(cachedAppFrame, landscape: smixInterfaceIsLandscape(app))
      )
    }
    return outcome ?? .notFound
  }

  static func snapshot(
    of app: XCUIApplication, scope: String?, bundleId: String, cachedAppFrame: CGRect
  ) -> SmixRunnerServer.SnapshotResult? {
    // XCUIElement.snapshot() is a throwing, blocking call
    // (~50-100 ms on Settings). Returning nil here causes the server to
    // respond `500 {"ok":false,"error":"snapshot_unavailable"}` — used
    // when the target app has terminated mid-test.
    //
    // `scope` carries the `?include=` query value.
    //
    //   nil / anything but "all-windows": LEGACY path. A single
    //     `app.snapshot()` root, byte-identical to before this
    //     checkpoint. This is the zero-regression anchor: no param ⇒
    //     the exact same bytes the SDK / host smoke gates already
    //     parse. Guarded so a mid-test crash → nil → 500
    //     snapshot_unavailable (the existing wire shape), never a
    //     thrown error that kills test_runForever.
    //
    //   "all-windows": SEE-THROUGH path. Any opaque native modal makes
    //     iOS accessibility mask the content beneath it out of the
    //     single-app snapshot, even though XCUITest's lower
    //     flat-enumeration layer can still reach it.
    //     Walk every window's `.snapshot()` AND a flat
    //     `descendants(.any)` fallback, merge into ONE synthetic
    //     root, then run the UNCHANGED `convertSnapshot` /
    //     `TreeRoute.serialize` over it. The synthetic root keeps
    //     `rootIdentifierOverride: bundleId` so host smoke
    //     `.identifier == bundle` still passes.
    if scope == "all-windows" {
      return smixGuarded("tree-all-windows") {
        buildAllWindowsSnapshot(
          app: app, bundleId: bundleId,
          appFrame: smixShaped(cachedAppFrame, landscape: smixInterfaceIsLandscape(app)))
      } ?? nil
    }
    let snap: XCUIElementSnapshot? = smixGuarded("tree") {
      try? app.snapshot()
    } ?? nil
    guard let snap else { return nil }
    // One-shot KVC walk on the snapshot tree to find the
    // first responder identifier. Threaded into convertSnapshot so the
    // matching POCO node gets `hasFocus=true`. Public
    // `dictionaryRepresentation` filters out `hasKeyboardFocus`, so
    // this KVC ivar read is the only reliable path in iOS 26.5 sim.
    let focusHint = FocusedIdentifier.find(in: snap)
    // `XCUIElementSnapshot.identifier` on the application root is
    // typically empty (XCUITest only auto-populates identifier for
    // accessibility-identified subviews). C1 surfaces the bundle id at
    // the root by overriding the converted POCO's identifier when the
    // snapshot doesn't carry one — keeps `TreeRoute.serialize` purely
    // mechanical and host-side smoke gates can assert on
    // `.identifier == "com.apple.Preferences"`.
    // The bundle THIS request resolved to, not the one the runner
    // booted with. `resolveApp()` rebinds per request off the
    // App-Bundle-Id header, so a client driving a second app got a
    // snapshot of that app carrying the launch-time id at its root
    // — right nearly always, wrong exactly when it matters.
    //
    // Same fallback shape as `frameFor` above, and for the same
    // reason: XCUIApplication does not expose its bundle id, so the
    // request context is the only place to read it from.
    let resolvedBundle = SmixRunnerServer.currentContext.bundleId ?? bundleId
    let landscape = smixInterfaceIsLandscape(app)
    let root = convertSnapshot(snap, rootIdentifierOverride: resolvedBundle, focusHint: focusHint)
      .inInterfaceShape(landscape: landscape)
    // Reuse cachedAppFrame (the same invariance the tapHandler
    // optimization relies on). app.frame access internally triggers a
    // light snapshot (~50-150ms); Settings is portrait-only and the
    // window doesn't resize across taps so the value is invariant for
    // this runner's lifetime. Saved ~50-100ms per /tree call.
    return (root: root, appFrame: smixShaped(cachedAppFrame, landscape: landscape))
  }

  static func findElement(
    on app: XCUIApplication, selectorText: String, scope: String?, requireOnScreen: Bool, bundleId: String
  ) -> SmixRunnerServer.FindOutcome {
    // `.exists` triggers a snapshot that can fail
    // under modal masking. Guard it; a caught failure maps to the
    // existing not-found wire shape (`false`), never a runner kill.
    //
    // nil scope: the default
    // `app.descendants(.any).matching(predicate).firstMatch.exists`
    // (the SDK posts /find with no `?include=`).
    // "all-windows": resolve from the same masked-content-reaching
    // see-through set /tree?include=all-windows uses, so
    // `expect.toBeVisible()` of content behind a native modal returns
    // the truthful answer instead of a masked false.
    if scope == "all-windows" {
      let hit = smixGuarded("find-all-windows") { () -> Bool in
        firstSeeThroughMatch(app: app, selector: .text(selectorText)) != nil
      } ?? false
      return SmixRunnerServer.FindOutcome(found: hit)
    }
    let hit = smixGuarded("find") { () -> Bool in
      let predicate = NSPredicate(
        format: "label == %@ OR identifier == %@",
        selectorText, selectorText
      )
      let el = app.descendants(matching: .any)
        .matching(predicate)
        .firstMatch
      guard el.exists else { return false }
      // Live on-screen confirmation. iOS 26.5 + RN
      // Fabric SNAPSHOT frames drift for below-the-fold elements
      // (report stale in-viewport coords with visible=true), so
      // the tree tier can false-green a wait while the same
      // element honestly fails a tap. The LIVE query here
      // re-resolves current layout: `el.frame` is the truth. We
      // check frame ∩ app.frame (on-screen) rather than
      // `isHittable` deliberately — hittability is false for
      // elements under floating overlays (e.g. a QA bubble),
      // which are genuinely visible and assertable.
      if requireOnScreen {
        let frame = el.frame
        guard frame.intersects(smixAppFrame(app)) else { return false }
        // The live frame is not the truth for a control inside an
        // off-screen list cell: iOS 27 gives it the list's origin.
        // The cell's own frame is right (see `CellPlacement`).
        let cell = app.cells.containing(predicate).firstMatch
        if cell.exists,
          CellPlacement.misplaced(control: frame, cell: cell.frame, screen: smixAppFrame(app))
        {
          return false
        }
        return true
      }
      return true
    } ?? false
    if hit {
      return SmixRunnerServer.FindOutcome(found: true)
    }
    // The refusal explains itself, and only the refusal: the second
    // query below is not free, and a match has nothing to explain.
    //
    // `candidates` separates "this app exposes no elements to the
    // query at all" from "it exposes them and none matched" — from
    // `found:false` alone those look the same, which is how a
    // cross-app flow could fail every assertion with no way in.
    let diagnostics = smixGuarded("find-diagnostics") {
      () -> SmixRunnerServer.FindOutcome in
      SmixRunnerServer.FindOutcome(
        found: false,
        diagnostics: FindRoute.Diagnostics(
          appState: Int(app.state.rawValue),
          candidates: Int(app.descendants(matching: .any).count),
          rebound: SmixRunnerServer.currentContext.bundleId.map { $0 != bundleId } ?? false
        )
      )
    }
    return diagnostics ?? SmixRunnerServer.FindOutcome(found: false)
  }
}
