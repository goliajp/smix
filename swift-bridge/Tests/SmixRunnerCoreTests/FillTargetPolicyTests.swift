import XCTest
@testable import SmixRunnerCore

// A fill that names a field types into that field or into nothing.
//
// The runner focused the first typable element on screen when none
// matched the named text, and typed there: the text went into another
// field and the fill answered ok.
final class FillTargetPolicyTests: XCTestCase {
  func testANamedFieldThatIsNowhereIsNotFound() {
    XCTAssertEqual(FillTargetPolicy.decide(.nowhere), .notFound)
  }

  func testANamedFieldFoundInTheAppIsTypedInto() {
    XCTAssertEqual(FillTargetPolicy.decide(.inApp), .type)
  }

  func testANamedFieldFoundBehindAModalIsTypedInto() {
    XCTAssertEqual(FillTargetPolicy.decide(.behindAModal), .type)
  }

  func testANamedFieldIsLookedForWhateverTheDispatchMode() {
    // The mode is not an argument: key-events once looked for nothing and
    // typed a named field's text into whatever held focus.
    XCTAssertTrue(FillTargetPolicy.looksForTheField(selectorText: "Email"))
  }

  func testTheFormsThatNameNoFieldLookForNothing() {
    let unnamed = ["", "_focused_"]
    for text in unnamed {
      XCTAssertFalse(FillTargetPolicy.namesAField(text), text)
      XCTAssertFalse(
        FillTargetPolicy.looksForTheField(selectorText: text), text)
    }
    XCTAssertEqual(unnamed.count, 2)
    XCTAssertTrue(FillTargetPolicy.namesAField("Email"))
  }
}
