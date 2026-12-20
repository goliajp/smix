import Foundation

extension FillSequence {
  public enum ClearStep: Equatable, Sendable { case empty, clearAgain(deletes: Int), lookAgain, residue }

  /// Which way a delete key takes: `backward` the character before the
  /// caret, `forward` the one after it.
  public enum DeleteKey: Equatable, Sendable { case backward, forward }

  /// The runs of the second clear, each `deletes` keys long. A backward run
  /// takes only what stands before the caret, and the tap puts the caret where
  /// it lands: a field the first run made shorter but left holding text had
  /// its caret inside the text, and the rest stands after it, so a forward run
  /// follows. The backward run stays first for a rest before the caret: a first
  /// run whose keys were partly lost, or a character one key does not take
  /// whole. A field the first run left as long as it was gets the backward run
  /// alone.
  public static func secondRuns(firstLength: Int, lastLength: Int, deletes: Int)
    -> [(count: Int, key: DeleteKey)]
  {
    lastLength < firstLength ? [(deletes, .backward), (deletes, .forward)] : [(deletes, .backward)]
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
    if sameField, let last, clearsSent == 1 && sinceFirst >= 0.5 {
      return .clearAgain(deletes: last.count + 4)
    }
    return .lookAgain
  }

  /// Step 3. true: the field was read empty, or gave no String twice after its
  /// text was deleted; false: it could not be read and four deletes were sent
  /// blind; nil: the answer is in `a`, type nothing.
  static func clearStep(
    _ ask: Ask, _ s: Steps, _ first: TextLanded.Read, _ a: inout Answer, notReadEmpty: Bool
  ) async -> Bool? {
    a.firstForm = FirstForm(first)
    guard first.present, let raw = first.raw else {
      guard await sent({ try await s.sendDeletes(4, .backward) }, &a) else { return nil }
      a.clears = 1
      a.clearResult = .blind
      return false
    }
    a.clears = 0
    if raw.isEmpty {
      a.clearResult = .emptyString
      return true
    }
    guard await sent({ try await s.sendDeletes(raw.count + 4, .backward) }, &a) else { return nil }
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
        let runs = secondRuns(firstLength: raw.count, lastLength: r.raw?.count ?? raw.count, deletes: deletes)
        for run in runs {
          // the backward run can move the focus: forward keys go only into the cleared field
          if run.key == .forward {
            let now = await s.read()
            guard TextLanded.sameForClear(first, now) else {
              a.clears = 2
              remained(now, sameField: false, &a, notReadEmpty: notReadEmpty)
              return nil
            }
          }
          guard await sent({ try await s.sendDeletes(run.count, run.key) }, &a) else { return nil }
        }
        a.forwardSent = runs.contains { $0.key == .forward }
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
