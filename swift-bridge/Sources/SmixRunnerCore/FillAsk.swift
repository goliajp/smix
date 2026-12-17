import Foundation

extension FillSequence {
  /// A request key the runner cannot use, named in `reason`.
  public struct Refused: Error, Equatable {
    public let reason: String
  }

  /// The keys `/fill`, `/clear` and `/input-text` share: what the field is to
  /// read, the secret flag, the read bounds, and what the host tapped with
  /// the bound of the wait for the focus. Absent or null: none, or the
  /// defaults 100, 3000 and 2000 ms. The focus bound has no default: the
  /// host owns it. `keyEvents` is the route's `Input-Dispatch-Mode: key-events`.
  public static func ask(
    from root: [String: Any], text: String, clearFirst: Bool, keyEvents: Bool = false
  ) throws -> Ask {
    var ask = Ask(text: text, clearFirst: clearFirst, keyEvents: keyEvents)
    switch root["reads"] {
    case nil, is NSNull: break
    case let s as String: ask.reads = s
    default: throw Refused(reason: "reads not string")
    }
    switch root["secret"] {
    case nil, is NSNull: break
    case let b as Bool: ask.secret = b
    default: throw Refused(reason: "secret not bool")
    }
    ask.readInterval = try readInterval(root)
    ask.readBound = try millis(root, "readBoundMs") ?? 3
    ask.clearBound = try millis(root, "clearBoundMs") ?? 2
    let focusBound = try millis(root, "focusBoundMs")
    switch root["tapped"] {
    case nil, is NSNull: break
    case let t as [String: Any]:
      let identifier = try optionalString(t, "identifier")
      let label = try optionalString(t, "label")
      let point = try normalisedPoint(t["point"])
      guard identifier != nil || label != nil || point != nil else {
        throw Refused(reason: "tapped names no identifier, no label and no point")
      }
      guard let focusBound else { throw Refused(reason: "focusBoundMs is required with tapped") }
      ask.tapped = FocusInTarget.Tapped(identifier: identifier, label: label, point: point)
      ask.focusBound = focusBound
    default: throw Refused(reason: "tapped not object")
    }
    return ask
  }

  /// A whole number of milliseconds, 0 or more, as seconds; nil when absent.
  private static func millis(_ root: [String: Any], _ key: String) throws -> TimeInterval? {
    switch root[key] {
    case nil, is NSNull: return nil
    case let v as NSNumber where CFGetTypeID(v) != CFBooleanGetTypeID()
      && v.doubleValue >= 0 && v.doubleValue == v.doubleValue.rounded():
      return v.doubleValue / 1000
    default: throw Refused(reason: "\(key) not a whole number of milliseconds, 0 or more")
    }
  }

  /// The pause between reads: a whole number of milliseconds from 1 to 1000, as seconds; 0.1 when absent.
  private static func readInterval(_ root: [String: Any]) throws -> TimeInterval {
    switch root["readIntervalMs"] {
    case nil, is NSNull: return 0.1
    case let v as NSNumber where CFGetTypeID(v) != CFBooleanGetTypeID()
      && v.doubleValue >= 1 && v.doubleValue <= 1000 && v.doubleValue == v.doubleValue.rounded():
      return v.doubleValue / 1000
    default: throw Refused(reason: "readIntervalMs not a whole number of milliseconds from 1 to 1000")
    }
  }

  /// `tapped.point`: two numbers from 0 to 1, or absent.
  private static func normalisedPoint(_ v: Any?) throws -> [Double]? {
    switch v {
    case nil, is NSNull: return nil
    case let pair as [Any] where pair.count == 2:
      let xy = pair.compactMap { n -> Double? in
        guard let n = n as? NSNumber, CFGetTypeID(n) != CFBooleanGetTypeID() else { return nil }
        return (0...1).contains(n.doubleValue) ? n.doubleValue : nil
      }
      if xy.count == 2 { return xy }
    default: break
    }
    throw Refused(reason: "tapped.point not two numbers from 0 to 1")
  }

  // an empty name would be looked for as `identifier == ""`, which every
  // element without an identifier matches, the app's window among them
  private static func optionalString(_ obj: [String: Any], _ key: String) throws -> String? {
    switch obj[key] {
    case nil, is NSNull: return nil
    case let s as String where s.isEmpty: throw Refused(reason: "tapped.\(key) is empty")
    case let s as String: return s
    default: throw Refused(reason: "tapped.\(key) not string")
    }
  }
}

extension KeyboardRoute {
  public struct ClearRequest: Equatable, Sendable {
    public let selector: Selector
    public let ask: FillSequence.Ask
    public init(selector: Selector, ask: FillSequence.Ask? = nil) {
      self.selector = selector
      self.ask = ask ?? FillSequence.Ask(text: "", clearFirst: true)
    }
  }

  static func ask(_ root: [String: Any], text: String, clearFirst: Bool, keyEvents: Bool = false)
    throws -> FillSequence.Ask
  {
    do {
      return try FillSequence.ask(from: root, text: text, clearFirst: clearFirst, keyEvents: keyEvents)
    }
    catch let refused as FillSequence.Refused { throw DecodeError.wrongType(refused.reason) }
  }
}

extension KeyboardRoute.DecodeError {
  /// The bad request's `reason`: a wrong type's own words, as they are.
  public var reason: String {
    if case .wrongType(let why) = self { return why }
    return "\(self)"
  }
}
