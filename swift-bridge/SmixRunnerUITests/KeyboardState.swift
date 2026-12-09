import SmixRunnerCore
import XCTest

extension FocusedIdentifier {
  /// The first node of `snap`, depth first, whose `key` reads true.
  static func firstNode(in snap: XCUIElementSnapshot, where key: String) -> AnyObject? {
    func walk(_ node: AnyObject) -> AnyObject? {
      if (node.value(forKey: key) as? Bool) == true { return node }
      for kid in (node.value(forKey: "children") as? [AnyObject]) ?? [] {
        if let hit = walk(kid) { return hit }
      }
      return nil
    }
    return walk(snap as AnyObject)
  }
}

extension RunnerActions {
  /// GET /keyboard-state. Nil anywhere but an iPhone or iPad, and the
  /// route is then not registered: a television's focus is its remote's,
  /// and a watch and a headset have no hardware keyboard this runner reads.
  var keyboardStateHandler: SmixRunnerServer.KeyboardStateHandler? {
    #if os(iOS)
    return {
      let app = await resolveApp()
      return await smixKeyboardState(of: app)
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

/// The keyboard's state and the focused element of `app`: the one the focus
/// system has focus on, else the first responder. Read from one snapshot.
func smixKeyboardState(of app: XCUIApplication) async -> KeyboardStateRoute.Reading {
  guard let connected = smixHardwareKeyboardConnected() else {
    return .unreadable(
      "GraphicsServices has no GSEventIsHardwareKeyboardAttached on this system, so the "
        + "runner cannot ask whether a hardware keyboard is connected")
  }
  // a snapshot of an app in the background waits 30 s for its window
  let inFront = await SmixRunnerServer.onMain { app.state == .runningForeground }
  guard inFront else { return .read(hardwareKeyboardConnected: connected, focused: nil) }
  let focused = smixGuarded("keyboard-state") { () -> KeyboardStateRoute.Focused? in
    guard let snap = try? app.snapshot(),
      let node = FocusedIdentifier.firstNode(in: snap, where: "hasFocus")
        ?? FocusedIdentifier.firstNode(in: snap, where: "hasKeyboardFocus")
    else { return nil }
    return KeyboardStateRoute.Focused(
      identifier: (node.value(forKey: "identifier") as? String) ?? "",
      label: (node.value(forKey: "label") as? String) ?? "",
      elementTypeRawValue: (node.value(forKey: "elementType") as? NSNumber)?.uintValue ?? 1)
  } ?? nil
  return .read(hardwareKeyboardConnected: connected, focused: focused)
}
#endif
