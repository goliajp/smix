import CoreGraphics
import XCTest

@testable import SmixRunnerCore

final class AimCheckTests: XCTestCase {
  private let target = TapAtCoordRoute.AimTarget(
    identifier: "btn-confirm", label: "Delete", frame: CGRect(x: 10, y: 10, width: 100, height: 40))
  private func entry(_ id: String, _ label: String = "") -> HitChainEntry {
    HitChainEntry(identifier: id, label: label, frame: CGRect(x: 0, y: 0, width: 400, height: 800))
  }

  func testATargetStillUnderThePointIsTouched() {
    XCTAssertNil(AimCheck.gone(target: target, chain: [entry("btn-confirm"), entry("sheet")], readable: true))
  }

  func testATargetGoneFromThePointIsNotTouchedAndWhatIsThereIsNamed() {
    XCTAssertEqual(
      AimCheck.gone(target: target, chain: [entry("scrim"), entry("", "Close sheet")], readable: true),
      "id=scrim < \"Close sheet\"")
  }

  func testAPointThatCouldNotBeReadLetsTheTouchGoIn() {
    XCTAssertNil(AimCheck.gone(target: target, chain: [], readable: false))
  }

  // The chain lists named elements only: an unnamed target cannot be
  // looked for in it.
  func testAnUnnamedTargetIsTouchedAsBefore() {
    let unnamed = TapAtCoordRoute.AimTarget(identifier: "", label: "", frame: .zero)
    XCTAssertNil(AimCheck.gone(target: unnamed, chain: [entry("scrim")], readable: true))
  }

  func testTheTargetIsReadFromTheRequestAndAnOlderHostSendsNone() throws {
    let with = try TapAtCoordRoute.decode(Data(
      #"{"nx":0.5,"ny":0.5,"aimedAt":{"identifier":"a","label":"A","frame":{"x":1,"y":2,"w":3,"h":4}}}"#.utf8))
    XCTAssertEqual(
      with.aimedAt,
      TapAtCoordRoute.AimTarget(identifier: "a", label: "A", frame: CGRect(x: 1, y: 2, width: 3, height: 4)))
    XCTAssertNil(try TapAtCoordRoute.decode(Data(#"{"nx":0.5,"ny":0.5}"#.utf8)).aimedAt)
  }

  func testTheRefusalIsAConflictTheHostRecognises() {
    let r = TapAtCoordRoute.targetGone(saw: "id=scrim")
    XCTAssertEqual(r.statusCode.code, 409)
  }

  private func at(_ x: CGFloat, _ y: CGFloat, _ w: CGFloat = 100, _ h: CGFloat = 40) -> HitChainEntry {
    HitChainEntry(identifier: "btn-confirm", label: "Delete", frame: CGRect(x: x, y: y, width: w, height: h))
  }

  // the second of the two readings: the target slid 30 points since the host read it
  func testATargetThatMovedIsNotTouchedAndWhereItIsIsSaid() {
    XCTAssertEqual(
      AimCheck.moved(target: target, chain: [at(10, 40)], readable: true),
      "id=btn-confirm is at (10,40 100×40), not (10,10 100×40)")
  }

  func testATargetLessThanAPointOffHasNotMoved() {
    XCTAssertNil(AimCheck.moved(target: target, chain: [at(10.5, 10.4)], readable: true))
  }

  func testATargetNotAtThePointIsGoneNotMoved() {
    XCTAssertNil(AimCheck.moved(target: target, chain: [entry("scrim")], readable: true))
  }

  func testAResizedTargetHasMoved() {
    XCTAssertNotNil(AimCheck.moved(target: target, chain: [at(10, 10, 100, 80)], readable: true))
  }

  // a UIButton and its title carry one name at one point: the button is
  // where the host saw it, the title is smaller and inside it
  func testAControlWhoseTitleCarriesItsNameHasNotMoved() {
    let title = HitChainEntry(
      identifier: "btn-confirm", label: "Delete", frame: CGRect(x: 30, y: 20, width: 60, height: 18))
    XCTAssertNil(AimCheck.moved(target: target, chain: [title, at(10, 10)], readable: true))
  }
}
