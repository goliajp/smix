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
    /// one with keyboard focus, else nil. `focusRead` says whether the
    /// app's elements were read for it: false when the request skipped
    /// the read, the app is not in front, or its snapshot failed — a nil
    /// `focused` is then "not read", not "nothing is focused".
    case read(hardwareKeyboardConnected: Bool, focused: Focused?, focusRead: Bool)
    /// The device could not be asked whether a keyboard is connected.
    /// Not the same answer as "not connected", so it is not given as one.
    case unreadable(String)
  }

  /// What reading the focused element came to.
  public enum FocusReading: Equatable, Sendable {
    /// The request asked for the keyboard's state alone.
    case skipped
    /// The app is not in front: a snapshot of it would wait for its window.
    case notInFront
    /// The snapshot could not be taken, or reading it raised.
    case snapshotFailed
    /// The snapshot was read; nil when nothing in it holds the focus.
    case read(Focused?)
  }

  /// The reading for a keyboard that could be asked. Only a snapshot that
  /// was read says `focusRead`: nothing focused and focus not read are two
  /// answers, and a host that took the second for the first would say a
  /// key left the focus where it was.
  public static func reading(hardwareKeyboardConnected: Bool, focus: FocusReading) -> Reading {
    switch focus {
    case .skipped, .notInFront, .snapshotFailed:
      return .read(
        hardwareKeyboardConnected: hardwareKeyboardConnected, focused: nil, focusRead: false)
    case let .read(focused):
      return .read(
        hardwareKeyboardConnected: hardwareKeyboardConnected, focused: focused, focusRead: true)
    }
  }

  /// Whether a request reads the focused element: every one but
  /// `?focused=skip`. The read costs a snapshot of the app — under a modal,
  /// over a second — and a caller that only chooses how to send a key
  /// needs the keyboard's state alone.
  public static func readsFocus(query focused: String?) -> Bool {
    focused != "skip"
  }

  public static func response(_ reading: Reading, onSimulator: Bool, udid: String?) -> HTTPResponse {
    switch reading {
    case let .read(connected, focused, focusRead):
      return envelope(
        .ok,
        body(
          hardwareKeyboardConnected: connected, onSimulator: onSimulator, udid: udid,
          focused: focused, focusRead: focusRead))
    case let .unreadable(why):
      return unreadable(why)
    }
  }

  public static func body(
    hardwareKeyboardConnected: Bool, onSimulator: Bool, udid: String?, focused: Focused?,
    focusRead: Bool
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
      "focusRead": focusRead,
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
  /// GET /keyboard-state handler. Reads the device and, when `readFocus`,
  /// the target app; presses nothing, focuses nothing.
  public typealias KeyboardStateHandler =
    @Sendable (_ readFocus: Bool) async -> KeyboardStateRoute.Reading
}
