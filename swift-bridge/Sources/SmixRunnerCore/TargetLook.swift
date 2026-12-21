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

    var word: String {
      switch self {
      case .nothing: return "nothing"
      case .other: return "other"
      case .preferred: return "preferred"
      case .raised: return "raised"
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
    let budget = PollBudget(limit: Double(boundMs) / 1000, start: clock.now())
    var onlyOthersSince: Date?
    var count = 0
    var raisedAtTheLast = false
    while true {
      let began = clock.now()
      let saw = look()
      let ended = clock.now()
      count += 1
      log(
        "look \(name) boundMs=\(boundMs) n=\(count) at=\(epochMs(began))"
          + " sinceMs=\(ms(budget.start, began)) tookMs=\(ms(began, ended)) saw=\(saw.word)")
      let last = budget.spent(by: began)
      switch saw {
      case .preferred(let element): return element
      case .other(let element):
        let since = onlyOthersSince ?? ended
        if last || began.timeIntervalSince(since) >= preferredFor { return element }
        onlyOthersSince = since
      case .raised:
        if last && raisedAtTheLast { return nil }
        raisedAtTheLast = last
      case .nothing:
        if last { return nil }
        onlyOthersSince = nil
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
