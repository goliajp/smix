import Foundation

@testable import SmixRunnerCore

/// A field and a clock for `FillSequence`: every closure call is logged
/// (sleeps are counted, not logged), and time moves only when a step says so.
final class FillStandIn {
  var value: String
  /// the delete run, counted from 1, from which deletes take
  var deletesTakeFrom: Int
  /// what the field makes of text typed into it
  var rewrite: (String) -> String = { $0 }
  var masked = false
  /// a read by its index, from 0, in place of the field's own
  var readOverride: (Int) -> TextLanded.Read? = { _ in nil }
  /// the look by its index, from 0; nil: `in`, read from the field
  var lookScript: (Int) -> FocusInTarget.Look? = { _ in nil }
  var deleteSeconds: TimeInterval = 0

  var log: [String] = []
  var t: TimeInterval = 0
  var reads = 0
  var looks = 0
  var deleteRuns = 0
  var textSends = 0
  var sleeps = 0
  var slept: TimeInterval = 0
  var readsBeforeFirstDelete: Int?
  var sleepsBeforeFirstDelete: Int?

  init(_ value: String, deletesTakeFrom: Int = 1) {
    self.value = value
    self.deletesTakeFrom = deletesTakeFrom
  }

  var fieldRead: TextLanded.Read {
    .of(.init(typeNumber: masked ? 50 : 49, identifier: "email", label: "", frame: [0, 100, 300, 40],
              value: value, placeholder: nil))
  }

  static let elsewhere = FocusInTarget.Look(
    seen: .elsewhere(tappedTakesText: true),
    read: .of(.init(typeNumber: 49, identifier: "other", label: "", frame: [0, 400, 300, 40],
                    value: "zq-marker", placeholder: nil)),
    readByQuery: true)

  var steps: FillSequence.Steps {
    FillSequence.Steps(
      read: {
        self.log.append("read")
        defer { self.reads += 1 }
        return self.readOverride(self.reads) ?? self.fieldRead
      },
      look: { _ in
        self.log.append("look")
        defer { self.looks += 1 }
        return self.lookScript(self.looks)
          ?? FocusInTarget.Look(seen: .inTarget, read: self.fieldRead, readByQuery: true)
      },
      sendDeletes: { n in
        self.log.append("deletes(\(n))")
        if self.deleteRuns == 0 {
          self.readsBeforeFirstDelete = self.reads
          self.sleepsBeforeFirstDelete = self.sleeps
        }
        self.deleteRuns += 1
        self.t += self.deleteSeconds
        if self.deleteRuns >= self.deletesTakeFrom { self.value = String(self.value.dropLast(n)) }
      },
      sendText: { text in
        self.log.append("text")
        self.textSends += 1
        self.value = self.rewrite(self.value + text)
      },
      sleep: { s in
        self.sleeps += 1
        self.slept += s
        self.t += s
      },
      now: { self.t })
  }
}
