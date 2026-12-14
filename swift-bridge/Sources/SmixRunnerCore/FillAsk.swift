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
  /// host owns it.
  public static func ask(from root: [String: Any], text: String, clearFirst: Bool) throws -> Ask {
    var ask = Ask(text: text, clearFirst: clearFirst)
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
    ask.readInterval = try millis(root, "readIntervalMs") ?? 0.1
    ask.readBound = try millis(root, "readBoundMs") ?? 3
    ask.clearBound = try millis(root, "clearBoundMs") ?? 2
    let focusBound = try millis(root, "focusBoundMs")
    switch root["tapped"] {
    case nil, is NSNull: break
    case let t as [String: Any]:
      let identifier = try optionalString(t, "identifier")
      let label = try optionalString(t, "label")
      guard identifier != nil || label != nil else {
        throw Refused(reason: "tapped names no identifier and no label")
      }
      guard let focusBound else { throw Refused(reason: "focusBoundMs is required with tapped") }
      ask.tapped = FocusInTarget.Tapped(identifier: identifier, label: label)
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
