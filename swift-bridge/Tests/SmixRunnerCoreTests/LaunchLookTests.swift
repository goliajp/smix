import Foundation
import XCTest

@testable import SmixRunnerCore

/// What one look for a launched app says, by when its turn came.
final class LaunchLookTests: XCTestCase {
  private let arrived = Date(timeIntervalSince1970: 1_000_000)
  private let states = ["running-foreground", "running-background", "not-running", "unknown"]

  /// The word and the waits of a look whose turn came `line` s after the
  /// request arrived.
  private func look(after line: TimeInterval, sees state: String) -> (word: String, waits: [TimeInterval]) {
    var waits: [TimeInterval] = []
    let word = AppLaunchedRoute.look(
      until: arrived.addingTimeInterval(5), now: arrived.addingTimeInterval(line),
      wait: { waits.append($0) }, state: { state })
    return (word, waits)
  }

  func test_aLookWithItsWholeTimeSaysWhatItSaw() {
    for line in [0, 0.02, 0.5] {
      for state in states {
        let said = look(after: line, sees: state)
        XCTAssertEqual(said.word, state, "turn after \(line) s")
        XCTAssertEqual(said.waits, [5], "turn after \(line) s")
      }
    }
  }

  func test_aLookCutShortInLineSaysOnlyThatTheAppIsInFront() {
    for (line, waits) in [(1.0, [4.0]), (4.5, [0.5]), (5.0, []), (6.5, [])] {
      for state in states {
        let said = look(after: line, sees: state)
        XCTAssertEqual(
          said.word, state == "running-foreground" ? state : "not-answered",
          "turn after \(line) s, seen \(state)")
        XCTAssertEqual(said.waits, waits, "turn after \(line) s")
      }
    }
  }

  func test_aLookNobodyWaitsForAsksNothing() async {
    let until = arrived
    let word = await Task {
      withUnsafeCurrentTask { $0?.cancel() }
      return AppLaunchedRoute.look(
        until: until, wait: { _ in XCTFail("waited") },
        state: {
          XCTFail("read")
          return "running-foreground"
        })
    }.value
    XCTAssertEqual(word, "not-answered")
  }
}
