import XCTest
import FlyingFox
@testable import SmixRunnerCore

// HideKeyboardRoute POCO unit tests. Mirrors BackRouteTests
// (parameterless app-level capability). Does not exercise XCUITest — route
// owns only decode + envelope serialization.
//
// case I: decode empty body → request OK (hide-keyboard parameterless)
// case J: decode `{}` empty JSON object body → request OK
// case K: decode non-JSON body → DecodeError.invalidJSON
final class HideKeyboardRouteTests: XCTestCase {

  // case I: empty body — hide-keyboard is parameterless
  func test_decode_empty_body_ok() throws {
    let body = Data()
    let req = try HideKeyboardRoute.decode(body)
    XCTAssertEqual(req, HideKeyboardRoute.HideKeyboardRequest())
  }

  // case J: empty JSON object `{}` body
  func test_decode_empty_object_ok() throws {
    let body = Data(#"{}"#.utf8)
    let req = try HideKeyboardRoute.decode(body)
    XCTAssertEqual(req, HideKeyboardRoute.HideKeyboardRequest())
  }

  // the host's budget is read, so the handler can stop before the host does
  func test_decode_reads_the_budget() throws {
    let req = try HideKeyboardRoute.decode(Data(#"{"budgetMs":20000}"#.utf8))
    XCTAssertEqual(req.budgetMs, 20000)
  }

  // a budget that is not a positive number is no budget, not a zero one
  func test_decode_ignores_a_budget_that_is_not_one() throws {
    XCTAssertNil(try HideKeyboardRoute.decode(Data(#"{"budgetMs":0}"#.utf8)).budgetMs)
    XCTAssertNil(try HideKeyboardRoute.decode(Data(#"{"budgetMs":"soon"}"#.utf8)).budgetMs)
  }

  // case K: not-JSON → DecodeError.invalidJSON
  func test_decode_non_json_throws() {
    let body = Data("not-json".utf8)
    XCTAssertThrowsError(try HideKeyboardRoute.decode(body)) { error in
      XCTAssertEqual(
        error as? HideKeyboardRoute.DecodeError,
        HideKeyboardRoute.DecodeError.invalidJSON
      )
    }
  }
}

// A failure that cannot say which failure it was.
//
// A consumer met `ok:false — the action did not happen` with the keyboard
// unmistakably on screen, and could not tell it from the answer they would
// have got if there had been no keyboard at all. Three different situations
// reached them as the same sentence: the strategies ran and the keyboard
// stayed, an XCUITest exception was caught, and the request context was
// lost. What a caller should do next differs in each.
//
// The typealias even documented one of them ("ok:false when smixGuarded
// caught an NSException") while the handler had a second path to false.
final class HideKeyboardOutcomeTests: XCTestCase {

  private func parse(_ resp: HTTPResponse) async throws -> [String: Any] {
    let data = try await resp.bodyData
    return (try? JSONSerialization.jsonObject(with: data, options: []))
      as? [String: Any] ?? [:]
  }

  func test_absent_keyboard_is_success() async throws {
    let json = try await parse(HideKeyboardRoute.outcome(.alreadyGone))
    XCTAssertEqual(json["ok"] as? Bool, true)
  }

  func test_dismissed_is_success() async throws {
    let json = try await parse(HideKeyboardRoute.outcome(.dismissed(by: "tap-above-keyboard")))
    XCTAssertEqual(json["ok"] as? Bool, true)
    XCTAssertEqual(json["saw"] as? String, "dismissed by tap-above-keyboard",
      "a success names the strategy that took the keyboard down")
  }

  func test_still_present_says_what_was_tried() async throws {
    let json = try await parse(
      HideKeyboardRoute.outcome(.stillPresent(tried: "Return, tap-above, swipe-down")))
    XCTAssertEqual(json["ok"] as? Bool, false)
    XCTAssertEqual(json["error"] as? String, "keyboard_did_not_close")
    let saw = json["saw"] as? String ?? ""
    XCTAssertTrue(saw.contains("swipe-down"), "the caller needs to know what was attempted: \(saw)")
  }

  func test_could_not_tell_is_not_the_same_as_did_not_close() async throws {
    let json = try await parse(
      HideKeyboardRoute.outcome(.couldNotTell(why: "XCUITest raised mid-interaction")))
    XCTAssertEqual(json["ok"] as? Bool, false)
    XCTAssertEqual(json["error"] as? String, "keyboard_state_unknown",
                   "an exception is not evidence the keyboard is still up")
    XCTAssertNotEqual(json["error"] as? String, "keyboard_did_not_close")
  }

  func test_a_keyboard_below_the_screen_is_success_that_names_the_focus() async throws {
    let json = try await parse(HideKeyboardRoute.outcome(
      .offScreen(focus: "input-camera-name", seen: "at y=918, unmoved for 0.5 s")))
    XCTAssertEqual(json["ok"] as? Bool, true)
    let saw = json["saw"] as? String ?? ""
    XCTAssertTrue(saw.contains("below the screen") && saw.contains("input-camera-name"), saw)
    XCTAssertTrue(saw.contains("y=918"), "where it was seen travels with the answer: \(saw)")
  }

  // the keyboard is read gone once and not watched after: an iOS keyboard
  // has been seen to leave the tree and come back a second later
  func test_every_success_says_it_was_read_once() async throws {
    let successes: [HideKeyboardRoute.Outcome] = [
      .alreadyGone,
      .dismissed(by: "Return"),
      .offScreen(focus: "f", seen: "at y=918"),
    ]
    for outcome in successes {
      let json = try await parse(HideKeyboardRoute.outcome(outcome))
      XCTAssertEqual(json["ok"] as? Bool, true, "\(outcome)")
      XCTAssertEqual(json["readOnce"] as? Bool, true, "\(outcome)")
    }
    XCTAssertEqual(successes.count, 3)
  }

  func test_a_keyboard_that_did_not_close_does_not_say_read_once() async throws {
    let failures: [HideKeyboardRoute.Outcome] = [
      .stillPresent(tried: "Return"),
      .couldNotTell(why: "x"),
      .textChanged(by: "the drag", field: "notes", keyboardGone: true),
    ]
    for outcome in failures {
      let json = try await parse(HideKeyboardRoute.outcome(outcome))
      XCTAssertEqual(json["ok"] as? Bool, false, "\(outcome)")
      XCTAssertNil(json["readOnce"], "\(outcome)")
    }
  }

  func test_a_changed_text_is_a_failure_that_says_where_the_keyboard_is() async throws {
    for (gone, words) in [(true, "the keyboard is gone"), (false, "the keyboard is still up")] {
      let json = try await parse(HideKeyboardRoute.outcome(
        .textChanged(by: "the Return key", field: "notes", keyboardGone: gone)))
      XCTAssertEqual(json["ok"] as? Bool, false)
      XCTAssertEqual(json["error"] as? String, "keyboard_text_changed")
      XCTAssertEqual(
        json["saw"] as? String,
        "after the Return key the text of notes is another one, and \(words); focus: notes")
    }
  }

  func test_on_screen_is_any_overlap_with_the_app() {
    let app = CGRect(x: 0, y: 0, width: 402, height: 874)
    // the consumer's minimized keyboard
    XCTAssertFalse(HideKeyboardRoute.keyboardOnScreen(
      keyboard: CGRect(x: 0, y: 918, width: 402, height: 226), app: app))
    // flush with the bottom edge: touching is not showing
    XCTAssertFalse(HideKeyboardRoute.keyboardOnScreen(
      keyboard: CGRect(x: 0, y: 874, width: 402, height: 226), app: app))
    XCTAssertTrue(HideKeyboardRoute.keyboardOnScreen(
      keyboard: CGRect(x: 0, y: 538, width: 402, height: 336), app: app))
    XCTAssertTrue(HideKeyboardRoute.keyboardOnScreen(
      keyboard: CGRect(x: 0, y: 860, width: 402, height: 226), app: app))
    XCTAssertFalse(HideKeyboardRoute.keyboardOnScreen(keyboard: .zero, app: app))
  }

  private let below = CGRect(x: 0, y: 918, width: 402, height: 226)

  func test_a_keyboard_sliding_in_is_not_minimized() {
    // the consumer's case: off the screen at first, then on it
    let looks: [(at: TimeInterval, sighting: HideKeyboardRoute.KeyboardSighting)] = [
      (0.0, .offScreen(CGRect(x: 0, y: 874, width: 402, height: 226))),
      (0.1, .offScreen(CGRect(x: 0, y: 760, width: 402, height: 226))),
    ]
    XCTAssertNil(HideKeyboardRoute.offScreenVerdict(looks, hold: 0.5),
                 "a keyboard that moved has not settled anywhere")
    XCTAssertEqual(
      HideKeyboardRoute.offScreenVerdict(looks + [(0.2, .onScreen)], hold: 0.5), .onScreen)
  }

  func test_a_keyboard_that_stays_below_the_screen_is_minimized() {
    let looks: [(at: TimeInterval, sighting: HideKeyboardRoute.KeyboardSighting)] = [
      (0.0, .offScreen(below)), (0.3, .offScreen(below)),
    ]
    XCTAssertNil(HideKeyboardRoute.offScreenVerdict(looks, hold: 0.5), "not held long enough yet")
    XCTAssertEqual(
      HideKeyboardRoute.offScreenVerdict(looks + [(0.6, .offScreen(below))], hold: 0.5),
      .minimized(below))
  }

  func test_the_hold_counts_from_the_last_move() {
    let looks: [(at: TimeInterval, sighting: HideKeyboardRoute.KeyboardSighting)] = [
      (0.0, .offScreen(CGRect(x: 0, y: 1000, width: 402, height: 226))),
      (0.4, .offScreen(below)), (0.7, .offScreen(below)),
    ]
    XCTAssertNil(HideKeyboardRoute.offScreenVerdict(looks, hold: 0.5))
  }

  func test_a_keyboard_that_left_is_gone() {
    XCTAssertEqual(
      HideKeyboardRoute.offScreenVerdict([(0.0, .offScreen(below)), (0.1, .gone)], hold: 0.5),
      .gone)
  }

  // Measured on iOS 27: a Go field's keyboard has two buttons.
  func test_the_return_key_is_the_bottom_right_button() {
    let buttons: [(identifier: String, frame: CGRect)] = [
      ("shift", CGRect(x: 4.7, y: 705, width: 51.3, height: 54)),
      ("Go", CGRect(x: 300.7, y: 759, width: 99, height: 54)),
    ]
    XCTAssertEqual(KeyboardReturnKey.untried(buttons: buttons, tried: []), "Go")
    XCTAssertEqual(
      KeyboardReturnKey.untried(buttons: Array(buttons.reversed()), tried: []), "Go")
  }

  func test_a_return_key_already_pressed_is_not_named_again() {
    let buttons: [(identifier: String, frame: CGRect)] = [
      ("shift", CGRect(x: 4.7, y: 705, width: 51.3, height: 54)),
      ("Return", CGRect(x: 300.7, y: 759, width: 99, height: 54)),
    ]
    XCTAssertNil(KeyboardReturnKey.untried(buttons: buttons, tried: ["Return", "Done"]))
    XCTAssertNil(KeyboardReturnKey.untried(buttons: [], tried: []))
  }
}

// Each strategy watches the keyboard for about a second after it acts, and
// the answer after the last of them used to rest on that strategy's own
// look: a dismissal finishing just after it was reported as a keyboard that
// stayed. The answer given when the host's time ran out already read the
// keyboard once more; both now rest on one read made at the end.
final class HideKeyboardLastReadTests: XCTestCase {
  private let tried = ["key:Return", "drag-into-keyboard", "tap-above-keyboard"]

  func test_a_keyboard_gone_at_the_last_read_was_dismissed() {
    // on screen at every strategy's own look; gone, focus released, now
    XCTAssertEqual(
      HideKeyboardRoute.afterLastRead(
        onScreen: false, focusHeld: false, tried: tried, otherwise: { "tried all three" }),
      .dismissed(by: "tap-above-keyboard"))
  }

  func test_a_keyboard_on_screen_at_the_last_read_stayed() {
    var focusReads = 0
    func focus() -> Bool { focusReads += 1; return true }
    XCTAssertEqual(
      HideKeyboardRoute.afterLastRead(
        onScreen: true, focusHeld: focus(), tried: tried, otherwise: { "tried all three" }),
      .stillPresent(tried: "tried all three"))
    XCTAssertEqual(focusReads, 0, "a keyboard on screen settles it without asking about focus")
  }

  func test_a_keyboard_out_of_the_tree_while_the_field_keeps_focus_stayed() {
    // measured on iOS 27: it left the tree for about a second and came back
    XCTAssertEqual(
      HideKeyboardRoute.afterLastRead(
        onScreen: false, focusHeld: true, tried: tried, otherwise: { "tried all three" }),
      .stillPresent(tried: "tried all three"))
  }

  func test_a_keyboard_that_went_before_anything_was_tried_says_so() {
    XCTAssertEqual(
      HideKeyboardRoute.afterLastRead(
        onScreen: false, focusHeld: false, tried: [], otherwise: { "stopped" }),
      .dismissed(by: "nothing: it went on its own"))
  }

  func test_the_reason_it_stayed_is_not_worked_out_when_it_went() {
    var asked = 0
    _ = HideKeyboardRoute.afterLastRead(
      onScreen: false, focusHeld: false, tried: tried,
      otherwise: { asked += 1; return "" })
    XCTAssertEqual(asked, 0)
  }
}
