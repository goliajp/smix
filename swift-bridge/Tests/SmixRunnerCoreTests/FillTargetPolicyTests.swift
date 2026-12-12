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

  func testEveryDispatchThatResolvesLooksForANamedField() {
    let looking: [FillFocusPolicy.Dispatch] = [.a11y, .auto]
    for dispatch in looking {
      XCTAssertTrue(
        FillTargetPolicy.looksForTheField(selectorText: "Email", dispatch: dispatch),
        "\(dispatch)")
    }
    XCTAssertEqual(looking.count, 2)
  }

  func testKeyEventsTypesWhereFocusIsAndLooksForNothing() {
    XCTAssertFalse(
      FillTargetPolicy.looksForTheField(selectorText: "Email", dispatch: .keyEvents))
  }

  func testTheFormsThatNameNoFieldLookForNothing() {
    let unnamed = ["", "_focused_"]
    for text in unnamed {
      XCTAssertFalse(FillTargetPolicy.namesAField(text), text)
      XCTAssertFalse(
        FillTargetPolicy.looksForTheField(selectorText: text, dispatch: .a11y), text)
    }
    XCTAssertEqual(unnamed.count, 2)
    XCTAssertTrue(FillTargetPolicy.namesAField("Email"))
  }
}
