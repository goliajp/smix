import XCTest

@testable import SmixRunnerCore

/// Which reading of the screen an ocrText needle meant.
///
/// The rule used to be "the first observation containing the needle, in
/// the recognizer's order". iOS's notification alert reads `Don't Allow`
/// and `Allow`; an ocrText of "Allow" tapped Don't Allow, reported
/// success, and iOS does not ask a second time — the app had to be
/// reinstalled before that flow could be tried again.
final class OcrPickTests: XCTestCase {
  /// The case that cost a consumer a verification path.
  func testAnExactReadingBeatsALongerOneContainingIt() {
    let screen = ["Don't Allow", "Allow"]
    XCTAssertEqual(FindTextByOcrRoute.matches(needle: "Allow", in: screen), [1])
    XCTAssertEqual(FindTextByOcrRoute.matches(needle: "Don't Allow", in: screen), [0])
  }

  /// Order must not decide it either way round.
  func testOrderDoesNotDecide() {
    XCTAssertEqual(FindTextByOcrRoute.matches(needle: "Allow", in: ["Allow", "Don't Allow"]), [0])
    XCTAssertEqual(FindTextByOcrRoute.matches(needle: "Allow", in: ["Don't Allow", "Allow"]), [1])
  }

  /// Two readings that both merely contain it are both given: the text is
  /// there, and choosing one is a coin flip the caller never sees.
  func testEveryContainingReadingIsGiven() {
    XCTAssertEqual(
      FindTextByOcrRoute.matches(needle: "Save", in: ["Save Draft", "Cancel", "Save As…"]), [0, 2])
  }

  /// Measured 2026-12-25: a title and a label with the same words were both
  /// read, and the answer was that the words were not on the screen.
  func testTheSameWordsTwiceAreInTwoPlaces() {
    XCTAssertEqual(
      FindTextByOcrRoute.matches(
        needle: "smix fixture", in: ["smix fixture", "Press", "smix fixture", "the smix fixture app"]),
      [0, 2])
  }

  /// And a single containing reading is still taken — refusing
  /// everything would be as useless as choosing wrongly.
  func testOneContainingReadingIsStillTaken() {
    XCTAssertEqual(FindTextByOcrRoute.matches(needle: "Save", in: ["Save Draft", "Cancel"]), [0])
  }

  /// Case and surrounding space are the recognizer's, not the caller's.
  func testCaseAndSpaceDoNotDecide() {
    XCTAssertEqual(FindTextByOcrRoute.matches(needle: "allow", in: [" Allow "]), [0])
  }

  /// Nothing on screen is nothing found.
  func testNoReadingIsNil() {
    XCTAssertEqual(FindTextByOcrRoute.matches(needle: "Allow", in: ["Cancel", "OK"]), [])
    XCTAssertEqual(FindTextByOcrRoute.matches(needle: "Allow", in: []), [])
    XCTAssertEqual(FindTextByOcrRoute.matches(needle: " ", in: ["Cancel"]), [])
  }
}
