import Foundation

/// Looking for what a tap names, for as long as the request says.
///
/// `lookBoundMs` is how long new looks go on being made. A "not yet" ends
/// them only when its look began at or after the bound (`PollBudget`), so a
/// bound of zero is one whole look.
public enum TargetLook {
  /// How the loop comes to its next look.
  public enum Method: String, Sendable {
    /// ask `exists` again after a pause
    case again
    /// let `waitForExistence` run for what is left, then evaluate the query.
    /// One such wait takes about a second at least, so a bound can be passed
    /// by that much.
    case wait

    // NOT SETTLED: no device has shown yet whether a repeated `exists` sees an
    // element that appeared since the one before. Until one has, a request can
    // ask for either with `Look-Method: again` or `wait`. To settle it, name
    // the one that works here and remove the other with the header
    // (`RequestContext.lookMethod`).
    public static let unlessAsked = Method.again
  }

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

  /// What a wait between two looks waits for.
  public enum Missing: String, Sendable { case any, preferred }

  /// How a wait between two looks ended.
  public enum Waited: String, Sendable { case came, no, raised }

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
  /// line logged for each look and each wait: when it began, what it took and
  /// what it saw. A look XCUITest raised out of is no "not yet": when it would
  /// have been the last, one more is made, and only one.
  public static func run<Element>(
    _ name: String, boundMs: Int, method: Method, clock: Clock = .steady(),
    log: (String) -> Void = logToStandardError,
    look: () -> Saw<Element>,
    wait: (Missing, TimeInterval) -> Waited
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
        "look \(name) method=\(method.rawValue) boundMs=\(boundMs) n=\(count) at=\(epochMs(began))"
          + " sinceMs=\(ms(budget.start, began)) tookMs=\(ms(began, ended)) saw=\(saw.word)")
      let last = budget.spent(by: began)
      var left = budget.limit - ended.timeIntervalSince(budget.start)
      let missing: Missing
      switch saw {
      case .preferred(let element): return element
      case .other(let element):
        let since = onlyOthersSince ?? ended
        if last || began.timeIntervalSince(since) >= preferredFor { return element }
        onlyOthersSince = since
        left = min(left, preferredFor - ended.timeIntervalSince(since))
        missing = .preferred
      case .raised:
        if last && raisedAtTheLast { return nil }
        raisedAtTheLast = last
        clock.pause(pauseBetween)
        continue
      case .nothing:
        if last { return nil }
        onlyOthersSince = nil
        missing = .any
      }
      switch method {
      case .again: clock.pause(pauseBetween)
      case .wait:
        // what is under a millisecond is the next look's, not a wait's: the
        // shortest `waitForExistence` takes about a second
        let leftMs = Int((left * 1000).rounded())
        guard leftMs > 0 else {
          clock.pause(0.001)
          continue
        }
        let waited = wait(missing, Double(leftMs) / 1000)
        let after = clock.now()
        log(
          "wait \(name) for=\(missing.rawValue) at=\(epochMs(ended)) upToMs=\(leftMs)"
            + " tookMs=\(ms(ended, after)) ended=\(waited.rawValue)")
        // it ends at once when the app is gone
        if waited != .came && ms(ended, after) < leftMs { clock.pause(pauseBetween) }
      }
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
