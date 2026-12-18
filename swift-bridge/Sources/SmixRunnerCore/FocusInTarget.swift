import Foundation

/// Where the keyboard focus is, relative to the element the host tapped, read in one snapshot.
public enum FocusInTarget {
  /// What the host tapped: a name, a place, or both; never none of the three.
  public struct Tapped: Equatable, Sendable {
    public var identifier: String?
    public var label: String?
    /// where the touch went, `[nx, ny]` normalised to the app's frame as `/tap-at-norm-coord` takes it
    public var point: [Double]?
    public init(identifier: String?, label: String?, point: [Double]? = nil) {
      self.identifier = identifier
      self.label = label
      self.point = point
    }

    var named: Bool { identifier != nil || label != nil }
  }

  public enum Seen: Equatable, Sendable {
    /// wire word "in"
    case inTarget
    /// the focused element's own frame holds the point that was tapped
    case inBox
    case elsewhere(tappedTakesText: Bool)
    case noFocusSeen, tappedNotSeen

    /// The `focusJudged` word of this look.
    public var word: String {
      switch self {
      case .inTarget: return "in"
      case .inBox: return "inBox"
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

  /// Why a look could not be made: the runner's log line and the `saw` of `focus_not_seen` name it.
  public enum LookNotMade: String, CaseIterable, Sendable {
    case appNotInFront = "app not in front"
    /// an element held the focus and its own snapshot failed
    case snapshotFailed = "snapshot failed"
    case guardCaught = "guard caught"
    case rootSnapshotFailed = "root snapshot failed"
    /// a node the walk reached is no XCUIElementSnapshot
    case nodeDidNotCast = "node did not cast"
    /// the query read a focused element and the app's snapshot then held none
    case snapshotLostFocus = "snapshot held no focus"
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

  /// The runner-log line of a look that was made: its time, whether it read
  /// by the query or the snapshot, and its word; nil for one that ended
  /// before any element was read.
  public static func madeLine(ms: UInt32, _ look: Look) -> String? {
    switch look.notMade {
    case .appNotInFront, .guardCaught, .snapshotFailed: return nil
    case .rootSnapshotFailed, .nodeDidNotCast, .snapshotLostFocus, nil: break
    }
    return "smix-runner: fill-focus-look ms=\(ms) by=\(look.readByQuery ? "query" : "snapshot") "
      + "seen=\(look.seen.word)"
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

  /// One depth-first walk of `root`, a node before its children. `at` is the
  /// tapped point in the app's points, compared only after a walk that found
  /// no node carrying the name.
  public static func look(in root: AnyObject, tapped: Tapped, at: [Double]? = nil, _ r: Reader)
    -> Look
  {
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
    if w.carriers.isEmpty {
      let seen: Seen = at.map { holds(frame, $0) } == true ? .inBox : .tappedNotSeen
      return Look(seen: seen, read: read, readByQuery: false)
    }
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

  /// Whether `frame` (x, y, width, height) holds `point` (x, y), its edges included.
  static func holds(_ frame: [Double], _ point: [Double]) -> Bool {
    guard frame.count == 4, point.count == 2 else { return false }
    return point[0] >= frame[0] && point[0] <= frame[0] + frame[2]
      && point[1] >= frame[1] && point[1] <= frame[1] + frame[3]
  }

  /// A normalised point in the app's points, scaled by the app's frame as a
  /// tap scales it; nil for a frame of no size.
  public static func place(_ normalised: [Double], in appFrame: [Double]) -> [Double]? {
    guard normalised.count == 2, appFrame.count == 4, appFrame[2] > 0, appFrame[3] > 0 else {
      return nil
    }
    return [appFrame[0] + appFrame[2] * normalised[0], appFrame[1] + appFrame[3] * normalised[1]]
  }

  /// A point in the app's points, normalised to the app's frame: the
  /// inverse of `place`; nil for a frame of no size.
  public static func normalised(_ point: [Double], in appFrame: [Double]) -> [Double]? {
    guard point.count == 2, appFrame.count == 4, appFrame[2] > 0, appFrame[3] > 0 else {
      return nil
    }
    return [(point[0] - appFrame[0]) / appFrame[2], (point[1] - appFrame[1]) / appFrame[3]]
  }

  /// What the query for the focused element gave.
  public enum FocusedRead: Equatable, Sendable {
    /// no element held the keyboard focus
    case notFound
    /// an element held it and could not be read
    case readFailed
    case read(TextLanded.RawField)
  }

  /// The two queries of the query form.
  public struct Queries {
    /// the element holding the keyboard focus, read once
    public var focused: () -> FocusedRead
    /// one snapshot of the app; nil when it failed
    public var root: () -> AnyObject?
    public init(focused: @escaping () -> FocusedRead, root: @escaping () -> AnyObject?) {
      self.focused = focused
      self.root = root
    }
  }

  /// The look by query. The focused element is read once; when it carries
  /// the name itself, or the host sent a place and no name, it is judged and
  /// read from that one read. Otherwise the judgement and the read both come
  /// from one snapshot of the app. `at`: the tapped point in the app's points.
  public static func lookByQuery(tapped: Tapped, at: [Double]?, _ q: Queries, _ r: Reader) -> Look {
    let raw: TextLanded.RawField
    switch q.focused() {
    case .notFound: return Look(seen: .noFocusSeen, read: .absent, readByQuery: true)
    case .readFailed: return notMade(.snapshotFailed)
    case .read(let field): raw = field
    }
    let read = TextLanded.Read.of(raw)
    if carries(identifier: raw.identifier, label: raw.label, tapped) {
      return Look(seen: .inTarget, read: read, readByQuery: true)
    }
    if !tapped.named {
      let seen: Seen = at.map { holds(raw.frame, $0) } == true
        ? .inBox : .elsewhere(tappedTakesText: false)
      return Look(seen: seen, read: read, readByQuery: true)
    }
    guard let root = q.root() else {
      return Look(seen: .noFocusSeen, read: .absent, readByQuery: false, notMade: .rootSnapshotFailed)
    }
    let l = look(in: root, tapped: tapped, at: at, r)
    if l.seen == .noFocusSeen && l.notMade == nil {
      return Look(seen: .noFocusSeen, read: .absent, readByQuery: false, notMade: .snapshotLostFocus)
    }
    return l
  }
}
