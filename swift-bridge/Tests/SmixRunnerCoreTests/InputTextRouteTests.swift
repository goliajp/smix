import XCTest
import FlyingFox
@testable import SmixRunnerCore

// InputTextRoute POCO unit tests. Route owns decode + envelope
// serialization only (no XCUITest).
//
// Wire contract cross-checked against both existing consumers/producers:
// - Rust client (crates/smix-runner-client HttpRunnerClient::input_text)
//   POSTs `{"text": <string>}` and parses a 200 OkEnvelope where absent
//   `ok` passes and `ok:false` is a refusal.
// - Kotlin runner (RunnerWire.decodeInputText) does
//   `JSONObject(payload).getString("text")` — "text" key required, must
//   be a string; extra fields ignored.
// The iOS decode must accept exactly the same body shape.
final class InputTextRouteTests: XCTestCase {

  private func parse(_ resp: HTTPResponse) async throws -> [String: Any] {
    let data = try await resp.bodyData
    return (try? JSONSerialization.jsonObject(with: data, options: []))
      as? [String: Any] ?? [:]
  }

  // -- decode --

  func test_decode_validBody_returnsText() throws {
    let body = Data(#"{"text":"hello world"}"#.utf8)
    let req = try InputTextRoute.decode(body)
    XCTAssertEqual(req, InputTextRoute.InputTextRequest(text: "hello world"))
  }

  func test_decode_emptyStringText_ok() throws {
    // Kotlin getString("text") accepts "" — so do we.
    let body = Data(#"{"text":""}"#.utf8)
    let req = try InputTextRoute.decode(body)
    XCTAssertEqual(req.text, "")
  }

  func test_decode_unicodeText_ok() throws {
    let body = Data(#"{"text":"héllo — 世界 🚀"}"#.utf8)
    let req = try InputTextRoute.decode(body)
    XCTAssertEqual(req.text, "héllo — 世界 🚀")
  }

  func test_decode_escapedCharactersInText_ok() throws {
    let body = Data(#"{"text":"line1\nline2\t\"quoted\""}"#.utf8)
    let req = try InputTextRoute.decode(body)
    XCTAssertEqual(req.text, "line1\nline2\t\"quoted\"")
  }

  func test_decode_extraFields_ignored() throws {
    // Additive payload fields are forward-compatible (Kotlin
    // getString ignores siblings too).
    let body = Data(#"{"text":"abc","future":123}"#.utf8)
    let req = try InputTextRoute.decode(body)
    XCTAssertEqual(req.text, "abc")
  }

  func test_decode_emptyBody_throwsInvalidJSON() {
    XCTAssertThrowsError(try InputTextRoute.decode(Data())) { err in
      XCTAssertEqual(err as? InputTextRoute.DecodeError, .invalidJSON)
    }
  }

  func test_decode_malformedJSON_throwsInvalidJSON() {
    let body = Data("{not json".utf8)
    XCTAssertThrowsError(try InputTextRoute.decode(body)) { err in
      XCTAssertEqual(err as? InputTextRoute.DecodeError, .invalidJSON)
    }
  }

  func test_decode_rootNotObject_throwsWrongType() {
    let body = Data(#"["text"]"#.utf8)
    XCTAssertThrowsError(try InputTextRoute.decode(body)) { err in
      guard let e = err as? InputTextRoute.DecodeError, case .wrongType = e else {
        return XCTFail("expected wrongType, got \(err)")
      }
    }
  }

  func test_decode_missingText_throwsMissingText() {
    let body = Data("{}".utf8)
    XCTAssertThrowsError(try InputTextRoute.decode(body)) { err in
      XCTAssertEqual(err as? InputTextRoute.DecodeError, .missingText)
    }
  }

  func test_decode_textIsNumber_throwsWrongType() {
    let body = Data(#"{"text":7}"#.utf8)
    XCTAssertThrowsError(try InputTextRoute.decode(body)) { err in
      guard let e = err as? InputTextRoute.DecodeError, case .wrongType(let msg) = e else {
        return XCTFail("expected wrongType, got \(err)")
      }
      XCTAssertTrue(msg.contains("text"), msg)
    }
  }

  // -- response envelopes --

  func test_success_okTrue_serializes() async throws {
    let resp = InputTextRoute.success(ok: true)
    XCTAssertEqual(resp.statusCode, .ok)
    let json = try await parse(resp)
    XCTAssertEqual(json["ok"] as? Bool, true)
    XCTAssertEqual(json.count, 1)
  }

  func test_success_okFalse_serializes() async throws {
    // ok:false on a 200 is what the Rust OkEnvelope.require_ok treats
    // as a refusal — daemon send failure surfaces here.
    let resp = InputTextRoute.success(ok: false)
    XCTAssertEqual(resp.statusCode, .ok)
    let json = try await parse(resp)
    XCTAssertEqual(json["ok"] as? Bool, false)
  }

  func test_badRequest_serializes() async throws {
    let resp = InputTextRoute.badRequest(reason: "missingText")
    XCTAssertEqual(resp.statusCode, .badRequest)
    let json = try await parse(resp)
    XCTAssertEqual(json["ok"] as? Bool, false)
    XCTAssertEqual(json["error"] as? String, "bad_request")
    XCTAssertEqual(json["reason"] as? String, "missingText")
  }

  func test_badRequest_reasonEscaped() async throws {
    let resp = InputTextRoute.badRequest(reason: "bad \"quote\"\nline")
    XCTAssertEqual(resp.statusCode, .badRequest)
    let json = try await parse(resp)
    XCTAssertEqual(json["reason"] as? String, "bad \"quote\"\nline")
  }

  // T6: the keys of the read-back and the focus rule, on the three decoders
  private let required = "focusBoundMs is required with tapped"
  private let notWhole = "focusBoundMs not a whole number of milliseconds, 0 or more"

  private func fill(_ extra: String) throws -> FillSequence.Ask {
    try KeyboardRoute.decodeFill(Data(#"{"selector":{"text":"_focused_"},"text":"ada"\#(extra)}"#.utf8)).ask
  }

  private func clear(_ extra: String) throws -> FillSequence.Ask {
    try KeyboardRoute.decodeClear(Data(#"{"selector":{"text":"_focused_"}\#(extra)}"#.utf8)).ask
  }

  private func type(_ extra: String) throws -> FillSequence.Ask {
    try InputTextRoute.decode(Data(#"{"text":"ada"\#(extra)}"#.utf8)).ask
  }

  private func reason(_ body: () throws -> FillSequence.Ask) -> String? {
    do {
      _ = try body()
      return nil
    } catch let e as KeyboardRoute.DecodeError {
      return e.reason
    } catch let e as InputTextRoute.DecodeError {
      return e.reason
    } catch {
      return "\(error)"
    }
  }

  func test_theReadBackKeysDecode() throws {
    let tapped = FocusInTarget.Tapped(identifier: "email", label: nil)
    let decoded: [FillSequence.Ask] = [
      try fill(#","tapped":{"identifier":"email"},"focusBoundMs":6000"#),
      try clear(#","tapped":{"identifier":"email"},"focusBoundMs":6000"#),
      try type(#","tapped":{"identifier":"email"},"focusBoundMs":6000"#),
      try fill(#","tapped":{"identifier":"email","text":"x"},"focusBoundMs":6000"#),
      try fill(""),
      try fill(#","reads":"ADA","secret":true,"readIntervalMs":50,"readBoundMs":1000,"clearBoundMs":500"#),
      try fill(#","focusBoundMs":6000"#),
      try clear(""),
      try type(""),
    ]
    XCTAssertEqual(decoded.count, 9)
    for i in 0..<4 {
      XCTAssertEqual(decoded[i].tapped, tapped, "\(i)")
      XCTAssertEqual(decoded[i].focusBound, 6, "\(i)")
    }
    XCTAssertEqual(decoded[4], FillSequence.Ask(text: "ada"))
    XCTAssertEqual(
      decoded[5],
      FillSequence.Ask(text: "ada", reads: "ADA", secret: true, readInterval: 0.05, readBound: 1, clearBound: 0.5))
    XCTAssertNil(decoded[6].tapped)
    XCTAssertEqual(decoded[7], FillSequence.Ask(text: ""))
    XCTAssertEqual(decoded[8], FillSequence.Ask(text: "ada", clearFirst: false))
  }

  func test_aRefusalNamesTheKey() {
    let reasons = [
      reason { try fill(#","tapped":{"identifier":"email"}"#) },
      reason { try fill(#","tapped":{"identifier":"email"},"focusBoundMs":"6000""#) },
      reason { try fill(#","tapped":{"identifier":"email"},"focusBoundMs":-1"#) },
      reason { try clear(#","tapped":{"label":"Email"}"#) },
      reason { try fill(#","tapped":{"identifier":"","label":"Email"},"focusBoundMs":6000"#) },
      reason { try type(#","tapped":{"label":""},"focusBoundMs":6000"#) },
    ]
    XCTAssertEqual(
      reasons, [required, notWhole, notWhole, required, "tapped.identifier is empty", "tapped.label is empty"])
    XCTAssertNotNil(reason { try fill(#","tapped":{},"focusBoundMs":6000"#) })
    XCTAssertNotNil(reason { try fill(#","tapped":{"text":"x"},"focusBoundMs":6000"#) })
    XCTAssertNotNil(reason { try type(#","tapped":{"text":"x"},"focusBoundMs":6000"#) })
    XCTAssertEqual(reason { try fill(#","reads":7"#) }, "reads not string")
  }

  // T4 (core): a point names what was tapped by itself; anything but two numbers from 0 to 1 is refused
  func test_aTappedPointDecodes() throws {
    let point = #","tapped":{"point":[0.25,1]},"focusBoundMs":6000"#
    let decoded = [try fill(point), try clear(point), try type(point)]
    XCTAssertEqual(decoded.count, 3)
    for ask in decoded {
      XCTAssertEqual(ask.tapped, FocusInTarget.Tapped(identifier: nil, label: nil, point: [0.25, 1]))
    }
    XCTAssertEqual(
      try fill(#","tapped":{"identifier":"email","point":[0,0.5]},"focusBoundMs":6000"#).tapped,
      FocusInTarget.Tapped(identifier: "email", label: nil, point: [0, 0.5]))
    let notAPoint = "tapped.point not two numbers from 0 to 1"
    let bad = [
      "[0.5]", "[0.5,1.2]", "[-0.1,0.5]", #"["0.5",0.5]"#, "[true,0.5]", "[0.5,0.5,0.5]", #""0.5,0.5""#, "{}",
    ]
    let reasons = bad.map { p in reason { try fill(#","tapped":{"identifier":"email","point":"# + p + #"},"focusBoundMs":6000"#) } }
    XCTAssertEqual(reasons, Array(repeating: notAPoint, count: 8))
    XCTAssertEqual(
      reason { try clear(#","tapped":{"point":null},"focusBoundMs":6000"#) },
      "tapped names no identifier, no label and no point")
  }

  func test_keyEventsReachTheAsk() throws {
    let root: [String: Any] = ["tapped": ["identifier": "email"], "focusBoundMs": 6000]
    for keyEvents in [false, true] {
      XCTAssertEqual(
        try FillSequence.ask(from: root, text: "a", clearFirst: true, keyEvents: keyEvents).keyEvents, keyEvents)
    }
    XCTAssertFalse(try fill("").keyEvents)
  }

  func test_aReadIntervalOutsideOneToAThousandIsRefused() throws {
    let refused = "readIntervalMs not a whole number of milliseconds from 1 to 1000"
    let decoders: [(String) throws -> FillSequence.Ask] = [fill, clear, type]
    let values = ["0", "1001", "-5", "1.5", #""100""#]
    var reasons: [String?] = []
    for decode in decoders {
      for v in values {
        reasons.append(reason { try decode(#","readIntervalMs":"# + v) })
      }
    }
    XCTAssertEqual(reasons.count, 15)
    XCTAssertEqual(reasons, Array(repeating: refused, count: 15))
    let held = try ["1", "250", "1000"].map { try fill(#","readIntervalMs":"# + $0).readInterval }
    XCTAssertEqual(held, [0.001, 0.25, 1])
    XCTAssertEqual(try fill("").readInterval, 0.1)
  }

  /// The decoder's words reach the body's `reason` unchanged, on each route.
  func test_theRouteAnswersTheRefusalInTheDecodersWords() async throws {
    let port = try await RouteHarness.freePort()
    let server = SmixRunnerServer()
    let runTask = Task {
      try await server.runForever(
        port: port, tapHandler: { _, _ in .notFound }, snapshotHandler: { _ in nil },
        fillHandler: { _, _, _ in .notFound }, clearHandler: { _, _ in .notFound },
        inputTextHandler: { req in FillSequence.Answer(req.ask) })
    }
    defer { runTask.cancel() }
    try await RouteHarness.waitUp(port)
    let bodies = [
      ("fill", #"{"selector":{"text":"_focused_"},"text":"a","tapped":{"identifier":"e"}}"#),
      ("clear", #"{"selector":{"text":"_focused_"},"tapped":{"identifier":"e"}}"#),
      ("input-text", #"{"text":"a","tapped":{"identifier":"e"}}"#),
    ]
    for (route, body) in bodies {
      var req = URLRequest(url: URL(string: "http://127.0.0.1:\(port)/\(route)")!)
      req.httpMethod = "POST"
      req.httpBody = Data(body.utf8)
      let (data, resp) = try await URLSession.shared.data(for: req)
      XCTAssertEqual((resp as? HTTPURLResponse)?.statusCode, 400, route)
      let json = try JSONSerialization.jsonObject(with: data) as? [String: Any]
      XCTAssertEqual(json?["reason"] as? String, required, route)
    }
    await RouteHarness.shutdown(port, runTask)
  }
}
