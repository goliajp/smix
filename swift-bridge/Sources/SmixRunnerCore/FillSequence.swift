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
    /// the app's frame, `[x, y, width, height]` in the space the reads' frames are in
    public var appFrame: () async -> [Double]
    /// one tap at a point normalised to the app's frame, as `/tap-at-norm-coord` takes it
    public var tap: ([Double]) async -> Void
    /// one look before a clear taps again, in the space of `appFrame`
    public var retapLook: () async -> RetapLook
    /// backward delete keys
    public var sendDeletes: (Int) async throws -> Void
    public var sendText: (String) async throws -> Void
    public var sleep: (TimeInterval) async -> Void
    public var now: () -> TimeInterval
    public init(
      read: @escaping () async -> TextLanded.Read,
      look: @escaping (FocusInTarget.Tapped) async -> FocusInTarget.Look,
      appFrame: @escaping () async -> [Double], tap: @escaping ([Double]) async -> Void,
      retapLook: @escaping () async -> RetapLook,
      sendDeletes: @escaping (Int) async throws -> Void,
      sendText: @escaping (String) async throws -> Void,
      sleep: @escaping (TimeInterval) async -> Void, now: @escaping () -> TimeInterval
    ) {
      self.read = read
      self.look = look
      self.appFrame = appFrame
      self.tap = tap
      self.retapLook = retapLook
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
    /// `Input-Dispatch-Mode: key-events`; read only with `tapped`: one look,
    /// and the keys go even when it does not see the focus in the target
    public var keyEvents: Bool
    public init(
      text: String, reads: String? = nil, secret: Bool = false, clearFirst: Bool = true,
      readInterval: TimeInterval = 0.1, readBound: TimeInterval = 3, clearBound: TimeInterval = 2,
      tapped: FocusInTarget.Tapped? = nil, focusBound: TimeInterval = 0, keyEvents: Bool = false
    ) {
      self.keyEvents = keyEvents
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

  public static func fill(_ ask: Ask, _ s: Steps) async -> Answer {
    var a = Answer(ask)
    let first: TextLanded.Read
    let ownTap: OwnTap?
    switch await begin(ask, s, &a) {
    case .stop: return a
    case .forced: return await forced(ask, s, deletes: ask.clearFirst, text: true, a)
    case .go(let read, let tap): (first, ownTap) = (read, tap)
    }
    var emptied = false
    if ask.clearFirst {
      guard let done = await clearStep(ask, s, first, ownTap: ownTap, &a, notReadEmpty: true)
      else { return a }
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
    let first: TextLanded.Read
    let ownTap: OwnTap?
    switch await begin(ask, s, &a) {
    case .stop: return a
    case .forced: return await forced(ask, s, deletes: true, text: false, a)
    case .go(let read, let tap): (first, ownTap) = (read, tap)
    }
    guard let emptied = await clearStep(ask, s, first, ownTap: ownTap, &a, notReadEmpty: false)
    else { return a }
    if emptied {
      a.kind = .cleared
      a.heldLength = 0
    } else {
      a.kind = .unread(first.present ? "no_value" : "field_left")
    }
    return a
  }

  private enum Began {
    /// the read before the keys, and the point this request tapped: nil
    /// without one
    case go(TextLanded.Read, ownTap: OwnTap?)
    /// the answer is written; nothing is sent
    case stop
    /// key events asked for and the one look did not see the focus in the target
    case forced
  }

  /// Steps 1 and 2: the read before the keys, and where the focus is. With
  /// `tapped`, keys go only at a look that says `in` or `inBox`; every other
  /// look waits until `focusBound` and is then refused, unless key events
  /// were asked for, which take one look and go on whatever it says.
  private static func begin(_ ask: Ask, _ s: Steps, _ a: inout Answer) async -> Began {
    guard let tapped = ask.tapped else { return .go(took(await s.read(), &a), ownTap: nil) }
    let began = s.now()
    while true {
      let lookBegan = s.now()
      let l = await s.look(tapped)
      a.focusJudged = l.seen.word
      a.lookNotMade = l.notMade
      switch l.seen {
      case .inTarget, .inBox:
        a.focused = l.read
        return .go(took(l.read, &a), ownTap: tapped.point.map { OwnTap(point: $0, fieldFrame: l.read.frame) })
      case .elsewhere, .tappedNotSeen, .noFocusSeen: break
      }
      if ask.keyEvents {
        a.focused = l.seen == .noFocusSeen ? nil : l.read
        return .forced
      }
      if lookBegan - began >= ask.focusBound {
        a.waitedMs = Int(((s.now() - began) * 1000).rounded())
        switch l.seen {
        case .elsewhere(let takes):
          a.shared = l.shared
          a.kind = .focusNotInTarget(focused: l.read, tappedTakesText: takes, tappedSeen: true)
        case .tappedNotSeen:
          a.kind = .focusNotInTarget(focused: l.read, tappedTakesText: false, tappedSeen: false)
        case .noFocusSeen, .inTarget, .inBox:
          a.kind = .focusNotSeen(notMade: l.notMade)
        }
        return .stop
      }
      await s.sleep(ask.readInterval)
    }
  }

  /// The keys of a request whose focus was not judged: four deletes when it
  /// clears (no field is read to size them), then the text. Nothing is read
  /// after them.
  private static func forced(_ ask: Ask, _ s: Steps, deletes: Bool, text: Bool, _ start: Answer)
    async -> Answer
  {
    var a = start
    if deletes {
      guard await sent({ try await s.sendDeletes(4) }, &a) else { return a }
      a.clears = 1
    }
    if text {
      do { try await s.sendText(ask.text) } catch {
        a.kind = .sendFailed
        return a
      }
    }
    a.kind = .unread("focus_not_judged")
    return a
  }

  private static func took(_ first: TextLanded.Read, _ a: inout Answer) -> TextLanded.Read {
    a.masked = first.masked
    a.identifiedBy = first.identifier.isEmpty ? .typeAndFrame : .identifier
    a.beforeText = first.present ? TextLanded.held(first, before: "", want: nil) : nil
    return first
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
