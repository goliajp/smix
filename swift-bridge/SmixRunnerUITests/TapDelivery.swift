import XCTest
import SmixRunnerCore

func smixTapAtCoordinate(
  on app: XCUIApplication, nx: Double, ny: Double, times: Int, intervalMs: Int,
  holdMs: Int, doubleTap: Bool, aimedAt: TapAtCoordRoute.AimTarget?, entryMs: Double
) async -> (
  ok: Bool, chain: [HitChainEntry], press: TapAtCoordRoute.PressTimings?, refused: TapAtCoordRoute.Refusal?
) {
  // Compute the physical point (nx × app.frame.width + frame.origin)
  // on the main thread.
  var px: CGFloat = 0
  var py: CGFloat = 0
  var tapLayout = SmixLayout(size: .zero, orientation: .portrait, source: "frame", displayID: nil)
  var tapFrame = CGRect.zero
  let setupOk = RouteStages.time("frame") { smixGuarded("tap-at-norm-coord-setup") {
    let frame = smixAppFrame(app)
    tapFrame = frame
    // An app just launched has no frame yet, and a point scaled by
    // nothing is not on the screen: XCTest asserts on such a touch
    // and the assertion ends this process.
    guard frame.width > 0, frame.height > 0 else {
      FileHandle.standardError.write(
        Data("smix-runner: tap-at-norm-coord: the app has no frame yet\n".utf8))
      return false
    }
    px = frame.origin.x + frame.size.width * CGFloat(nx)
    py = frame.origin.y + frame.size.height * CGFloat(ny)
    tapLayout = smixLayout(of: app)
    return px.isFinite && py.isFinite
  } }
  guard setupOk == true else { return (ok: false, chain: [], press: nil, refused: nil) }

  let delivery = smixDelivery(
    of: CGPoint(x: px, y: py), layout: tapLayout)
  // Separate taps are one record per touch, each one finger down
  // and up. Several paths in one record are several fingers, and
  // measured on iOS 27 their start offsets were not honoured: taps
  // asked for 1000 ms apart arrived 0.06-0.12 s apart, and a Button
  // counted one fewer than were sent. A double tap wants exactly
  // that closeness, so it alone stays one record.
  let downs = doubleTap
    ? [0] : TouchTimeline.downOffsets(times: times, intervalMs: intervalMs)
  var records: [SmixEventRecord] = []
  for _ in downs {
    guard let record = SmixEventRecord(orientation: delivery.orientation, displayID: delivery.displayID) else {
      FileHandle.standardError.write(
        Data("smix-runner: tap-at-norm-coord: XCSynthesizedEventRecord unavailable\n".utf8))
      return (ok: false, chain: [], press: nil, refused: nil)
    }
    let added = doubleTap
      ? record.addPointerDoubleTap(
        at: delivery.point, intervalMs: intervalMs, holdMs: holdMs)
      : record.addPointerTap(at: delivery.point, holdMs: holdMs)
    guard added else {
      FileHandle.standardError.write(
        Data("smix-runner: tap-at-norm-coord: XCPointerEventPath unavailable\n".utf8))
      return (ok: false, chain: [], press: nil, refused: nil)
    }
    records.append(record)
  }
  // What the point is inside, from a fresh snapshot taken here —
  // immediately before the touch, and from the runner rather than
  // from the host's tree, which is a round trip older and would
  // only confirm the arithmetic the host already did.
  //
  // Not after the touch. A tap that opens a screen has the
  // destination under that point by the time a post-touch
  // snapshot returns, so the successful taps — the ones that
  // navigate — are exactly the ones such a check calls misses.
  // The two things it exists to catch, a target that moved since
  // the host looked and an overlay swallowing the touch, are both
  // visible in the state the touch is about to be delivered to.
  //
  // What it still cannot see: the snapshot takes time, so a screen
  // moving during it can leave the target under the point here and
  // gone by the touch, which reads as confirmed. That window is the
  // snapshot's own duration against the host round trip this
  // replaces, and it errs towards accepting a tap rather than
  // failing a working one — the opposite of the trade the
  // post-touch reading made.
  //
  // A failure to snapshot yields an empty chain rather than a
  // failed tap: the touch still happens, and the host reads an
  // empty chain as "could not be judged" rather than as a pass.
  var chain: [HitChainEntry] = []
  // and, from the same snapshot, the coordinate-space check
  var spaces: String?
  let readable = RouteStages.time("snapshot") { smixGuarded("tap-at-norm-coord-chain") { () -> Bool in
    guard let snap = try? app.snapshot() else { return false }
    let shaped = convertSnapshot(snap).inInterfaceShape(landscape: smixInterfaceIsLandscape(app))
    chain = HitChain.at(point: CGPoint(x: px, y: py), in: shaped)
    spaces = smixSpacesRefusal(appFrame: tapFrame, rootFrame: shaped.frame, layout: tapLayout, nx: nx, ny: ny)
    return true
  } } == true
  if let spaces { return (ok: false, chain: chain, press: nil, refused: .spaces(spaces)) }
  // Gone from the point already: no touch, so nothing under it is
  // pressed in its place.
  if let aimedAt, let saw = AimCheck.gone(target: aimedAt, chain: chain, readable: readable) {
    return (ok: false, chain: chain, press: nil, refused: .gone(saw))
  }
  // The second of the two readings that must agree before a touch.
  if let aimedAt, let saw = AimCheck.moved(target: aimedAt, chain: chain, readable: readable) {
    return (ok: false, chain: chain, press: nil, refused: .moved(saw))
  }
  #if os(tvOS)
    // A television takes no touch: the point names the element under
    // it, which is focused with the remote and selected.
    let activated = smixGuarded("tap-at-norm-coord-tv") {
      SmixRemote.activate(
        at: CGVector(dx: nx, dy: ny), in: app, times: times, hold: Double(holdMs) / 1000)
    } == true
    return (ok: activated, chain: chain, press: nil, refused: nil)
  #elseif !os(iOS)
    return (ok: smixHeadsetTap(app, nx: nx, ny: ny, times: times, holdMs: holdMs, aimedAt: aimedAt, chain: chain), chain: chain, press: nil, refused: nil)
  #endif
  // Timed around the synthesise alone: this process authors the
  // timeline, so the call's span and the hold bound when a single
  // touch was down (see `TapAtCoordRoute.PressTimings`). A burst
  // has several downs and no one window, so it reports none.
  let callStartMs = Date().timeIntervalSince1970 * 1000.0
  do {
    // Each touch starts at its scheduled offset, or as soon as the
    // one before it has been delivered if that took longer.
    try await RouteStages.time("synthesize") { for (record, down) in zip(records, downs) {
      let due = callStartMs + down * 1000.0
      let wait = due - Date().timeIntervalSince1970 * 1000.0
      if wait > 0 { try await Task.sleep(nanoseconds: UInt64(wait * 1_000_000)) }
      try await SmixRunnerDaemonProxy.shared.synthesize(record: record)
    } }
  } catch {
    FileHandle.standardError.write(
      Data("smix-runner: tap-at-norm-coord: synthesize error: \(error)\n".utf8))
    return (ok: false, chain: [], press: nil, refused: nil)
  }
  let callEndMs = Date().timeIntervalSince1970 * 1000.0
  let press = times == 1
    ? TapAtCoordRoute.PressTimings.around(
      callStartMs: callStartMs, callEndMs: callEndMs,
      holdMs: UInt32(max(0, holdMs)), handlerEntryMs: entryMs)
    : nil
  return (ok: true, chain: chain, press: press, refused: nil)
}

func smixHittable(on app: XCUIApplication, identifier: String) -> HittableRoute.Answer {
  let answer: HittableRoute.Answer? = smixGuarded("hittable") {
    let el = app.descendants(matching: .any)
      .matching(smixPredicate(for: .id(identifier)))
      .firstMatch
    guard el.exists else { return .absent }
    return .found(hittable: el.isHittable)
  }
  return answer ?? .unknown(why: "XCUITest raised while hit-testing \(identifier)")
}

func smixTapById(
  on app: XCUIApplication, identifier: String, lookBoundMs: Int?
) async -> TapByIdRoute.Answer {
  // The tap goes out via the IOHID daemonProxy synthesize path, outside the
  // guards, so SwiftUI bindings fire on iOS 17+ (XCUI coordinate-anchored tap
  // dispatches without firing Button onTap closures for non-modal Buttons —
  // observed ground truth: big29 visible after swipe-scroll
  // + Button[0.50,0.50] synthesize logged, but @State lastTapped
  // stays nil).
  // a target found and not yet hittable (covered, still sliding in) is
  // looked for again within the bound; nothing that is not hittable is touched,
  // and past the bound's own limit nothing is pressed at all
  let now = TargetLook.Clock.steadyNow()
  let record = TapByIdRecord(now: now)
  let pastBound = lookBoundMs.map { PastBound(start: now(), boundMs: $0, now: now) }
  let ending = smixReachableById(
    app, identifier, lookBoundMs: lookBoundMs, pastBound: pastBound,
    reach: { smixBroughtIntoView(app, $0, identifier, record, pastBound) })
  return await TapByIdFlow.finish(
    ending, record: record, pastBound: pastBound,
    point: { (onScreen: XCUIElement) -> CGPoint? in
      smixGuarded("tap-by-id-setup") { () -> CGPoint? in
        // Snapshot the element for a fresh ground-truth frame — `.frame`
        // on a live XCUIElement caches the pre-scroll bounds even after
        // a predicate re-query, and `.coordinate(...).screenPoint` is
        // derived from that cached frame. `snapshot()` forces a fresh
        // accessibility snapshot, so the post-scroll on-screen frame is
        // returned.
        do {
          let snap = try onScreen.snapshot()
          return CGPoint(x: snap.frame.midX, y: snap.frame.midY)
        } catch {
          FileHandle.standardError.write(
            Data("smix-runner: tap-by-id: snapshot error: \(error)\n".utf8))
          return nil
        }
      } ?? nil
    },
    layout: { smixGuarded("tap-by-id-layout") { smixLayout(of: app) } },
    press: { at, layout in await smixTouchById(at, layout: layout) })
}

/// `found` where a touch reaches it, swiped onto the screen if it has to be;
/// not yet when the swipes did not bring it there. The time past the bound is
/// read between every two asks.
///
/// XCUIElement.tap() / coordinate.tap don't auto-scroll SwiftUI
/// ScrollView contents — surface as "Activation point invalid, no
/// suggested hit points". Walk all ScrollViews, swipe in the
/// direction that brings the element's frame inside the
/// scroll-view's frame, retry hittability via a fresh predicate
/// query (subscript-anchored `app.buttons[id]` caches its snapshot
/// across the swipe and reports stale isHittable=false even after
/// the element is visually scrolled into view).
private func smixBroughtIntoView(
  _ app: XCUIApplication, _ found: XCUIElement, _ identifier: String, _ record: TapByIdRecord,
  _ pastBound: PastBound?
) -> TargetLook.Reach<XCUIElement> {
  let ranOut = { pastBound?.ranOut == true }
  // a television brings an element into view by focusing it,
  // which the activation does; there is nothing to swipe
  guard smixCanSwipe && !found.isHittable else { return .reached(found) }
  if ranOut() { return .ranOut }
  var current = found
  var target = CGRect.zero
  let reached = ScrollIntoView.run(
    record: record, ranOut: ranOut,
    reached: { current.isHittable },
    views: {
      target = current.frame
      return ranOut() ? [] : app.scrollViews.allElementsBoundByIndex
    },
    towards: { (view: XCUIElement) in
      guard view.exists, !ranOut(), let direction = smixDirection(to: target, from: view.frame) else { return nil }
      return {
        smixSwipe(view, direction)
        // Re-query with a fresh predicate-based descendants query;
        // subscript queries can return stale-snapshotted elements.
        current = app.descendants(matching: .any)
          .matching(smixPredicate(for: .id(identifier)))
          .firstMatch
      }
    })
  if ranOut() { return .ranOut }
  guard reached else { return .notYet }
  record.settleBegan()
  smixSettle(current, record, ranOut)
  record.settleEnded()
  return ranOut() ? .ranOut : .reached(current)
}

private func smixDirection(to target: CGRect, from view: CGRect) -> SmixSwipeDirection? {
  if target.midX > view.maxX { return .left }
  if target.midX < view.minX { return .right }
  if target.midY > view.maxY { return .up }
  if target.midY < view.minY { return .down }
  return nil
}

/// Wait out the glide after the last swipe.
///
/// XCUIElement.swipeLeft / .swipeUp etc carry inertial momentum;
/// the scroll continues briefly after the gesture call returns.
/// A fixed `Thread.sleep(1.2)` would cover deceleration before
/// snapshotting, but this uses a responsive snapshot-frame
/// stability poll instead: snapshot midX every 100ms, declare
/// settled after 2 consecutive snapshots with |Δ midX| < 0.5
/// (sub-pixel). The upper bound (`ScrollIntoView.settleMs`) is slightly above the 1.2s
/// observed worst case, to absorb slow scrolls.
/// Fast scrolls settle in ~300-500ms; we no longer pay the
/// fixed 1.2s tax on the off-screen path.
/// iOS scrollView deceleration is monotonic ease-out (no bounce
/// outside over-scroll edge cases), so 2 stable polls suffice.
private func smixSettle(_ element: XCUIElement, _ record: TapByIdRecord, _ ranOut: () -> Bool) {
  var prevX: CGFloat? = nil
  var stableTicks = 0
  while !record.settleSpent && !ranOut() {
    Thread.sleep(forTimeInterval: 0.1)
    if ranOut() { break }
    guard let tickSnap = try? element.snapshot() else { break }
    let tickX = tickSnap.frame.origin.x + tickSnap.frame.size.width * 0.5
    if let p = prevX, abs(tickX - p) < 0.5 {
      stableTicks += 1
      if stableTicks >= 2 { break }
    } else {
      stableTicks = 0
    }
    prevX = tickX
  }
}

private func smixTouchById(_ at: CGPoint, layout: SmixLayout) async -> Bool {
  let byIdDelivery = smixDelivery(of: at, layout: layout)
  guard let record = SmixEventRecord(orientation: byIdDelivery.orientation, displayID: byIdDelivery.displayID) else {
    FileHandle.standardError.write(
      Data("smix-runner: tap-by-id: XCSynthesizedEventRecord unavailable\n".utf8))
    return false
  }
  let pathAdded = record.addPointerTouchEvent(at: byIdDelivery.point)
  guard pathAdded else {
    FileHandle.standardError.write(
      Data("smix-runner: tap-by-id: XCPointerEventPath unavailable\n".utf8))
    return false
  }
  do {
    try await SmixRunnerDaemonProxy.shared.synthesize(record: record)
    return true
  } catch {
    FileHandle.standardError.write(
      Data("smix-runner: tap-by-id: synthesize error: \(error)\n".utf8))
    return false
  }
}
