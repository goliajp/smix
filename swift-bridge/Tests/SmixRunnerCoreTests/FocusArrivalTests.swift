import FlyingFox
import Foundation
import XCTest
@testable import SmixRunnerCore

// A tap on a field and the field holding focus are two moments.
//
// Seen on a hosted macOS runner, the first input after a cold launch: the
// host tapped the field, and the runner's one look for "something holds
// focus, or a keyboard is up" found neither and answered not-found. The
// same flow run again passed. One look cannot tell "not yet" from "never".
final class FocusArrivalTests: XCTestCase {
  private func look(_ at: TimeInterval, focus: Bool = false, keyboard: Bool = false)
    -> FocusArrival.Look
  {
    FocusArrival.Look(at: at, focus: focus, keyboard: keyboard)
  }

  func testFocusThatArrivesAfterAnEmptyLookProceeds() {
    let looks = [look(0.3), look(1.2, focus: true)]
    XCTAssertEqual(
      FocusArrival.verdict(looks, awaiting: .focusOrKeyboard, budget: 2.0),
      .arrived(looks: 2))
  }

  func testAnEmptyLookInsideTheBudgetKeepsLooking() {
    XCTAssertEqual(
      FocusArrival.verdict([look(0.3)], awaiting: .focusOrKeyboard, budget: 2.0),
      .keepLooking)
    XCTAssertEqual(
      FocusArrival.verdict([look(0.0), look(1.999)], awaiting: .focusOrKeyboard, budget: 2.0),
      .keepLooking)
  }

  func testNothingForTheWholeBudgetGivesUpAndSaysWhatWasSeen() {
    let looks = [look(0.0), look(0.5), look(1.0), look(1.5), look(2.04)]
    XCTAssertEqual(
      FocusArrival.verdict(looks, awaiting: .focusOrKeyboard, budget: 2.0),
      .never(saw: "nothing took keyboard focus and no keyboard came up in 5 looks over 2.0 s"))
  }

  func testFocusAtTheFirstLookProceedsOnThatLook() {
    // the ordinary case costs what it cost before: one look
    XCTAssertEqual(
      FocusArrival.verdict([look(0.0, focus: true)], awaiting: .focusOrKeyboard, budget: 2.0),
      .arrived(looks: 1))
  }

  func testAKeyboardAloneIsSomewhereForTheTextToGo() {
    XCTAssertEqual(
      FocusArrival.verdict(
        [look(0.0), look(0.4, keyboard: true)], awaiting: .focusOrKeyboard, budget: 2.0),
      .arrived(looks: 2))
  }

  func testAFirstLookBegunPastTheBudgetIsTheOnlyOne() {
    // a budget cut to nothing by the host's own deadline still looks once
    XCTAssertEqual(
      FocusArrival.verdict([look(0.0)], awaiting: .focusOrKeyboard, budget: 0),
      .never(saw: "nothing took keyboard focus and no keyboard came up in 1 look over 0.0 s"))
  }

  func testNoLookYetKeepsLooking() {
    XCTAssertEqual(
      FocusArrival.verdict([], awaiting: .focusOrKeyboard, budget: 2.0), .keepLooking)
  }

  // hide-keyboard's wait: the field holds focus and its keyboard is on its
  // way into the tree. Focus is not what it waits for.
  func testAHeldFocusIsNotTheKeyboardItsFieldIsWaitingFor() {
    XCTAssertEqual(
      FocusArrival.verdict(
        [look(0.0, focus: true), look(0.1, focus: true)], awaiting: .keyboard, budget: 2.0),
      .keepLooking)
    XCTAssertEqual(
      FocusArrival.verdict(
        [look(0.0, focus: true), look(1.1, focus: true, keyboard: true)],
        awaiting: .keyboard, budget: 2.0),
      .arrived(looks: 2))
  }

  func testAKeyboardThatNeverComesIsSaidWithTheFocusThatWaitedForIt() {
    XCTAssertEqual(
      FocusArrival.verdict(
        [look(0.0, focus: true), look(1.0, focus: true), look(2.0, focus: true)],
        awaiting: .keyboard, budget: 2.0),
      .never(saw: "a field held keyboard focus and no keyboard came up in 3 looks over 2.0 s"))
  }

  // the fill that names no field, over the same looks

  func testAFillWaitsForFocusThatIsOnItsWay() {
    XCTAssertEqual(
      FillFocusPolicy.decide(
        dispatch: .a11y, isFocusedSelector: true, looks: [look(0.3)],
        budget: FocusArrival.fillBudget),
      .keepLooking)
    XCTAssertEqual(
      FillFocusPolicy.decide(
        dispatch: .a11y, isFocusedSelector: true,
        looks: [look(0.3), look(1.2, focus: true)], budget: FocusArrival.fillBudget),
      .proceed)
  }

  func testAFillRefusedAfterTheBudgetCarriesWhatWasSeen() {
    XCTAssertEqual(
      FillFocusPolicy.decide(
        dispatch: .auto, isFocusedSelector: true,
        looks: [look(0.0), look(1.0), look(2.1)], budget: FocusArrival.fillBudget),
      .refuse(saw: "nothing took keyboard focus and no keyboard came up in 3 looks over 2.1 s"))
  }

  func testForcedKeyEventsAndANamedFieldDoNotWait() {
    XCTAssertEqual(
      FillFocusPolicy.decide(
        dispatch: .keyEvents, isFocusedSelector: true, looks: [look(0.0)],
        budget: FocusArrival.fillBudget),
      .proceed)
    XCTAssertEqual(
      FillFocusPolicy.decide(
        dispatch: .a11y, isFocusedSelector: false, looks: [look(0.0)],
        budget: FocusArrival.fillBudget),
      .proceed)
  }

  func testTheNotFoundAnswerCarriesWhatWasSeen() async throws {
    let saw = "nothing took keyboard focus and no keyboard came up in 3 looks over 2.1 s"
    let resp = KeyboardRoute.notFound(selector: .init(text: "_focused_"), saw: saw)
    XCTAssertEqual(resp.statusCode, .notFound)
    let data = try await resp.bodyData
    let json = (try? JSONSerialization.jsonObject(with: data, options: []))
      as? [String: Any] ?? [:]
    XCTAssertEqual(json["error"] as? String, "not_found")
    XCTAssertEqual(json["saw"] as? String, saw)
    XCTAssertEqual((json["selector"] as? [String: Any])?["text"] as? String, "_focused_")
  }
}
