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

  /// How much of the app's snapshot the count of who has the name is over.
  public enum Counted: Equatable, Sendable {
    /// every node was read and one held the focus
    case full
    case partial(Why)

    public enum Why: String, Sendable {
      /// a node did not cast and the rest was not read
      case early
      case noFocus
      case failed
    }
  }

  /// A name that more than one element has, which nothing told apart.
  public struct Shared: Equatable, Sendable {
    public var count: Int
    /// `count` is of text-taking elements; false: of elements that carry the name
    public var areFields: Bool
    /// the request said where the tap went
    public var hasPlace: Bool
    public init(count: Int, areFields: Bool, hasPlace: Bool) {
      self.count = count
      self.areFields = areFields
      self.hasPlace = hasPlace
    }
  }

  /// `readByQuery`: `read` came from the query for the focused element, not
  /// from the app's snapshot. `read.present` is false for `noFocusSeen`.
  public struct Look: Equatable, Sendable {
    public var seen: Seen
    public var read: TextLanded.Read
    public var readByQuery: Bool
    public var notMade: LookNotMade? = nil
    /// nil: the look took no snapshot of the app
    public var counted: Counted?
    /// set when the focus is `elsewhere` because the name did not decide
    public var shared: Shared?
    public init(
      seen: Seen, read: TextLanded.Read, readByQuery: Bool, notMade: LookNotMade? = nil,
      counted: Counted? = nil, shared: Shared? = nil
    ) {
      self.seen = seen
      self.read = read
      self.readByQuery = readByQuery
      self.notMade = notMade
      self.counted = counted
      self.shared = shared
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
  /// by the query or the snapshot, its word, and of the app's snapshot its
  /// time with its walk (part of `ms`) and how much of it was counted; nil for
  /// a look that ended before any element was read.
  public static func madeLine(ms: UInt32, snapMs: UInt32?, _ look: Look) -> String? {
    switch look.notMade {
    case .appNotInFront, .guardCaught, .snapshotFailed: return nil
    case .rootSnapshotFailed, .nodeDidNotCast, .snapshotLostFocus, nil: break
    }
    return "smix-runner: fill-focus-look ms=\(ms) by=\(look.readByQuery ? "query" : "snapshot") "
      + "seen=\(look.seen.word) snapMs=\(snapMs.map(String.init) ?? "-") \(countWords(look.counted))"
  }

  private static func countWords(_ counted: Counted?) -> String {
    switch counted {
    case nil: return "count=- why=-"
    case .full: return "count=full why=-"
    case .partial(let why): return "count=partial why=\(why.rawValue)"
    }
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

  /// One depth-first walk of the whole of `root`. `at` is the tapped point in
  /// the app's points, compared when no node carries the name and when more
  /// than one does, since a name that two share decides nothing.
  public static func look(in root: AnyObject, tapped: Tapped, at: [Double]? = nil, _ r: Reader)
    -> Look
  {
    judged(Walk(of: root, tapped, r), at: at, r)
  }

  private static func judged(_ w: Walk, at: [Double]?, _ r: Reader) -> Look {
    let counted = w.counted
    // a focus found under the name before the walk stopped stands
    if w.didNotCast && !w.under {
      return Look(
        seen: .noFocusSeen, read: .absent, readByQuery: false, notMade: .nodeDidNotCast,
        counted: counted)
    }
    guard let (frame, read) = w.focusedRead() else {
      return Look(seen: .noFocusSeen, read: .absent, readByQuery: false, counted: counted)
    }
    if w.fields >= 2 { return byPlace(w, frame: frame, read, readByQuery: false, at: at) }
    let seen: Seen
    if w.under {
      seen = .inTarget
    } else if w.carriers.isEmpty {
      seen = at.map { holds(frame, $0) } == true ? .inBox : .tappedNotSeen
    } else if w.carriers.count >= 2 {
      return byPlace(w, frame: frame, read, readByQuery: false, at: at)
    } else if drawnInside(frame, r.frame(w.carriers[0])) {
      seen = .inTarget
    } else {
      let type = TreeRoute.elementTypeName(r.typeNumber(w.carriers[0]))
      seen = .elsewhere(tappedTakesText: takesText.contains(type))
    }
    return Look(seen: seen, read: read, readByQuery: false, counted: counted)
  }

  /// The look where more than one element has the name: the focused element's
  /// own frame holds the point that was tapped, or the focus is elsewhere.
  private static func byPlace(
    _ w: Walk, frame: [Double], _ read: TextLanded.Read, readByQuery: Bool, at: [Double]?
  ) -> Look {
    if at.map({ holds(frame, $0) }) == true {
      return Look(seen: .inBox, read: read, readByQuery: readByQuery, counted: w.counted)
    }
    let areFields = w.fields >= 2
    return Look(
      seen: .elsewhere(tappedTakesText: w.fields > 0), read: read, readByQuery: readByQuery,
      counted: w.counted,
      shared: Shared(
        count: areFields ? w.fields : w.carriers.count, areFields: areFields,
        hasPlace: w.tapped.point != nil))
  }

  private struct Walk {
    let tapped: Tapped
    let r: Reader
    var focused: AnyObject?
    var focusedIdentifier = ""
    /// the focused node carries the name or lies under a node that does
    var under = false
    var carriers: [AnyObject] = []
    /// the text-taking nodes that carry the name or lie under a node that
    /// does, each with no text-taking node below it
    var fields = 0
    /// the walk ended at a node that does not cast, and the rest was not read
    var didNotCast = false

    init(of root: AnyObject, _ tapped: Tapped, _ r: Reader) {
      self.tapped = tapped
      self.r = r
      _ = visit(root, ancestorCarries: false)
    }

    var counted: Counted {
      if didNotCast { return .partial(.early) }
      return focused == nil ? .partial(.noFocus) : .full
    }

    /// The focused node's frame and its read; nil when the walk found none.
    func focusedRead() -> (frame: [Double], read: TextLanded.Read)? {
      guard let focused else { return nil }
      let frame = r.frame(focused)
      // the read keeps no label, so the focused node's label is not asked for it
      return (
        frame,
        TextLanded.Read.of(
          TextLanded.RawField(
            typeNumber: r.typeNumber(focused), identifier: focusedIdentifier, label: "",
            frame: frame, value: r.value(focused), placeholder: r.placeholder(focused),
            valueNotString: r.valueNotString(focused)))
      )
    }

    /// Whether the part of this subtree that lies under the name holds a node
    /// that takes text: a type is read only there.
    private mutating func visit(_ node: AnyObject, ancestorCarries: Bool) -> Bool {
      guard r.casts(node) else {
        didNotCast = true
        return false
      }
      let isFocused = focused == nil && r.hasKeyboardFocus(node)
      let id = r.identifier(node)
      let carriesIt = FocusInTarget.carries(identifier: id, label: r.label(node), tapped)
      if carriesIt { carriers.append(node) }
      let named = carriesIt || ancestorCarries
      if isFocused {
        focused = node
        focusedIdentifier = id
        under = named
      }
      var holdsText = false
      for kid in r.children(node) {
        if visit(kid, ancestorCarries: named) { holdsText = true }
        if didNotCast { break }
      }
      if named, !holdsText, takesText.contains(TreeRoute.elementTypeName(r.typeNumber(node))) {
        fields += 1
        holdsText = true
      }
      return holdsText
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

  /// The look by query. The focused element is read once; when the host sent
  /// a place and no name it is judged and read from that one read. A name is
  /// judged in one snapshot of the app. Where the focused element carries the
  /// name itself, the snapshot only counts who else does and says whether the
  /// focus has moved: one that could not be read leaves the query's answer.
  /// `at`: the tapped point in the app's points.
  public static func lookByQuery(tapped: Tapped, at: [Double]?, _ q: Queries, _ r: Reader) -> Look {
    let raw: TextLanded.RawField
    switch q.focused() {
    case .notFound: return Look(seen: .noFocusSeen, read: .absent, readByQuery: true)
    case .readFailed: return notMade(.snapshotFailed)
    case .read(let field): raw = field
    }
    let read = TextLanded.Read.of(raw)
    if !tapped.named {
      let seen: Seen = at.map { holds(raw.frame, $0) } == true
        ? .inBox : .elsewhere(tappedTakesText: false)
      return Look(seen: seen, read: read, readByQuery: true)
    }
    let w = q.root().map { Walk(of: $0, tapped, r) }
    if carries(identifier: raw.identifier, label: raw.label, tapped) {
      return carried(w, at: at, raw, read, r)
    }
    guard let w else {
      return Look(
        seen: .noFocusSeen, read: .absent, readByQuery: false, notMade: .rootSnapshotFailed,
        counted: .partial(.failed))
    }
    var l = judged(w, at: at, r)
    if l.seen == .noFocusSeen && l.notMade == nil { l.notMade = .snapshotLostFocus }
    return l
  }

  /// The look whose focused element carries the name by the query's read
  /// `raw`; `w` is nil when the app's snapshot failed.
  private static func carried(
    _ w: Walk?, at: [Double]?, _ raw: TextLanded.RawField, _ read: TextLanded.Read, _ r: Reader
  ) -> Look {
    if let w, w.fields >= 2 {
      if let (frame, seen) = w.focusedRead() {
        return byPlace(w, frame: frame, seen, readByQuery: false, at: at)
      }
      return byPlace(w, frame: raw.frame, read, readByQuery: true, at: at)
    }
    if let w, w.counted == .full { return judged(w, at: at, r) }
    return Look(
      seen: .inTarget, read: read, readByQuery: true, counted: w?.counted ?? .partial(.failed))
  }
}
