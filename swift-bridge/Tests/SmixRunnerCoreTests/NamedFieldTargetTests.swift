import XCTest

@testable import SmixRunnerCore

// A fill or a clear whose selector names a field and whose request has no
// `tapped`: the element the runner activated is its target, so the keys go
// only once the focus is seen in it, wherever the field was looked for.
final class NamedFieldTargetTests: XCTestCase {
  private let email = FillTargetPolicy.Activated(
    identifier: "email", label: "Email", frame: [100, 200, 200, 40], appFrame: [0, 0, 400, 800])

  private var found: [(String, FillTargetPolicy.Found)] {
    [("in the app", .inApp(email)), ("all-windows", .behindAModal(email))]
  }

  func testTheActivatedElementIsTheTargetWhereverItWasFound() throws {
    for (place, f) in found {
      let made = try XCTUnwrap(FillTargetPolicy.ask(.init(text: "ada"), f), place)
      XCTAssertEqual(
        made.tapped, FocusInTarget.Tapped(identifier: "email", label: "Email", point: [0.5, 0.275]), place)
      XCTAssertEqual(made.focusBound, FocusArrival.fillBudget, place)
      XCTAssertEqual(made.text, "ada", place)
    }
    XCTAssertEqual(found.count, 2)
  }

  func testANameTheElementDoesNotHaveIsNotSent() throws {
    let unnamed = FillTargetPolicy.Activated(
      identifier: "", label: "", frame: [0, 400, 400, 80], appFrame: [0, 0, 400, 800])
    let made = try XCTUnwrap(FillTargetPolicy.ask(.init(text: ""), .inApp(unnamed)))
    XCTAssertEqual(made.tapped, FocusInTarget.Tapped(identifier: nil, label: nil, point: [0.5, 0.55]))
  }

  func testWhatTheHostTappedIsKeptAndAFieldNotFoundIsNoAsk() {
    let hosts = FillSequence.Ask(
      text: "ada", tapped: .init(identifier: "name", label: nil, point: [0.1, 0.1]), focusBound: 6)
    XCTAssertEqual(FillTargetPolicy.ask(hosts, .inApp(email)), hosts)
    XCTAssertNil(FillTargetPolicy.ask(.init(text: "ada"), .nowhere))
  }

  func testNormalisedIsTheInverseOfPlace() {
    let app: [Double] = [10, 20, 400, 800]
    let p = FocusInTarget.normalised([110, 420], in: app)
    XCTAssertEqual(p, [0.25, 0.5])
    XCTAssertEqual(p.flatMap { FocusInTarget.place($0, in: app) }, [110, 420])
    XCTAssertNil(FocusInTarget.normalised([1, 1], in: [0, 0, 0, 800]))
  }

  // the focus in another field: a named fill or clear with no tapped sends no key
  func testANamedFillOrClearIsJudged() async throws {
    var rows = 0
    for (place, f) in found {
      for clear in [false, true] {
        let ask = try XCTUnwrap(FillTargetPolicy.ask(.init(text: clear ? "" : "ada"), f))
        let s = FillStandIn("zq-held")
        s.other = "keep-me-zq"
        s.lookScript = { _ in FillStandIn.elsewhere }
        let a = clear ? await FillSequence.clear(ask, s.steps) : await FillSequence.fill(ask, s.steps)
        let row = "\(place) \(clear ? "clear" : "fill")"
        XCTAssertEqual(Set(s.log), ["look"], row)
        XCTAssertEqual([s.other, s.value], ["keep-me-zq", "zq-held"], row)
        XCTAssertEqual(
          a.kind,
          .focusNotInTarget(focused: FillStandIn.elsewhere.read, tappedTakesText: true, tappedSeen: true), row)
        XCTAssertGreaterThanOrEqual(a.waitedMs, 2000, row)
        rows += 1
      }
    }
    XCTAssertEqual(rows, 4)
  }

  func testANamedFillOrClearWhoseFocusIsSeenInItGoesOn() async throws {
    for (place, f) in found {
      let fill = try XCTUnwrap(FillTargetPolicy.ask(.init(text: "ada"), f))
      let s = FillStandIn("old")
      let a = await FillSequence.fill(fill, s.steps)
      XCTAssertEqual(a.kind, .matched, place)
      XCTAssertEqual(a.focusJudged, "in", place)
      XCTAssertEqual(s.value, "ada", place)
      let clear = try XCTUnwrap(FillTargetPolicy.ask(.init(text: ""), f))
      let c = FillStandIn("old")
      let cleared = await FillSequence.clear(clear, c.steps)
      XCTAssertEqual(cleared.kind, .cleared, place)
      XCTAssertEqual(c.value, "", place)
    }
  }
}
