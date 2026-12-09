import XCTest
import SmixRunnerCore
import ObjectiveC.runtime
import UIKit

// The Swift swizzler is only the maxDepth fallback entry point. The modal
// overlay (`snapshotKeyHonorModalViews=0`) is installed permanently by the
// ObjC `SmixA11ySwizzle.m` `+load`, which runs at the dyld stage — earlier
// than the XCTest framework. This mirrors maestro `cli-2.2.0`, which runs
// the same two mechanisms in parallel:
//   - ObjC `+load` `XCAXClient_iOS+FBSnapshotReqParams.m` (modal overlay)
//   - Swift `AXClientSwizzler.swift` (maxDepth fallback, fires only on the
//     ViewHierarchyHandler IllegalArgumentError path; never on the happy path)
//
// The IMP-direct call below is what avoids an iOS 26.5 `unrecognized
// selector` crash. Naming the literal `Standin.self` is not enough on its
// own: dispatching through ObjC msgSend still means calling a Standin
// selector on an XCAXClient_iOS instance, which the runtime rejects.
// `class_getMethodImplementation(Standin.self, swizzledSel)` +
// `unsafeBitCast` calls the IMP directly over the C ABI, bypassing msgSend
// and its selector/class registration check entirely.

private var _overwriteDefaultParameters: [String: Int] = [:]

private final class AXClientStandin: NSObject {
  // IMP-direct lookup. Must use the literal `AXClientStandin.self`, NOT
  // `type(of: self)`: on a swizzled call `self` is an XCAXClient_iOS
  // instance, and the Standin selector does not exist on that class.
  // `class_getMethodImplementation` yields the IMP, and `unsafeBitCast`
  // calls it over the C ABI, skipping ObjC msgSend's check that the
  // selector is registered on `self.class`.
  func originalDefaultParameters() -> NSDictionary {
    let selector = NSSelectorFromString("defaultParameters")
    let swizzledSelector = #selector(swizzledDefaultParameters)
    let imp = class_getMethodImplementation(AXClientStandin.self, swizzledSelector)
    typealias DefaultParametersIMP = @convention(c) (NSObject, Selector) -> NSDictionary
    let method = unsafeBitCast(imp, to: DefaultParametersIMP.self)
    return method(self, selector)
  }

  @objc func swizzledDefaultParameters() -> NSDictionary {
    let defaults = originalDefaultParameters().mutableCopy() as! NSMutableDictionary
    for (k, v) in _overwriteDefaultParameters { defaults[k] = v }
    return defaults
  }
}

enum AXClientSwizzler {
  // Force Standin into the ObjC runtime table early, so that when the
  // lazy `setupOnce` fires, `class_getMethodImplementation(Standin.self,
  // ...)` cannot miss the lookup.
  fileprivate static let proxy = AXClientStandin()

  /// maxDepth fallback injection point, in the ViewHierarchyHandler style
  /// (same as maestro's `AXClientSwizzler.swift`). First access to the
  /// setter triggers the lazy `setupOnce`. Never fires on the happy path —
  /// the modal overlay is already installed permanently by the ObjC `+load`.
  static var overwriteDefaultParameters: [String: Int] {
    get { _overwriteDefaultParameters }
    set { _ = setupOnce; _overwriteDefaultParameters = newValue }
  }

  private static let setupOnce: Void = {
    guard let target = NSClassFromString("XCAXClient_iOS") else {
      FileHandle.standardError.write(
        Data("smix-runner: AXClientSwizzler: XCAXClient_iOS not found\n".utf8))
      return
    }
    let origSel = NSSelectorFromString("defaultParameters")
    let replaceSel = #selector(AXClientStandin.swizzledDefaultParameters)
    guard
      let origMethod = class_getInstanceMethod(target, origSel),
      let replaceMethod = class_getInstanceMethod(AXClientStandin.self, replaceSel)
    else {
      FileHandle.standardError.write(
        Data("smix-runner: AXClientSwizzler: method lookup failed\n".utf8))
      return
    }
    method_exchangeImplementations(origMethod, replaceMethod)
    FileHandle.standardError.write(
      Data("smix-runner: AXClientSwizzler: maxDepth-fallback swizzle installed\n".utf8))
  }()
}

// Runner-lifetime resilience, layered.
//
// Root cause: when a resolved element vanishes mid-interaction, XCUITest's
// engine fails the running test ("Failed to get matching snapshot: No
// matches found …"). It surfaces two ways, and which one lands first
// cannot be decided a priori — that unknown is exactly why the defense is
// layered rather than betting on one: (a) a raw ObjC exception from
// `_XCTFailureHandler`, and/or (b) an `XCTIssue` recorded via
// `XCTestCase.record(_:)` that fails the test.
//
//   Trampoline (load-bearing): `SmixRunCatching` (ObjC @try/@catch,
//        UITest target only) converts (a) into a Swift Error so the
//        handler maps it to its EXISTING wire shape — `.notFound` (tap),
//        `nil` (snapshot → 500 snapshot_unavailable), `false` (find).
//        Wire shape unchanged.
//   Record backstop: `record(_:)` is overridden. A handler sets
//        `inHandlerSpan` only around its XCUITest calls; while set, a
//        recorded issue is written to stderr in an AI-readable form and
//        `super.record` is NOT called, so the issue does not fail
//        `test_runForever`. OUTSIDE that span (real setUp / launch
//        failures) `super.record` runs unchanged — genuine startup
//        failures still fail loudly.
//
// `HandlerSpanFlag` is process-wide (the runner serves one request at a
// time on the FlyingFox actor; the flag is set/cleared synchronously
// around each handler's XCUITest span). NSLock keeps it sound across the
// async route boundary.
private final class HandlerSpanFlag: @unchecked Sendable {
  static let shared = HandlerSpanFlag()
  private let lock = NSLock()
  private var _inSpan = false

  var inSpan: Bool {
    lock.lock(); defer { lock.unlock() }
    return _inSpan
  }
  func enter() { lock.lock(); _inSpan = true; lock.unlock() }
  func leave() { lock.lock(); _inSpan = false; lock.unlock() }
}

/// Run `body` inside the ObjC exception trampoline AND the record-backstop
/// handler span. Returns `nil` when the XCUITest engine failed (vanished element
/// → caught NSException); the caller maps `nil` to its existing
/// element-not-found wire shape. On success returns the body's value.
/// The thrown NSException reason is written to stderr (AI-readable).
///
/// `SmixRunCatching` marshals `body` onto the main thread before running
/// it. This is required, not incidental. FlyingFox route closures run
/// off-main on the cooperative pool; an unwrapped `element.tap()`
/// works because XCUITest internally marshals the touch dispatch, but
/// the ObjC `@try/@catch` frame disrupts that marshaling and trips
/// `XCUIElementBaseEventTarget.m:391` (`Must be called on the main
/// thread`). Running the whole guarded XCUITest span on main restores
/// correct dispatch while keeping the NSException → Error trampoline.
func smixGuarded<T>(_ label: String, _ body: () -> T) -> T? {
  HandlerSpanFlag.shared.enter()
  defer { HandlerSpanFlag.shared.leave() }
  var result: T?
  var caught: NSError?
  let ok = SmixRunCatching({ result = body() }, &caught)
  if !ok {
    let msg = caught?.localizedDescription ?? "unknown XCUITest failure"
    FileHandle.standardError.write(
      Data("smix-runner: guarded(\(label)) caught: \(msg)\n".utf8))
    return nil
  }
  return result
}

// Long-running XCTestCase that hosts the in-simulator HTTP server.
// Pattern: Maestro re-building-the-ios-driver.
// The test method `test_runForever` intentionally never returns — `runForever()`
// blocks on FlyingFox `server.run()` until xcodebuild cancels the runner.
final class SmixRunnerUITests: XCTestCase {
  /// The predicate for a selector form.
  ///
  /// `text` keeps the historical `label OR identifier` shape byte for
  /// byte: it is what callers have been getting, and narrowing it here
  /// would break flows that (knowingly or not) rely on a text selector
  /// landing on an identifier. The new forms are exact, which is the
  /// point — an id selector that matched a label would be the same
  /// confusion in the other direction.
  static func predicate(for selector: RouteSelector) -> NSPredicate {
    switch selector {
    case .text(let v):
      return NSPredicate(format: "label == %@ OR identifier == %@", v, v)
    case .id(let v):
      return NSPredicate(format: "identifier == %@", v)
    case .label(let v):
      return NSPredicate(format: "label == %@", v)
    }
  }

  // `continueAfterFailure = true` (which is what maestro sets) was tried
  // and measured as a regression (2/5). XCTest's internal swallow has side
  // effects that destabilize it in combination with the `record(_:)`
  // override below. Leaving it unset keeps XCTest's default behaviour.
  //
  // Issue-recording backstop. While a handler's XCUITest
  // span is active a recorded XCTIssue (the second way a vanished element
  // surfaces — `_XCTFailureHandler` may `record(_:)` instead of `@throw`)
  // is swallowed (logged AI-readable, not propagated) so one failed
  // interaction does not terminate `test_runForever` = does not restart
  // the runner. Outside the span the default behaviour is preserved: a
  // genuine setUp/launch failure still fails the test loudly.
  override func record(_ issue: XCTIssue) {
    if HandlerSpanFlag.shared.inSpan {
      let desc = issue.compactDescription
      FileHandle.standardError.write(
        Data("smix-runner: swallowed in-handler XCTIssue: \(desc)\n".utf8))
      // Sniff "Application X is not running" issues and
      // mark the bundle-id in the app-alive cache. Task-local read
      // works here because record(_:) is called synchronously from
      // the XCUITest span running under the current request's task
      // scope. Parse conservatively (bundle-id-shaped substring
      // between "Application " and " is not running"); anything not
      // matching is a no-op.
      if let range = desc.range(of: "Application "),
         let end = desc.range(of: " is not running"),
         range.upperBound < end.lowerBound,
         let cache = SmixRunnerServer.currentAppAliveCache {
        let bundleId = String(desc[range.upperBound..<end.lowerBound])
          .trimmingCharacters(in: .whitespaces)
        if !bundleId.isEmpty && bundleId.contains(".") {
          Task {
            await cache.markDead(bundleId: bundleId)
            await cache.noteReprobeAttempted()
            // Adaptive re-probe. During the 20 s dead
            // window, poll XCUIApplication.state every 3 s. On the
            // first observation of `.runningForeground` (or any
            // "not notRunning" state), invalidate the cache early
            // so a slow-bootstrap app doesn't sit blocked for the
            // full 20 s while it's actually alive again.
            //
            // Bounded to 6 iterations (18 s) — matches the cache
            // window minus one probe interval for slack. If the
            // app is still `.notRunning` after 6 probes the cache
            // expires naturally.
            //
            // Every observable exit path advances a
            // counter (noteReprobeInvalidatedEarly / Succeeded /
            // ExhaustedWindow) so /diagnostic/dump can prove whether
            // this fired, hit, or timed out. A stderr log line alone
            // cannot: a grep returning zero does not distinguish these
            // states from a dropped log line.
            var iterationsRun = 0
            for _ in 0..<6 {
              try? await Task.sleep(nanoseconds: 3_000_000_000)
              iterationsRun += 1
              // Cache may have been invalidated by /session/open or
              // /sim/launch during the wait; check before probing.
              if !(await cache.isSuppressed(bundleId: bundleId)) {
                await cache.noteReprobeInvalidatedEarly()
                return
              }
              let target = XCUIApplication(bundleIdentifier: bundleId)
              let state = await SmixRunnerServer.onMain { target.state }
              if state != .notRunning && state != .unknown {
                await cache.markAlive(bundleId: bundleId)
                await cache.noteReprobeSucceeded()
                FileHandle.standardError.write(
                  Data("smix-runner: app-alive cache re-probe hit \(bundleId) state=\(state.rawValue); early invalidate\n".utf8))
                return
              }
            }
            if iterationsRun == 6 {
              await cache.noteReprobeExhaustedWindow()
            }
          }
        }
      }
      return
    }
    super.record(issue)
  }

  // There is deliberately no UI-interruption monitor here. An earlier one
  // tapped the affirmative button of every two-button SpringBoard alert
  // exposing a `cancel-button` AX attribute. That bypassed the
  // `/system-popups` decision layer: deciding which button to press
  // belongs to the upper layer, never to the driver.
  //
  // e2e does not depend on such a monitor: `popup_decided =
  // rn-window-dismiss` runs entirely through the core `/system-popups`
  // sense path plus the `/tap` act path, with the AI / e2e author making
  // the decision. Settings and acceptance flows never trigger a
  // two-button alert, so the monitor was inert there anyway. Its absence
  // keeps the runner's sense / decide / act layering free of a hidden
  // actor.

  func test_runForever() async throws {
    // The modal overlay is installed permanently by the ObjC
    // `SmixA11ySwizzle.m` `+load`, which runs at the dyld stage — earlier
    // than this test entry point. The Swift `AXClientSwizzler` is only the
    // maxDepth fallback entry (the ViewHierarchyHandler
    // IllegalArgumentError path) and is never actively installed on the
    // happy path. This mirrors maestro `cli-2.2.0`, which runs the same
    // two mechanisms in parallel.

    // EventRecorder swizzle gated by `SMIX_RECORD_ENABLED` env.
    // SMIX_ prefixed env vars are forwarded by Xcode via the TEST_RUNNER_
    // prefix convention (same forwarding mechanism as TEST_RUNNER_SMIX_RUNNER_
    // LAUNCH_ARGS). Default off → install never runs → v1.x stable runner
    // path is byte-identical (no extra method_setImplementation, no extra
    // memory residence, no buffer accumulation).
    let recordEnabled = ProcessInfo.processInfo.environment["SMIX_RECORD_ENABLED"] == "1"
    if recordEnabled {
      EventRecorder.shared.installSwizzle()
    }

    // C2 target app: Settings (Calculator not preinstalled on iOS 26 sim runtime).
    // R4.d (audit #6) — launchArguments resolved from
    // `SMIX_RUNNER_LAUNCH_ARGS` env (JSON array literal) via
    // LaunchArgsResolver. Empty/missing/malformed env → empty array
    // = app's natural locale. e2e wanting English locale injects
    // `TEST_RUNNER_SMIX_RUNNER_LAUNCH_ARGS=
    // ["-AppleLanguages","(en)","-AppleLocale","en_US"]` (same
    // TEST_RUNNER_ prefix convention as TargetBundleResolver /
    // LaunchModeResolver). Pre-R4 hard-coded the en literal which
    // hijacked locale unconditionally.
    let bundleId = TargetBundleResolver.resolve(env: ProcessInfo.processInfo.environment)
    let app = XCUIApplication(bundleIdentifier: bundleId)
    app.launchArguments = LaunchArgsResolver.resolve(
      env: ProcessInfo.processInfo.environment
    )
    // `test_runForever` is an XCTest test method; XCTest
    // guarantees test methods execute on the main queue, so `.launch()`
    // / `.activate()` here are on-main by construction (no explicit
    // MainActor hop needed). Any XCUITest mutation added inside this
    // setup block inherits the same guarantee. Handlers below use
    // `resolveApp()` (async) with SmixRunnerServer.onMain instead.
    switch LaunchModeResolver.resolve(env: ProcessInfo.processInfo.environment) {
    case .launch: app.launch()
    case .activate: app.activate()
    }

    let bindings = RunnerAppBindings.make(app: app, bundleId: bundleId)
    let resolveApp = bindings.resolveApp
    let store = bindings.store
    let actions = RunnerActions(app: app, bundleId: bundleId, resolveApp: resolveApp, cachedAppFrame: bindings.cachedAppFrame)

    // R5.b (audit Med-11) — runner bind port resolved from
    // `SMIX_RUNNER_PORT` env (Xcode strips `TEST_RUNNER_` prefix) via
    // `RunnerPortResolver`. Empty/missing → default 22087. cell-pool
    // N>1 was structurally broken pre-R5.b because every cell shared
    // port 22087; now each cell ships its own TEST_RUNNER_SMIX_RUNNER_PORT
    // through `buildRunnerLaunchSpec`.
    let resolvedPort = RunnerPortResolver.resolve(
      env: ProcessInfo.processInfo.environment
    )
    // Mark boot time so `/diagnostic/dump` can report
    // runner uptime.
    let bootAt: Date = Date()
    let server = SmixRunnerServer()

    /// Session idle timeout (seconds). Tightened from
    /// the aspirational 120 s pre-implementation window down to 60 s
    /// so SIGKILL-orphaned client sessions vanish within a minute.
    let sessionIdleTimeoutSec: TimeInterval = 60.0
    /// How often the idle-close sweep runs.
    let sessionIdleSweepIntervalSec: TimeInterval = 15.0
    // Background idle-close sweep. Detached task lives
    // for the lifetime of the runner. Every `sessionIdleSweepIntervalSec`
    // seconds it enumerates the session table and closes any entry
    // whose `lastAccessedAt` is older than `sessionIdleTimeoutSec`.
    // SIGKILL-orphaned client sessions (client vanished without POST
    // /session/close) vanish within 60-75 s instead of lingering
    // until runner restart.
    Task.detached { @Sendable in
      while !Task.isCancelled {
        try? await Task.sleep(nanoseconds: UInt64(sessionIdleSweepIntervalSec * 1_000_000_000))
        store.reap(sessionIdleTimeoutSec: sessionIdleTimeoutSec)
      }
    }

    // Extract the app-alive cache so the diagnostic handler can
    // direct-capture it rather than read the task-local. Reading the
    // task-local reports `aliveCache: null`: FlyingFox's per-request task
    // spawn does not inherit the `withValue` scope wrapping
    // `server.run()`, so `SmixRunnerServer.currentAppAliveCache` is nil at
    // request time. Capturing the reference in the closure sidesteps that.
    let localAppAliveCache = AppAliveCache(ttlMs: 20_000)

    let lifecycleCounters = LifecycleCounters()
    let lastInteractiveIdsBox = LastInteractiveIdsBox()

    try await server.runForever(
      port: resolvedPort,
      tapHandler: actions.tapHandler,
      snapshotHandler: actions.snapshotHandler,
      fillHandler: actions.fillHandler,
      clearHandler: actions.clearHandler,
      pressKeyHandler: actions.pressKeyHandler,
      findHandler: actions.findHandler,
      systemPopupsHandler: actions.systemPopupsHandler,
      systemPopupActionHandler: actions.systemPopupActionHandler,
      foregroundHandler: actions.foregroundHandler,
      backHandler: actions.backHandler,
      swipeOnceHandler: actions.swipeOnceHandler,
      hideKeyboardHandler: actions.hideKeyboardHandler,
      inputTextHandler: actions.inputTextHandler,
      tapAtCoordHandler: actions.tapAtCoordHandler,
      hittableHandler: actions.hittableHandler,
      tapByIdHandler: actions.tapByIdHandler,
      findTextByOcrHandler: actions.findTextByOcrHandler,
      screenshotHandler: actions.screenshotHandler,
      swipeAtCoordHandler: actions.swipeAtCoordHandler,
      pinchHandler: actions.pinchHandler,
      dragHandler: actions.dragHandler,
      setOrientationHandler: actions.setOrientationHandler,
      crownHandler: actions.crownHandler,
      recordHandlers: recordEnabled ? SmixRunnerServer.RecordHandlers(
        start: {
          EventRecorder.shared.installSwizzle(appBundleId: bundleId)
          EventRecorder.shared.start()
        },
        stop: {
          return EventRecorder.shared.stop()
        },
        poll: {
          return EventRecorder.shared.drain()
        }
      ) : nil,
      sessionHandlers: bindings.sessionHandlers(
        bootAt: bootAt, localAppAliveCache: localAppAliveCache, lifecycleCounters: lifecycleCounters,
        lastInteractiveIdsBox: lastInteractiveIdsBox),
      // Per-session `/system-popups` 500 ms floor. Hard-
      // wired at 500 ms because the failure mode is a runaway poll
      // loop (~1.7 QPS × 6 XCUIQuery); no consumer benefit at faster
      // than 500 ms cadence and the arbitration cost is decisive.
      popupPacer: PopupPacer(floorMs: 500),
      // 20 s app-alive suppression window after an observed XCTIssue
      // about the target app. The cache is instantiated into a named
      // local `localAppAliveCache` so the diagnostic handler can
      // direct-capture it, rather than reading it via the task-local —
      // which does not propagate through FlyingFox's per-request spawn.
      appAliveCache: localAppAliveCache,
      // Initially `.healthy`; downgraded by the runner
      // supervisor as it observes SimRenderServer / xcodebuild
      // signals or by handlers that catch specific error shapes.
      simHealthPublisher: SimHealthPublisher(initial: .healthy),
      unavailableReasonInferer: actions.unavailableReasonInferer,
      appRunningWaiter: actions.appRunningWaiter,
      softCycleHandler: actions.softCycleHandler,
      coordinateSpaceHandler: actions.coordinateSpaceHandler,
      keyboardStateHandler: actions.keyboardStateHandler
    )
  }
}
