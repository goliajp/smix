import Foundation

/// The order of a fill, a clear and a typing: read the field, judge where the
/// focus is, clear and read it empty, type, read it until it is judged.
/// Everything that touches the app comes in through `Steps`.
public enum FillSequence {
  /// The only things the UITests side supplies.
  public struct Steps {
    public var read: () async -> TextLanded.Read
    /// One look at the app: where the focus is relative to `tapped`, and the
    /// read of the focused element. Called only for a request that carries `tapped`.
    public var look: (FocusInTarget.Tapped) async -> FocusInTarget.Look
    public var sendDeletes: (Int) async throws -> Void
    public var sendText: (String) async throws -> Void
    public var sleep: (TimeInterval) async -> Void
    public var now: () -> TimeInterval
    public init(
      read: @escaping () async -> TextLanded.Read,
      look: @escaping (FocusInTarget.Tapped) async -> FocusInTarget.Look,
      sendDeletes: @escaping (Int) async throws -> Void,
      sendText: @escaping (String) async throws -> Void,
      sleep: @escaping (TimeInterval) async -> Void, now: @escaping () -> TimeInterval
    ) {
      self.read = read
      self.look = look
      self.sendDeletes = sendDeletes
      self.sendText = sendText
      self.sleep = sleep
      self.now = now
    }
  }

  public struct Ask: Equatable, Sendable {
    public var text: String
    public var reads: String?
    public var secret: Bool
    public var clearFirst: Bool
    public var readInterval: TimeInterval
    public var readBound: TimeInterval
    public var clearBound: TimeInterval
    public var tapped: FocusInTarget.Tapped?
    /// read only with `tapped`
    public var focusBound: TimeInterval
    public init(
      text: String, reads: String? = nil, secret: Bool = false, clearFirst: Bool = true,
      readInterval: TimeInterval = 0.1, readBound: TimeInterval = 3, clearBound: TimeInterval = 2,
      tapped: FocusInTarget.Tapped? = nil, focusBound: TimeInterval = 0
    ) {
      self.text = text
      self.reads = reads
      self.secret = secret
      self.clearFirst = clearFirst
      self.readInterval = readInterval
      self.readBound = readBound
      self.clearBound = clearBound
      self.tapped = tapped
      self.focusBound = focusBound
    }
  }

  public enum ClearStep: Equatable, Sendable { case empty, clearAgain(deletes: Int), lookAgain, residue }

  /// One read of the clear's poll; the first branch that holds wins.
  /// `sameField`: the read is of the field that was cleared. `noStringTwice`:
  /// so was the one before it, and neither gave a String.
  public static func clearDecide(
    last: String?, placeholder: String?, sameField: Bool, noStringTwice: Bool, clearsSent: Int,
    sinceFirst: TimeInterval, bound: TimeInterval
  ) -> ClearStep {
    if sameField && noStringTwice { return .empty }
    if sameField, let last, last.isEmpty || last == placeholder { return .empty }
    if sinceFirst >= bound { return .residue }
    if sameField, let last, clearsSent == 1 && sinceFirst >= 0.5 {
      return .clearAgain(deletes: last.count + 4)
    }
    return .lookAgain
  }

  public static func fill(_ ask: Ask, _ s: Steps) async -> Answer {
    var a = Answer(ask)
    guard let first = await begin(ask, s, &a) else { return a }
    var emptied = false
    if ask.clearFirst {
      guard let done = await clearStep(ask, s, first, &a, notReadEmpty: true) else { return a }
      emptied = done
    }
    do { try await s.sendText(ask.text) } catch {
      a.kind = .sendFailed
      return a
    }
    let before = emptied ? "" : (a.beforeText ?? "")
    return await readAfter(ask, s, first, before: before, a)
  }

  /// `/input-text`: no clear.
  public static func type(_ ask: Ask, _ s: Steps) async -> Answer {
    var plain = ask
    plain.clearFirst = false
    return await fill(plain, s)
  }

  public static func clear(_ ask: Ask, _ s: Steps) async -> Answer {
    var a = Answer(ask)
    a.typedLength = nil
    guard let first = await begin(ask, s, &a) else { return a }
    guard let emptied = await clearStep(ask, s, first, &a, notReadEmpty: false) else { return a }
    if emptied {
      a.kind = .cleared
      a.heldLength = 0
    } else {
      a.kind = .unread(first.present ? "no_value" : "field_left")
    }
    return a
  }

  /// Steps 1 and 2: the read before the keys, and where the focus is. nil:
  /// the answer is written into `a` and nothing is sent.
  private static func begin(_ ask: Ask, _ s: Steps, _ a: inout Answer) async -> TextLanded.Read? {
    guard let tapped = ask.tapped else { return took(await s.read(), &a) }
    let began = s.now()
    while true {
      let lookBegan = s.now()
      let l = await s.look(tapped)
      switch l.seen {
      case .inTarget, .tappedNotSeen:
        a.focusJudged = l.seen.word
        return took(l.read, &a)
      case .noFocusSeen:
        a.focusJudged = l.seen.word
        // the look's snapshot can miss an element a query reaches; a look
        // by query has just asked that query
        return took(l.readByQuery ? l.read : await s.read(), &a)
      case .elsewhere(let takes):
        if lookBegan - began >= ask.focusBound {
          a.kind = .focusNotInTarget(focused: l.read, tappedTakesText: takes)
          a.waitedMs = Int(((s.now() - began) * 1000).rounded())
          return nil
        }
        await s.sleep(ask.readInterval)
      }
    }
  }

  private static func took(_ first: TextLanded.Read, _ a: inout Answer) -> TextLanded.Read {
    a.masked = first.masked
    a.identifiedBy = first.identifier.isEmpty ? .typeAndFrame : .identifier
    a.beforeText = first.present ? TextLanded.held(first, before: "", want: nil) : nil
    return first
  }

  /// Step 3. true: the field was read empty, or gave no String twice after its
  /// text was deleted; false: it could not be read and four deletes were sent
  /// blind; nil: the answer is in `a`, type nothing.
  private static func clearStep(
    _ ask: Ask, _ s: Steps, _ first: TextLanded.Read, _ a: inout Answer, notReadEmpty: Bool
  ) async -> Bool? {
    a.firstForm = FirstForm(first)
    guard first.present, let raw = first.raw else {
      guard await sent({ try await s.sendDeletes(4) }, &a) else { return nil }
      a.clears = 1
      a.clearResult = .blind
      return false
    }
    a.clears = 0
    if raw.isEmpty {
      a.clearResult = .emptyString
      return true
    }
    guard await sent({ try await s.sendDeletes(raw.count + 4) }, &a) else { return nil }
    var (clearsSent, previousGaveNone) = (1, false)
    a.clears = clearsSent
    let firstClearEnded = s.now()
    while true {
      let r = await s.read()
      let sinceFirst = s.now() - firstClearEnded
      let sameField = TextLanded.sameForClear(first, r)
      let gaveNone = sameField && r.givesNoString
      let step = clearDecide(
        last: r.raw, placeholder: r.placeholder, sameField: sameField,
        noStringTwice: gaveNone && previousGaveNone, clearsSent: clearsSent,
        sinceFirst: sinceFirst, bound: ask.clearBound)
      previousGaveNone = gaveNone
      let read = ClearRead(r, same: sameField, sinceFirst: sinceFirst, decision: step)
      a.clearReads.append(read)
      switch step {
      case .empty:
        a.identifiedBy = TextLanded.same(first, r).1
        a.clearResult = ClearResult(emptyAt: read)
        return true
      case .residue:
        remained(r, sameField: sameField, &a, notReadEmpty: notReadEmpty)
        return nil
      case .clearAgain(let deletes):
        guard await sent({ try await s.sendDeletes(deletes) }, &a) else { return nil }
        clearsSent = 2
        a.clears = clearsSent
        await s.sleep(ask.readInterval)
      case .lookAgain:
        await s.sleep(ask.readInterval)
      }
    }
  }

  /// The bound passed and the field was not read empty.
  private static func remained(
    _ r: TextLanded.Read, sameField: Bool, _ a: inout Answer, notReadEmpty: Bool
  ) {
    if sameField, let remains = r.raw {
      a.kind = .fieldNotEmpty(remains: remains)
      a.clearResult = .residue
      return
    }
    a.kind = notReadEmpty ? .notReadEmpty : .unread(r.present ? "read_failed" : "field_left")
    a.clearResult = .notRead
  }

  private static func sent(_ send: () async throws -> Void, _ a: inout Answer) async -> Bool {
    do {
      try await send()
      return true
    } catch {
      a.kind = .sendFailed
      a.clearResult = .sendFailed
      return false
    }
  }

  /// Step 5: read every `readInterval` until `decide` answers.
  private static func readAfter(
    _ ask: Ask, _ s: Steps, _ first: TextLanded.Read, before: String, _ start: Answer
  ) async -> Answer {
    var a = start
    let want = ask.reads ?? ask.text
    var reads: [TextLanded.Read] = []
    var firstReadAt: TimeInterval?
    while true {
      let r = await s.read()
      reads.append(r)
      let at = s.now()
      let began = firstReadAt ?? at
      firstReadAt = began
      switch TextLanded.decide(
        before: before, first: first, reads: reads, want: want, elapsed: at - began,
        bound: ask.readBound)
      {
      case .lookAgain:
        await s.sleep(ask.readInterval)
      case .answer(let outcome, let because):
        a.record(reads: reads, first: first, before: before, want: want)
        switch outcome {
        case .matched: a.kind = .matched
        case .differs: a.kind = .differs
        case .unread: a.kind = .unread(because ?? "no_value")
        }
        return a
      }
    }
  }
}
