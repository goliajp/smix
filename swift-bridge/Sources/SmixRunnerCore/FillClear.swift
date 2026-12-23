import Foundation

extension FillSequence {
  public enum ClearStep: Equatable, Sendable {
    case empty, clearAgain(deletes: Int), lookAgain, residue
    /// tap `at`, normalised to the app's frame as `/tap-at-norm-coord` takes
    /// it, then send `deletes` backward delete keys
    case tapAgain(at: [Double], deletes: Int)
  }

  /// How long after a delete run the field is read for the next one. A
  /// re-tap therefore comes at least this long after the tap before it,
  /// longer than the double-tap interval (about 0.35 s), so no separate wait
  /// keeps the two taps apart; a pair taken as a double tap would select a
  /// word, and the delete after it takes the word, which counts as progress.
  public static let nextRunAfter: TimeInterval = 0.5

  /// Where a clear taps again before its next backward run; nil: it does
  /// not. Backward delete keys take only the text before the caret, and a
  /// fill that tapped a place in the field put the caret where the tap
  /// landed, often inside the text. What a run leaves is the text that stood
  /// after the caret, now at the start of the field, so the place tapped
  /// before lies further on in it: a tap there puts the caret back after
  /// some or all of the rest. `ownTap` is that place in the field's frame
  /// (0...1 each way) as it was at the tap; the point is that place in the
  /// frame the field has now, and only inside it. Only after a run that
  /// made the field shorter (`lengthBefore` is its length before the run),
  /// by length alone, which is all a secure field gives.
  public static func retapAt(
    ownTap: [Double]?, last: String?, sameField: Bool, lengthBefore: Int, frame: [Double],
    sinceRun: TimeInterval
  ) -> [Double]? {
    guard let ownTap, sameField, let last, !last.isEmpty, last.count < lengthBefore,
      sinceRun >= nextRunAfter, let at = FocusInTarget.place(ownTap, in: frame),
      FocusInTarget.holds(frame, at)
    else { return nil }
    return at
  }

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
    if sameField, let last, clearsSent == 1 && sinceFirst >= nextRunAfter {
      return .clearAgain(deletes: last.count + 4)
    }
    return .lookAgain
  }

  /// The point a fill tapped, normalised to the app's frame, and the frame of
  /// the field that held the focus at the look after it.
  struct OwnTap {
    var point: [Double]
    var fieldFrame: [Double]

    /// The point in the field's frame (0...1 each way inside it), placed in
    /// `appFrame` as a tap places it; nil for a frame of no size.
    func inField(_ appFrame: [Double]) -> [Double]? {
      FocusInTarget.place(point, in: appFrame).flatMap { FocusInTarget.normalised($0, in: fieldFrame) }
    }
  }

  /// When a clear taps again: the request's own tap, when the last delete run
  /// ended and how long the field was before it.
  struct Retap {
    let own: OwnTap?
    var runEnded: TimeInterval
    var lengthBefore: Int
    /// read at the first read that may tap again, and not otherwise
    var appFrame: [Double]?
    /// a look found the place covered: no tap for the rest of the clear
    var covered = false

    init(own: OwnTap?, runEnded: TimeInterval, lengthBefore: Int) {
      (self.own, self.runEnded, self.lengthBefore) = (own, runEnded, lengthBefore)
    }

    /// `decided`, or a tap again in its place when it would send another run
    /// or look again, `retapAt` gives a point, and the look before the tap
    /// finds that point in the focused field's frame and under no keyboard
    /// or other window. `looked`: the point the look judged and the cover
    /// it lies in, nil when it lies in none; when that cover is there the
    /// clear goes on with `decided`.
    mutating func step(
      _ decided: ClearStep, _ r: TextLanded.Read, sameField: Bool, at: TimeInterval, _ s: Steps
    ) async -> (step: ClearStep, looked: RetapJudged?) {
      guard !covered, decided == .lookAgain || decided.isClearAgain, let own,
        let rest = r.raw?.count, rest < lengthBefore, at - runEnded >= nextRunAfter
      else { return (decided, nil) }
      if appFrame == nil { appFrame = await s.appFrame() }
      let app = appFrame ?? []
      let ownInField = own.inField(app)
      guard
        retapAt(
          ownTap: ownInField, last: r.raw, sameField: sameField, lengthBefore: lengthBefore,
          frame: r.frame, sinceRun: at - runEnded) != nil
      else { return (decided, nil) }
      let look = await s.retapLook()
      guard let field = look.field, let ownInField, let point = FocusInTarget.place(ownInField, in: field),
        FocusInTarget.holds(field, point), let n = FocusInTarget.normalised(point, in: app)
      else { return (decided, nil) }
      let judged = RetapJudged(point: point, cover: look.cover(holding: point))
      if judged.cover != nil {
        covered = true
        return (decided, judged)
      }
      return (.tapAgain(at: n, deletes: rest + 4), judged)
    }
  }

  /// Step 3. true: the field was read empty, or gave no String twice after its
  /// text was deleted; false: it could not be read and four deletes were sent
  /// blind; nil: the answer is in `a`, type nothing. `ownTap`: nil when this
  /// request tapped no point.
  static func clearStep(
    _ ask: Ask, _ s: Steps, _ first: TextLanded.Read, ownTap: OwnTap?, _ a: inout Answer,
    notReadEmpty: Bool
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
    var again = Retap(own: ownTap, runEnded: firstClearEnded, lengthBefore: raw.count)
    while true {
      let r = await s.read()
      let at = s.now()
      let sinceFirst = at - firstClearEnded
      let sameField = TextLanded.sameForClear(first, r)
      let gaveNone = sameField && r.givesNoString
      let decided = clearDecide(
        last: r.raw, placeholder: r.placeholder, sameField: sameField,
        noStringTwice: gaveNone && previousGaveNone, clearsSent: clearsSent,
        sinceFirst: sinceFirst, bound: ask.clearBound)
      let (step, looked) = await again.step(decided, r, sameField: sameField, at: at, s)
      previousGaveNone = gaveNone
      let read = ClearRead(r, same: sameField, sinceFirst: sinceFirst, decision: step, looked: looked)
      a.clearReads.append(read)
      switch step {
      case .empty:
        a.identifiedBy = TextLanded.same(first, r).1
        a.clearResult = ClearResult(emptyAt: read)
        return true
      case .residue:
        remained(r, sameField: sameField, &a, notReadEmpty: notReadEmpty)
        return nil
      case .clearAgain(let deletes), .tapAgain(_, let deletes):
        if case .tapAgain(let point, _) = step {
          await s.tap(point)
          a.retaps += 1
        }
        guard await sent({ try await s.sendDeletes(deletes) }, &a) else { return nil }
        clearsSent += 1
        a.clears = clearsSent
        (again.runEnded, again.lengthBefore) = (s.now(), r.raw?.count ?? again.lengthBefore)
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

  static func sent(_ send: () async throws -> Void, _ a: inout Answer) async -> Bool {
    do {
      try await send()
      return true
    } catch {
      a.kind = .sendFailed
      a.clearResult = .sendFailed
      return false
    }
  }
}

extension FillSequence.ClearStep {
  var isClearAgain: Bool {
    if case .clearAgain = self { return true }
    return false
  }
}
