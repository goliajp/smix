import Foundation

/// Whether the text typed into a field is what the field reads, judged from
/// reads of the element that holds the keyboard focus.
public enum TextLanded {
  /// The attributes of one snapshot node, as read: the only input a `Read` of a present element is built from.
  public struct RawField: Equatable, Sendable {
    /// XCUIElement.ElementType's raw value
    public var typeNumber: UInt
    /// "" when it has none
    public var identifier: String
    public var label: String
    /// x, y, w, h in points
    public var frame: [Double]
    public var value: String?
    public var placeholder: String?
    /// the element has a value and it is no String
    public var valueNotString: Bool
    public init(
      typeNumber: UInt, identifier: String, label: String, frame: [Double],
      value: String?, placeholder: String?, valueNotString: Bool = false
    ) {
      self.typeNumber = typeNumber
      self.identifier = identifier
      self.label = label
      self.frame = frame
      self.value = value
      self.placeholder = placeholder
      self.valueNotString = valueNotString
    }
  }

  public enum ValueKind: Equatable, Sendable { case string, missing, notString }

  /// One read of the focused field. `raw` nil: the element gave no String.
  public struct Read: Equatable, Sendable {
    public let raw: String?
    public let placeholder: String?
    public let masked: Bool
    /// an element holds keyboard focus and was read
    public let present: Bool
    /// "" when it has none
    public let identifier: String
    /// TreeRoute's type name
    public let type: String
    /// x, y, w, h in points
    public let frame: [Double]
    public let valueKind: ValueKind

    /// A text input is there and gave no String.
    public var givesNoString: Bool {
      present && raw == nil && FocusInTarget.takesText.contains(type)
    }

    /// The read of a present element. The one place such a `Read` is built:
    /// the read by query and the look both call it, so the two spell `type`
    /// the same way and `same` can compare them.
    public static func of(_ raw: RawField) -> Read {
      let type = TreeRoute.elementTypeName(raw.typeNumber)
      return Read(
        raw: raw.value, placeholder: raw.placeholder, masked: type == "secureTextField",
        present: true, identifier: raw.identifier, type: type, frame: raw.frame,
        valueKind: raw.value != nil ? .string : raw.valueNotString ? .notString : .missing)
    }

    /// The read when no element holds the keyboard focus or it could not be read.
    public static let absent = Read(
      raw: nil, placeholder: nil, masked: false, present: false, identifier: "", type: "",
      frame: [], valueKind: .missing)
  }

  public enum Outcome: String, Sendable { case matched, differs, unread }
  public enum Identity: String, Sendable { case identifier, typeAndFrame }

  /// The criterion. Not masked: `after` is `before` with `want` put in once,
  /// whole, at one place, compared scalar for scalar (no case folding, no
  /// normalisation). Masked: only the lengths, `String.count` on both sides.
  public static func landed(before: String, after: String, want: String, masked: Bool) -> Bool {
    if masked { return after.count - before.count == want.count }
    return insertions(of: [want], into: before).contains { scalarsEqual($0, after) }
  }

  /// What a read holds: `raw`, or "" when `raw == placeholder` and the
  /// criterion does not hold on it. `want` nil (the read before the keys):
  /// "" whenever `raw == placeholder`.
  public static func held(_ r: Read, before: String, want: String?) -> String? {
    guard let raw = r.raw else { return nil }
    guard let placeholder = r.placeholder, scalarsEqual(raw, placeholder) else { return raw }
    guard let want else { return "" }
    return landed(before: before, after: raw, want: want, masked: r.masked) ? raw : ""
  }

  /// Whether a read shows the placeholder's own text where the criterion
  /// holds on it: what was typed cannot be told from nothing typed.
  public static func sameAsPlaceholder(_ r: Read, before: String, want: String) -> Bool {
    guard r.present, let raw = r.raw, let placeholder = r.placeholder, scalarsEqual(raw, placeholder)
    else { return false }
    return landed(before: before, after: raw, want: want, masked: r.masked)
  }

  /// Whether `now` is the field `first` was: by identifier when both have
  /// one, else by type and the whole frame (a moved origin is another field).
  public static func same(_ first: Read, _ now: Read) -> (Bool, Identity) {
    if !first.identifier.isEmpty && !now.identifier.isEmpty {
      return (first.identifier == now.identifier, .identifier)
    }
    return (first.type == now.type && first.frame == now.frame, .typeAndFrame)
  }

  /// Whether a read of the clear's poll is of the field `first` was: by
  /// identifier, or for a field without one by its type and having none. The
  /// frame is not asked: the keyboard can move the field meanwhile.
  public static func sameForClear(_ first: Read, _ now: Read) -> Bool {
    guard now.present, first.identifier == now.identifier else { return false }
    return !first.identifier.isEmpty || first.type == now.type
  }

  public enum Decision: Equatable {
    case answer(Outcome, because: String?)
    case lookAgain
  }

  /// The judgement after the keys, on the reads made so far (oldest first).
  /// `elapsed` is the time since the first of them.
  public static func decide(
    before: String, first: Read, reads: [Read], want: String, elapsed: TimeInterval,
    bound: TimeInterval
  ) -> Decision {
    guard let r = reads.last else { return .lookAgain }
    if !r.present { return .answer(.unread, because: "field_left") }
    let ref = first.present ? first : (reads.first { $0.present } ?? r)
    if !same(ref, r).0 { return .answer(.unread, because: "focus_moved") }
    guard let h = held(r, before: before, want: want) else {
      return .answer(.unread, because: "no_value")
    }
    let p = reads.count >= 2 ? reads[reads.count - 2] : nil
    let hp = p.flatMap { $0.present && same(ref, $0).0 ? held($0, before: before, want: want) : nil }
    if let p, sameAsPlaceholder(p, before: before, want: want),
      sameAsPlaceholder(r, before: before, want: want)
    {
      return .answer(.unread, because: "same_as_placeholder")
    }
    let lands = landed(before: before, after: h, want: want, masked: r.masked)
    let steady = hp.map { scalarsEqual($0, h) } ?? false
    if lands && steady { return .answer(.matched, because: nil) }
    let late = elapsed >= bound
    if onItsWay(h, before: before, want: want, masked: r.masked) && !late { return .lookAgain }
    if steady && !lands { return .answer(.differs, because: nil) }
    if late && p != nil { return .answer(.unread, because: "still_changing") }
    return .lookAgain
  }

  /// Nothing typed yet, or a proper prefix of `want` put in once.
  static func onItsWay(_ h: String, before: String, want: String, masked: Bool) -> Bool {
    if masked {
      let grown = h.count - before.count
      return grown >= 0 && grown < want.count
    }
    let prefixes = (0..<max(want.count, 1)).map { String(want.prefix($0)) }
    return insertions(of: prefixes, into: before).contains { scalarsEqual($0, h) }
  }

  /// `before` with each of `pieces` put in at every character position.
  private static func insertions(of pieces: [String], into before: String) -> [String] {
    var out: [String] = []
    for at in 0...before.count {
      let head = String(before.prefix(at))
      let tail = String(before.suffix(before.count - at))
      for piece in pieces { out.append(head + piece + tail) }
    }
    return out
  }

  /// Swift's `==` on strings treats canonically equivalent forms as equal;
  /// the criterion compares what the field holds unit for unit.
  static func scalarsEqual(_ a: String, _ b: String) -> Bool {
    a.unicodeScalars.elementsEqual(b.unicodeScalars)
  }
}
