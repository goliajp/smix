import XCTest

@testable import SmixRunnerCore

/// A field and a clock for `FillSequence`: every closure call is logged
/// (sleeps are counted, not logged), and time moves only when a step says so.
final class FillStandIn {
  /// what a field that holds nothing reads as
  enum EmptyForm: Equatable { case emptyString, missing, notString, placeholder(String) }
  struct SendFailed: Error {}

  var value: String
  var emptyForm = EmptyForm.emptyString
  var identifier = "email"
  var typeNumber: UInt = 49
  var frame: [Double] = [0, 100, 300, 40]
  /// what a delete run leaves of the field's text
  var deleteTakes: (String, Int) -> String = { text, n in String(text.dropLast(n)) }
  /// characters after the caret; a delete run takes only what is before them
  var afterCaret = 0
  /// the app's frame
  var appFrame: [Double] = [0, 0, 400, 800]
  /// the windows drawn over the app's, as the look before a tap again reads them
  var windows: [FillSequence.RetapLook.Window] = []
  /// the characters after the caret that the nth tap (from 1) leaves
  var tapLeaves: (Int) -> Int = { _ in 0 }
  var deletesFail = false
  var textFails = false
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
  /// a second field; while it is set the keyboard focus is in it, so keys
  /// and reads reach it and not this field
  var other: String?

  var log: [String] = []
  var t: TimeInterval = 0
  var reads = 0
  var looks = 0
  var deleteRuns = 0
  var appFrameReads = 0
  var retapLooks = 0
  /// when each tap and each delete run came
  var tapTimes: [TimeInterval] = []
  var deleteTimes: [TimeInterval] = []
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
    guard value.isEmpty else { return read(value) }
    switch emptyForm {
    case .emptyString: return read("")
    case .missing: return read(nil)
    case .notString: return read(nil, notString: true)
    case .placeholder(let p): return read(p, placeholder: p)
    }
  }

  /// A read of the field with another value, or of another field.
  func read(
    _ value: String?, identifier: String? = nil, type: UInt? = nil, placeholder: String? = nil,
    notString: Bool = false
  ) -> TextLanded.Read {
    .of(.init(typeNumber: type ?? (masked ? 50 : typeNumber), identifier: identifier ?? self.identifier,
              label: "", frame: frame, value: value, placeholder: placeholder, valueNotString: notString))
  }

  /// A sequence that never answers ends here: the clock passes every bound
  /// and no field is left to read.
  private func runaway() -> Bool {
    if reads == 199 {
      XCTFail("200 reads and no answer")
      t += 1000
    }
    return reads >= 199
  }

  /// A read of the second field holding `value`.
  static func otherRead(_ value: String) -> TextLanded.Read {
    .of(.init(typeNumber: 49, identifier: "other", label: "", frame: [0, 400, 300, 40], value: value,
              placeholder: nil))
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
        if self.runaway() { return .absent }
        return self.readOverride(self.reads) ?? self.other.map(Self.otherRead) ?? self.fieldRead
      },
      look: { _ in
        self.log.append("look")
        defer { self.looks += 1 }
        return self.lookScript(self.looks)
          ?? FocusInTarget.Look(seen: .inTarget, read: self.fieldRead, readByQuery: true)
      },
      appFrame: {
        self.appFrameReads += 1
        return self.appFrame
      },
      tap: { p in
        self.log.append("tap(\(p.map { String(format: "%.2f", $0) }.joined(separator: ",")))")
        self.tapTimes.append(self.t)
        self.afterCaret = min(self.value.count, self.tapLeaves(self.tapTimes.count))
      },
      retapLook: {
        self.retapLooks += 1
        let focused = self.other == nil ? self.frame : Self.otherRead("").frame
        let app = FillSequence.RetapLook.Window(frame: self.appFrame, holdsFocus: true)
        return FillSequence.RetapLook(field: focused, app: self.appFrame, windows: [app] + self.windows)
      },
      sendDeletes: { n in
        self.log.append("deletes(\(n))")
        self.deleteTimes.append(self.t)
        if self.deleteRuns == 0 {
          self.readsBeforeFirstDelete = self.reads
          self.sleepsBeforeFirstDelete = self.sleeps
        }
        if self.deletesFail { throw SendFailed() }
        self.deleteRuns += 1
        self.t += self.deleteSeconds
        if let other = self.other {
          self.other = String(other.dropLast(n))
        } else if self.deleteRuns >= self.deletesTakeFrom {
          let tail = String(self.value.suffix(self.afterCaret))
          self.value = self.deleteTakes(String(self.value.dropLast(tail.count)), n) + tail
        }
      },
      sendText: { text in
        self.log.append("text")
        if self.textFails { throw SendFailed() }
        self.textSends += 1
        if let other = self.other {
          self.other = other + text
        } else {
          let tail = String(self.value.suffix(self.afterCaret))
          self.value = self.rewrite(String(self.value.dropLast(tail.count)) + text + tail)
        }
      },
      sleep: { s in
        self.sleeps += 1
        self.slept += s
        self.t += s
      },
      now: { self.t })
  }
}
