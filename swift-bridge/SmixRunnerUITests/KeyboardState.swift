import SmixRunnerCore
import XCTest

extension RunnerActions {
  /// GET /keyboard-state. Nil anywhere but an iPhone or iPad, and the
  /// route is then not registered: a television's focus is its remote's,
  /// and a watch and a headset have no hardware keyboard this runner reads.
  var keyboardStateHandler: SmixRunnerServer.KeyboardStateHandler? {
    #if os(iOS)
    return { readFocus in
      guard let connected = smixHardwareKeyboardConnected() else {
        return .unreadable(
          "GraphicsServices has no GSEventIsHardwareKeyboardAttached on this system, so the "
            + "runner cannot ask whether a hardware keyboard is connected")
      }
      // without the focus the app is not asked for anything
      guard readFocus else {
        return KeyboardStateRoute.reading(hardwareKeyboardConnected: connected, focus: .skipped)
      }
      let app = await resolveApp()
      return KeyboardStateRoute.reading(
        hardwareKeyboardConnected: connected, focus: await smixFocusReading(of: app))
    }
    #else
    return nil
    #endif
  }
}

#if os(iOS)
/// Whether a hardware keyboard is connected to this device, or nil when the
/// device could not be asked. The only place that names where the answer
/// comes from: GraphicsServices' own question, reached by dlsym.
func smixHardwareKeyboardConnected() -> Bool? {
  typealias Attached = @convention(c) () -> UInt8
  guard
    let graphicsServices = dlopen(
      "/System/Library/PrivateFrameworks/GraphicsServices.framework/GraphicsServices", RTLD_NOW),
    let symbol = dlsym(graphicsServices, "GSEventIsHardwareKeyboardAttached")
  else { return nil }
  return unsafeBitCast(symbol, to: Attached.self)() != 0
}

/// The focused element of `app`: the one the focus system has focus on,
/// else the first responder. One snapshot, walked once.
func smixFocusReading(of app: XCUIApplication) async -> KeyboardStateRoute.FocusReading {
  // a snapshot of an app in the background waits 30 s for its window
  let inFront = await SmixRunnerServer.onMain { app.state == .runningForeground }
  guard inFront else { return .notInFront }
  let read = smixGuarded("keyboard-state") { () -> KeyboardStateRoute.FocusReading in
    guard let snap = try? app.snapshot() else { return .snapshotFailed }
    let hits = FocusedIdentifier.nodes(in: snap)
    guard let node = hits.focusSystem ?? hits.firstResponder else { return .read(nil) }
    return .read(
      KeyboardStateRoute.Focused(
        identifier: FocusWalk.identifier(of: node),
        label: (node.value(forKey: "label") as? String) ?? "",
        elementTypeRawValue: (node.value(forKey: "elementType") as? NSNumber)?.uintValue ?? 1))
  }
  return read ?? .snapshotFailed
}
#endif
