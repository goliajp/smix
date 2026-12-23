import XCTest
import FlyingFox
@testable import SmixRunnerCore

/// fill/clear/pressKey timing emitted to SDK side via response
/// body `stages` field (mirrors TapRoute.TapStages wire convention).
final class KeyboardRouteStagesTest: XCTestCase {

  private func parseBody(_ resp: HTTPResponse) async throws -> [String: Any] {
    let data = try await resp.bodyData
    return (try? JSONSerialization.jsonObject(with: data, options: []))
      as? [String: Any] ?? [:]
  }

  func test_successWithStages_serializesOkAndStages() async throws {
    let resp = KeyboardRoute.successWithStages(focusMs: 12, daemonSendMs: 34)
    XCTAssertEqual(resp.statusCode, .ok)
    let json = try await parseBody(resp)
    XCTAssertEqual(json["ok"] as? Bool, true)
    let stages = json["stages"] as? [String: Any]
    XCTAssertNotNil(stages)
    XCTAssertEqual(stages?["focus_ms"] as? Int, 12)
    XCTAssertEqual(stages?["daemon_send_ms"] as? Int, 34)
  }

  func test_success_backwardCompatible_noStages() async throws {
    let resp = KeyboardRoute.success()
    let json = try await parseBody(resp)
    XCTAssertEqual(json["ok"] as? Bool, true)
    XCTAssertNil(json["stages"], "legacy success() must not emit stages field")
  }

  // T6: every body of a fill, a typing and a clear, byte for byte
  private typealias A = FillSequence.Answer

  private func answer(
    _ kind: A.Kind, masked: Bool = false, before: String? = "zq", held: String? = "ada",
    previous: String? = nil, clears: Int? = nil, focus: String? = nil
  ) -> A {
    var a = A(FillSequence.Ask(text: "ada"))
    a.kind = kind
    a.masked = masked
    a.identifiedBy = .identifier
    a.beforeText = before
    a.heldText = held
    a.heldLength = held?.count
    a.previousText = previous
    a.clears = clears
    a.focusJudged = focus
    a.waitedMs = 6000
    return a
  }

  private static let focused = TextLanded.Read.of(
    .init(typeNumber: 49, identifier: "other", label: "", frame: [0, 400, 300, 40],
          value: "zq-marker", placeholder: nil))

  /// (name, route, answer, the body expected, or nil for the masked twin's own expectation)
  private func bodies(masked: Bool) -> [(String, FillSequence.Route, A, String)] {
    let m = masked
    let still = answer(.unread("still_changing"), masked: m, held: "adX", previous: "ad")
    let differs = answer(.differs, masked: m, held: "ADA")
    let residue = answer(.fieldNotEmpty(remains: "zq"), masked: m, before: "zq-held", clears: 2)
    let stillBody = m
      ? #"{"ok":true,"readOutcome":"unread","unreadBecause":"still_changing","saw":"the field still changed after 3 s: it read 2 and then 3 characters","masked":true,"identifiedBy":"identifier","typedLength":3,"beforeLength":2,"heldLength":3,"previousLength":2}"#
      : #"{"ok":true,"readOutcome":"unread","unreadBecause":"still_changing","saw":"the field still changed after 3 s: it read 2 and then 3 characters","masked":false,"identifiedBy":"identifier","typedLength":3,"beforeLength":2,"heldLength":3,"previousLength":2,"heldText":"adX","previousText":"ad"}"#
    let differsBody = m
      ? #"{"ok":false,"error":"text_did_not_land","readOutcome":"differs","masked":true,"identifiedBy":"identifier","typedLength":3,"beforeLength":2,"heldLength":3,"saw":"the masked field reads 3 characters where 3 were typed: it differs from the input"}"#
      : #"{"ok":false,"error":"text_did_not_land","readOutcome":"differs","masked":false,"identifiedBy":"identifier","typedLength":3,"beforeLength":2,"heldLength":3,"heldText":"ADA","saw":"the field reads 3 characters, not the 3 typed, at two reads in a row"}"#
    let residueBody = m
      ? #"{"ok":false,"error":"field_not_empty","masked":true,"beforeLength":7,"remainsLength":2,"clears":2,"saw":"the field still held 2 characters 2 s after it was cleared 2 times; nothing was typed"}"#
      : #"{"ok":false,"error":"field_not_empty","masked":false,"beforeLength":7,"remainsLength":2,"remainsText":"zq","clears":2,"saw":"the field still held 2 characters 2 s after it was cleared 2 times; nothing was typed"}"#
    let refused = answer(.unread("read_failed"), masked: m, before: "zq-held", held: nil, clears: 1)
    let refusedBody = #"{"ok":true,"readOutcome":"unread","unreadBecause":"read_failed","saw":"the field could not be read","masked":\#(m),"clears":1,"beforeLength":7}"#
    let texts: [(String, FillSequence.Route, A, String)] = [
      ("unread still_changing", .fill, still, stillBody),
      ("differs /fill", .fill, differs, differsBody),
      ("differs /input-text", .inputText, differs, differsBody),
      ("field-not-empty /fill", .fill, residue, residueBody),
      ("field-not-empty /clear", .clear, residue, residueBody),
      ("clear-unread after deletes", .clear, refused, refusedBody),
    ]
    if masked { return texts }
    let away = answer(.focusNotInTarget(focused: Self.focused, tappedTakesText: true, tappedSeen: true))
    let awayBody = #"{"ok":false,"error":"focus_not_in_target","focused":{"identifier":"other","type":"textField","frame":[0,400,300,40]},"tappedTakesText":true,"waitedMs":6000,"saw":"the keyboard focus is in textField \"other\" at (0, 400, 300, 40) after 6 s, not in what was tapped"}"#
    return texts + [
      ("matched /fill", .fill, answer(.matched),
       #"{"ok":true,"readOutcome":"matched","masked":false,"identifiedBy":"identifier","typedLength":3,"beforeLength":2,"heldLength":3,"stages":{"daemon_send_ms":5,"focus_ms":4}}"#),
      ("matched /input-text", .inputText, answer(.matched),
       #"{"ok":true,"readOutcome":"matched","masked":false,"identifiedBy":"identifier","typedLength":3,"beforeLength":2,"heldLength":3}"#),
      ("unread no_value", .fill, answer(.unread("no_value"), held: nil),
       #"{"ok":true,"readOutcome":"unread","unreadBecause":"no_value","saw":"the focused element gave no value to read","masked":false,"identifiedBy":"identifier","typedLength":3,"beforeLength":2}"#),
      ("unread same_as_placeholder", .fill, answer(.unread("same_as_placeholder"), before: "", held: "type here"),
       #"{"ok":true,"readOutcome":"unread","unreadBecause":"same_as_placeholder","saw":"the field reads its placeholder's own text (9 characters): the runner cannot tell this value from the placeholder","masked":false,"identifiedBy":"identifier","typedLength":3,"beforeLength":0,"heldLength":9}"#),
      ("not-read-empty", .fill, answer(.notReadEmpty, before: "zq-held", held: nil, clears: 1),
       #"{"ok":false,"error":"field_not_empty","unreadBecause":"read_failed","masked":false,"beforeLength":7,"clears":1,"saw":"the field could not be read after it was cleared"}"#),
      ("cleared", .clear, answer(.cleared, before: "zq-held", held: "", clears: 1),
       #"{"ok":true,"readOutcome":"matched","masked":false,"identifiedBy":"identifier","beforeLength":7,"heldLength":0,"clears":1,"stages":{"daemon_send_ms":5,"focus_ms":4}}"#),
      ("clear-unread", .clear, answer(.unread("no_value"), before: nil, held: nil, clears: 1),
       #"{"ok":true,"readOutcome":"unread","unreadBecause":"no_value","saw":"the focused element gave no value to read","clears":1}"#),
      ("focus-not-in-target /fill", .fill, away, awayBody),
      ("focus-not-in-target /input-text", .inputText, away, awayBody),
      ("focus-not-in-target /clear", .clear, away, awayBody),
    ] + sharedNames() + refusedAndForced()
  }

  /// The bodies of a refusal for a name that did not decide.
  private func sharedNames() -> [(String, FillSequence.Route, A, String)] {
    func shared(_ count: Int, fields: Bool, place: Bool) -> A {
      var a = answer(.focusNotInTarget(focused: Self.focused, tappedTakesText: fields, tappedSeen: true))
      a.shared = .init(count: count, areFields: fields, hasPlace: place)
      return a
    }
    func body(_ takes: Bool, _ clause: String) -> String {
      #"{"ok":false,"error":"focus_not_in_target","focused":{"identifier":"other","type":"textField","frame":[0,400,300,40]},"tappedTakesText":\#(takes),"sharedName":true,"waitedMs":6000,"saw":"the keyboard focus is in textField \"other\" at (0, 400, 300, 40) after 6 s, not in what was tapped; \#(clause)"}"#
    }
    let decides = "so the place of the tap decides and the focused field does not hold it"
    let nothing = "and the request sent no place, so nothing tells them apart"
    return [
      ("shared by fields, a place", .fill, shared(2, fields: true, place: true),
       body(true, "2 fields carry the name that was tapped, \(decides)")),
      ("shared by fields, no place", .clear, shared(3, fields: true, place: false),
       body(true, "3 fields carry the name that was tapped, \(nothing)")),
      ("shared by elements, a place", .inputText, shared(2, fields: false, place: true),
       body(false, "2 elements carry the name that was tapped, \(decides)")),
      ("shared by elements, no place", .fill, shared(2, fields: false, place: false),
       body(false, "2 elements carry the name that was tapped, \(nothing)")),
    ]
  }

  /// The bodies of a refusal for the focus, and of keys sent without a judgement.
  private func refusedAndForced() -> [(String, FillSequence.Route, A, String)] {
    let unseen = answer(.focusNotInTarget(focused: Self.focused, tappedTakesText: false, tappedSeen: false))
    func forced(_ word: String, focused: Bool, clears: Int?) -> A {
      // the answer holds texts and lengths that the forced body must not write
      var a = answer(.unread("focus_not_judged"), masked: true, clears: clears, focus: word)
      a.focused = focused ? Self.focused : nil
      return a
    }
    let saw = "the keys were sent without the keyboard focus seen in what was tapped: the look said"
    let other = #""focused":{"identifier":"other","type":"textField","frame":[0,400,300,40]}"#
    return [
      ("focus-not-seen", .fill, answer(.focusNotSeen(notMade: nil)),
       #"{"ok":false,"error":"focus_not_seen","waitedMs":6000,"saw":"no element held the keyboard focus for 6 s"}"#),
      ("focus-not-seen, look not made", .clear, answer(.focusNotSeen(notMade: .rootSnapshotFailed)),
       #"{"ok":false,"error":"focus_not_seen","waitedMs":6000,"saw":"the keyboard focus could not be looked for (root snapshot failed) for 6 s"}"#),
      ("focus-not-in-target, tapped not seen", .inputText, unseen,
       #"{"ok":false,"error":"focus_not_in_target","focused":{"identifier":"other","type":"textField","frame":[0,400,300,40]},"tappedTakesText":false,"tappedSeen":false,"waitedMs":6000,"saw":"the keyboard focus is in textField \"other\" at (0, 400, 300, 40) after 6 s, not in what was tapped"}"#),
      ("forced /fill", .fill, forced("elsewhere", focused: true, clears: 1),
       #"{"ok":true,"readOutcome":"unread","unreadBecause":"focus_not_judged","saw":"\#(saw) elsewhere","focusJudged":"elsewhere",\#(other),"typedLength":3,"clears":1}"#),
      ("forced /input-text", .inputText, forced("noFocusSeen", focused: false, clears: nil),
       #"{"ok":true,"readOutcome":"unread","unreadBecause":"focus_not_judged","saw":"\#(saw) noFocusSeen","focusJudged":"noFocusSeen","typedLength":3}"#),
      ("forced /clear", .clear, forced("tappedNotSeen", focused: true, clears: 1),
       #"{"ok":true,"readOutcome":"unread","unreadBecause":"focus_not_judged","saw":"\#(saw) tappedNotSeen","focusJudged":"tappedNotSeen",\#(other),"clears":1}"#),
    ]
  }

  func testAForcedBodySaysNothingOfAFieldsText() {
    let forced = refusedAndForced().filter { $0.0.hasPrefix("forced") }
    XCTAssertEqual(forced.count, 3)
    for (name, route, a, _) in forced {
      let body = FillSequence.body(a, route: route, stages: (4, 5)) ?? ""
      for key in ["masked", "beforeLength", "heldLength", "heldText", "zq-marker", "stages"] {
        XCTAssertEqual(count(key, in: body), 0, "\(name): \(key)")
      }
    }
  }

  private func count(_ needle: String, in hay: String) -> Int {
    hay.components(separatedBy: needle).count - 1
  }

  func testEveryBodyByName() {
    let all = bodies(masked: false) + bodies(masked: true)
    XCTAssertEqual(all.count, 32)
    XCTAssertEqual(Set(all.map(\.0)).count, 26)
    for (name, route, a, want) in all {
      XCTAssertEqual(FillSequence.body(a, route: route, stages: (4, 5)), want, name)
    }
  }

  func testWhatABodyHoldsAndWhatItNeverHolds() {
    for word in ["in", "inBox", "noFocusSeen", "tappedNotSeen"] {
      let body = FillSequence.body(answer(.matched, focus: word), route: .fill, stages: nil) ?? ""
      XCTAssertEqual(count(#""focusJudged":"\#(word)""#, in: body), 1, body)
    }
    XCTAssertEqual(count("focusJudged", in: FillSequence.body(answer(.matched), route: .fill, stages: nil) ?? ""), 0)
    let cleared = answer(.cleared, held: "", clears: 1, focus: "in")
    XCTAssertEqual(count(#""focusJudged":"in""#, in: FillSequence.body(cleared, route: .clear, stages: nil) ?? ""), 1)
    XCTAssertEqual(count("focusJudged", in: FillSequence.body(answer(.cleared, held: "", clears: 1), route: .clear, stages: nil) ?? ""), 0)
    let away = FillSequence.body(
      answer(.focusNotInTarget(focused: Self.focused, tappedTakesText: false, tappedSeen: true)), route: .fill,
      stages: nil) ?? ""
    XCTAssertEqual(count("zq-marker", in: away), 0)
    XCTAssertEqual(count(#""identifier":"other""#, in: away), 1)
    for (name, route, a, _) in bodies(masked: true) {
      let body = FillSequence.body(a, route: route, stages: nil) ?? ""
      for key in ["heldText", "previousText", "remainsText"] { XCTAssertEqual(count(key, in: body), 0, name) }
    }
    var plainTexts = 0
    for (_, route, a, _) in bodies(masked: false).prefix(5) {
      let body = FillSequence.body(a, route: route, stages: nil) ?? ""
      plainTexts += ["heldText", "remainsText"].map { count($0, in: body) }.reduce(0, +)
    }
    XCTAssertEqual(plainTexts, 5)
    let differs = FillSequence.body(answer(.differs, held: "ADA"), route: .fill, stages: nil) ?? ""
    let saw = differs.components(separatedBy: #""saw":"#).last ?? ""
    XCTAssertEqual(count("ADA", in: saw) + count("ada", in: saw), 0)
    XCTAssertEqual(count(#""heldText":"ADA""#, in: differs), 1)
    var secret = answer(.differs, held: "ADA")
    secret.secret = true
    XCTAssertEqual(count("heldText", in: FillSequence.body(secret, route: .fill, stages: nil) ?? ""), 0)
  }
}
