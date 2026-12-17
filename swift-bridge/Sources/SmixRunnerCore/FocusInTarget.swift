import Foundation

/// Where the keyboard focus is, relative to the element the host tapped, read in one snapshot.
public enum FocusInTarget {
  /// What the host tapped. Never both nil.
  public struct Tapped: Equatable, Sendable {
    public var identifier: String?
    public var label: String?
    public init(identifier: String?, label: String?) {
      self.identifier = identifier
      self.label = label
    }
  }

  public enum Seen: Equatable, Sendable {
    /// wire word "in"
    case inTarget
    case elsewhere(tappedTakesText: Bool)
    case noFocusSeen, tappedNotSeen

    /// The `focusJudged` word a fill that went on at this look answers.
    public var word: String {
      switch self {
      case .inTarget: return "in"
      case .elsewhere: return "elsewhere"
      case .noFocusSeen: return "noFocusSeen"
      case .tappedNotSeen: return "tappedNotSeen"
      }
    }
  }

  /// `readByQuery`: `read` came from the query for the focused element, not
  /// from the app's snapshot. `read.present` is false for `noFocusSeen`.
  public struct Look: Equatable, Sendable {
    public var seen: Seen
    public var read: TextLanded.Read
    public var readByQuery: Bool
    public var notMade: LookNotMade? = nil
    public init(seen: Seen, read: TextLanded.Read, readByQuery: Bool, notMade: LookNotMade? = nil) {
      self.seen = seen
      self.read = read
      self.readByQuery = readByQuery
      self.notMade = notMade
    }
  }

  /// Why a look could not be made. The fill never reads it: the runner's log line is built from it.
  public enum LookNotMade: String, CaseIterable, Sendable {
    case appNotInFront = "app not in front"
    case snapshotFailed = "snapshot failed"
    case guardCaught = "guard caught"
    case rootSnapshotFailed = "root snapshot failed"
    /// a node the walk reached is no XCUIElementSnapshot
    case nodeDidNotCast = "node did not cast"
  }

  /// The look that ended before any node was read.
  public static func notMade(_ reason: LookNotMade) -> Look {
    Look(seen: .noFocusSeen, read: .absent, readByQuery: false, notMade: reason)
  }

  /// The runner-log line of a look that was not made, nil for one that was.
  public static func notMadeLine(_ look: Look) -> String? {
    guard let reason = look.notMade else { return nil }
    return "smix-runner: fill-focus-look not made (\(reason.rawValue)): answered \(look.seen.word)"
  }

  /// How a node of a snapshot is read. The UITests side supplies the real one.
  public struct Reader {
    public var hasKeyboardFocus: (AnyObject) -> Bool
    public var identifier: (AnyObject) -> String
    public var label: (AnyObject) -> String
    public var typeNumber: (AnyObject) -> UInt
    public var frame: (AnyObject) -> [Double]
    public var children: (AnyObject) -> [AnyObject]
    public var value: (AnyObject) -> String?
    public var placeholder: (AnyObject) -> String?
    /// whether the attributes of this node can be read at all
    public var casts: (AnyObject) -> Bool
    public var valueNotString: (AnyObject) -> Bool
    public init(
      hasKeyboardFocus: @escaping (AnyObject) -> Bool, identifier: @escaping (AnyObject) -> String,
      label: @escaping (AnyObject) -> String, typeNumber: @escaping (AnyObject) -> UInt,
      frame: @escaping (AnyObject) -> [Double], children: @escaping (AnyObject) -> [AnyObject],
      value: @escaping (AnyObject) -> String?, placeholder: @escaping (AnyObject) -> String?,
      casts: @escaping (AnyObject) -> Bool,
      valueNotString: @escaping (AnyObject) -> Bool = { _ in false }
    ) {
      self.hasKeyboardFocus = hasKeyboardFocus
      self.identifier = identifier
      self.label = label
      self.typeNumber = typeNumber
      self.frame = frame
      self.children = children
      self.value = value
      self.placeholder = placeholder
      self.casts = casts
      self.valueNotString = valueNotString
    }
  }

  public static let takesText: Set<String> = ["textField", "secureTextField", "textView", "searchField"]

  /// Whether a node with these two names carries the identity. An identifier
  /// sent: equal identifiers, nothing else compared. None sent: a node with
  /// no identifier whose label is the tapped label. An empty name never matches.
  public static func carries(identifier: String, label: @autoclosure () -> String, _ tapped: Tapped)
    -> Bool
  {
    if let id = tapped.identifier { return !id.isEmpty && identifier == id }
    guard identifier.isEmpty, let want = tapped.label, !want.isEmpty else { return false }
    return label() == want
  }

  /// One depth-first walk of `root`, a node before its children.
  public static func look(in root: AnyObject, tapped: Tapped, _ r: Reader) -> Look {
    var w = Walk(tapped: tapped, r: r)
    _ = w.visit(root, ancestorCarries: false)
    if w.didNotCast {
      return Look(seen: .noFocusSeen, read: .absent, readByQuery: false, notMade: .nodeDidNotCast)
    }
    guard let focused = w.focused else {
      return Look(seen: .noFocusSeen, read: .absent, readByQuery: false)
    }
    let frame = r.frame(focused)
    // the read keeps no label, so the focused node's label is not asked for it
    let read = TextLanded.Read.of(
      TextLanded.RawField(
        typeNumber: r.typeNumber(focused), identifier: w.focusedIdentifier, label: "",
        frame: frame, value: r.value(focused), placeholder: r.placeholder(focused),
        valueNotString: r.valueNotString(focused)))
    if w.under { return Look(seen: .inTarget, read: read, readByQuery: false) }
    if w.carriers.isEmpty { return Look(seen: .tappedNotSeen, read: read, readByQuery: false) }
    if w.carriers.contains(where: { drawnInside(frame, r.frame($0)) }) {
      return Look(seen: .inTarget, read: read, readByQuery: false)
    }
    let takes = w.carriers.contains { takesText.contains(TreeRoute.elementTypeName(r.typeNumber($0))) }
    return Look(seen: .elsewhere(tappedTakesText: takes), read: read, readByQuery: false)
  }

  private struct Walk {
    let tapped: Tapped
    let r: Reader
    var focused: AnyObject?
    var focusedIdentifier = ""
    var under = false
    var carriers: [AnyObject] = []
    var didNotCast = false

    /// Returns true when the walk is over.
    mutating func visit(_ node: AnyObject, ancestorCarries: Bool) -> Bool {
      guard r.casts(node) else {
        didNotCast = true
        return true
      }
      let isFocused = focused == nil && r.hasKeyboardFocus(node)
      let id = r.identifier(node)
      let carriesIt = FocusInTarget.carries(identifier: id, label: r.label(node), tapped)
      if carriesIt { carriers.append(node) }
      if isFocused {
        focused = node
        focusedIdentifier = id
        if carriesIt || ancestorCarries {
          under = true
          return true
        }
      }
      for kid in r.children(node) {
        if visit(kid, ancestorCarries: ancestorCarries || carriesIt) { return true }
      }
      return false
    }
  }

  /// The centre of `inner` lies inside `outer` grown by 1 point on each side.
  static func drawnInside(_ inner: [Double], _ outer: [Double]) -> Bool {
    guard inner.count == 4, outer.count == 4 else { return false }
    let cx = inner[0] + inner[2] / 2
    let cy = inner[1] + inner[3] / 2
    return cx >= outer[0] - 1 && cx <= outer[0] + outer[2] + 1
      && cy >= outer[1] - 1 && cy <= outer[1] + outer[3] + 1
  }

  /// The three queries of the query form.
  public struct Queries {
    /// the element holding the keyboard focus, read once
    public var focused: () -> TextLanded.RawField?
    /// a node that carries the identity has the focus under it
    public var carrierHoldsFocus: () -> Bool
    /// one snapshot of the app; nil when it failed
    public var root: () -> AnyObject?
    public init(
      focused: @escaping () -> TextLanded.RawField?, carrierHoldsFocus: @escaping () -> Bool,
      root: @escaping () -> AnyObject?
    ) {
      self.focused = focused
      self.carrierHoldsFocus = carrierHoldsFocus
      self.root = root
    }
  }

  /// The look by query: the focused element first, a query for a carrier
  /// holding it second, the app's snapshot only when neither says `in`.
  public static func lookByQuery(tapped: Tapped, _ q: Queries, _ r: Reader) -> Look {
    guard let raw = q.focused() else {
      return Look(seen: .noFocusSeen, read: .absent, readByQuery: true)
    }
    let read = TextLanded.Read.of(raw)
    if carries(identifier: raw.identifier, label: raw.label, tapped) || q.carrierHoldsFocus() {
      return Look(seen: .inTarget, read: read, readByQuery: true)
    }
    guard let root = q.root() else {
      return Look(seen: .tappedNotSeen, read: read, readByQuery: true, notMade: .rootSnapshotFailed)
    }
    let l = look(in: root, tapped: tapped, r)
    if l.notMade == .nodeDidNotCast {
      return Look(seen: .tappedNotSeen, read: read, readByQuery: true, notMade: .nodeDidNotCast)
    }
    let seen: Seen = l.seen == .noFocusSeen ? .tappedNotSeen : l.seen
    return Look(seen: seen, read: read, readByQuery: true)
  }

  /// The predicate `carrierHoldsFocus` matches carriers with, as a format and its one argument.
  public static func carrierPredicate(_ tapped: Tapped) -> (format: String, argument: String) {
    if let id = tapped.identifier { return ("identifier == %@", id) }
    return ("identifier == \"\" AND label == %@", tapped.label ?? "")
  }
}
