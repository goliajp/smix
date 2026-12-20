import Foundation

extension FillSequence {
  /// What the read before the deletes gave.
  public enum FirstForm: String, Sendable {
    case text, empty
    case noString = "no-string"
    case absent

    init(_ first: TextLanded.Read) {
      guard first.present else {
        self = .absent
        return
      }
      self = first.raw.map { $0.isEmpty ? .empty : .text } ?? .noString
    }
  }

  /// How a clear ended.
  public enum ClearResult: String, Sendable {
    case emptyString = "empty-string"
    case emptyPlaceholder = "empty-placeholder"
    case emptyPair = "empty-pair"
    case residue
    case notRead = "not-read"
    case blind, sendFailed

    /// by the read the poll ended on as empty
    init(emptyAt read: ClearRead) {
      switch read.valueKind {
      case .empty: self = .emptyString
      case .placeholder: self = .emptyPlaceholder
      case .text, .missing, .notAString: self = .emptyPair
      }
    }
  }

  /// One read of the clear's poll, as the runner's log tells it. It holds no
  /// text, length, identifier or frame.
  public struct ClearRead: Equatable, Sendable {
    public enum Value: String, Sendable {
      case empty, placeholder, text, missing
      case notAString = "not-a-string"
    }
    public var present: Bool
    public var type: String
    public var same: Bool
    public var valueKind: Value
    /// since the first delete run ended
    public var ms: Int
    public var decision: ClearStep
    /// the place of a tap again was under the keyboard or another window, so
    /// none went; the log says `covered` in place of `decision`
    public var covered = false
  }

  /// The runner-log lines of a clear, none when `clears` is nil.
  public static func logLines(_ a: Answer, route: Route, request: Int) -> [String] {
    guard let clears = a.clears, let first = a.firstForm, let result = a.clearResult else { return [] }
    let reads = a.clearReads.enumerated().map { i, r in
      "smix-runner: fill-clear-read req=\(request) n=\(i + 1) ms=\(r.ms) present=\(r.present) "
        + "type=\(r.present ? r.type : "-") same=\(r.same) value=\(r.valueKind.rawValue) "
        + "decision=\(r.covered ? "covered" : r.decision.word)"
    }
    return reads + [
      "smix-runner: fill-clear-end req=\(request) route=\(route.word) reads=\(a.clearReads.count) "
        + "clears=\(clears) first=\(first.rawValue) result=\(result.rawValue) "
        + "retaps=\(a.retaps)"
    ]
  }
}

extension FillSequence.ClearRead {
  init(
    _ r: TextLanded.Read, same: Bool, sinceFirst: TimeInterval, decision: FillSequence.ClearStep,
    covered: Bool
  ) {
    present = r.present
    type = r.type
    self.same = same
    if let raw = r.raw {
      valueKind = raw.isEmpty ? .empty : raw == r.placeholder ? .placeholder : .text
    } else {
      valueKind = r.valueKind == .notString ? .notAString : .missing
    }
    ms = Int((sinceFirst * 1000).rounded())
    self.decision = decision
    self.covered = covered
  }
}

extension FillSequence.ClearStep {
  fileprivate var word: String {
    switch self {
    case .empty: return "empty"
    case .clearAgain: return "clearAgain"
    case .tapAgain: return "tapAgain"
    case .lookAgain: return "lookAgain"
    case .residue: return "residue"
    }
  }
}

extension FillSequence.Route {
  fileprivate var word: String {
    switch self {
    case .fill: return "fill"
    case .clear: return "clear"
    case .inputText: return "input-text"
    }
  }
}
