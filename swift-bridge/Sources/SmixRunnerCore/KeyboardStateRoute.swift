import FlyingFox
import Foundation

// GET /keyboard-state → 200, and it touches nothing.
//
// Whether a hardware keyboard is connected decides what a key press is: with
// one connected the software keyboard never shows and Tab, Escape and the
// arrows are keys the app's focus system answers; without one they are keys
// the software keyboard does not have. A host cannot see that state from
// outside the device, and it cannot see which element the focus system has
// focus on either — `/tree` marks it, at the price of the whole tree. This
// answers both in one read, so a host can choose how to send a key and say
// afterwards what the key moved.
public enum KeyboardStateRoute {
  /// The element that holds the focus.
  public struct Focused: Equatable, Sendable {
    public let identifier: String
    public let label: String
    public let elementTypeRawValue: UInt
    public init(identifier: String, label: String, elementTypeRawValue: UInt) {
      self.identifier = identifier
      self.label = label
      self.elementTypeRawValue = elementTypeRawValue
    }
  }

  /// What the runner read on the device.
  public enum Reading: Equatable, Sendable {
    /// `focused` is the element the focus system has focus on, else the
    /// one with keyboard focus, else nil — also nil when the app is not in
    /// front or its elements could not be read.
    case read(hardwareKeyboardConnected: Bool, focused: Focused?)
    /// The device could not be asked whether a keyboard is connected.
    /// Not the same answer as "not connected", so it is not given as one.
    case unreadable(String)
  }

  public static func response(_ reading: Reading, onSimulator: Bool, udid: String?) -> HTTPResponse {
    switch reading {
    case let .read(connected, focused):
      return envelope(
        .ok,
        body(
          hardwareKeyboardConnected: connected, onSimulator: onSimulator, udid: udid,
          focused: focused))
    case let .unreadable(why):
      return unreadable(why)
    }
  }

  public static func body(
    hardwareKeyboardConnected: Bool, onSimulator: Bool, udid: String?, focused: Focused?
  ) -> Data {
    let focusedValue: Any
    if let focused {
      focusedValue = [
        "identifier": focused.identifier,
        "label": focused.label,
        "role": TreeRoute.elementTypeName(focused.elementTypeRawValue),
      ] as [String: String]
    } else {
      focusedValue = NSNull()
    }
    let root: [String: Any] = [
      "ok": true,
      "hardwareKeyboard": hardwareKeyboardConnected ? "connected" : "not-connected",
      "device": onSimulator ? "simulator" : "physical",
      "udid": udid.map { $0 as Any } ?? NSNull(),
      "focused": focusedValue,
    ]
    return try! JSONSerialization.data(withJSONObject: root, options: [.sortedKeys])
  }

  /// The refusal when the state could not be read: 500, the name, and the
  /// reason in `saw` where the host reads it.
  public static func unreadable(_ saw: String) -> HTTPResponse {
    let root: [String: Any] = ["ok": false, "error": "keyboard_state_unreadable", "saw": saw]
    return envelope(
      .internalServerError,
      try! JSONSerialization.data(withJSONObject: root, options: [.sortedKeys]))
  }

  private static func envelope(_ status: HTTPStatusCode, _ body: Data) -> HTTPResponse {
    HTTPResponse(statusCode: status, headers: [.contentType: "application/json"], body: body)
  }
}

extension SmixRunnerServer {
  /// GET /keyboard-state handler. Reads the target app and the device;
  /// presses nothing, focuses nothing.
  public typealias KeyboardStateHandler = @Sendable () async -> KeyboardStateRoute.Reading
}
