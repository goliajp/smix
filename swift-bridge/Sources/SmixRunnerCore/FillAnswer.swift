import FlyingFox
import Foundation

extension FillSequence {
  /// What a fill, a clear or a typing found. The texts are kept here; the
  /// body writes them only for a field that does not mask with no secret.
  public struct Answer: Equatable, Sendable {
    public enum Kind: Equatable, Sendable {
      case matched, differs, notReadEmpty, cleared, sendFailed
      /// the `unreadBecause` word
      case unread(String)
      case fieldNotEmpty(remains: String)
      /// `tappedSeen`: false when the host named what it tapped and no node carried the name
      case focusNotInTarget(focused: TextLanded.Read, tappedTakesText: Bool, tappedSeen: Bool)
      /// no element held the keyboard focus, or the look could not be made, until the bound
      case focusNotSeen(notMade: FocusInTarget.LookNotMade?)

      /// the text was sent, and no reading says that it did not land
      var wentIn: Bool {
        switch self {
        case .matched, .unread: return true
        case .differs, .notReadEmpty, .cleared, .sendFailed, .fieldNotEmpty, .focusNotInTarget,
          .focusNotSeen: return false
        }
      }
    }
    public var kind: Kind = .sendFailed
    public var secret: Bool
    public var masked = false
    public var identifiedBy: TextLanded.Identity = .typeAndFrame
    public var typedLength: Int?
    /// what the field held before the clear (or before the keys)
    public var beforeText: String?
    public var heldText: String?
    public var heldLength: Int?
    public var previousText: String?
    public var clears: Int?
    /// nil: the clear did not begin
    public var firstForm: FirstForm?
    public var clearResult: ClearResult?
    public var clearReads: [ClearRead] = []
    /// taps a clear sent again at the place the request tapped, before a backward run
    public var retaps = 0
    public var focusJudged: String?
    /// why the last look could not be made; nil when it was
    public var lookNotMade: FocusInTarget.LookNotMade?
    /// why the name did not decide, when the refusal rests on that
    public var shared: FocusInTarget.Shared?
    /// the element that held the focus when keys were sent to a named target; its text is never written
    public var focused: TextLanded.Read?
    public var waitedMs = 0
    public var readBound: TimeInterval
    public var clearBound: TimeInterval
    public var wantLength: Int
    public var wantIsReads: Bool

    init(_ ask: Ask) {
      secret = ask.secret
      typedLength = ask.text.count
      readBound = ask.readBound
      clearBound = ask.clearBound
      wantLength = (ask.reads ?? ask.text).count
      wantIsReads = ask.reads != nil
    }

    /// The last two reads after the keys, as the body reports them. A last
    /// read of another field says nothing of this one: `masked` and the
    /// identity are of the read it was compared with, and no length is said.
    mutating func record(
      reads: [TextLanded.Read], first: TextLanded.Read, before: String, want: String
    ) {
      guard let r = reads.last, r.present else { return }
      let ref = first.present ? first : (reads.first { $0.present } ?? r)
      let (same, by) = TextLanded.same(ref, r)
      guard same else {
        masked = ref.masked
        identifiedBy = ref.identifier.isEmpty ? .typeAndFrame : .identifier
        return
      }
      masked = r.masked
      identifiedBy = by
      heldText = TextLanded.held(r, before: before, want: want)
      heldLength = heldText?.count
      if reads.count >= 2 {
        previousText = TextLanded.held(reads[reads.count - 2], before: before, want: want)
      }
    }
  }

  public enum Route { case fill, clear, inputText }

  /// The body of an answer; nil for a send that failed, which each route
  /// answers as it did before the field was read back.
  public static func body(_ a: Answer, route: Route, stages: (focusMs: UInt32, sendMs: UInt32)?)
    -> String?
  {
    let shows = !a.masked && !a.secret
    var keys: [(String, String)]
    switch a.kind {
    case .sendFailed:
      return nil
    case .matched, .cleared:
      keys = [("ok", "true"), ("readOutcome", q("matched")), ("masked", "\(a.masked)"),
        ("identifiedBy", q(a.identifiedBy.rawValue))]
      if route != .clear { keys.append(("typedLength", n(a.typedLength))) }
      keys += [("beforeLength", n(a.beforeText?.count)), ("heldLength", n(a.heldLength))]
      if route == .clear { keys.append(("clears", n(a.clears))) }
    case .unread("focus_not_judged"):
      // the keys went with no field read: nothing of a field's text or masking is said
      var forced = [("ok", "true"), ("readOutcome", q("unread")),
        ("unreadBecause", q("focus_not_judged")), ("saw", q(forcedSaw(a))),
        ("focusJudged", qn(a.focusJudged))]
      if let f = a.focused { forced.append(("focused", focusedObject(f))) }
      if route != .clear { forced.append(("typedLength", n(a.typedLength))) }
      forced.append(("clears", n(a.clears)))
      return object(forced.filter { $0.1 != "null" })
    case .unread(let why) where route == .clear:
      keys = [("ok", "true"), ("readOutcome", q("unread")), ("unreadBecause", q(why)),
        ("saw", q(unreadSaw(why, a)))]
      if a.beforeText != nil { keys.append(("masked", "\(a.masked)")) }
      keys += [("clears", n(a.clears)), ("beforeLength", n(a.beforeText?.count))]
    case .unread(let why):
      keys = [("ok", "true"), ("readOutcome", q("unread")), ("unreadBecause", q(why)),
        ("saw", q(unreadSaw(why, a))), ("masked", "\(a.masked)"),
        ("identifiedBy", q(a.identifiedBy.rawValue)), ("typedLength", n(a.typedLength)),
        ("beforeLength", n(a.beforeText?.count)), ("heldLength", n(a.heldLength))]
      if why == "still_changing" {
        keys.append(("previousLength", n(a.previousText?.count)))
        if shows { keys += [("heldText", qn(a.heldText)), ("previousText", qn(a.previousText))] }
      }
    case .differs:
      keys = [("ok", "false"), ("error", q("text_did_not_land")), ("readOutcome", q("differs")),
        ("masked", "\(a.masked)"), ("identifiedBy", q(a.identifiedBy.rawValue)),
        ("typedLength", n(a.typedLength)), ("beforeLength", n(a.beforeText?.count)),
        ("heldLength", n(a.heldLength))]
      if shows { keys.append(("heldText", qn(a.heldText))) }
      keys.append(("saw", q(differsSaw(a))))
    case .fieldNotEmpty(let remains):
      keys = [("ok", "false"), ("error", q("field_not_empty")), ("masked", "\(a.masked)"),
        ("beforeLength", n(a.beforeText?.count)), ("remainsLength", "\(remains.count)")]
      if shows { keys.append(("remainsText", q(remains))) }
      keys += [("clears", n(a.clears)), ("saw", q(
        "the field still held \(remains.count) characters \(secs(a.clearBound)) s after it was "
          + "cleared \(a.clears ?? 0) times; nothing was typed"))]
    case .notReadEmpty:
      keys = [("ok", "false"), ("error", q("field_not_empty")), ("unreadBecause", q("read_failed")),
        ("masked", "\(a.masked)"), ("beforeLength", n(a.beforeText?.count)), ("clears", n(a.clears)),
        ("saw", q("the field could not be read after it was cleared"))]
    case .focusNotInTarget(let f, let takes, let tappedSeen):
      let at = "(\(f.frame.map(num).joined(separator: ", ")))"
      var away = [("ok", "false"), ("error", q("focus_not_in_target")), ("focused", focusedObject(f)),
        ("tappedTakesText", "\(takes)")]
      if !tappedSeen { away.append(("tappedSeen", "false")) }
      if a.shared != nil { away.append(("sharedName", "true")) }
      return object(away + [("waitedMs", "\(a.waitedMs)"), ("saw", q(
        "the keyboard focus is in \(f.type) \"\(f.identifier)\" at \(at) after "
          + "\(secs(Double(a.waitedMs) / 1000)) s, not in what was tapped" + (a.shared.map(sharedSaw) ?? "")))])
    case .focusNotSeen(let notMade):
      let waited = secs(Double(a.waitedMs) / 1000)
      let saw = notMade.map { "the keyboard focus could not be looked for (\($0.rawValue)) for \(waited) s" }
        ?? "no element held the keyboard focus for \(waited) s"
      return object([("ok", "false"), ("error", q("focus_not_seen")), ("waitedMs", "\(a.waitedMs)"),
        ("saw", q(saw))])
    }
    if let word = a.focusJudged { keys.append(("focusJudged", q(word))) }
    if route != .clear, let f = a.focused, a.kind.wentIn { keys.append(("focused", focusedObject(f))) }
    // /input-text never carried stages: it makes no focus tap to time
    if let stages, route != .inputText, a.kind == .matched || a.kind == .cleared {
      keys.append(("stages", #"{"daemon_send_ms":\#(stages.sendMs),"focus_ms":\#(stages.focusMs)}"#))
    }
    return object(keys.filter { $0.1 != "null" })
  }

  public static func response(_ body: String) -> HTTPResponse {
    HTTPResponse(statusCode: .ok, headers: [.contentType: "application/json"], body: Data(body.utf8))
  }

  static func unreadSaw(_ why: String, _ a: Answer) -> String {
    switch why {
    case "field_left": return "no element held the keyboard focus when the field was read"
    case "focus_moved": return "the keyboard focus was in another element when the field was read"
    case "read_failed": return "the field could not be read"
    case "still_changing":
      return "the field still changed after \(secs(a.readBound)) s: it read "
        + "\(a.previousText?.count ?? 0) and then \(a.heldLength ?? 0) characters"
    case "same_as_placeholder":
      return "the field reads its placeholder's own text (\(a.heldLength ?? 0) characters): "
        + "the runner cannot tell this value from the placeholder"
    default: return "the focused element gave no value to read"
    }
  }

  static func forcedSaw(_ a: Answer) -> String {
    "the keys were sent without the keyboard focus seen in what was tapped: "
      + (a.lookNotMade.map { "it could not be looked for (\($0.rawValue))" }
        ?? "the look said \(a.focusJudged ?? "nothing")")
  }

  static func sharedSaw(_ s: FocusInTarget.Shared) -> String {
    "; \(s.count) \(s.areFields ? "fields" : "elements") carry the name that was tapped, "
      + (s.hasPlace
        ? "so the place of the tap decides and the focused field does not hold it"
        : "and the request sent no place, so nothing tells them apart")
  }

  /// The focused element's identifier, type and frame; never its text.
  private static func focusedObject(_ f: TextLanded.Read) -> String {
    #"{"identifier":\#(q(f.identifier)),"type":\#(q(f.type)),"frame":[\#(f.frame.map(num).joined(separator: ","))]}"#
  }

  static func differsSaw(_ a: Answer) -> String {
    let held = a.heldLength ?? 0
    if a.masked {
      return "the masked field reads \(held) characters where \(a.wantLength) were typed: "
        + "it differs from the input"
    }
    let what = a.wantIsReads ? "it was to read" : "typed"
    return "the field reads \(held) characters, not the \(a.wantLength) \(what), at two reads in a row"
  }

  private static func object(_ keys: [(String, String)]) -> String {
    "{" + keys.map { "\(q($0.0)):\($0.1)" }.joined(separator: ",") + "}"
  }

  private static func n(_ v: Int?) -> String { v.map(String.init) ?? "null" }
  private static func qn(_ s: String?) -> String { s.map(q) ?? "null" }

  private static func num(_ v: Double) -> String {
    v == v.rounded() && abs(v) < 1e15 ? String(Int(v)) : String(v)
  }

  private static func secs(_ v: TimeInterval) -> String { num((v * 10).rounded() / 10) }

  /// A JSON string literal: quote, backslash and control characters escaped.
  static func q(_ s: String) -> String {
    var out = "\""
    for scalar in s.unicodeScalars {
      switch scalar {
      case "\"": out += "\\\""
      case "\\": out += "\\\\"
      case "\n": out += "\\n"
      case "\r": out += "\\r"
      case "\t": out += "\\t"
      default:
        if scalar.value < 0x20 {
          out += String(format: "\\u%04x", scalar.value)
        } else {
          out.unicodeScalars.append(scalar)
        }
      }
    }
    return out + "\""
  }
}
