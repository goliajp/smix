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
      .matching(NSPredicate(format: "identifier == %@", identifier))
      .firstMatch
    guard el.exists else { return .absent }
    return .found(hittable: el.isHittable)
  }
  return answer ?? .unknown(why: "XCUITest raised while hit-testing \(identifier)")
}

func smixTapById(on app: XCUIApplication, identifier: String) async -> Bool {
  // Resolve element + swipe-scroll into view + compute the
  // post-scroll frame center. All XCUI ops sit inside smixGuarded
  // (main-thread + NSException trampoline). The actual tap dispatch
  // runs outside via the IOHID daemonProxy synthesize path so SwiftUI
  // bindings fire on iOS 17+ (XCUI coordinate-anchored tap dispatches
  // without firing Button onTap closures for non-modal Buttons —
  // observed ground truth: big29 visible after swipe-scroll
  // + Button[0.50,0.50] synthesize logged, but @State lastTapped
  // stays nil).
  var cx: CGFloat = 0
  var cy: CGFloat = 0
  var byIdLayout = SmixLayout(size: .zero, orientation: .portrait, source: "frame", displayID: nil)
  let setupOk: Bool? = smixGuarded("tap-by-id-setup") {
    // Resolve by a11y identifier. Try button-typed first (fast path),
    // then fall back to descendants-any when the id sits on a non-Button
    // (Text, View container, etc).
    guard let resolved = smixReachableById(app, identifier) else { return false }
    // Off-screen scroll-into-view via swipe on ancestor ScrollView.
    // XCUIElement.tap() / coordinate.tap don't auto-scroll SwiftUI
    // ScrollView contents — surface as "Activation point invalid, no
    // suggested hit points". Walk all ScrollViews, swipe in the
    // direction that brings the element's frame inside the
    // scroll-view's frame, retry hittability via a fresh predicate
    // query (subscript-anchored `app.buttons[id]` caches its snapshot
    // across the swipe and reports stale isHittable=false even after
    // the element is visually scrolled into view). Max 8 swipe-rounds.
    var current = resolved
    // a television brings an element into view by focusing it,
    // which the activation does; there is nothing to swipe
    if smixCanSwipe && !current.isHittable {
      var attempts = 0
      while !current.isHittable && attempts < 8 {
        let elFrame = current.frame
        var scrolledOne = false
        for sv in app.scrollViews.allElementsBoundByIndex {
          guard sv.exists else { continue }
          let svFrame = sv.frame
          if elFrame.midX > svFrame.maxX {
            smixSwipe(sv, .left)
          } else if elFrame.midX < svFrame.minX {
            smixSwipe(sv, .right)
          } else if elFrame.midY > svFrame.maxY {
            smixSwipe(sv, .up)
          } else if elFrame.midY < svFrame.minY {
            smixSwipe(sv, .down)
          } else {
            continue
          }
          scrolledOne = true
          // Re-query with a fresh predicate-based descendants query;
          // subscript queries can return stale-snapshotted elements.
          current = app.descendants(matching: .any)
            .matching(NSPredicate(format: "identifier == %@", identifier))
            .firstMatch
          if current.isHittable { break }
        }
        if !scrolledOne { break }
        attempts += 1
      }
      guard current.isHittable else { return false }
      // XCUIElement.swipeLeft / .swipeUp etc carry inertial momentum;
      // the scroll continues briefly after the gesture call returns.
      // A fixed `Thread.sleep(1.2)` would cover deceleration before
      // snapshotting, but this uses a responsive snapshot-frame
      // stability poll instead: snapshot midX every 100ms, declare
      // settled after 2 consecutive snapshots with |Δ midX| < 0.5
      // (sub-pixel). 2.0s upper bound — slightly above the 1.2s
      // observed worst case, to absorb slow scrolls.
      // Fast scrolls settle in ~300-500ms; we no longer pay the
      // fixed 1.2s tax on the off-screen path.
      // iOS scrollView deceleration is monotonic ease-out (no bounce
      // outside over-scroll edge cases), so 2 stable polls suffice.
      var prevX: CGFloat? = nil
      var stableTicks = 0
      let settleStart = Date()
      while Date().timeIntervalSince(settleStart) < 2.0 {
        Thread.sleep(forTimeInterval: 0.1)
        guard let tickSnap = try? current.snapshot() else { break }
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
    // Snapshot the element for a fresh ground-truth frame — `.frame`
    // on a live XCUIElement caches the pre-scroll bounds even after
    // a predicate re-query, and `.coordinate(...).screenPoint` is
    // derived from that cached frame. `snapshot()` forces a fresh
    // accessibility snapshot, so the post-scroll on-screen frame is
    // returned.
    let snap: XCUIElementSnapshot
    do {
      snap = try current.snapshot()
    } catch {
      FileHandle.standardError.write(
        Data("smix-runner: tap-by-id: snapshot error: \(error)\n".utf8))
      return false
    }
    let f = snap.frame
    cx = f.origin.x + f.size.width * 0.5
    cy = f.origin.y + f.size.height * 0.5
    byIdLayout = smixLayout(of: app)
    return true
  }
  guard setupOk == true else { return false }
  let byIdDelivery = smixDelivery(of: CGPoint(x: cx, y: cy), layout: byIdLayout)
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
