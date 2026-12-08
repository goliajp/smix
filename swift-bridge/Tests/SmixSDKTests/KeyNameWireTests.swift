import XCTest
@testable import SmixSDK

/// `KeyName.wireName` is the only place the Swift SDK translates a key
/// to the string the runner accepts. `enter` regressed once — the FFI
/// carries no `enter` synonym, and sending the rawValue meant the
/// runner rejected it — with no test on this side to notice: a comment
/// claimed the Rust wiremock suite covered it end-to-end, but that
/// suite passes the literal `"return"` and never crosses this mapping.
final class KeyNameWireTests: XCTestCase {
  func test_enter_maps_to_return() {
    XCTAssertEqual(KeyName.enter.wireName, "return")
  }

  func test_every_other_key_is_its_own_rawValue() {
    for key in KeyName.allCases where key != .enter {
      XCTAssertEqual(key.wireName, key.rawValue, "\(key) drifted from its wire string")
    }
  }

  /// A television's refusal of a swipe tells a Swift caller to write
  /// `app.pressKey(.arrowDown)`; the call has to type-check, and the key
  /// has to go out under the name the runner reads.
  func test_the_arrow_a_refusal_names_is_a_key_press_that_compiles() {
    let written: [(App) async throws -> Void] = [
      { app in try await app.pressKey(.arrowUp) },
      { app in try await app.pressKey(.arrowDown) },
      { app in try await app.pressKey(.arrowLeft) },
      { app in try await app.pressKey(.arrowRight) },
    ]
    XCTAssertEqual(written.count, 4)
    let sent: [(KeyName, String)] = [
      (.arrowUp, "arrowUp"), (.arrowDown, "arrowDown"),
      (.arrowLeft, "arrowLeft"), (.arrowRight, "arrowRight"),
    ]
    for (key, wire) in sent {
      XCTAssertEqual(key.wireName, wire)
    }
    XCTAssertEqual(sent.count, 4)
  }

  func test_the_device_buttons_go_out_under_their_wire_names() {
    let sent: [(KeyName, String)] = [
      (.home, "home"), (.lock, "lock"), (.volumeUp, "volumeUp"),
      (.volumeDown, "volumeDown"), (.back, "back"),
    ]
    for (key, wire) in sent {
      XCTAssertEqual(key.wireName, wire)
    }
    XCTAssertEqual(KeyName.allCases.count, 15)
  }

  func test_no_wire_name_is_the_unknown_enter_spelling() {
    // The runner has no "enter" key; nothing may ever send it.
    for key in KeyName.allCases {
      XCTAssertNotEqual(key.wireName, "enter", "\(key) sends a key the runner rejects")
    }
  }
}
