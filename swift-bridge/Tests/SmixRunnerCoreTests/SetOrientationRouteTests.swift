import XCTest
import FlyingFox
@testable import SmixRunnerCore

// SetOrientationRoute POCO unit tests — decode + envelope.
//
// The four orientation literals are the wire contract with the Rust
// client (HttpRunnerClient::turn_answer and turn / Orientation::as_wire).
// The answer carries what the device read back, which the host puts in
// the failure of a turn that did not read as asked.
final class SetOrientationRouteTests: XCTestCase {
  // -- decode --

  func test_decode_allFourValidOrientations() throws {
    for o in ["portrait", "portraitUpsideDown", "landscapeLeft", "landscapeRight"] {
      let body = Data(#"{"orientation":"\#(o)"}"#.utf8)
      let req = try SetOrientationRoute.decode(body)
      XCTAssertEqual(req, SetOrientationRoute.SetOrientationRequest(orientation: o))
    }
  }

  func test_validOrientations_tableMatchesWireLiterals() {
    XCTAssertEqual(
      SetOrientationRoute.validOrientations,
      ["portrait", "portraitUpsideDown", "landscapeLeft", "landscapeRight"])
  }

  func test_decode_emptyBody_throwsInvalidJSON() {
    XCTAssertThrowsError(try SetOrientationRoute.decode(Data())) { err in
      XCTAssertEqual(err as? SetOrientationRoute.DecodeError, .invalidJSON)
    }
  }

  func test_decode_malformedJSON_throwsInvalidJSON() {
    let body = Data("{not json".utf8)
    XCTAssertThrowsError(try SetOrientationRoute.decode(body)) { err in
      XCTAssertEqual(err as? SetOrientationRoute.DecodeError, .invalidJSON)
    }
  }

  func test_decode_rootNotObject_throwsWrongType() {
    let body = Data(#"["portrait"]"#.utf8)
    XCTAssertThrowsError(try SetOrientationRoute.decode(body)) { err in
      XCTAssertEqual(err as? SetOrientationRoute.DecodeError, .wrongType("root not object"))
    }
  }

  func test_decode_missingOrientation_throwsMissingOrientation() {
    let body = Data("{}".utf8)
    XCTAssertThrowsError(try SetOrientationRoute.decode(body)) { err in
      XCTAssertEqual(err as? SetOrientationRoute.DecodeError, .missingOrientation)
    }
  }

  func test_decode_orientationIsNumber_throwsWrongType() {
    let body = Data(#"{"orientation":90}"#.utf8)
    XCTAssertThrowsError(try SetOrientationRoute.decode(body)) { err in
      XCTAssertEqual(err as? SetOrientationRoute.DecodeError, .wrongType("orientation not string"))
    }
  }

  func test_decode_unknownOrientation_throwsUnknownOrientation() {
    let body = Data(#"{"orientation":"upsideDown"}"#.utf8)
    XCTAssertThrowsError(try SetOrientationRoute.decode(body)) { err in
      XCTAssertEqual(
        err as? SetOrientationRoute.DecodeError, .unknownOrientation("upsideDown"))
    }
  }

  // -- response builders --

  func test_success_okTrue_200ExactBody() async throws {
    let resp = SetOrientationRoute.success(ok: true)
    XCTAssertEqual(resp.statusCode, .ok)
    let body = try await String(decoding: resp.bodyData, as: UTF8.self)
    XCTAssertEqual(body, #"{"ok":true}"#)
  }

  func test_success_okFalse_200ExactBody() async throws {
    let resp = SetOrientationRoute.success(ok: false)
    XCTAssertEqual(resp.statusCode, .ok)
    let body = try await String(decoding: resp.bodyData, as: UTF8.self)
    XCTAssertEqual(body, #"{"ok":false}"#)
  }

  // -- read back --

  private func wire(_ outcome: SetOrientationRoute.Outcome) async throws -> [String: Any] {
    let resp = SetOrientationRoute.success(outcome)
    XCTAssertEqual(resp.statusCode, .ok)
    let data = try await resp.bodyData
    return try XCTUnwrap(try JSONSerialization.jsonObject(with: data) as? [String: Any])
  }

  func test_readBack_aTurnThatNeverReadsAsAsked_isNotOk_andSaysWhatItRead() async throws {
    var reads = 0
    let outcome = SetOrientationRoute.readBack(
      asked: "landscapeLeft", budget: PollBudget(limit: 0.2),
      read: { reads += 1; return "portrait" },
      pause: { Thread.sleep(forTimeInterval: 0.05) })
    XCTAssertEqual(outcome.read, "portrait")
    XCTAssertGreaterThanOrEqual(reads, 2, "a read begun after the budget must still be made")
    let body = try await wire(outcome)
    XCTAssertEqual(body["ok"] as? Bool, false)
    XCTAssertEqual(body["orientation"] as? String, "landscapeLeft")
    XCTAssertEqual(body["read"] as? String, "portrait")
    XCTAssertEqual(body["previousRead"] as? String, "portrait")
  }

  func test_readBack_aDeviceStillTurning_saysTheReadBeforeTheLast() async throws {
    var now = "landscapeRight"
    let outcome = SetOrientationRoute.readBack(
      asked: "landscapeLeft", budget: PollBudget(limit: 0),
      read: { now }, pause: { now = "portrait" })
    XCTAssertEqual(
      outcome,
      SetOrientationRoute.Outcome(
        asked: "landscapeLeft", read: "landscapeRight", previous: nil))
    let once = try await wire(outcome)
    XCTAssertFalse(once.keys.contains("previousRead"), "\(once)")

    var reads = ["landscapeRight", "faceUp", "portrait"]
    let turning = SetOrientationRoute.readBack(
      asked: "landscapeLeft", budget: PollBudget(limit: 0.1),
      read: { reads.count > 1 ? reads.removeFirst() : reads[0] },
      pause: { if reads.count == 1 { Thread.sleep(forTimeInterval: 0.2) } })
    XCTAssertEqual(turning.read, "portrait")
    let body = try await wire(turning)
    XCTAssertEqual(body["read"] as? String, "portrait")
    XCTAssertEqual(body["previousRead"] as? String, "faceUp")
  }

  func test_readBack_aTurnThatReadsAsAskedAtTheThirdRead_isOk_afterExactlyThreeReads()
    async throws
  {
    var reads = 0
    let outcome = SetOrientationRoute.readBack(
      asked: "landscapeLeft", budget: PollBudget(limit: 3.0),
      read: {
        reads += 1
        return reads >= 3 ? "landscapeLeft" : "portrait"
      },
      pause: {})
    XCTAssertEqual(reads, 3)
    XCTAssertEqual(
      outcome,
      SetOrientationRoute.Outcome(
        asked: "landscapeLeft", read: "landscapeLeft", previous: "portrait"))
    let body = try await wire(outcome)
    XCTAssertEqual(body["ok"] as? Bool, true)
    XCTAssertEqual(body["read"] as? String, "landscapeLeft")
  }

  func test_badRequest_400ExactBody() async throws {
    let resp = SetOrientationRoute.badRequest(reason: "unknownOrientation(\"diag\")")
    XCTAssertEqual(resp.statusCode, .badRequest)
    let body = try await String(decoding: resp.bodyData, as: UTF8.self)
    XCTAssertEqual(
      body, #"{"ok":false,"error":"bad_request","reason":"unknownOrientation(\"diag\")"}"#)
  }
}
