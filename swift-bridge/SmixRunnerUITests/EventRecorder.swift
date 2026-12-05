import Darwin
import Foundation
import ObjectiveC.runtime
import SmixRunnerCore

// AX-event capture via a swizzle of `XCAXClient_iOS.
// handleAccessibilityNotification:fromElement:payload:`. Same pattern as
// `SmixA11ySwizzle.m`'s `+load` swizzle: method_setImplementation (not
// exchange), the original IMP stashed in a C function pointer, and the
// swizzled IMP forwarding to Apple's original handler through that pointer
// (direct IMP call via unsafeBitCast, no msgSend) so XCAXClient internals
// continue to run unimpaired. The recorder is purely additive — when the
// SMIX_RECORD_ENABLED env var is not "1", `installSwizzle()` is never
// called and the swizzle is never installed, leaving every non-recording
// code path untouched.
//
// Selector note: maestro cli-2.2.0's copied `XCAXClient_iOS.h` lists
// `handleAccessibilityNotification:withPayload:` (2-arg). That selector
// does NOT exist on iOS 26.5's live `XCAXClient_iOS` class
// (`class_getInstanceMethod` returns nil). The class DOES carry
// `handleAccessibilityNotification:fromElement:payload:` (3-arg: int
// code + id element + id payload) and the cleaner block-API
// `addObserverForAXNotification:handler:`. The maestro header dump appears
// to be from an older iOS SDK; the swizzle target here is the real name on
// the live iOS 26.5 class, found via a runtime `class_copyMethodList` dump.
//
// Two C functions exported by the XCTAutomationSupport framework binary
// (they are absent from maestro's copied headers, so read the binary's
// symbol table rather than those headers):
//   T _XCGetWrappedAXUIElementFromNotificationPayload
//   T _XCTStringFromAXNotification
// Both are reached via dlsym against RTLD_DEFAULT (the `-2` sentinel, same
// pattern as SmixIndigoHID/IOHIDDigitizerTap.swift) rather than being
// hard-linked. `XCTStringFromAXNotification(int code)` returns the named
// Apple constant ("kAXHIDEventReceivedNotification" /
// "kAXFirstResponderChangedNotification" / "kAXUserTestingNotification"
// etc) used for kind classification.
// `XCGetWrappedAXUIElementFromNotificationPayload(id payload)` wraps the
// binary `_NSInlineData` payload into an `XCAccessibilityElement` instance
// for introspection of identifier / label / placeholderValue / value /
// frame / elementType.

@objc(SmixEventRecorderStandin)
final class SmixEventRecorderStandin: NSObject {
  // Direct IMP lookup: `class_getMethodImplementation(Standin.self,
  // swizzledSel)` pulls the static IMP — the same trick AXClientStandin uses
  // to dodge msgSend re-validation when the receiver class is XCAXClient_iOS
  // (which has never had `swizzledHandle:fromElement:payload:` registered).
  //
  // Signature taken from the live iOS 26.5 runtime via
  // `class_copyMethodList`: `handleAccessibilityNotification:fromElement:
  // payload:` is 3-arg `(int code, id element, id payload)` → Void.
  @objc func swizzledHandle(_ code: Int, fromElement element: Any?, payload: Any?) {
    EventRecorder.shared.captureFromSwizzle(code: code, element: element, payload: payload)
    // Forward to Apple's original implementation via the C function pointer
    // saved at install time. Mirrors SmixA11ySwizzle.m's direct-IMP,
    // zero-msgSend forwarding pattern.
    if let imp = EventRecorder.shared.originalHandleIMP {
      typealias HandleIMP = @convention(c) (NSObject, Selector, Int, Any?, Any?) -> Void
      let fn = unsafeBitCast(imp, to: HandleIMP.self)
      let selector = NSSelectorFromString("handleAccessibilityNotification:fromElement:payload:")
      // `self` here is the XCAXClient_iOS instance the IMP was originally
      // bound to (swizzle installed on its class method table) — Apple's
      // handler reads `self` as XCAXClient and runs its internal dispatch
      // (e.g., re-broadcast to subscribers, internal state machine).
      fn(self, selector, code, element, payload)
    }
  }
}

final class EventRecorder: @unchecked Sendable {
  static let shared = EventRecorder()

  // Captured at install time so the swizzled IMP can forward to Apple's
  // original handler. Stored as `IMP` (= function pointer); unsafeBitCast
  // is done at each call site to keep the typealias local.
  fileprivate var originalHandleIMP: IMP?

  // Whether the recorder is actively accumulating events. start() flips on,
  // stop() flips off. The swizzle stays installed across start/stop cycles
  // (install is idempotent); inactive recorder discards events but still
  // forwards to Apple's handler.
  private var active: Bool = false
  private var events: [RecordedEvent] = []
  private var appBundleIdHint: String?
  private let lock = NSLock()
  private static let installLock = NSLock()
  private static var installed = false

  // Force the Standin into the ObjC runtime table BEFORE installSwizzle
  // tries `class_getMethodImplementation(Standin.self, ...)`. Same eager
  // realization trick AXClientSwizzler uses.
  fileprivate static let standin: SmixEventRecorderStandin = SmixEventRecorderStandin()

  func installSwizzle(appBundleId: String? = nil) {
    Self.installLock.lock()
    defer { Self.installLock.unlock() }
    if let appBundleId {
      lock.lock(); appBundleIdHint = appBundleId; lock.unlock()
    }
    if Self.installed { return }
    _ = Self.standin
    guard let target = NSClassFromString("XCAXClient_iOS") else {
      FileHandle.standardError.write(
        Data("smix-runner: EventRecorder: XCAXClient_iOS not found, skipping\n".utf8))
      return
    }
    let origSel = NSSelectorFromString("handleAccessibilityNotification:fromElement:payload:")
    guard let origMethod = class_getInstanceMethod(target, origSel) else {
      FileHandle.standardError.write(
        Data("smix-runner: EventRecorder: handleAccessibilityNotification:fromElement:payload: not found, dumping XCAXClient_iOS methods\n".utf8))
      Self.dumpInstanceMethods(of: target, label: "XCAXClient_iOS")
      return
    }
    let replaceSel = #selector(SmixEventRecorderStandin.swizzledHandle(_:fromElement:payload:))
    guard let replaceIMP = class_getMethodImplementation(
      SmixEventRecorderStandin.self, replaceSel
    ) else {
      FileHandle.standardError.write(
        Data("smix-runner: EventRecorder: swizzled IMP lookup failed\n".utf8))
      return
    }
    originalHandleIMP = method_setImplementation(origMethod, replaceIMP)
    Self.installed = true
    FileHandle.standardError.write(
      Data("smix-runner: EventRecorder: handleAccessibilityNotification swizzle installed\n".utf8))
    Self.sweepNotificationNames()
    Self.registerForUIEventNotifications(target: target)
  }

  // Flip the active flag + reset the buffer. The swizzle stays installed
  // (cheap to leave on; only `active` gates the append).
  func start() {
    lock.lock()
    active = true
    events = []
    lock.unlock()
  }

  // Flip inactive + return the accumulated events. The caller
  // (RecordHandlers' stop closure) emits them over the wire.
  func stop() -> [RecordedEvent] {
    lock.lock()
    active = false
    let out = events
    events = []
    lock.unlock()
    return out
  }

  // Snapshot current events, clear, leave `active` unchanged. Used by
  // the host poller (GET /record/poll) for streaming reads during a
  // long record session without losing in-flight events between polls.
  func drain() -> [RecordedEvent] {
    lock.lock()
    let out = events
    events = []
    lock.unlock()
    return out
  }

  fileprivate func captureFromSwizzle(code: Int, element: Any?, payload: Any?) {
    lock.lock()
    let recording = active
    let bundleId = appBundleIdHint
    lock.unlock()
    if !recording { return }
    let event = Self.makeEvent(code: code, element: element, payload: payload, appBundleId: bundleId)
    lock.lock()
    events.append(event)
    lock.unlock()
  }

}
