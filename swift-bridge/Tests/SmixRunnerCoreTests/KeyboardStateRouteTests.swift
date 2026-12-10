import FlyingFox
import XCTest

@testable import SmixRunnerCore

/// What `/keyboard-state` puts on the wire for each thing the runner can
/// have read. The host chooses how to send a key from `hardwareKeyboard`
/// and says what the key moved from `focused`, so a field that is absent,
/// or present with the wrong one of its two values, is a wrong key press.
final class KeyboardStateRouteTests: XCTestCase {
  private let button = KeyboardStateRoute.Focused(
    identifier: "hk_two", label: "two", elementTypeRawValue: 9)

  private func parse(_ data: Data) throws -> [String: Any] {
    try XCTUnwrap(try JSONSerialization.jsonObject(with: data) as? [String: Any])
  }

  private func body(
    connected: Bool, onSimulator: Bool, udid: String?, focused: KeyboardStateRoute.Focused?,
    focusRead: Bool = true
  ) throws -> [String: Any] {
    try parse(
      KeyboardStateRoute.body(
        hardwareKeyboardConnected: connected, onSimulator: onSimulator, udid: udid,
        focused: focused, focusRead: focusRead))
  }

  func test_everyBodyHasTheSameSixKeys() throws {
    var seen = 0
    for connected in [true, false] {
      for focused in [button, nil] {
        for (onSimulator, udid) in [(true, "A1B2"), (false, nil)] as [(Bool, String?)] {
          let json = try body(
            connected: connected, onSimulator: onSimulator, udid: udid, focused: focused)
          XCTAssertEqual(
            Set(json.keys), ["ok", "hardwareKeyboard", "device", "udid", "focused", "focusRead"])
          XCTAssertEqual(json["ok"] as? Bool, true)
          seen += 1
        }
      }
    }
    XCTAssertEqual(seen, 8)
  }

  func test_connectedAndNotConnectedAreTwoWords() throws {
    let on = try body(connected: true, onSimulator: true, udid: "A1B2", focused: nil)
    XCTAssertEqual(on["hardwareKeyboard"] as? String, "connected")
    let off = try body(connected: false, onSimulator: true, udid: "A1B2", focused: nil)
    XCTAssertEqual(off["hardwareKeyboard"] as? String, "not-connected")
  }

  func test_aSimulatorCarriesItsUdid() throws {
    let json = try body(connected: true, onSimulator: true, udid: "A1B2-C3", focused: nil)
    XCTAssertEqual(json["device"] as? String, "simulator")
    XCTAssertEqual(json["udid"] as? String, "A1B2-C3")
  }

  func test_aPhysicalDeviceCarriesANullUdid() throws {
    let json = try body(connected: false, onSimulator: false, udid: nil, focused: nil)
    XCTAssertEqual(json["device"] as? String, "physical")
    XCTAssertTrue(json["udid"] is NSNull, "udid must be null, not absent: \(json)")
  }

  func test_theFocusedElementIsNamedAsTheTreeNamesIt() throws {
    let json = try body(connected: true, onSimulator: true, udid: "A1B2", focused: button)
    let focused = try XCTUnwrap(json["focused"] as? [String: Any])
    XCTAssertEqual(Set(focused.keys), ["identifier", "label", "role"])
    XCTAssertEqual(focused["identifier"] as? String, "hk_two")
    XCTAssertEqual(focused["label"] as? String, "two")
    XCTAssertEqual(focused["role"] as? String, "button")
    XCTAssertEqual(focused["role"] as? String, TreeRoute.elementTypeName(9))
  }

  func test_nothingFocusedIsNullNotAbsent() throws {
    let json = try body(connected: true, onSimulator: true, udid: "A1B2", focused: nil)
    XCTAssertTrue(json["focused"] is NSNull, "focused must be null, not absent: \(json)")
  }

  func test_anElementWithoutAnIdentifierIsStillReported() throws {
    let unnamed = KeyboardStateRoute.Focused(
      identifier: "", label: "Search", elementTypeRawValue: 49)
    let json = try body(connected: true, onSimulator: true, udid: "A1B2", focused: unnamed)
    let focused = try XCTUnwrap(json["focused"] as? [String: Any])
    XCTAssertEqual(focused["identifier"] as? String, "")
    XCTAssertEqual(focused["label"] as? String, "Search")
    XCTAssertEqual(focused["role"] as? String, TreeRoute.elementTypeName(49))
  }

  func test_aLabelWithAQuoteSurvivesTheWire() throws {
    let label = "say \"hi\" \\ twice\nand again"
    let quoted = KeyboardStateRoute.Focused(
      identifier: "q\"id", label: label, elementTypeRawValue: 9)
    let data = KeyboardStateRoute.body(
      hardwareKeyboardConnected: true, onSimulator: true, udid: "A1B2", focused: quoted,
      focusRead: true)
    let text = try XCTUnwrap(String(data: data, encoding: .utf8))
    XCTAssertTrue(text.contains(#"say \"hi\" \\ twice\nand again"#), text)
    let focused = try XCTUnwrap(try parse(data)["focused"] as? [String: Any])
    XCTAssertEqual(focused["label"] as? String, label)
    XCTAssertEqual(focused["identifier"] as? String, "q\"id")
  }

  func test_aReadIsAnswered200() async throws {
    let resp = KeyboardStateRoute.response(
      .read(hardwareKeyboardConnected: false, focused: button, focusRead: true),
      onSimulator: true, udid: "A1B2")
    XCTAssertEqual(resp.statusCode, .ok)
    let json = try parse(try await resp.bodyData)
    XCTAssertEqual(json["hardwareKeyboard"] as? String, "not-connected")
    XCTAssertEqual((json["focused"] as? [String: Any])?["identifier"] as? String, "hk_two")
    XCTAssertEqual(json["focusRead"] as? Bool, true)
  }

  private func answer(_ focus: KeyboardStateRoute.FocusReading) async throws -> [String: Any] {
    let resp = KeyboardStateRoute.response(
      KeyboardStateRoute.reading(hardwareKeyboardConnected: true, focus: focus),
      onSimulator: true, udid: "A1B2")
    XCTAssertEqual(resp.statusCode, .ok)
    return try parse(try await resp.bodyData)
  }

  /// A snapshot that was read says so whatever it found: nothing focused
  /// is an answer, and the host may say the focus stayed or moved from it.
  func test_aSnapshotThatWasReadSaysFocusReadWhateverItFound() async throws {
    let found = try await answer(.read(button))
    XCTAssertEqual(found["focusRead"] as? Bool, true)
    XCTAssertEqual((found["focused"] as? [String: Any])?["identifier"] as? String, "hk_two")
    let nothing = try await answer(.read(nil))
    XCTAssertEqual(nothing["focusRead"] as? Bool, true)
    XCTAssertTrue(nothing["focused"] is NSNull, "\(nothing)")
  }

  /// Focus that was not read is not "nothing is focused": each of the three
  /// ways it goes unread answers `focusRead: false` with a null `focused`,
  /// and still says whether the keyboard is connected.
  func test_focusThatWasNotReadSaysSoAndStillAnswersTheKeyboard() async throws {
    var unread = 0
    for focus in [
      KeyboardStateRoute.FocusReading.skipped, .notInFront, .snapshotFailed,
    ] {
      let json = try await answer(focus)
      XCTAssertEqual(json["focusRead"] as? Bool, false, "\(focus)")
      XCTAssertTrue(json["focused"] is NSNull, "\(focus): \(json)")
      XCTAssertEqual(json["hardwareKeyboard"] as? String, "connected", "\(focus)")
      unread += 1
    }
    XCTAssertEqual(unread, 3)
  }

  func test_onlyTheSkipQuerySkipsTheFocus() {
    XCTAssertFalse(KeyboardStateRoute.readsFocus(query: "skip"))
    XCTAssertTrue(KeyboardStateRoute.readsFocus(query: nil))
    XCTAssertTrue(KeyboardStateRoute.readsFocus(query: ""))
    XCTAssertTrue(KeyboardStateRoute.readsFocus(query: "read"))
  }

  /// "Could not ask" is not "not connected": a host that read it as the
  /// second would refuse Tab on a simulator whose keyboard is connected.
  func test_anUnreadableStateIsNotAnsweredAsNotConnected() async throws {
    let resp = KeyboardStateRoute.response(
      .unreadable("no such symbol"), onSimulator: true, udid: "A1B2")
    XCTAssertEqual(resp.statusCode, .internalServerError)
    let json = try parse(try await resp.bodyData)
    XCTAssertEqual(json["ok"] as? Bool, false)
    XCTAssertEqual(json["error"] as? String, "keyboard_state_unreadable")
    XCTAssertEqual(json["saw"] as? String, "no such symbol")
    XCTAssertNil(json["hardwareKeyboard"])
  }
}
