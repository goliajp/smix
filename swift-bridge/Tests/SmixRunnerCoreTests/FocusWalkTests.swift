import XCTest

@testable import SmixRunnerCore

/// A node that answers the keys a snapshot answers, and counts how often
/// each was asked: the walk is one pass, so no node is asked a key twice.
private final class Node: NSObject {
  let id: String
  let responder: Bool
  let focused: Bool
  let kids: [Node]
  var asked: [String: Int] = [:]

  init(_ id: String, responder: Bool = false, focused: Bool = false, _ kids: [Node] = []) {
    self.id = id
    self.responder = responder
    self.focused = focused
    self.kids = kids
  }

  override func value(forKey key: String) -> Any? {
    asked[key, default: 0] += 1
    switch key {
    case "identifier": return id
    case "hasKeyboardFocus": return responder
    case "hasFocus": return focused
    case "children": return kids
    default: return nil
    }
  }

  var all: [Node] { [self] + kids.flatMap(\.all) }
}

final class FocusWalkTests: XCTestCase {
  private func id(_ node: NSObject?) -> String? { node.map(FocusWalk.identifier(of:)) }

  func test_theFirstResponderAndTheFocusSystemsItemAreFoundTogether() {
    let tree = Node("root", [
      Node("group", [Node("field", responder: true), Node("other")]),
      Node("button", focused: true),
      Node("late", responder: true, focused: true),
    ])
    let hits = FocusWalk.find(in: tree, focusSystem: true)
    XCTAssertEqual(id(hits.firstResponder), "field")
    XCTAssertEqual(id(hits.focusSystem), "button")
  }

  func test_oneNodeCanBeBoth() {
    let tree = Node("root", [Node("field", responder: true, focused: true)])
    let hits = FocusWalk.find(in: tree, focusSystem: true)
    XCTAssertEqual(id(hits.firstResponder), "field")
    XCTAssertEqual(id(hits.focusSystem), "field")
  }

  func test_nothingFocusedIsNoHit() {
    let hits = FocusWalk.find(in: Node("root", [Node("a"), Node("b")]), focusSystem: true)
    XCTAssertNil(hits.firstResponder)
    XCTAssertNil(hits.focusSystem)
  }

  func test_noNodeIsAskedAKeyTwice() {
    let tree = Node("root", [
      Node("group", [Node("field", responder: true), Node("other")]),
      Node("button", focused: true),
    ])
    _ = FocusWalk.find(in: tree, focusSystem: true)
    var askedNodes = 0
    for node in tree.all {
      for key in ["hasKeyboardFocus", "hasFocus", "children"] {
        XCTAssertLessThanOrEqual(node.asked[key, default: 0], 1, "\(node.id) \(key)")
      }
      if node.asked["children", default: 0] == 1 { askedNodes += 1 }
    }
    // root, group, field and other are walked into; the walk ends at button
    XCTAssertEqual(askedNodes, 4)
  }

  func test_theWalkStopsOnceBothAreFound() {
    let after = Node("after")
    let tree = Node("root", [Node("field", responder: true, focused: true), after])
    _ = FocusWalk.find(in: tree, focusSystem: true)
    XCTAssertTrue(after.asked.isEmpty, "asked \(after.asked)")
  }

  func test_whereHasFocusIsNotTheFocusSystemsItIsNotRead() {
    let tree = Node("root", [Node("row", focused: true), Node("field", responder: true)])
    let hits = FocusWalk.find(in: tree, focusSystem: false)
    XCTAssertEqual(id(hits.firstResponder), "field")
    XCTAssertNil(hits.focusSystem)
    XCTAssertEqual(tree.all.map { $0.asked["hasFocus", default: 0] }, [0, 0, 0])
  }
}
