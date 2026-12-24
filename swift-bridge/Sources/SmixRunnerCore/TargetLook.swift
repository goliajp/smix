import Foundation

/// Looking for what a tap names, for as long as the request says.
///
/// `lookBoundMs` is how long new looks go on being made. A "not yet" ends
/// them only when its look began at or after the bound (`PollBudget`), so a
/// bound of zero is one whole look.
public enum TargetLook {
  /// What one look saw.
  public enum Saw<Element> {
    case nothing
    /// named right, and not the kind preferred: a container where a button is
    case other(Element)
    case preferred(Element)
    /// XCUITest raised out of the look: it says nothing about what is there
    case raised
    /// the time past the bound ran out between two asks of the look, which
    /// was not read
    case cut

    var word: String {
      switch self {
      case .nothing: return "nothing"
      case .other: return "other"
      case .preferred: return "preferred"
      case .raised: return "raised"
      case .cut: return "cut"
      }
    }
  }

  /// The clock the loop reads and pauses by.
  public struct Clock {
    let now: () -> Date
    let pause: (TimeInterval) -> Void
    public init(now: @escaping () -> Date, pause: @escaping (TimeInterval) -> Void) {
      (self.now, self.pause) = (now, pause)
    }
    public static func steady() -> Clock {
      Clock(now: steadyNow(), pause: { Thread.sleep(forTimeInterval: $0) })
    }
    /// The date now, moved on by the uptime from there: a system clock that is
    /// set during a tap changes no length measured by it.
    public static func steadyNow(
      date: () -> Date = { Date() },
      uptimeNs: @escaping () -> UInt64 = { DispatchTime.now().uptimeNanoseconds }
    ) -> () -> Date {
      let (began, beganNs) = (date(), uptimeNs())
      return { began.addingTimeInterval(Double(uptimeNs() - beganNs) / 1_000_000_000) }
    }
  }

  /// A match that is not the preferred kind is taken once it has been the only
  /// one this long: a container can be in the tree before its button of the
  /// same name.
  static let preferredFor: TimeInterval = 2

  static let pauseBetween: TimeInterval = 0.1

  /// What `/tap-by-id` waits when no bound was sent: for a button, and then
  /// for anything of the name.
  public static let unboundedButtonMs: Int = 2000
  public static let unboundedAnyMs: Int = 3000
  /// What `/tap` waits when no bound was sent.
  public static let unboundedTapMs: Int = 3000

  /// What a touch came to on an element a look took.
  public enum Reach<Reached> {
    case reached(Reached)
    /// no touch reaches it yet: covered, still moving in, or still off the
    /// screen after the swipes
    case notYet
    /// it was read still moving from the swipes, and was not touched
    case stillMoving
    /// XCUITest raised out of the try: it says nothing about the element
    case raised
    /// the time past the bound ran out during the try
    case ranOut
  }

  /// What the last look that was read saw.
  public enum LastRead: Equatable {
    case nothing
    case element
    /// no look was read: none was made, or XCUITest raised out of each
    case none
  }

  /// How the looking ended.
  public enum Ending<Reached> {
    case reached(Reached)
    /// the last look was read and found nothing
    case sawNothing
    /// the last look found the element and no touch reached it
    case sawUnreachable
    /// the last look found the element, still moving from the swipes
    case sawMoving
    /// XCUITest raised out of the last look, or out of the try on what it took
    case raised
    /// the time past the bound ran out before a look or a try, or during a try
    case ranOut(LastRead)
  }

  /// Look until something is taken or the bound ends it. `name` goes into the
  /// line logged for each look: when it began, what it took and
  /// what it saw. Between two looks the loop pauses and asks `exists` again,
  /// which sees what came since the look before. A look XCUITest raised out of
  /// is no "not yet": when it would have been the last, one more is made, and
  /// only one.
  public static func run<Element>(
    _ name: String, boundMs: Int, clock: Clock = .steady(),
    log: (String) -> Void = logToStandardError,
    look: () -> Saw<Element>
  ) -> Element? {
    let ending: Ending<Element> = run(
      name, boundMs: boundMs, clock: clock, log: log, look: look, reach: { .reached($0) })
    guard case .reached(let element) = ending else { return nil }
    return element
  }

  /// `run`, with `reach` tried on each element a look takes: an element no
  /// touch reaches yet is a "not yet" like a look that found nothing, so it is
  /// looked for again until the bound ends it, and the try that raised is
  /// treated as a look that raised. With `pastBound`, the time left is read
  /// before every look and every try, and once it has run out the looking
  /// ends with what the last look that was read saw.
  public static func run<Element, Reached>(
    _ name: String, boundMs: Int, clock: Clock = .steady(),
    log: (String) -> Void = logToStandardError, pastBound: PastBound? = nil,
    look: () -> Saw<Element>, reach: (Element) -> Reach<Reached>
  ) -> Ending<Reached> {
    let budget = PollBudget(limit: Double(boundMs) / 1000, start: clock.now())
    var onlyOthersSince: Date?
    var count = 0
    var raisedAtTheLast = false
    var lastRead = LastRead.none
    let ranOut = { pastBound?.ranOut == true }
    while true {
      if ranOut() { return .ranOut(lastRead) }
      let began = clock.now()
      let saw = look()
      let ended = clock.now()
      count += 1
      log(
        "look \(name) boundMs=\(boundMs) n=\(count) at=\(epochMs(began))"
          + " sinceMs=\(ms(budget.start, began)) tookMs=\(ms(began, ended)) saw=\(saw.word)")
      let last = budget.spent(by: began)
      var taken: Element?
      switch saw {
      case .preferred, .other: lastRead = .element
      case .nothing: lastRead = .nothing
      case .raised, .cut: break
      }
      switch saw {
      case .preferred(let element): taken = element
      case .other(let element):
        let since = onlyOthersSince ?? ended
        if last || began.timeIntervalSince(since) >= preferredFor { taken = element }
        onlyOthersSince = since
      case .raised:
        if last && raisedAtTheLast { return .raised }
        raisedAtTheLast = last
      case .nothing:
        if last { return .sawNothing }
        onlyOthersSince = nil
      case .cut: return .ranOut(lastRead)
      }
      if let taken {
        if ranOut() { return .ranOut(lastRead) }
        let reach = reach(taken)
        switch reach {
        case .reached(let reached): return .reached(reached)
        case .notYet:
          log("reach \(name) n=\(count) tookMs=\(ms(ended, clock.now())) said=notYet")
          if last { return .sawUnreachable }
        case .stillMoving:
          log("reach \(name) n=\(count) tookMs=\(ms(ended, clock.now())) said=notYet moving")
          if last { return .sawMoving }
        case .raised:
          log("reach \(name) n=\(count) tookMs=\(ms(ended, clock.now())) said=raised")
          if last && raisedAtTheLast { return .raised }
          raisedAtTheLast = last
        case .ranOut:
          log("reach \(name) n=\(count) tookMs=\(ms(ended, clock.now())) said=ranOut")
          return .ranOut(lastRead)
        }
      }
      clock.pause(pauseBetween)
    }
  }

  /// Among several of one name the first a touch reaches, else the first.
  public static func pick<Element>(_ all: [Element], reaches: (Element) -> Bool) -> Element? {
    all.count <= 1 ? all.first : all.first(where: reaches) ?? all.first
  }

  /// `lookBoundMs`: a whole number of milliseconds the host can send; nil when
  /// absent, and only then: a null is refused, as the Android runner does.
  static func bound(_ root: [String: Any]) throws -> Int? {
    switch root["lookBoundMs"] {
    case nil: return nil
    case let v as NSNumber where CFGetTypeID(v) != CFBooleanGetTypeID():
      if let whole = Int32(exactly: v.doubleValue), whole >= 0 { return Int(whole) }
      throw NotABound()
    default: throw NotABound()
    }
  }

  struct NotABound: Error {
    let reason = "lookBoundMs not a whole number of milliseconds from 0 to \(Int32.max)"
  }

  public static func logToStandardError(_ line: String) {
    FileHandle.standardError.write(Data("smix-runner: \(line)\n".utf8))
  }

  private static func ms(_ from: Date, _ to: Date) -> Int {
    Int((to.timeIntervalSince(from) * 1000).rounded())
  }

  private static func epochMs(_ at: Date) -> Int { Int((at.timeIntervalSince1970 * 1000).rounded()) }
}
