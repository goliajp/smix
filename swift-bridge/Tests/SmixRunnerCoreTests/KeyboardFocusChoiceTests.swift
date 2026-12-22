import XCTest
@testable import SmixRunnerCore

// Which element hideKeyboard takes for the focused one. Its answer decides
// whether a drag is tried, whether the keyboard counts as let go of, and
// what a failure names.
final class KeyboardFocusChoiceTests: XCTestCase {
  func test_what_the_query_found_is_the_focused_element() {
    XCTAssertEqual(
      KeyboardFocusChoice.pick(byPredicate: "email", textViewsHoldingFocus: []), "email")
    XCTAssertEqual(
      KeyboardFocusChoice.pick(byPredicate: "email", textViewsHoldingFocus: ["notes"]), "email")
  }

  func test_with_nothing_from_the_query_nothing_holds_the_focus() {
    XCTAssertNil(
      KeyboardFocusChoice.pick(byPredicate: String?.none, textViewsHoldingFocus: []))
    XCTAssertNil(
      KeyboardFocusChoice.pick(byPredicate: String?.none, textViewsHoldingFocus: ["notes"]))
  }
}
