import XCTest
@testable import SmixRunnerCore

// A fill that names a field types into that field or into nothing.
//
// The runner focused the first typable element on screen when none
// matched the named text, and typed there: the text went into another
// field and the fill answered ok.
final class FillTargetPolicyTests: XCTestCase {
  static let email = FillTargetPolicy.Activated(
    identifier: "email", label: "Email", frame: [100, 200, 200, 40], appFrame: [0, 0, 400, 800])

  /// A look that counts its calls and finds `email` in the app, or only
  /// behind a modal when `modalOnly`, and then only for `all-windows`.
  final class Look {
    var calls: [String?] = []
    var modalOnly = false
    var result: FillTargetPolicy.Found?

    func callAsFunction(_ text: String, _ scope: String?) -> FillTargetPolicy.Found {
      calls.append(scope)
      if let result { return result }
      guard text == "Email" else { return .nowhere }
      if !modalOnly { return .inApp(FillTargetPolicyTests.email) }
      return scope == "all-windows" ? .behindAModal(FillTargetPolicyTests.email) : .nowhere
    }
  }

  private func begin(_ ask: FillSequence.Ask, _ text: String, _ scope: String?, _ look: Look)
    -> FillTargetPolicy.Begun
  {
    FillTargetPolicy.begin(ask, selectorText: text, scope: scope) { look($0, $1) }
  }

  func testANamedFieldIsLookedForWhateverTheDispatchMode() {
    // The mode is not an argument: key-events once looked for nothing and
    // typed a named field's text into whatever held focus.
    XCTAssertEqual(FillTargetPolicy.form("Email"), .named)
  }

  func testTheFormsThatNameNoFieldLookForNothing() {
    let unnamed = ["", "_focused_"]
    for text in unnamed {
      XCTAssertFalse(FillTargetPolicy.namesAField(text), text)
      XCTAssertEqual(FillTargetPolicy.form(text), .focused, text)
      let look = Look()
      let ask = FillSequence.Ask(text: "ada")
      XCTAssertEqual(begin(ask, text, nil, look), .focused(ask), text)
      XCTAssertEqual(look.calls.count, 0, text)
    }
    XCTAssertEqual(unnamed.count, 2)
    XCTAssertTrue(FillTargetPolicy.namesAField("Email"))
  }

  // a named fill with no tapped: its target is the element activated, and the
  // focus in another field sends no key
  func testANamedFillWithNoTappedIsJudged() async throws {
    let look = Look()
    guard case .named(let own) = begin(.init(text: "ada"), "Email", nil, look) else {
      return XCTFail("a named field found in the app is not begun as named")
    }
    XCTAssertEqual(look.calls, [nil])
    XCTAssertEqual(own.tapped, FocusInTarget.Tapped(identifier: "email", label: "Email", point: [0.5, 0.275]))
    XCTAssertEqual(own.focusBound, FocusArrival.fillBudget)
    let s = FillStandIn("zq-held")
    s.other = "keep-me-zq"
    s.lookScript = { _ in FillStandIn.elsewhere }
    let a = await FillSequence.fill(own, s.steps)
    XCTAssertEqual(Set(s.log), ["look"])
    XCTAssertEqual([s.other, s.value], ["keep-me-zq", "zq-held"])
    XCTAssertEqual(
      a.kind, .focusNotInTarget(focused: FillStandIn.elsewhere.read, tappedTakesText: true, tappedSeen: true))
  }

  // the clear goes with the ask begun for its named field, not the request's
  func testANamedClearGoesWithItsOwnAsk() async throws {
    let request = FillSequence.Ask(text: "")
    guard case .named(let own) = begin(request, "Email", nil, Look()) else {
      return XCTFail("a named field found in the app is not begun as named")
    }
    XCTAssertNotEqual(own, request)
    let s = FillStandIn("zq-held")
    s.other = "keep-me-zq"
    s.lookScript = { _ in FillStandIn.elsewhere }
    let a = await FillSequence.clear(own, s.steps)
    XCTAssertEqual(Set(s.log), ["look"])
    XCTAssertEqual([s.other, s.value], ["keep-me-zq", "zq-held"])
    XCTAssertGreaterThanOrEqual(a.waitedMs, 2000)
  }

  func testAllWindowsReachesTheLookAndFindsWhatIsBehindAModal() {
    let look = Look()
    look.modalOnly = true
    XCTAssertEqual(begin(.init(text: "ada"), "Email", nil, look), .notFound)
    guard case .named(let own) = begin(.init(text: "ada"), "Email", "all-windows", look) else {
      return XCTFail("a field behind a modal is not found with all-windows")
    }
    XCTAssertEqual(own.tapped?.identifier, "email")
    XCTAssertEqual(look.calls, [nil, "all-windows"])
  }

  func testANamedFieldNowhereIsNotFound() {
    XCTAssertEqual(begin(.init(text: "ada"), "Phone", nil, Look()), .notFound)
  }

  // a field that matched and could not be read is on screen: its refusal is its own
  func testAMatchedFieldThatCouldNotBeReadIsNotSaidToBeMissing() {
    let look = Look()
    look.result = .notRead("timed out")
    XCTAssertEqual(
      begin(.init(text: "ada"), "Email", nil, look),
      .notRead(saw: "a field named \"Email\" was found and could not be read (timed out), "
        + "so it was not focused and nothing was sent"))
    XCTAssertNil(FillTargetPolicy.ask(.init(text: "ada"), .notRead("timed out")))
  }
}
