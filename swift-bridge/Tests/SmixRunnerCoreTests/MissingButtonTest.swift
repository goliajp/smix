import XCTest
import FlyingFox
@testable import SmixRunnerCore

/// Which hardware buttons an iOS runner cannot press, and the answer it
/// gives instead of pressing nothing.
///
/// These keys used to be skipped on the host for every device with the
/// simulator's reason, so the runner never had to answer. Now the host
/// sends every key and the device says what it has.
final class MissingButtonTest: XCTestCase {

  private func parseBody(_ resp: HTTPResponse) async throws -> [String: Any] {
    let data = try await resp.bodyData
    return (try? JSONSerialization.jsonObject(with: data, options: []))
      as? [String: Any] ?? [:]
  }

  func test_lockHasNoButtonAnywhere() {
    for onSimulator in [true, false] {
      let why = KeyboardRoute.missingButton(key: "lock", onSimulator: onSimulator)
      XCTAssertNotNil(why, "onSimulator=\(onSimulator)")
      XCTAssertTrue(why?.contains("XCUIDevice") == true, why ?? "")
    }
  }

  func test_volumeHasNoButtonOnTheSimulatorAndIsNotDrivenOnAPhone() {
    for key in ["volumeUp", "volumeDown"] {
      let sim = KeyboardRoute.missingButton(key: key, onSimulator: true)
      XCTAssertTrue(sim?.contains("Simulator") == true, sim ?? "nil for \(key)")
      let phone = KeyboardRoute.missingButton(key: key, onSimulator: false)
      XCTAssertNotNil(phone, key)
      XCTAssertFalse(phone?.contains("Simulator has no") == true,
        "a phone's refusal must not borrow the simulator's reason: \(phone ?? "")")
    }
  }

  func test_keysThatArePressedAreNotRefused() {
    for key in ["home", "return", "delete", "space"] {
      for onSimulator in [true, false] {
        XCTAssertNil(
          KeyboardRoute.missingButton(key: key, onSimulator: onSimulator),
          "\(key) onSimulator=\(onSimulator)")
      }
    }
  }

  /// The software keyboard has no Tab, Escape or arrow key, so the runner
  /// presses none: on a simulator the refusal names the setting that
  /// connects a hardware keyboard, on a phone it says the phone is not
  /// measured and names no setting.
  func test_keysOnlyAHardwareKeyboardHasAreRefusedByName() {
    XCTAssertEqual(
      Set(KeyboardRoute.hardwareOnlyKeys),
      ["tab", "escape", "arrowUp", "arrowDown", "arrowLeft", "arrowRight"])
    XCTAssertEqual(KeyboardRoute.hardwareOnlyKeys.count, 6)
    for key in KeyboardRoute.hardwareOnlyKeys {
      let sim = KeyboardRoute.missingButton(key: key, onSimulator: true) ?? ""
      XCTAssertTrue(sim.hasPrefix("pressKey \(key): the software keyboard has no \(key) key"), sim)
      XCTAssertTrue(sim.contains("pressed from the host"), sim)
      XCTAssertTrue(
        sim.contains("smix sim settings --device <D> hardware-keyboard=on"), sim)

      let phone = KeyboardRoute.missingButton(key: key, onSimulator: false) ?? ""
      XCTAssertTrue(phone.hasPrefix("pressKey \(key): the software keyboard has no \(key) key"), phone)
      XCTAssertTrue(phone.contains("physical iPhone or iPad that is not measured"), phone)
      XCTAssertFalse(
        phone.contains("smix sim settings"),
        "a phone's refusal must not name a simulator's setting: \(phone)")
    }
  }

  func test_theRefusalNamesItselfAndCarriesTheReason() async throws {
    let resp = KeyboardRoute.noSuchButton(saw: "the reason")
    XCTAssertEqual(resp.statusCode, .ok)
    let json = try await parseBody(resp)
    XCTAssertEqual(json["ok"] as? Bool, false)
    XCTAssertEqual(json["error"] as? String, "no_such_button")
    XCTAssertEqual(json["saw"] as? String, "the reason")
  }
}
