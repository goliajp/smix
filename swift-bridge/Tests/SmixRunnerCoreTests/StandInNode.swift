import Foundation

@testable import SmixRunnerCore

/// A snapshot node for `FocusInTarget`, read through a test `Reader` that
/// counts what it is asked.
final class StandInNode: NSObject {
  let identifier: String
  let label: String
  let type: UInt
  let frame: [Double]
  let value: String?
  let placeholder: String?
  let focused: Bool
  let casts: Bool
  let kids: [StandInNode]

  init(
    id: String = "", label: String = "", type: UInt = 1, frame: [Double] = [0, 0, 390, 844],
    value: String? = nil, placeholder: String? = nil, focused: Bool = false, casts: Bool = true,
    _ kids: [StandInNode] = []
  ) {
    self.identifier = id
    self.label = label
    self.type = type
    self.frame = frame
    self.value = value
    self.placeholder = placeholder
    self.focused = focused
    self.casts = casts
    self.kids = kids
  }

  /// The six attributes, as the read of the node would carry them.
  var raw: TextLanded.RawField {
    .init(typeNumber: type, identifier: identifier, label: label, frame: frame, value: value,
          placeholder: placeholder)
  }

  /// How often each closure of the reader was asked, by name, and of which nodes.
  final class Asked {
    var count: [String: Int] = [:]
    var nodes: [ObjectIdentifier] = []
    func note(_ key: String, _ node: AnyObject) {
      count[key, default: 0] += 1
      if !nodes.contains(ObjectIdentifier(node)) { nodes.append(ObjectIdentifier(node)) }
    }
  }

  static func reader(_ asked: Asked = Asked()) -> FocusInTarget.Reader {
    func n(_ o: AnyObject) -> StandInNode { o as! StandInNode }
    return FocusInTarget.Reader(
      hasKeyboardFocus: { asked.note("hasKeyboardFocus", $0); return n($0).focused },
      identifier: { asked.note("identifier", $0); return n($0).identifier },
      label: { asked.note("label", $0); return n($0).label },
      typeNumber: { asked.note("typeNumber", $0); return n($0).type },
      frame: { asked.note("frame", $0); return n($0).frame },
      children: { asked.note("children", $0); return n($0).kids },
      value: { asked.note("value", $0); return n($0).value },
      placeholder: { asked.note("placeholder", $0); return n($0).placeholder },
      casts: { asked.note("casts", $0); return n($0).casts })
  }
}
